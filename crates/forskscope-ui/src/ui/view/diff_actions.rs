//! Diff workspace action functions (pure state mutations, RFC-003 §state ownership).
//! These are free functions used by `diff.rs` components and `app.rs` keyboard handlers.

use std::path::PathBuf;

use dioxus::prelude::*;
use dioxus_core::spawn_forever;

use forskscope_compare::CoreError;
use forskscope_compare::diff::HunkId;
use forskscope_compare::encoding::BomPresence;
use forskscope_compare::error::{AppError, AppErrorKind, RecoveryAction};
use forskscope_edit::compare_prep::{
    SaveTargetBlockReason, SaveTargetSnapshot, SaveTargetState, TargetExpectation,
    inspect_save_target,
};
use forskscope_edit::save::{
    BackupPolicy, SaveOutcome, SaveRequest, TargetPrecondition, save_text,
};
use forskscope_ui_logic::{CompareTabId, SaveErrorView};

use crate::i18n::{TranslatableMessage, t};
use crate::state::tab::CompareTab;
use crate::state::{Modal, Store};

// ─── Public action functions ──────────────────────────────────────────────────

/// RFC-103 §1 (F245) and §2 (stop at the ends): given the id currently
/// focused (if any) and the full, ordered list of every change hunk's
/// own id — the same list the highlight and the `n / m` counter both
/// read, *not* only the pending ones — which id should become focused
/// after stepping by `delta`. `None` means nothing happens at all:
/// there are no changes, there is only one (§2: "one change only: both
/// unavailable"), or `delta` would step past the first or last one
/// (§2: no wrap — stopping, not cycling around).
///
/// **This is also the availability rule** ([`can_move_focus_on_screen`]
/// is just `.is_some()` of [`focus_after_move_on_screen`], which itself
/// calls back into this function), per RFC-103 §2's own "the rule for
/// whether a button is available is the rule for what pressing it
/// would do" — a single function instead of two that could silently
/// drift apart.
///
/// Pure: no `Store`, no page access, so F245's own regression (the
/// highlight indexing into every change while `apply_focused_hunk`
/// indexed into *pending* changes only, with the two disagreeing the
/// moment one change before the focused one is applied) is provable
/// without a live `Store` or webview — see
/// `enter_applies_each_change_exactly_once_in_order` below.
///
/// `current` missing from `all_change_ids` (stale, or `None` — should
/// not normally happen once a comparison is open; [`first_change_id`]
/// focuses the first change on open and reload) steps from the start
/// of the list rather than losing the move entirely.
pub(crate) fn focus_after_move(
    current: Option<HunkId>,
    all_change_ids: &[HunkId],
    delta: i32,
) -> Option<HunkId> {
    if all_change_ids.len() < 2 {
        return None;
    }
    let idx = current
        .and_then(|id| all_change_ids.iter().position(|&x| x == id))
        .unwrap_or(0) as i32;
    let next = idx + delta;
    if next < 0 || next >= all_change_ids.len() as i32 {
        return None;
    }
    Some(all_change_ids[next as usize])
}

// ── RFC-103 §3: start from what's on screen ─────────────────────────────

/// One change's own position, relative to the diff's own scrollable
/// viewport — `top`/`bottom`, [`DomRect`](https://developer.mozilla.org/en-US/docs/Web/API/DOMRect)-shaped,
/// in the same coordinate space `getBoundingClientRect` already gives
/// both a hunk's own element and the `.diff-scroll` container's, so
/// neither side needs to account for scroll offset by hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChangeRect {
    pub hunk_id: HunkId,
    pub top: f64,
    pub bottom: f64,
}

/// A snapshot of every change's own position, read from the page at
/// some point — `rects` empty means "not read yet" (or there are no
/// changes), in which case [`focus_after_move_on_screen`] degrades to
/// plain [`focus_after_move`] rather than acting on stale emptiness as
/// if nothing were ever on screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OnScreenGeometry {
    pub viewport_top: f64,
    pub viewport_bottom: f64,
    pub rects: Vec<ChangeRect>,
}

/// RFC-103 §3: "a change is on screen when any part of it is inside
/// the diff's visible area."
fn is_on_screen(rect: &ChangeRect, geometry: &OnScreenGeometry) -> bool {
    rect.bottom > geometry.viewport_top && rect.top < geometry.viewport_bottom
}

/// RFC-103 §3, layered onto §1/§2's [`focus_after_move`]: if the
/// currently focused change is on screen, step from it exactly as
/// before (§3 changes nothing there). If it isn't — scrolled away, or
/// nothing focused yet — Next starts from the first change that
/// starts at or below the top of the visible area, and Previous from
/// the last one that starts at or above the bottom, so a change
/// already on screen is never skipped. `geometry.rects` empty (not
/// read yet, or no changes) falls back to plain `focus_after_move`,
/// same as "no changes" already does there.
///
/// Round 2 (review 255): two corrections to §3's first cut.
/// - **§2.2:** a rect whose id isn't among `all_change_ids` belongs to a
///   *different* diff — hunk ids are unique only within one
///   `DiffDocument` (RFC-086 §4), so a tab switch or a re-compare can
///   leave a stale, foreign-tab rect behind long enough to be read here.
///   Such rects are dropped before anything else; if nothing real is
///   left, this is "not read" the same as an empty `rects`.
/// - **§2.3:** with the focus off screen and *nothing real ahead in
///   view* (scrolled past the last change, or before the first), this
///   now returns `None` rather than falling back to plain stepping from
///   the stale focus — that fallback used to jump the view back up to
///   it, exactly what #109 asked to stop. The fallback to plain
///   stepping stays only for "no real geometry at all".
///
/// **This is also §3's own availability rule**
/// ([`can_move_focus_on_screen`] is just `.is_some()` of this), for the
/// same reason §2's [`can_move_focus`] is — see `focus_after_move`'s
/// own doc.
///
/// Pure: `geometry` is read from the page once, by the caller — see
/// [`read_change_rects`] for the one place that needs a live webview.
pub(crate) fn focus_after_move_on_screen(
    current: Option<HunkId>,
    all_change_ids: &[HunkId],
    geometry: &OnScreenGeometry,
    delta: i32,
) -> Option<HunkId> {
    let rects: Vec<ChangeRect> = geometry
        .rects
        .iter()
        .copied()
        .filter(|r| all_change_ids.contains(&r.hunk_id))
        .collect();
    if rects.is_empty() {
        return focus_after_move(current, all_change_ids, delta);
    }
    let current_on_screen = current
        .and_then(|id| rects.iter().find(|r| r.hunk_id == id))
        .is_some_and(|r| is_on_screen(r, geometry));
    if current_on_screen {
        return focus_after_move(current, all_change_ids, delta);
    }
    if delta > 0 {
        rects
            .iter()
            .find(|r| r.top >= geometry.viewport_top)
            .map(|r| r.hunk_id)
    } else {
        rects
            .iter()
            .rev()
            .find(|r| r.top <= geometry.viewport_bottom)
            .map(|r| r.hunk_id)
    }
}

/// RFC-103 round 2 (review 255 §2.2): `store.on_screen_changes`, but
/// only if it was actually read for `tab_id` — otherwise treated the
/// same as "not read at all" ([`OnScreenGeometry::default`]), never
/// handed to a different diff as if it were its own. The one call site
/// that reads the cached geometry rather than reading it fresh
/// (`TabSnapshot::from_tab`, via `DiffWorkspace`) goes through this
/// rather than `store.on_screen_changes.read()` directly, so a stale
/// cross-tab read can never reach [`focus_after_move_on_screen`]'s own
/// availability decision before the owning tab's own refresh has had a
/// chance to run — see [`Store::on_screen_changes_tab`](crate::state::Store).
pub(crate) fn current_on_screen_geometry(store: &Store, tab_id: CompareTabId) -> OnScreenGeometry {
    if *store.on_screen_changes_tab.read() == Some(tab_id) {
        store.on_screen_changes.read().clone()
    } else {
        OnScreenGeometry::default()
    }
}

/// RFC-103 §3: whether *Next change*/*Previous change* would do
/// anything from `current`, accounting for what's on screen — see
/// [`focus_after_move_on_screen`]'s own doc.
pub(crate) fn can_move_focus_on_screen(
    current: Option<HunkId>,
    all_change_ids: &[HunkId],
    geometry: &OnScreenGeometry,
    delta: i32,
) -> bool {
    focus_after_move_on_screen(current, all_change_ids, geometry, delta).is_some()
}

#[derive(serde::Deserialize)]
struct RawChangeRect {
    id: HunkId,
    top: f64,
    bottom: f64,
}

#[derive(serde::Deserialize)]
struct RawOnScreenGeometry {
    viewport_top: f64,
    viewport_bottom: f64,
    rects: Vec<RawChangeRect>,
}

/// RFC-103 §3's own Risk, named directly: the only part of "start from
/// what's on screen" that needs a live page — [`focus_after_move_on_screen`]
/// itself is pure. Reads each change's own position through its
/// existing `h-{hunk_id}` element (the same one [`scroll_to_hunk`]
/// already scrolls to), relative to the `.diff-scroll` container that
/// owns this diff's own vertical scrolling — found via the first
/// matched change's own ancestor, since `.diff-scroll` carries no
/// per-tab id (only one diff tab is ever mounted at a time,
/// `app.rs`'s own `(Some(index), None) => DiffWorkspace { index }`).
///
/// `None` if no hunk element was found at all (no changes, or the page
/// not yet mounted) — callers treat that the same as an empty
/// [`OnScreenGeometry`].
pub(crate) async fn read_change_rects(all_change_ids: &[HunkId]) -> Option<OnScreenGeometry> {
    if all_change_ids.is_empty() {
        return None;
    }
    let ids_js = all_change_ids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let js = format!(
        "const ids = [{ids_js}]; \
         const rects = []; \
         let container = null; \
         for (const id of ids) {{ \
           const el = document.getElementById('h-' + id); \
           if (!el) continue; \
           if (!container) container = el.closest('.diff-scroll'); \
           const r = el.getBoundingClientRect(); \
           rects.push({{id, top: r.top, bottom: r.bottom}}); \
         }} \
         if (!container) {{ dioxus.send(JSON.stringify(null)); }} \
         else {{ \
           const cr = container.getBoundingClientRect(); \
           dioxus.send(JSON.stringify({{viewport_top: cr.top, viewport_bottom: cr.bottom, rects}})); \
         }}"
    );
    let mut eval = dioxus::document::eval(&js);
    let raw = eval.recv::<String>().await.ok()?;
    let parsed: Option<RawOnScreenGeometry> = serde_json::from_str(&raw).ok()?;
    parsed.map(|g| OnScreenGeometry {
        viewport_top: g.viewport_top,
        viewport_bottom: g.viewport_bottom,
        rects: g
            .rects
            .into_iter()
            .map(|r| ChangeRect {
                hunk_id: r.id,
                top: r.top,
                bottom: r.bottom,
            })
            .collect(),
    })
}

/// What Enter just did, so the caller knows whether to scroll to a
/// *newly*-focused change or merely bring the still-focused one into
/// view — see [`apply_focused_hunk_inner`].
enum EnterOutcome {
    /// Applied the focused change and advanced focus to `HunkId` (the
    /// next pending change, or the one just applied if there wasn't
    /// one — RFC-103 §2, unchanged by §4).
    Applied(HunkId),
    /// RFC-103 §4: the focused change is pending but off screen —
    /// nothing was applied; `HunkId` (the unchanged focus) should be
    /// scrolled into view so the *next* Enter can apply it.
    BroughtIntoView(HunkId),
}

/// The store-mutating half of [`apply_focused_hunk`] — everything
/// except the page scroll, which only makes sense with a live webview
/// behind it (`document::eval` has none in a plain unit test's
/// synthetic `with_test_store` root). `None` means Enter does nothing
/// at all: no tab, read-only, nothing focused, or the focused change
/// isn't pending (already applied) — RFC-103 §4: "already applied,
/// Enter does nothing" takes priority over the on-screen check, since
/// there's nothing worth bringing into view.
///
/// `geometry` empty (not read yet) applies unconditionally once
/// pending, exactly as §1/§2 did before §4 existed — the same
/// graceful-degradation shape as [`focus_after_move_on_screen`].
fn apply_focused_hunk_inner(
    store: &mut Store,
    index: usize,
    geometry: &OnScreenGeometry,
) -> Option<EnterOutcome> {
    let mut tabs = store.tabs.write();
    let tab = tabs.get_mut(index)?;
    if !tab.can_save {
        return None;
    }
    let id = tab.focused_hunk?;
    let is_pending = tab
        .merge
        .hunks()
        .iter()
        .any(|h| h.hunk_id == id && h.is_pending_change());
    if !is_pending {
        return None;
    }
    let on_screen = geometry.rects.is_empty()
        || geometry
            .rects
            .iter()
            .find(|r| r.hunk_id == id)
            .is_some_and(|r| is_on_screen(r, geometry));
    if !on_screen {
        // RFC-103 §4: out of view — scroll it into view, apply nothing;
        // the next Enter (by then on screen) applies it.
        return Some(EnterOutcome::BroughtIntoView(id));
    }
    tab.merge.apply_left_to_right(id).ok()?;
    // Advance to the next *pending* change (RFC-103 §4, round 2 — review
    // 255 §2.1), not just the next change of any kind: a change further
    // along may already have been applied out of order (its own per-hunk
    // apply control, in the Act column), in which case landing on it
    // would make the following Enter do nothing, silently. No change
    // ahead is still pending (including "nothing ahead at all", RFC-103
    // §2's no-wrap) leaves the focus on what was just applied, same as
    // before this round.
    let hunks = tab.merge.hunks();
    let all_ids: Vec<HunkId> = hunks
        .iter()
        .filter(|h| h.kind.is_change())
        .map(|h| h.hunk_id)
        .collect();
    let after = all_ids.iter().position(|&x| x == id).map_or(0, |i| i + 1);
    let next = all_ids[after..]
        .iter()
        .copied()
        .find(|&candidate| {
            hunks
                .iter()
                .any(|h| h.hunk_id == candidate && h.is_pending_change())
        })
        .unwrap_or(id);
    tab.focused_hunk = Some(next);
    Some(EnterOutcome::Applied(next))
}

/// Apply the focused changed hunk and auto-advance to the next one —
/// RFC-103 §4: reads this tab's current on-screen geometry fresh
/// first (same "and when a press needs it" as [`move_focus`]), so an
/// Enter on a change that's scrolled out of view brings it into sight
/// instead of applying it blind.
pub fn apply_focused_hunk(store: &mut Store, index: usize) {
    let mut store = *store;
    spawn(async move {
        let (tab_id, all_ids): (CompareTabId, Vec<HunkId>) = {
            let tabs = store.tabs.read();
            let Some(tab) = tabs.get(index) else {
                return;
            };
            if !tab.can_save {
                return;
            }
            let Some(id) = tab.focused_hunk else {
                return;
            };
            let is_pending = tab
                .merge
                .hunks()
                .iter()
                .any(|h| h.hunk_id == id && h.is_pending_change());
            if !is_pending {
                return;
            }
            (
                tab.id,
                tab.merge
                    .hunks()
                    .iter()
                    .filter(|h| h.kind.is_change())
                    .map(|h| h.hunk_id)
                    .collect(),
            )
        };
        let geometry = read_change_rects(&all_ids).await.unwrap_or_default();
        store.on_screen_changes.set(geometry.clone());
        store.on_screen_changes_tab.set(Some(tab_id));
        match apply_focused_hunk_inner(&mut store, index, &geometry) {
            Some(EnterOutcome::Applied(hunk_id) | EnterOutcome::BroughtIntoView(hunk_id)) => {
                scroll_to_hunk(hunk_id);
            }
            None => {}
        }
    });
}

/// The store-mutating decision behind both *Next change* and *Previous
/// change* — geometry-aware (RFC-103 §3): `geometry` empty (no changes,
/// or not read yet) falls back to plain id-stepping exactly as before
/// §3 existed, via [`focus_after_move_on_screen`]'s own fallback, so
/// this one function covers §1/§2's original tests (pass
/// `&OnScreenGeometry::default()`) and §3's on-screen-aware ones alike
/// — never two separately-maintained rules.
fn move_focus_inner(
    store: &mut Store,
    index: usize,
    geometry: &OnScreenGeometry,
    delta: i32,
) -> Option<HunkId> {
    let mut tabs = store.tabs.write();
    let tab = tabs.get_mut(index)?;
    let all_ids: Vec<HunkId> = tab
        .merge
        .hunks()
        .iter()
        .filter(|h| h.kind.is_change())
        .map(|h| h.hunk_id)
        .collect();
    // RFC-103 §2: `None` here means "at an end, do nothing" — `?`, not an
    // unconditional assignment, so the focus is never cleared when
    // there is genuinely nowhere to move to.
    let next = focus_after_move_on_screen(tab.focused_hunk, &all_ids, geometry, delta)?;
    tab.focused_hunk = Some(next);
    Some(next)
}

/// *Next change*/*Previous change* (F7/F8, and the toolbar buttons):
/// reads this tab's current on-screen geometry fresh — RFC-103 §3's own
/// "and when a press needs it", not just the ~100ms-debounced
/// background reading `DiffWorkspace`'s own scroll listener keeps for
/// the toolbar's displayed availability — then applies
/// [`move_focus_inner`]'s decision. Async only because the geometry
/// read needs a live webview; the decision itself stays in that one
/// synchronous, testable function.
pub fn move_focus(store: &mut Store, index: usize, delta: i32) {
    let mut store = *store;
    spawn(async move {
        let (tab_id, all_ids): (CompareTabId, Vec<HunkId>) = {
            let tabs = store.tabs.read();
            let Some(tab) = tabs.get(index) else {
                return;
            };
            (
                tab.id,
                tab.merge
                    .hunks()
                    .iter()
                    .filter(|h| h.kind.is_change())
                    .map(|h| h.hunk_id)
                    .collect(),
            )
        };
        let geometry = read_change_rects(&all_ids).await.unwrap_or_default();
        store.on_screen_changes.set(geometry.clone());
        store.on_screen_changes_tab.set(Some(tab_id));
        if let Some(hunk_id) = move_focus_inner(&mut store, index, &geometry, delta) {
            scroll_to_hunk(hunk_id);
        }
    });
}

fn scroll_to_hunk(hunk_id: HunkId) {
    spawn(async move {
        let _ = dioxus::document::eval(
            &format!("document.getElementById('h-{hunk_id}')?.scrollIntoView({{block:'nearest',behavior:'smooth'}});")
        ).await;
    });
}

pub fn save_tab(store: &mut Store, index: usize) {
    dispatch(store, index, build_request(store, index, false, None));
}

/// Save As: the destination is a path the tab's `save_target` doesn't
/// describe, so it's inspected fresh rather than reused — RFC-077:
/// "validate/inspect the selected destination and derive `MustBeAbsent` or
/// `MustMatch`; selecting an existing file does not imply force." `force`
/// is always `false` here; only [`confirm_overwrite`] ever constructs
/// [`TargetPrecondition::Force`], and only for the exact path the user just
/// confirmed (review 048 C1 — never a path a stale `Store` read reintroduces).
pub fn save_as(store: &mut Store, index: usize, path: String) {
    let target = PathBuf::from(&path);
    dispatch(
        store,
        index,
        build_request(store, index, false, Some(target)),
    );
}

/// What choosing `target` as a Save As destination requires, before any
/// write is attempted — `SaveAsModal`'s pre-check (review 050 §3.2). Reuses
/// [`inspect_save_target`]'s classification rather than a plain
/// `Path::exists()`, which could not distinguish "exists and is
/// overwritable" from "exists and can never be written to" (a directory, a
/// binary file, ...) — the latter used to show a confirmation dialog asking
/// to overwrite something that would then be refused as unwritable one step
/// later.
pub enum SaveAsPrecheck {
    /// Nothing exists at this path yet — proceed straight to `save_as`.
    New,
    /// A plain, writable file exists — show a pre-write confirmation.
    Overwrite,
    /// This path can never be written to — report immediately, no
    /// confirmation dialog to dismiss first.
    Blocked(TranslatableMessage),
}

pub fn precheck_save_as_target(
    store: &Store,
    index: usize,
    target: &std::path::Path,
) -> SaveAsPrecheck {
    let tabs = store.tabs.read();
    let Some(tab) = tabs.get(index) else {
        return SaveAsPrecheck::New;
    };
    let fallback_encoding = current_encoding_label(tab);
    let fallback_bom = current_bom(tab);
    match inspect_save_target(target, &fallback_encoding, fallback_bom).state {
        SaveTargetState::Writable {
            expectation: TargetExpectation::MustBeAbsent,
            ..
        } => SaveAsPrecheck::New,
        SaveTargetState::Writable {
            expectation: TargetExpectation::MustMatch(_),
            ..
        } => SaveAsPrecheck::Overwrite,
        SaveTargetState::Blocked { reason } => SaveAsPrecheck::Blocked(describe_block(&reason)),
    }
}

/// The confirmed-overwrite flow, reached only from `OverwriteModal`'s
/// `Modal::ConfirmOverwrite(index, target)` — `target` is `request.target`
/// from whichever save produced the conflict (review 048 C1: the tab's own
/// save target for a plain `save_tab` conflict, or the exact Save As
/// destination for a Save As conflict — never one confused for the other).
pub fn confirm_overwrite(store: &mut Store, index: usize, target: PathBuf) {
    dispatch(
        store,
        index,
        build_request(store, index, true, Some(target)),
    );
}

/// Common tail for every save entry point: run the request (if any) through
/// `save_text` and `handle_result`, report a blocked destination (review
/// 048 C2 — a blocked target used to fail silently), or show F88a's guard
/// dialog without ever calling `save_text` at all.
fn dispatch(store: &mut Store, index: usize, outcome: RequestOutcome) {
    match outcome {
        RequestOutcome::Ready(request) => {
            let result = save_text(&request);
            handle_result(store, index, &request, result);
        }
        RequestOutcome::NotSaveable => {}
        RequestOutcome::Blocked(reason) => {
            store.notify(describe_block(&reason));
        }
        RequestOutcome::RequiresGuard(target) => {
            // F88a/RFC-082 §D3 §4: known purely from already-loaded state
            // (unlike F87's lossy-encode check, which needs the actual
            // content), so this never reaches save_text at all — no write
            // is even attempted, let alone refused mid-flight.
            let app_err = AppError::new(
                AppErrorKind::UnsavableAfterDecodeLoss,
                "one or both loaded sides required decode substitutions",
            );
            let view = SaveErrorView::from_error(
                &app_err,
                Some(
                    forskscope_desktop::platform::display_path(&target)
                        .display()
                        .to_string(),
                ),
            );
            store.modal.set(Modal::SaveError(index, target, view));
        }
    }
}

/// What [`build_request`] found, distinguishing an ordinary "nothing to do"
/// (no tab, tab isn't saveable) from a destination that exists but cannot be
/// written to — the two used to be conflated into one silent `None`
/// (review 048 C2) — and (F88a) a save that must be blocked and explained
/// because of what happened at *load* time, not at this write attempt.
enum RequestOutcome {
    Ready(SaveRequest),
    NotSaveable,
    Blocked(SaveTargetBlockReason),
    RequiresGuard(PathBuf),
}

/// Builds the exact write that will be attempted, using only `tab.save_target`
/// for target path, precondition, and encoding (RFC-077: `build_request`
/// "never reads `right_doc.fingerprint_at_load` as an implicit save
/// target"). `target: Some(_)` is Save As (or, with `force: true`, a
/// confirmed overwrite of that same explicit destination — see
/// [`confirm_overwrite`]); `target: None` is a normal, unforced save.
fn build_request(
    store: &Store,
    index: usize,
    force: bool,
    target: Option<PathBuf>,
) -> RequestOutcome {
    let tabs = store.tabs.read();
    let Some(tab) = tabs.get(index) else {
        return RequestOutcome::NotSaveable;
    };
    if !tab.can_save {
        return RequestOutcome::NotSaveable;
    }
    if tab.save_capability.requires_guard() {
        let guard_target = target.clone().unwrap_or_else(|| {
            tab.save_target
                .as_ref()
                .map(|st| st.path.clone())
                .unwrap_or_default()
        });
        return RequestOutcome::RequiresGuard(guard_target);
    }

    let (tgt, precondition, encoding_label, bom) = match target {
        Some(explicit) => {
            let fallback_encoding = current_encoding_label(tab);
            let fallback_bom = current_bom(tab);
            let snapshot = inspect_save_target(&explicit, &fallback_encoding, fallback_bom);
            match snapshot.state {
                SaveTargetState::Writable {
                    expectation,
                    encoding_label,
                    bom,
                } => {
                    let precondition = if force {
                        TargetPrecondition::Force
                    } else {
                        to_precondition(expectation)
                    };
                    (explicit, precondition, encoding_label, bom)
                }
                // Force still rejects an unsupported target kind (RFC-077:
                // "Force... still rejects unsupported target kinds unless
                // the user chose a different valid path") — it bypasses the
                // conflict check, not the classification.
                SaveTargetState::Blocked { reason } => return RequestOutcome::Blocked(reason),
            }
        }
        None => {
            let Some(save_target) = tab.save_target.as_ref() else {
                return RequestOutcome::NotSaveable;
            };
            match &save_target.state {
                SaveTargetState::Writable {
                    expectation,
                    encoding_label,
                    bom,
                } => {
                    let precondition = if force {
                        TargetPrecondition::Force
                    } else {
                        to_precondition(*expectation)
                    };
                    (
                        save_target.path.clone(),
                        precondition,
                        encoding_label.clone(),
                        *bom,
                    )
                }
                SaveTargetState::Blocked { reason } => {
                    return RequestOutcome::Blocked(reason.clone());
                }
            }
        }
    };

    // RFC-095 §4.5: a document-portal file's backup would report success
    // but never reach the host - the portal keeps it as a sandbox-only
    // temporary copy - so it is not attempted at all for one. Outside a
    // Flatpak, is_document_portal_file is always false and this is the
    // same SiblingBak as before.
    let flatpak = forskscope_desktop::platform::flatpak();
    let backup = if forskscope_desktop::platform::is_document_portal_file(&flatpak, &tgt) {
        BackupPolicy::None
    } else {
        BackupPolicy::SiblingBak
    };

    RequestOutcome::Ready(SaveRequest {
        target: tgt,
        content: tab.merge.result_text(),
        encoding_label,
        bom,
        precondition,
        backup,
    })
}

fn to_precondition(expectation: TargetExpectation) -> TargetPrecondition {
    match expectation {
        TargetExpectation::MustMatch(fp) => TargetPrecondition::MustMatch(fp),
        TargetExpectation::MustBeAbsent => TargetPrecondition::MustBeAbsent,
    }
}

fn current_encoding_label(tab: &CompareTab) -> String {
    tab.save_target
        .as_ref()
        .and_then(|st| match &st.state {
            SaveTargetState::Writable { encoding_label, .. } => Some(encoding_label.clone()),
            SaveTargetState::Blocked { .. } => None,
        })
        .unwrap_or_else(|| "UTF-8".into())
}

/// RFC-083 §2: the BOM fallback mirroring [`current_encoding_label`] — both
/// describe "what this target's bytes currently look like," so a Save As
/// destination that doesn't exist yet inherits both from the tab's current
/// save target, not just the encoding.
fn current_bom(tab: &CompareTab) -> BomPresence {
    tab.save_target
        .as_ref()
        .and_then(|st| match &st.state {
            SaveTargetState::Writable { bom, .. } => Some(*bom),
            SaveTargetState::Blocked { .. } => None,
        })
        .unwrap_or_default()
}

/// User-facing message for a save destination `build_request` refused
/// (review 048 C2). F238 (review 238 §1.4): this used to bypass `t()`
/// entirely — a toast only, never rendered through `TranslatedText`, so
/// `reason`/`message` (the OS's own text) go in as plain substitutions,
/// same as `tf()` itself (review 232 §3.4's "where markup isn't possible,
/// it goes in as it is" rule) rather than needing isolation here.
fn describe_block(reason: &SaveTargetBlockReason) -> TranslatableMessage {
    match reason {
        SaveTargetBlockReason::Binary => TranslatableMessage::new("cannot-save-here-binary"),
        SaveTargetBlockReason::Spreadsheet => {
            TranslatableMessage::new("cannot-save-here-spreadsheet")
        }
        SaveTargetBlockReason::NotAPlainFile { reason } => {
            TranslatableMessage::new("cannot-save-here-not-a-plain-file")
                .arg("reason", reason.clone())
                .isolating("reason")
        }
        SaveTargetBlockReason::Unreadable { message } => {
            TranslatableMessage::new("cannot-save-here-unreadable")
                .arg("message", message.clone())
                .isolating("message")
        }
    }
}

/// F238 (review 238 §1.4): `UserMessage::for_kind`'s short texts
/// (`forskscope-compare`) never passed through translation — that crate
/// keeps no i18n of its own (RFC-093 crate boundaries), so the catalog id
/// for a kind's short text is looked up here, in the UI, instead of ever
/// reading `AppError::message.short` for display. Each arm names its own
/// literal id, not through a variable, so `cargo xtask i18n`'s usage scan
/// can see every one as used. `.detail` and the recovery-button labels
/// are a separate, larger system (`SaveErrorView`/`action_label`) not in
/// 203a's own finding and out of this reply's scope.
pub(crate) fn app_error_kind_short_id(kind: AppErrorKind) -> &'static str {
    match kind {
        AppErrorKind::PathNotFound => "app-error-path-not-found",
        AppErrorKind::PathNotFile => "app-error-path-not-file",
        AppErrorKind::PathNotDirectory => "app-error-path-not-directory",
        AppErrorKind::PermissionDenied => "app-error-permission-denied",
        AppErrorKind::SymlinkUnsupported => "app-error-symlink-unsupported",
        AppErrorKind::FileReadFailed => "app-error-file-read-failed",
        AppErrorKind::FileWriteFailed => "app-error-file-write-failed",
        AppErrorKind::EncodingDetectionFailed => "app-error-encoding-detection-failed",
        AppErrorKind::DecodeLossy => "app-error-decode-lossy",
        AppErrorKind::EncodeLossy => "app-error-encode-lossy",
        AppErrorKind::UnsavableAfterDecodeLoss => "app-error-unsavable-after-decode-loss",
        AppErrorKind::BinaryNotComparable => "app-error-binary-not-comparable",
        AppErrorKind::FileTooLarge => "app-error-file-too-large",
        AppErrorKind::DiffFailed => "app-error-diff-failed",
        AppErrorKind::InlineDiffTooLarge => "app-error-inline-diff-too-large",
        AppErrorKind::SaveConflict => "app-error-save-conflict",
        AppErrorKind::ExternalModificationDetected => "app-error-external-modification-detected",
        AppErrorKind::BackupFailed => "app-error-backup-failed",
        AppErrorKind::BackgroundJobFailed => "app-error-background-job-failed",
        AppErrorKind::BackgroundJobCancelled => "app-error-background-job-cancelled",
        AppErrorKind::SessionTooNew => "app-error-session-too-new",
        AppErrorKind::SessionCorrupted => "app-error-session-corrupted",
        AppErrorKind::VcsUnavailable => "app-error-vcs-unavailable",
        AppErrorKind::VcsCommandFailed => "app-error-vcs-command-failed",
        AppErrorKind::SpreadsheetReadFailed => "app-error-spreadsheet-read-failed",
        AppErrorKind::EncryptedWorkbook => "app-error-encrypted-workbook",
        AppErrorKind::InternalFault => "app-error-internal-fault",
    }
}

/// F238 remainder (review 239 §2.2): `UserMessage::for_kind`'s *detail*
/// texts, mapped the same way `app_error_kind_short_id` already maps the
/// short ones. `None` only for `BackgroundJobCancelled` — `for_kind`'s
/// own detail for that kind is `""`, nothing to translate, and this
/// catalog's own parser rejects an empty value after `" = "` (confirmed
/// by reading `catalog.rs`'s `parse`, not assumed).
pub(crate) fn app_error_kind_detail_id(kind: AppErrorKind) -> Option<&'static str> {
    Some(match kind {
        AppErrorKind::PathNotFound => "app-error-detail-path-not-found",
        AppErrorKind::PathNotFile => "app-error-detail-path-not-file",
        AppErrorKind::PathNotDirectory => "app-error-detail-path-not-directory",
        AppErrorKind::PermissionDenied => "app-error-detail-permission-denied",
        AppErrorKind::SymlinkUnsupported => "app-error-detail-symlink-unsupported",
        AppErrorKind::FileReadFailed => "app-error-detail-file-read-failed",
        AppErrorKind::FileWriteFailed => "app-error-detail-file-write-failed",
        AppErrorKind::EncodingDetectionFailed => "app-error-detail-encoding-detection-failed",
        AppErrorKind::DecodeLossy => "app-error-detail-decode-lossy",
        AppErrorKind::EncodeLossy => "app-error-detail-encode-lossy",
        AppErrorKind::UnsavableAfterDecodeLoss => "app-error-detail-unsavable-after-decode-loss",
        AppErrorKind::BinaryNotComparable => "app-error-detail-binary-not-comparable",
        AppErrorKind::FileTooLarge => "app-error-detail-file-too-large",
        AppErrorKind::DiffFailed => "app-error-detail-diff-failed",
        AppErrorKind::InlineDiffTooLarge => "app-error-detail-inline-diff-too-large",
        AppErrorKind::SaveConflict => "app-error-detail-save-conflict",
        AppErrorKind::ExternalModificationDetected => {
            "app-error-detail-external-modification-detected"
        }
        AppErrorKind::BackupFailed => "app-error-detail-backup-failed",
        AppErrorKind::BackgroundJobFailed => "app-error-detail-background-job-failed",
        AppErrorKind::BackgroundJobCancelled => return None,
        AppErrorKind::SessionTooNew => "app-error-detail-session-too-new",
        AppErrorKind::SessionCorrupted => "app-error-detail-session-corrupted",
        AppErrorKind::VcsUnavailable => "app-error-detail-vcs-unavailable",
        AppErrorKind::VcsCommandFailed => "app-error-detail-vcs-command-failed",
        AppErrorKind::SpreadsheetReadFailed => "app-error-detail-spreadsheet-read-failed",
        AppErrorKind::EncryptedWorkbook => "app-error-detail-encrypted-workbook",
        AppErrorKind::InternalFault => "app-error-detail-internal-fault",
    })
}

/// The translated body message for a [`SaveErrorView`] (review 239
/// §2.2/F238): the static per-kind detail, except `EncodeLossy` built
/// from a real `CoreError::Encode`, where `encode_detail`'s own
/// characters/encoding are isolated placeholders in their own sentence
/// (RFC-082 §D4) rather than the static fallback text.
pub(crate) fn save_error_body_message(
    kind: AppErrorKind,
    encode_detail: &Option<forskscope_compare::error::EncodeDetail>,
) -> crate::i18n::TranslatableMessage {
    if let Some(detail) = encode_detail {
        return crate::i18n::TranslatableMessage::new("app-error-detail-encode-lossy-dynamic")
            .arg("characters", detail.characters.clone())
            .isolating("characters")
            .arg("encoding", detail.encoding_label.clone())
            .isolating("encoding");
    }
    match app_error_kind_detail_id(kind) {
        Some(id) => crate::i18n::TranslatableMessage::new(id),
        // BackgroundJobCancelled only: no real id (see
        // app_error_kind_detail_id's own doc comment) - an empty id
        // falls back to itself, i.e. empty text, in both tf() and
        // TranslatedText's template_segments (confirmed by reading
        // both, not assumed), matching for_kind's own "" detail exactly.
        None => crate::i18n::TranslatableMessage::new(""),
    }
}

/// On success, replaces `tab.save_target` with `MustMatch(outcome.new_fingerprint)`
/// at the path just written — never `tab.right_doc.fingerprint_at_load`, and
/// never `tab.right_path` (RFC-077: "do not change the compared right input
/// path"). `request` is the exact request that produced `result`, so the
/// updated snapshot's path/encoding always match what was actually written,
/// and a conflict's `ConfirmOverwrite` always names that same exact path
/// (review 048 C1).
fn handle_result(
    store: &mut Store,
    index: usize,
    request: &SaveRequest,
    result: Result<SaveOutcome, CoreError>,
) {
    match result {
        Ok(outcome) => {
            let mut tabs = store.tabs.write();
            if let Some(tab) = tabs.get_mut(index) {
                tab.merge.mark_saved();
                tab.save_target = Some(SaveTargetSnapshot {
                    path: request.target.clone(),
                    state: SaveTargetState::Writable {
                        expectation: TargetExpectation::MustMatch(outcome.new_fingerprint),
                        encoding_label: request.encoding_label.clone(),
                        bom: request.bom,
                    },
                });
            }
            drop(tabs);
            store.modal.set(Modal::None);
            // F87 §4e: this flag has existed since SaveOutcome was written,
            // documented as "the UI should warn", and was read by nobody
            // until now. Distinct from EncodeLossy (which blocks the save
            // entirely): here the write succeeded, but the requested label
            // wasn't recognized, so UTF-8 was silently substituted for it.
            if outcome.encoding_fallback_to_utf8 {
                store.notify_warning(TranslatableMessage::new(
                    "saved-but-the-requested-encoding-was-not-recognized-used",
                ));
            } else {
                store.notify_success(TranslatableMessage::new("saved"));
            }
        }
        Err(CoreError::Conflict { .. }) => {
            store
                .modal
                .set(Modal::ConfirmOverwrite(index, request.target.clone()));
        }
        Err(e) => {
            let app_err = AppError::from_core(&e);
            let view = SaveErrorView::from_error(
                &app_err,
                Some(
                    forskscope_desktop::platform::display_path(&request.target)
                        .display()
                        .to_string(),
                ),
            );
            store
                .modal
                .set(Modal::SaveError(index, request.target.clone(), view));
        }
    }
}

/// Exhaustive handler for every button [`SaveErrorModal`](crate::ui::overlay::modals::SaveErrorModal)
/// can show. Only [`RecoveryAction::ChooseAnotherFile`], [`RecoveryAction::Dismiss`],
/// [`RecoveryAction::SaveAs`], and (F87) [`RecoveryAction::SaveAsUtf8`] are
/// reachable here — the only `CoreError` variants `save_text` can produce
/// (`Conflict` aside, which never reaches this dialog — see
/// [`handle_result`]) are `Io { Metadata | Write | Rename | CreateBackup }`
/// and (F87) `Encode`, which map through `AppErrorKind::from_core` to
/// `FileReadFailed | FileWriteFailed | BackupFailed | EncodeLossy`, and
/// through `default_recovery_actions()` to exactly this set (F52 review
/// request has the full trace; F87's extends it with `EncodeLossy`). (F88a)
/// `AppErrorKind::UnsavableAfterDecodeLoss` is built directly via
/// `AppError::new` in [`dispatch`], never through a `CoreError` at all — its
/// only action is `Dismiss`, already in this set. The other eight
/// `RecoveryAction` variants are named explicitly rather than matched with
/// `_` so that a future thirteenth variant is a compile error here, not a
/// silently swallowed button — the same principle `file_digest_equal`'s
/// `unreachable!()` established for F77 (review 074 §5).
pub fn handle_save_recovery_action(
    store: &mut Store,
    index: usize,
    target: PathBuf,
    action: RecoveryAction,
) {
    match action {
        RecoveryAction::Dismiss => store.modal.set(Modal::None),
        RecoveryAction::ChooseAnotherFile | RecoveryAction::SaveAs => {
            store
                .modal
                .set(Modal::SaveAs(index, target.display().to_string()));
        }
        RecoveryAction::SaveAsUtf8 => retry_save_as_utf8(store, index),
        RecoveryAction::Reload
        | RecoveryAction::OverwriteAnyway
        | RecoveryAction::OpenLimitedDiff
        | RecoveryAction::OpenAsBinary
        | RecoveryAction::Retry
        | RecoveryAction::RetryWithoutInline
        | RecoveryAction::Cancel
        | RecoveryAction::StartFresh
        | RecoveryAction::ReportBug => unreachable!(
            "{action:?} is not in save_text's reachable CoreError set — see F52/F87 review requests"
        ),
    }
}

/// F87/RFC-082 §D4 §4d: re-runs the save at the *same* target with
/// `encoding_label` forced to `"UTF-8"` — reuses [`build_request`]'s normal
/// (non-explicit-target) path so the target and precondition are re-derived
/// fresh from the tab, exactly as any other save would, then overrides only
/// the encoding. No new plumbing needed for "update the tab's save target
/// to match": [`handle_result`]'s success arm already builds the new
/// `save_target` from `request.encoding_label`, so once that field reads
/// `"UTF-8"` here, a save immediately following this one inherits it and
/// does not block again.
fn retry_save_as_utf8(store: &mut Store, index: usize) {
    let mut outcome = build_request(store, index, false, None);
    if let RequestOutcome::Ready(request) = &mut outcome {
        request.encoding_label = "UTF-8".into();
    }
    dispatch(store, index, outcome);
}

pub(crate) fn trunc(s: &str) -> String {
    if let Some(i) = s.rfind('/').or_else(|| s.rfind('\\')) {
        let (parent, name) = s.split_at(i + 1);
        if parent.len() > 24 {
            return format!("…/{name}");
        }
    }
    s.to_string()
}

pub(crate) fn algo_val(a: forskscope_compare::DiffAlgorithm) -> &'static str {
    use forskscope_compare::DiffAlgorithm;
    match a {
        DiffAlgorithm::Patience => "patience",
        DiffAlgorithm::Histogram => "histogram",
        _ => "myers",
    }
}

/// The diff-algorithm picker's own options - shared by the diff
/// toolbar's `SelectField` and the compare-profile editor's own
/// identical one, so there is exactly one list to keep in sync, and
/// one list `select_field.rs`'s own cap test (review 247 §2.1) can
/// walk. Algorithm names, not translated text.
pub(crate) fn diff_algorithm_options() -> Vec<crate::ui::component::select_field::SelectOption> {
    use crate::ui::component::select_field::SelectOption;
    vec![
        SelectOption::new("myers", "Myers"),
        SelectOption::new("patience", "Patience"),
        SelectOption::new("histogram", "Histogram"),
    ]
}

/// The export dialog's format picker - shared by the file-comparison
/// and the directory-report export dialogs, which offer the identical
/// choice (review 247 §2.1's own "the export dialog's" entry).
pub(crate) fn export_format_options(
    lang: crate::state::Lang,
) -> Vec<crate::ui::component::select_field::SelectOption> {
    use crate::ui::component::select_field::SelectOption;
    vec![
        SelectOption::new("html", t(lang, "html-report")),
        SelectOption::new("patch", t(lang, "unified-diff-patch")),
    ]
}

/// The export dialog's path-style picker - same sharing reason as
/// [`export_format_options`] above.
pub(crate) fn export_path_mode_options(
    lang: crate::state::Lang,
) -> Vec<crate::ui::component::select_field::SelectOption> {
    use crate::ui::component::select_field::SelectOption;
    vec![
        SelectOption::new("name-only", t(lang, "file-names-only")),
        SelectOption::new(
            "relative",
            t(lang, "paths-relative-to-the-compared-folders"),
        ),
        SelectOption::new("absolute", t(lang, "full-paths")),
    ]
}

/// `PatchOptions` for an export, with `context_lines` following the user's
/// settings rather than the library default — the wiring this function
/// exists to make directly testable (RFC-084 §3).
fn export_patch_options(store: &Store) -> forskscope_report::PatchOptions {
    forskscope_report::PatchOptions {
        context_lines: store.settings.read().context_lines,
        ..forskscope_report::PatchOptions::default()
    }
}

/// Export the current comparison as a unified-diff patch file.
/// Opens a native save dialog, then writes the patch text to the chosen path.
/// Does nothing if the diff is identical (no changes to export).
pub fn export_patch(store: &mut Store, index: usize) {
    use forskscope_report::{patch_from_file_diff, to_unified};

    let options = export_patch_options(store);

    // Collect what we need from the tab before spawning.
    let tabs = store.tabs.read();
    let Some(tab) = tabs.get(index) else { return };

    let patch_doc = {
        // Use the relative filename as the patch path, falling back to "file".
        let rel = tab
            .right_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("file"));

        patch_from_file_diff(rel, &tab.diff, options)
    };

    let Some(patch) = patch_doc else {
        // Identical files — nothing to export. Notify but don't error.
        drop(tabs);
        store.notify_info(TranslatableMessage::new(
            "files-are-identical-nothing-to-export",
        ));
        return;
    };

    let patch_text = to_unified(&patch);

    // Use a default filename based on the right-side file, e.g. "main.rs.patch".
    let default_name = tab
        .right_path
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| format!("{}.patch", n.to_string_lossy()))
        .unwrap_or_else(|| "changes.patch".into());

    drop(tabs);

    let mut store = *store;

    // `spawn_forever`, not `spawn`: the caller is a modal's own "Export"
    // button, which closes the modal (unmounting its scope) right after
    // this call returns (F208) — a plain `spawn` would be dropped before
    // `save_file()` ever resolves. See `keyboard.rs::focus_handle`'s doc
    // for the same trap on a different caller.
    spawn_forever(async move {
        let handle = rfd::AsyncFileDialog::new()
            .set_title("Export patch")
            .set_file_name(&default_name)
            .add_filter("Patch files", &["patch", "diff"])
            .add_filter("All files", &["*"])
            .save_file()
            .await;

        if let Some(file) = handle {
            let path = file.path();
            if let Err(msg) =
                write_export_file(path, patch_text.as_bytes(), ReportExportFormat::Patch)
            {
                store.notify(msg);
            }
        }
    });
}

// ── Comparison report export (RFC-092, handoff 084) ────────────────────────────

/// The export dialog's format choice (RFC-092 §2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReportExportFormat {
    Html,
    Patch,
}

/// "Generated" timestamp for a report's header: local time with its UTC
/// offset (RFC-092 §3 item 1), e.g. `2026-10-19 12:00 +09:00`.
pub(crate) fn local_timestamp_display() -> String {
    chrono::Local::now()
        .format("%Y-%m-%d %H:%M %:z")
        .to_string()
}

/// Writes `contents` to `path`, the one place every export write site
/// (`export_patch`, the file report, and both branches of `start_dir_export`)
/// calls through, after review 176 found two of them doing this with a bare
/// `eprintln!` on failure instead of telling the user (F208).
///
/// `format` picks which of the two "Could not save the..." detail ids to
/// use — the only part of the message that differs between call sites
/// (review 239 §2.1/F238: used to be an already-translated `&str` prefix
/// the caller joined with `format!`, which can't isolate `path`/the OS
/// error text; now a real `TranslatableMessage` with both isolated).
///
/// Deliberately returns the message rather than calling `Store::notify`
/// itself: `Store` needs a live Dioxus scope to construct
/// (`Signal::new_in_scope` panics outside one — F36), so a real write
/// failure (review 176 §3: GTK's save dialog refuses a path outside the
/// Home folder before our code ever runs, so this cannot be driven end
/// to end through the UI) can only be asserted here, against the pure
/// path-in / message-out contract.
pub(crate) fn write_export_file(
    path: &std::path::Path,
    contents: &[u8],
    format: ReportExportFormat,
) -> Result<(), TranslatableMessage> {
    std::fs::write(path, contents).map_err(|e| {
        // Each branch names its own literal id, not through a variable,
        // so `cargo xtask i18n`'s usage scan can see both as used.
        let message = match format {
            ReportExportFormat::Patch => {
                TranslatableMessage::new("could-not-save-the-patch-detail")
            }
            ReportExportFormat::Html => {
                TranslatableMessage::new("could-not-save-the-report-detail")
            }
        };
        message
            .arg("path", path.display().to_string())
            .isolating("path")
            .arg("error", e.to_string())
            .isolating("error")
    })
}

/// Export the current file comparison as an HTML report or a unified-diff
/// patch, per the dialog's chosen format and path mode.
///
/// §0's two refusal rules are enforced here, not left to the caller:
/// - **a dirty tab never writes a report** — the dialog's own "Export
///   report…" control is disabled for one, with its own tooltip
///   (`Toolbar`'s wiring); this is a second check, not the only one.
/// - **either compared file changed on disk since it was loaded** refuses
///   before anything is written, reusing the exact fingerprint/staleness
///   check the save-conflict path already trusts
///   (`fingerprint_at_load`/`check_external_state`) rather than a second,
///   parallel mechanism — this *is* "the save path's fingerprint where it
///   exists" the handoff names.
pub fn export_file_report(
    store: &mut Store,
    index: usize,
    format: ReportExportFormat,
    path_mode: forskscope_report::report::ReportPathMode,
) {
    let lang = store.lang();
    let tabs = store.tabs.read();
    let Some(tab) = tabs.get(index) else { return };

    if tab.merge.is_dirty() {
        drop(tabs);
        store.notify(TranslatableMessage::new(
            "save-or-undo-your-changes-first-a-report-describes-the",
        ));
        return;
    }

    let staleness_checks: Vec<(std::path::PathBuf, forskscope_compare::FileFingerprint)> = [
        (tab.left_path.clone(), tab.left_doc.fingerprint_at_load),
        (tab.right_path.clone(), tab.right_doc.fingerprint_at_load),
    ]
    .into_iter()
    .filter_map(|(path, fp)| Some((path?, fp?)))
    .collect();
    drop(tabs);

    for (path, fp) in &staleness_checks {
        let state = forskscope_compare::check_external_state(path, fp, false);
        if state != forskscope_compare::ExternalFileState::Clean {
            store.notify(TranslatableMessage::new(
                "a-file-changed-since-it-was-compared-compare-again-then",
            ));
            return;
        }
    }

    let tabs = store.tabs.read();
    let Some(tab) = tabs.get(index) else { return };

    match format {
        ReportExportFormat::Patch => {
            drop(tabs);
            export_patch(store, index);
        }
        ReportExportFormat::Html => {
            let report_options = forskscope_report::report::ReportOptions {
                path_mode,
                context_lines: store.settings.read().context_lines,
                ..Default::default()
            };
            // Cloned, not yet hashed or rendered - RFC-092 §5: that work
            // (SHA-256 over however large the file is, plus building the
            // HTML string) runs off the UI thread below, not here.
            let diff = tab.diff.clone();
            let left_path = tab.left_path.clone();
            let right_path = tab.right_path.clone();
            let left_bytes = tab.left_doc.text.as_ref().map(|t| t.raw_bytes.clone());
            let right_bytes = tab.right_doc.text.as_ref().map(|t| t.raw_bytes.clone());
            let left_bidi_controls = tab.left_doc.bidi_controls();
            let right_bidi_controls = tab.right_doc.bidi_controls();
            // Review 174 §6: a checksum appears only where a reader can
            // reproduce it by running `sha256sum` on a real file.
            // `fingerprint_at_load` is `None` for exactly one case in this
            // codebase today - `LoadedDocument::empty()`, "one side is
            // intentionally absent" (a new or deleted file in a
            // comparison). There is no git-revision-as-a-side feature
            // wired into CompareTab to check for (`vcs::read_revision_file`
            // exists but nothing in forskscope-ui ever calls it) - if one
            // is ever added, it will need this same decision made again
            // for whatever it sets `fingerprint_at_load` to. Showing a
            // checksum for an absent side would be the SHA-256 of zero
            // bytes (`raw_bytes: Vec::new()` in `empty()`), which proves
            // nothing about any real file.
            let left_has_fingerprint = tab.left_doc.fingerprint_at_load.is_some();
            let right_has_fingerprint = tab.right_doc.fingerprint_at_load.is_some();

            let default_name = tab
                .right_path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| format!("{}-report.html", n.to_string_lossy()))
                .unwrap_or_else(|| "report.html".into());
            let color_vision_safe = matches!(
                store.settings.read().colour_vision,
                crate::state::settings::ColourVision::RedGreenSafe
            );
            let generated_at = local_timestamp_display();

            drop(tabs);
            let mut store = *store;

            // `spawn_forever`, not `spawn`: `ExportReportModal`'s "Export"
            // button calls this and then closes the modal in the same
            // click handler, unmounting the scope this would otherwise be
            // tied to, before `save_file()` ever resolves (F208 — the save
            // dialog silently never opened).
            spawn_forever(async move {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Export report")
                    .set_file_name(&default_name)
                    .add_filter("HTML", &["html"])
                    .add_filter("All files", &["*"])
                    .save_file()
                    .await;
                let Some(file) = handle else { return };
                let path = file.path().to_path_buf();

                let html = tokio::task::spawn_blocking(move || {
                    let left_checksum = forskscope_report::report::checksum_if_fingerprinted(
                        left_bytes.as_deref(),
                        left_has_fingerprint,
                    );
                    let right_checksum = forskscope_report::report::checksum_if_fingerprinted(
                        right_bytes.as_deref(),
                        right_has_fingerprint,
                    );
                    let path_mode = report_options.path_mode;
                    let mut report = forskscope_report::report::build_file_report(
                        &diff,
                        left_path.as_deref(),
                        right_path.as_deref(),
                        report_options,
                        left_checksum,
                        right_checksum,
                        left_bidi_controls,
                        right_bidi_controls,
                    );
                    // RFC-095 §4.4: same correction as the directory
                    // report's own (export_dir_report.rs) - `Absolute`
                    // ("full") mode shows the sandbox path for a
                    // forwarded file in a Flatpak; forskscope-report
                    // cannot read `/.flatpak-info` itself.
                    if path_mode == forskscope_report::report::ReportPathMode::Absolute {
                        if let Some(p) = left_path.as_deref() {
                            report.left_display = forskscope_desktop::platform::display_path(p)
                                .display()
                                .to_string();
                        }
                        if let Some(p) = right_path.as_deref() {
                            report.right_display = forskscope_desktop::platform::display_path(p)
                                .display()
                                .to_string();
                        }
                    }
                    forskscope_report::report::render_file_report(
                        &report,
                        env!("CARGO_PKG_VERSION"),
                        &generated_at,
                        color_vision_safe,
                        &|s| t(lang, s),
                    )
                })
                .await;

                match html {
                    Ok(html) => {
                        match write_export_file(&path, html.as_bytes(), ReportExportFormat::Html) {
                            Ok(()) => {
                                store.notify_success_with_open(
                                    TranslatableMessage::new("report-saved"),
                                    t(lang, "open"),
                                    path.display().to_string(),
                                );
                            }
                            Err(msg) => store.notify(msg),
                        }
                    }
                    Err(e) => store.notify(
                        TranslatableMessage::new("could-not-save-the-report-task-failed")
                            .arg("error", e.to_string())
                            .isolating("error"),
                    ),
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Lang;
    use forskscope_compare::document::FileFingerprint;

    // `build_request`/`save_tab`/`save_as`/`handle_result` all need a live
    // `Store` (Signal::new_in_scope panics outside a Dioxus runtime — F36,
    // the same limitation review 046 named for RFC-076's Store-dependent
    // code). `to_precondition` is the one piece of this migration's logic
    // that's genuinely pure; the rest is covered by runtime evidence
    // (see the RFC-077 patch 4b review request).

    // ── Review 177 §3: the write-error message, by a test since GTK's own
    //    save dialog refuses to hand a live write path a folder it cannot
    //    write to ────────────────────────────────────────────────────────

    #[test]
    fn write_export_file_writes_the_bytes_on_a_writable_folder() {
        let dir = std::env::temp_dir().join(format!(
            "fsk-diff-actions-write-export-ok-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("report.html");

        assert!(write_export_file(&path, b"<html></html>", ReportExportFormat::Html).is_ok());
        assert_eq!(std::fs::read(&path).unwrap(), b"<html></html>");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn write_export_file_names_the_path_and_the_os_reason_on_a_read_only_folder() {
        let dir = std::env::temp_dir().join(format!(
            "fsk-diff-actions-write-export-readonly-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut perms = std::fs::metadata(&dir).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&dir, perms).unwrap();

        let path = dir.join("report.html");
        let result = write_export_file(&path, b"<html></html>", ReportExportFormat::Html);

        // Restore before any assertion can panic and skip cleanup.
        let mut perms = std::fs::metadata(&dir).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        std::fs::set_permissions(&dir, perms).unwrap();
        std::fs::remove_dir_all(&dir).ok();

        let message = result.expect_err("a read-only folder must refuse the write");
        assert_eq!(message.id, "could-not-save-the-report-detail");
        assert!(message.isolate.contains(&"path"));
        assert!(message.isolate.contains(&"error"));
        let msg = message.render(Lang::En);
        assert!(
            msg.contains(&path.display().to_string()),
            "message must name the path: {msg}"
        );
        assert!(
            msg.starts_with("Could not save the report"),
            "message must carry the caller's label: {msg}"
        );
        // The OS reason, not just the label and the path: on every platform
        // this crate ships for, a permission failure's `Display` names
        // "denied"/"permission" in some form.
        assert!(
            msg.to_lowercase().contains("denied") || msg.to_lowercase().contains("permission"),
            "message must carry the OS reason: {msg}"
        );
    }

    #[test]
    fn to_precondition_maps_must_match_one_to_one() {
        let dir = std::env::temp_dir().join(format!("fsk-diff-actions-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("f.txt");
        std::fs::write(&path, "x").unwrap();
        let fp = FileFingerprint::capture(&path, None).unwrap();

        assert_eq!(
            to_precondition(TargetExpectation::MustMatch(fp)),
            TargetPrecondition::MustMatch(fp)
        );
    }

    #[test]
    fn to_precondition_maps_must_be_absent_one_to_one() {
        assert_eq!(
            to_precondition(TargetExpectation::MustBeAbsent),
            TargetPrecondition::MustBeAbsent
        );
    }

    // ── describe_block (review 048 C2) ──────────────────────────────────

    #[test]
    fn describe_block_is_non_empty_for_every_reason() {
        let reasons = [
            SaveTargetBlockReason::Binary,
            SaveTargetBlockReason::Spreadsheet,
            SaveTargetBlockReason::NotAPlainFile {
                reason: "not a regular file".into(),
            },
            SaveTargetBlockReason::Unreadable {
                message: "permission denied".into(),
            },
        ];
        for reason in reasons {
            assert!(!describe_block(&reason).render(Lang::En).is_empty());
        }
    }

    #[test]
    fn describe_block_includes_the_underlying_detail() {
        let reason = SaveTargetBlockReason::NotAPlainFile {
            reason: "not a regular file".into(),
        };
        assert!(
            describe_block(&reason)
                .render(Lang::En)
                .contains("not a regular file")
        );

        let reason = SaveTargetBlockReason::Unreadable {
            message: "permission denied".into(),
        };
        assert!(
            describe_block(&reason)
                .render(Lang::En)
                .contains("permission denied")
        );
    }

    // ── Review 239 §2.2 (F238 remainder): app_error_kind_detail_id /
    //    save_error_body_message ───────────────────────────────────────────

    #[test]
    fn every_kind_but_background_job_cancelled_has_a_detail_id() {
        use forskscope_compare::error::AppErrorKind as K;
        for kind in [
            K::PathNotFound,
            K::PathNotFile,
            K::PathNotDirectory,
            K::PermissionDenied,
            K::SymlinkUnsupported,
            K::FileReadFailed,
            K::FileWriteFailed,
            K::EncodingDetectionFailed,
            K::DecodeLossy,
            K::EncodeLossy,
            K::UnsavableAfterDecodeLoss,
            K::BinaryNotComparable,
            K::FileTooLarge,
            K::DiffFailed,
            K::InlineDiffTooLarge,
            K::SaveConflict,
            K::ExternalModificationDetected,
            K::BackupFailed,
            K::BackgroundJobFailed,
            K::SessionTooNew,
            K::SessionCorrupted,
            K::VcsUnavailable,
            K::VcsCommandFailed,
            K::SpreadsheetReadFailed,
            K::EncryptedWorkbook,
            K::InternalFault,
        ] {
            assert!(
                app_error_kind_detail_id(kind).is_some(),
                "{kind:?} must have a detail id"
            );
        }
        assert_eq!(
            app_error_kind_detail_id(
                forskscope_compare::error::AppErrorKind::BackgroundJobCancelled
            ),
            None,
            "for_kind's own detail for this kind is empty - nothing to translate"
        );
    }

    #[test]
    fn save_error_body_message_uses_the_static_detail_id_with_no_encode_detail() {
        let msg =
            save_error_body_message(forskscope_compare::error::AppErrorKind::FileTooLarge, &None);
        assert_eq!(msg.id, "app-error-detail-file-too-large");
        assert!(msg.args.is_empty());
    }

    #[test]
    fn save_error_body_message_isolates_the_dynamic_encode_detail_when_present() {
        let detail = forskscope_compare::error::EncodeDetail {
            encoding_label: "Shift_JIS".into(),
            characters: "'✓', 2 more".into(),
        };
        let msg = save_error_body_message(
            forskscope_compare::error::AppErrorKind::EncodeLossy,
            &Some(detail),
        );
        assert_eq!(msg.id, "app-error-detail-encode-lossy-dynamic");
        assert!(msg.isolate.contains(&"characters"));
        assert!(msg.isolate.contains(&"encoding"));
        let characters = msg
            .args
            .iter()
            .find(|(n, _)| *n == "characters")
            .map(|(_, v)| v.as_str());
        assert_eq!(characters, Some("'✓', 2 more"));
        let encoding = msg
            .args
            .iter()
            .find(|(n, _)| *n == "encoding")
            .map(|(_, v)| v.as_str());
        assert_eq!(encoding, Some("Shift_JIS"));
    }

    #[test]
    fn save_error_body_message_for_background_job_cancelled_renders_empty() {
        let msg = save_error_body_message(
            forskscope_compare::error::AppErrorKind::BackgroundJobCancelled,
            &None,
        );
        assert_eq!(msg.render(Lang::En), "");
        assert_eq!(msg.render(Lang::Ja), "");
    }

    // ── F52: save-error recovery dialog (handoff 012) ──────────────────────

    fn save_request(target: PathBuf, precondition: TargetPrecondition) -> SaveRequest {
        SaveRequest {
            target,
            content: "content\n".into(),
            encoding_label: "UTF-8".into(),
            bom: BomPresence::Absent,
            precondition,
            backup: BackupPolicy::None,
        }
    }

    /// Drives the real `save_text` against a target whose parent path is a
    /// plain file, not a directory — a genuine `CoreError::Io` from the
    /// exact function `handle_result` is wired to, not a hand-built error
    /// (the "review 077 fed `classify_digest_outcome` a real `Err`"
    /// precedent).
    #[test]
    fn a_real_non_conflict_save_failure_opens_the_save_error_dialog_not_a_toast() {
        let dir = std::env::temp_dir().join(format!(
            "fsk-diff-actions-save-error-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, "not a directory").unwrap();
        let target = blocker.join("output.txt");

        let request = save_request(target, TargetPrecondition::MustBeAbsent);
        let result = save_text(&request);
        assert!(
            matches!(result, Err(CoreError::Io { .. })),
            "test setup must produce a real Io failure, got {result:?}"
        );

        crate::state::with_test_store(|store| {
            handle_result(store, 0, &request, result);
            match &*store.modal.read() {
                Modal::SaveError(index, path, view) => {
                    assert_eq!(*index, 0);
                    assert_eq!(path, &request.target);
                    assert!(!view.buttons.is_empty());
                }
                Modal::None => panic!(
                    "expected Modal::SaveError — the old notify(...) toast path must be gone"
                ),
                other_modal => panic!(
                    "expected Modal::SaveError, got a different modal: {:?}",
                    std::mem::discriminant(other_modal)
                ),
            }
        });
    }

    /// The exact case that matters more than the one above: a real
    /// `CoreError::Conflict` (target already exists under `MustBeAbsent`)
    /// must still raise `Modal::ConfirmOverwrite`, never the new F52 dialog
    /// — RFC-077/review 048 C1 machinery is untouched by this handoff.
    #[test]
    fn a_real_conflict_still_opens_confirm_overwrite_not_the_save_error_dialog() {
        let dir =
            std::env::temp_dir().join(format!("fsk-diff-actions-conflict-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("existing.txt");
        std::fs::write(&target, "already here\n").unwrap();

        let request = save_request(target.clone(), TargetPrecondition::MustBeAbsent);
        let result = save_text(&request);
        assert!(
            matches!(result, Err(CoreError::Conflict { .. })),
            "test setup must produce a real Conflict, got {result:?}"
        );

        crate::state::with_test_store(|store| {
            handle_result(store, 3, &request, result);
            match &*store.modal.read() {
                Modal::ConfirmOverwrite(index, path) => {
                    assert_eq!(*index, 3);
                    assert_eq!(path, &target);
                }
                _ => panic!(
                    "a save conflict must still raise Modal::ConfirmOverwrite, not the F52 dialog"
                ),
            }
        });
    }

    /// Every button `SaveErrorView` can actually produce for a save error
    /// (`{ChooseAnotherFile, Dismiss, SaveAs}` — see F52 review request for
    /// the full reachability trace) must have a real, non-panicking handler.
    #[test]
    fn every_reachable_recovery_action_has_a_working_non_panicking_handler() {
        let target = PathBuf::from("/some/target.txt");

        crate::state::with_test_store(|store| {
            handle_save_recovery_action(store, 2, target.clone(), RecoveryAction::Dismiss);
            assert!(matches!(&*store.modal.read(), Modal::None));
        });

        crate::state::with_test_store(|store| {
            handle_save_recovery_action(store, 2, target.clone(), RecoveryAction::SaveAs);
            match &*store.modal.read() {
                Modal::SaveAs(index, path) => {
                    assert_eq!(*index, 2);
                    assert_eq!(path, &target.display().to_string());
                }
                _ => panic!("SaveAs must open Modal::SaveAs"),
            }
        });

        crate::state::with_test_store(|store| {
            handle_save_recovery_action(
                store,
                2,
                target.clone(),
                RecoveryAction::ChooseAnotherFile,
            );
            match &*store.modal.read() {
                Modal::SaveAs(index, path) => {
                    assert_eq!(*index, 2);
                    assert_eq!(path, &target.display().to_string());
                }
                _ => panic!("ChooseAnotherFile must open Modal::SaveAs"),
            }
        });
    }

    /// Review 083 §4: naming all twelve `RecoveryAction` variants in
    /// `handle_save_recovery_action` means a *thirteenth* variant is a
    /// compile error — but it does not catch `forskscope-compare` changing
    /// which actions an *existing* `AppErrorKind` emits. If
    /// `default_recovery_actions()` ever grows to include, say, `Retry` for
    /// `FileWriteFailed`, the button would render and panic on click, with
    /// no compile error and no failing test in this crate. This closes that
    /// gap from this crate's side: for every `AppErrorKind` a save error can
    /// actually produce (§3 of the F52 review request's reachability
    /// trace, extended by F87/handoff 017 with `EncodeLossy`),
    /// `default_recovery_actions()` must stay a subset of what
    /// `handle_save_recovery_action` handles. A cross-crate change that
    /// violates this now fails here instead of panicking in the GUI.
    #[test]
    fn every_save_reachable_kind_only_emits_handled_recovery_actions() {
        use forskscope_compare::error::AppErrorKind;

        const HANDLED: [RecoveryAction; 4] = [
            RecoveryAction::ChooseAnotherFile,
            RecoveryAction::Dismiss,
            RecoveryAction::SaveAs,
            RecoveryAction::SaveAsUtf8,
        ];
        for kind in [
            AppErrorKind::FileReadFailed,
            AppErrorKind::FileWriteFailed,
            AppErrorKind::BackupFailed,
            AppErrorKind::EncodeLossy,
            AppErrorKind::UnsavableAfterDecodeLoss,
        ] {
            for action in kind.default_recovery_actions() {
                assert!(
                    HANDLED.contains(action),
                    "{kind:?} can emit {action:?}, which handle_save_recovery_action \
                     does not handle — it would hit unreachable!() if a save ever \
                     produced this kind"
                );
            }
        }
    }

    /// A minimal, savable tab whose `save_target` names an encoding —
    /// standing in for the tab F87's `EncodeLossy` dialog was raised
    /// against, now retrying via `SaveAsUtf8`.
    fn tab_with_encoding(
        target: std::path::PathBuf,
        content: &str,
        encoding_label: &str,
    ) -> CompareTab {
        use crate::state::tab::{CompareLaunchMode, TabState};
        use forskscope_compare::document::{FileFingerprint, LoadedDocument, TextDocument};
        use forskscope_compare::encoding::{NewlineStyle, TextEncoding};
        use forskscope_compare::file_kind::FileKind;
        use forskscope_compare::{DiffOptions, compute_diff};
        use forskscope_edit::MergeSession;
        use forskscope_edit::compare_prep::SaveCapability;
        use forskscope_ui_logic::{CompareTabId, LoadGeneration};

        let fp = FileFingerprint::capture(&target, None).unwrap();
        let doc = LoadedDocument {
            file_id: None,
            fingerprint_at_load: Some(fp),
            kind: FileKind::Text,
            bytes_len: content.len() as u64,
            text: Some(TextDocument {
                content: content.to_string(),
                encoding: TextEncoding {
                    label: encoding_label.into(),
                },
                newline_style: NewlineStyle::Lf,
                had_decode_errors: false,
                bom: BomPresence::Absent,
                raw_bytes: Vec::new(),
            }),
            warnings: Vec::new(),
        };
        // Identical left/right: result_text() reconstructs to exactly
        // `content`, with no applied-hunk plumbing needed for this test.
        let diff = compute_diff(content, content, DiffOptions::default());
        let merge = MergeSession::from_diff(&diff);

        CompareTab {
            id: CompareTabId::new(1).unwrap(),
            load_generation: LoadGeneration::new(1).unwrap(),
            title: "t".into(),
            left_path: Some(target.clone()),
            right_path: Some(target.clone()),
            state: TabState::Ready,
            left_doc: doc.clone(),
            right_doc: doc,
            diff,
            merge,
            diff_options: DiffOptions::default(),
            can_save: true,
            save_capability: SaveCapability::Saveable,
            spreadsheet_warnings: Vec::new(),
            char_mode: false,
            word_wrap: false,
            focused_hunk: None,
            save_target: Some(SaveTargetSnapshot {
                path: target,
                state: SaveTargetState::Writable {
                    expectation: TargetExpectation::MustMatch(fp),
                    encoding_label: encoding_label.into(),
                    bom: BomPresence::Absent,
                },
            }),
            launch_mode: CompareLaunchMode::Normal,
        }
    }

    /// F87/RFC-082 §D4: `SaveAsUtf8` must actually write the file and
    /// update the tab's `save_target` to the new encoding, so a save
    /// immediately following does not revert to the original encoding and
    /// block again (§4d).
    #[test]
    fn save_as_utf8_writes_the_file_and_updates_the_save_targets_encoding() {
        let dir = std::env::temp_dir().join(format!(
            "fsk-diff-actions-save-as-utf8-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join("output.sjis.txt");
        std::fs::write(&target, "placeholder\n").unwrap();

        crate::state::with_test_store(|store| {
            let tab = tab_with_encoding(target.clone(), "hi 😀\n", "shift_jis");
            store.tabs.write().push(tab);

            handle_save_recovery_action(store, 0, target.clone(), RecoveryAction::SaveAsUtf8);

            assert!(
                matches!(&*store.modal.read(), Modal::None),
                "a successful SaveAsUtf8 must close the dialog, not reopen it"
            );
            let tabs = store.tabs.read();
            let save_target = tabs[0].save_target.as_ref().expect("save must have run");
            match &save_target.state {
                SaveTargetState::Writable { encoding_label, .. } => assert_eq!(
                    encoding_label, "UTF-8",
                    "the tab's save target must record UTF-8, or the next save \
                     reverts to the original encoding and blocks again"
                ),
                other => panic!("expected Writable, got {other:?}"),
            }
        });

        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "hi 😀\n",
            "the emoji must actually be written now that the encoding is UTF-8"
        );
    }

    // ── RFC-084 §3, §5: export_patch's context-lines wiring and its
    // identical-files notice ────────────────────────────────────────────

    /// A minimal `Normal`-mode tab reflecting `left`/`right`, with
    /// `right_path` supplying the exported patch's filename. Only
    /// `export_patch`'s pre-spawn logic is under test here (the settings
    /// read and the identical-files branch), both of which return before
    /// any file I/O or dialog, so the tab's save-related fields are unused
    /// placeholders.
    fn tab_for_export(
        right_path: Option<std::path::PathBuf>,
        left: &str,
        right: &str,
    ) -> CompareTab {
        use crate::state::tab::{CompareLaunchMode, TabState};
        use forskscope_compare::document::{LoadedDocument, TextDocument};
        use forskscope_compare::encoding::{NewlineStyle, TextEncoding};
        use forskscope_compare::file_kind::FileKind;
        use forskscope_compare::{DiffOptions, compute_diff};
        use forskscope_edit::MergeSession;
        use forskscope_edit::compare_prep::SaveCapability;
        use forskscope_ui_logic::{CompareTabId, LoadGeneration};

        fn doc(content: &str) -> LoadedDocument {
            LoadedDocument {
                file_id: None,
                fingerprint_at_load: None,
                kind: FileKind::Text,
                bytes_len: content.len() as u64,
                text: Some(TextDocument {
                    content: content.to_string(),
                    encoding: TextEncoding {
                        label: "UTF-8".into(),
                    },
                    newline_style: NewlineStyle::Lf,
                    had_decode_errors: false,
                    bom: BomPresence::Absent,
                    raw_bytes: Vec::new(),
                }),
                warnings: Vec::new(),
            }
        }

        let diff = compute_diff(left, right, DiffOptions::default());
        let merge = MergeSession::from_diff(&diff);

        CompareTab {
            id: CompareTabId::new(1).unwrap(),
            load_generation: LoadGeneration::new(1).unwrap(),
            title: "t".into(),
            left_path: None,
            right_path,
            state: TabState::Ready,
            left_doc: doc(left),
            right_doc: doc(right),
            diff,
            merge,
            diff_options: DiffOptions::default(),
            can_save: false,
            save_capability: SaveCapability::Saveable,
            spreadsheet_warnings: Vec::new(),
            char_mode: false,
            word_wrap: false,
            focused_hunk: None,
            save_target: None,
            launch_mode: CompareLaunchMode::Normal,
        }
    }

    /// Falsify by reverting `export_patch_options` to `PatchOptions::default()`
    /// (the shipped defect): `context_lines` would stay 3 regardless of the
    /// setting, and this assertion (set to 1) fails.
    #[test]
    fn export_patch_options_honors_the_context_lines_setting() {
        crate::state::with_test_store(|store| {
            store.settings.write().context_lines = 1;
            let options = export_patch_options(store);
            assert_eq!(
                options.context_lines, 1,
                "exported context must follow the user's setting, not the library default"
            );
        });
    }

    /// Falsify by reverting the `None` branch to its shipped form (`let _ =
    /// tab; return;`, no notify call): this assertion fails with no toast at
    /// all.
    #[test]
    fn export_patch_notifies_when_there_is_nothing_to_export() {
        crate::state::with_test_store(|store| {
            let tab = tab_for_export(Some(std::path::PathBuf::from("f.txt")), "same\n", "same\n");
            store.tabs.write().push(tab);

            export_patch(store, 0);

            match &*store.toast.read() {
                Some(notice) => {
                    assert_eq!(notice.severity, crate::state::NoticeSeverity::Info);
                    assert_eq!(notice.message.id, "files-are-identical-nothing-to-export");
                }
                None => panic!("exporting identical files must notify the user, not do nothing"),
            }
        });
    }

    // ── RFC-103 §1 (F245): one definition of "the focused change" ──────────

    /// Three changes (A, B, C — `line3`/`line8`/`line13`), each its own
    /// `Replace` hunk, separated by enough unchanged context that
    /// `compute_diff` never merges them into one. `can_save: true`,
    /// `save_target: None`: `apply_focused_hunk` only reads `can_save`.
    fn tab_with_three_changes() -> CompareTab {
        use crate::state::tab::{CompareLaunchMode, TabState};
        use forskscope_compare::document::{LoadedDocument, TextDocument};
        use forskscope_compare::encoding::{NewlineStyle, TextEncoding};
        use forskscope_compare::file_kind::FileKind;
        use forskscope_compare::{DiffOptions, compute_diff};
        use forskscope_edit::MergeSession;
        use forskscope_edit::compare_prep::SaveCapability;
        use forskscope_ui_logic::{CompareTabId, LoadGeneration};

        fn doc(content: &str) -> LoadedDocument {
            LoadedDocument {
                file_id: None,
                fingerprint_at_load: None,
                kind: FileKind::Text,
                bytes_len: content.len() as u64,
                text: Some(TextDocument {
                    content: content.to_string(),
                    encoding: TextEncoding {
                        label: "UTF-8".into(),
                    },
                    newline_style: NewlineStyle::Lf,
                    had_decode_errors: false,
                    bom: BomPresence::Absent,
                    raw_bytes: Vec::new(),
                }),
                warnings: Vec::new(),
            }
        }

        let left = "line1\nline2\nA\nline4\nline5\nline6\nline7\nB\nline9\nline10\nline11\nline12\nC\nline14\n";
        let right = "line1\nline2\nA2\nline4\nline5\nline6\nline7\nB2\nline9\nline10\nline11\nline12\nC2\nline14\n";
        let diff = compute_diff(left, right, DiffOptions::default());
        let merge = MergeSession::from_diff(&diff);

        let mut tab = CompareTab {
            id: CompareTabId::new(1).unwrap(),
            load_generation: LoadGeneration::new(1).unwrap(),
            title: "t".into(),
            left_path: None,
            right_path: None,
            state: TabState::Ready,
            left_doc: doc(left),
            right_doc: doc(right),
            diff,
            merge,
            diff_options: DiffOptions::default(),
            can_save: true,
            save_capability: SaveCapability::Saveable,
            spreadsheet_warnings: Vec::new(),
            char_mode: false,
            word_wrap: false,
            focused_hunk: None,
            save_target: None,
            launch_mode: CompareLaunchMode::Normal,
        };
        // Mirrors `first_change_id`'s own rule ("a new comparison focuses
        // the first change") — this fixture builds the tab directly,
        // bypassing the real open path that normally sets this.
        tab.focused_hunk = crate::state::tab::first_change_id(&tab);
        tab
    }

    /// F245 (RFC-103 §1): with three pending changes A, B, C, pressing
    /// Enter three times must apply exactly A, then B, then C, in that
    /// order — never skip one because the highlight (indexed into every
    /// change) and `apply_focused_hunk` (indexed into *pending* changes
    /// only) disagree once an earlier Enter has shrunk the pending list.
    /// **Fails on today's code** (before RFC-103 §1's fix): applies A,
    /// then C while B is still highlighted, then does nothing on the
    /// third Enter — exactly RFC-103's own reproduction.
    #[test]
    fn enter_applies_each_change_exactly_once_in_order() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            assert_eq!(
                change_ids.len(),
                3,
                "fixture must produce exactly three change hunks"
            );
            store.tabs.write().push(tab);

            for (step, &expected_id) in change_ids.iter().enumerate() {
                assert_eq!(
                    store.tabs.read()[0].focused_hunk,
                    Some(expected_id),
                    "before Enter #{}, the highlighted change must be the \
                     one about to be applied (change {} of 3 in document order)",
                    step + 1,
                    step + 1
                );
                apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default());
                let tabs = store.tabs.read();
                let hunk = tabs[0]
                    .merge
                    .hunks()
                    .iter()
                    .find(|h| h.hunk_id == expected_id)
                    .unwrap();
                assert_eq!(
                    hunk.state,
                    forskscope_edit::merge::HunkState::AppliedLeftToRight,
                    "Enter #{} must apply the change that was highlighted \
                     (change {} of 3 in document order), not a different one",
                    step + 1,
                    step + 1
                );
            }

            assert_eq!(
                store.tabs.read()[0].merge.pending_changes(),
                0,
                "all three changes must end up applied"
            );
        });
    }

    /// RFC-103 §1's own risk, named explicitly: a hunk id must survive
    /// undo so Enter keeps working afterward. Undo does not move the
    /// focus itself (only Next/Previous/Enter do) — so after applying A
    /// (focus moves to B) and then undoing A (A becomes pending again,
    /// focus is still B, untouched), Enter applies B, not A — exactly
    /// what's highlighted, same as before any undo happened.
    #[test]
    fn enter_still_works_on_the_focused_change_after_an_undo() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            let (a, b, c) = (change_ids[0], change_ids[1], change_ids[2]);
            store.tabs.write().push(tab);

            apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default()); // applies A, focus -> B
            assert_eq!(store.tabs.read()[0].focused_hunk, Some(b));

            {
                let mut tabs = store.tabs.write();
                let undone = tabs[0].merge.undo().expect("A was just applied");
                assert_eq!(undone, a, "undo must name the hunk it reverted");
            }
            // Undo does not move the focus.
            assert_eq!(store.tabs.read()[0].focused_hunk, Some(b));
            assert_eq!(store.tabs.read()[0].merge.pending_changes(), 3);

            apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default()); // applies B, focus -> C
            assert_eq!(store.tabs.read()[0].focused_hunk, Some(c));
            let tabs = store.tabs.read();
            let hunks = tabs[0].merge.hunks();
            assert!(
                hunks
                    .iter()
                    .find(|h| h.hunk_id == a)
                    .unwrap()
                    .is_pending_change(),
                "A must be pending again after the undo"
            );
            assert!(
                !hunks
                    .iter()
                    .find(|h| h.hunk_id == b)
                    .unwrap()
                    .is_pending_change(),
                "B must be applied — Enter after the undo acted on what was \
                 highlighted (B), not on the undone hunk (A)"
            );
        });
    }

    /// RFC-103 §2, through the real `Store`-mutating path (not just
    /// `focus_after_move` directly): pressing Next repeatedly stops at
    /// the last change rather than cycling back to the first, and the
    /// toolbar's own availability would already have said so
    /// (`can_move_focus`).
    #[test]
    fn move_focus_stops_at_the_last_change_through_the_real_store() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            let (a, b, c) = (change_ids[0], change_ids[1], change_ids[2]);
            store.tabs.write().push(tab);

            assert_eq!(
                move_focus_inner(store, 0, &OnScreenGeometry::default(), 1),
                Some(b)
            );
            assert_eq!(
                move_focus_inner(store, 0, &OnScreenGeometry::default(), 1),
                Some(c)
            );
            assert!(
                !can_move_focus_on_screen(Some(c), &change_ids, &OnScreenGeometry::default(), 1),
                "Next must already report unavailable once C, the last change, is focused"
            );
            assert_eq!(
                move_focus_inner(store, 0, &OnScreenGeometry::default(), 1),
                None,
                "Next at the last change must do nothing"
            );
            assert_eq!(
                store.tabs.read()[0].focused_hunk,
                Some(c),
                "the focus must stay on C — a no-op Next must never clear or move it"
            );
            let _ = a; // named for readability; only b/c are asserted on above
        });
    }

    /// RFC-103 §2's own interaction with Enter: applying the last
    /// pending change has nowhere to advance the focus to, so it must
    /// stay on what was just applied rather than becoming unfocused.
    #[test]
    fn applying_the_last_pending_change_keeps_focus_on_it() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            let c = change_ids[2];
            store.tabs.write().push(tab);

            apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default()); // A
            apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default()); // B
            assert_eq!(store.tabs.read()[0].focused_hunk, Some(c));
            apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default()); // C — the last one
            assert_eq!(
                store.tabs.read()[0].focused_hunk,
                Some(c),
                "with nothing left to advance to, focus must stay on the \
                 just-applied change, not become unfocused"
            );
        });
    }

    /// Round 2 (review 255 §2.1): a change applied out of order by its
    /// own per-hunk button (`hunk.rs`'s own `apply_left_to_right` call,
    /// not through Enter at all) must be skipped when Enter later
    /// advances past it — landing on the next change that is actually
    /// still pending, never on one already applied with nothing left
    /// for a following Enter to do.
    #[test]
    fn enter_skips_a_change_already_applied_out_of_order() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            let (a, b, c) = (change_ids[0], change_ids[1], change_ids[2]);
            store.tabs.write().push(tab);

            // B applied directly — the same action its own per-hunk
            // button takes — without going through Enter and without
            // moving the focus (still on A).
            store.tabs.write()[0].merge.apply_left_to_right(b).unwrap();
            assert_eq!(store.tabs.read()[0].focused_hunk, Some(a));

            let outcome = apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default());
            assert!(
                matches!(outcome, Some(EnterOutcome::Applied(id)) if id == c),
                "Enter applies A, then must skip B (already applied out \
                 of order) and land on C, the next change still pending"
            );
            assert!(
                !store.tabs.read()[0]
                    .merge
                    .hunks()
                    .iter()
                    .find(|h| h.hunk_id == a)
                    .unwrap()
                    .is_pending_change(),
                "A must now be applied"
            );
            assert_eq!(store.tabs.read()[0].focused_hunk, Some(c));

            let outcome = apply_focused_hunk_inner(store, 0, &OnScreenGeometry::default());
            assert!(
                matches!(outcome, Some(EnterOutcome::Applied(id)) if id == c),
                "with nothing left pending after C, focus stays on C — \
                 RFC-103 §2's no-wrap, unchanged by this round"
            );
        });
    }

    /// RFC-103 §4: the focused change is pending but has scrolled out
    /// of view — Enter must scroll it into view and apply nothing,
    /// leaving it pending and focus unchanged. Falsified below by
    /// dropping the on-screen gate.
    #[test]
    fn enter_off_screen_brings_it_into_view_and_applies_nothing() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            let a = change_ids[0];
            store.tabs.write().push(tab);

            // A, the focused change, is off screen; nothing else is on
            // screen either (the geometry simply doesn't place A in view).
            let geometry = OnScreenGeometry {
                viewport_top: 1000.0,
                viewport_bottom: 1010.0,
                rects: vec![rect(a, 0.0, 10.0)],
            };
            let outcome = apply_focused_hunk_inner(store, 0, &geometry);
            assert!(
                matches!(outcome, Some(EnterOutcome::BroughtIntoView(id)) if id == a),
                "off screen and pending must bring A into view, not apply it"
            );
            assert_eq!(
                store.tabs.read()[0].focused_hunk,
                Some(a),
                "focus must stay on A — Enter didn't act on it yet"
            );
            assert!(
                store.tabs.read()[0]
                    .merge
                    .hunks()
                    .iter()
                    .find(|h| h.hunk_id == a)
                    .unwrap()
                    .is_pending_change(),
                "A must still be pending — Enter applied nothing"
            );
        });
    }

    /// The companion case: once A is actually on screen, the very next
    /// Enter applies it — matching the handoff's own "next Enter
    /// applies it."
    #[test]
    fn enter_applies_once_the_focused_change_is_on_screen() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            let (a, b) = (change_ids[0], change_ids[1]);
            store.tabs.write().push(tab);

            let geometry = OnScreenGeometry {
                viewport_top: 0.0,
                viewport_bottom: 10.0,
                rects: vec![rect(a, 0.0, 10.0)],
            };
            let outcome = apply_focused_hunk_inner(store, 0, &geometry);
            assert!(
                matches!(outcome, Some(EnterOutcome::Applied(id)) if id == b),
                "A is on screen and pending; Enter must apply it and \
                 advance focus to B"
            );
            assert!(
                !store.tabs.read()[0]
                    .merge
                    .hunks()
                    .iter()
                    .find(|h| h.hunk_id == a)
                    .unwrap()
                    .is_pending_change(),
                "A must now be applied"
            );
        });
    }

    /// RFC-103 §4's own stated priority: an already-applied change is
    /// left alone by Enter even if it's off screen — there's nothing
    /// to bring into view for, and nothing to apply.
    #[test]
    fn enter_does_nothing_for_an_already_applied_change_even_off_screen() {
        crate::state::with_test_store(|store| {
            let tab = tab_with_three_changes();
            let change_ids: Vec<u64> = tab
                .merge
                .hunks()
                .iter()
                .filter(|h| h.kind.is_change())
                .map(|h| h.hunk_id)
                .collect();
            let a = change_ids[0];
            store.tabs.write().push(tab);

            // Apply A first (on screen), then focus it again and try
            // Enter while it's off screen.
            let on_screen = OnScreenGeometry {
                viewport_top: 0.0,
                viewport_bottom: 10.0,
                rects: vec![rect(a, 0.0, 10.0)],
            };
            apply_focused_hunk_inner(store, 0, &on_screen);
            store.tabs.write()[0].focused_hunk = Some(a);

            let off_screen = OnScreenGeometry {
                viewport_top: 1000.0,
                viewport_bottom: 1010.0,
                rects: vec![rect(a, 0.0, 10.0)],
            };
            let outcome = apply_focused_hunk_inner(store, 0, &off_screen);
            assert!(
                outcome.is_none(),
                "A is already applied; Enter must do nothing, not scroll \
                 to it as if it were still pending"
            );
        });
    }

    // ── `focus_after_move`/`can_move_focus`: the pure decision, exhaustively
    //    (RFC-103 §1 and §2) ─────────────────────────────────────────────────

    #[test]
    fn focus_after_move_steps_forward_in_the_middle() {
        let ids = [1, 2, 3];
        assert_eq!(focus_after_move(Some(1), &ids, 1), Some(2));
        assert_eq!(focus_after_move(Some(2), &ids, 1), Some(3));
    }

    #[test]
    fn focus_after_move_steps_backward_in_the_middle() {
        let ids = [1, 2, 3];
        assert_eq!(focus_after_move(Some(2), &ids, -1), Some(1));
        assert_eq!(focus_after_move(Some(3), &ids, -1), Some(2));
    }

    /// RFC-103 §2: stop at the ends — no wrap. Falsify by reverting the
    /// `next < 0 || next >= len` guard to a `rem_euclid` wrap (F245's own
    /// shape): this becomes `Some(1)`/`Some(3)` instead of `None`.
    #[test]
    fn focus_after_move_stops_at_both_ends_rather_than_wrapping() {
        let ids = [1, 2, 3];
        assert_eq!(
            focus_after_move(Some(3), &ids, 1),
            None,
            "Next at the last change must do nothing, not wrap to the first"
        );
        assert_eq!(
            focus_after_move(Some(1), &ids, -1),
            None,
            "Previous at the first change must do nothing, not wrap to the last"
        );
    }

    #[test]
    fn focus_after_move_with_no_changes_is_none() {
        assert_eq!(focus_after_move(Some(1), &[], 1), None);
        assert_eq!(focus_after_move(None, &[], -1), None);
    }

    /// RFC-103 §2: "one change only: both unavailable" — there is
    /// nowhere else to move to, in either direction.
    #[test]
    fn focus_after_move_with_one_change_is_none_either_direction() {
        let ids = [42];
        assert_eq!(focus_after_move(Some(42), &ids, 1), None);
        assert_eq!(focus_after_move(Some(42), &ids, -1), None);
    }

    #[test]
    fn focus_after_move_recovers_from_a_stale_or_missing_current() {
        let ids = [10, 20, 30];
        // A `current` not in the list (stale, or never set) is treated
        // as if it were the first change — moving forward steps to the
        // second; moving backward is the same as Previous at the first
        // change (RFC-103 §2: unavailable, not a wrap to the last).
        assert_eq!(focus_after_move(None, &ids, 1), Some(20));
        assert_eq!(focus_after_move(Some(999), &ids, 1), Some(20));
        assert_eq!(focus_after_move(None, &ids, -1), None);
    }

    /// RFC-103 §2: "the rule for whether a button is available is the
    /// rule for what pressing it would do" — `can_move_focus_on_screen`
    /// is just `focus_after_move_on_screen(..).is_some()`, so this is
    /// really exercising the same decision through its other name. No
    /// geometry here (`OnScreenGeometry::default()`), so §3 plays no
    /// part — this is §1/§2's own rule in isolation.
    #[test]
    fn can_move_focus_agrees_with_focus_after_move_at_every_boundary() {
        let ids = [1, 2, 3];
        let geo = OnScreenGeometry::default();
        assert!(can_move_focus_on_screen(Some(1), &ids, &geo, 1)); // middle, forward: available
        assert!(!can_move_focus_on_screen(Some(3), &ids, &geo, 1)); // at the end: unavailable
        assert!(!can_move_focus_on_screen(Some(1), &ids, &geo, -1)); // at the start: unavailable
        assert!(!can_move_focus_on_screen(Some(1), &[1], &geo, 1)); // one change: unavailable
        assert!(!can_move_focus_on_screen(None, &[], &geo, 1)); // no changes: unavailable
    }

    // ── RFC-103 §3: start from what's on screen ─────────────────────────

    fn rect(hunk_id: HunkId, top: f64, bottom: f64) -> ChangeRect {
        ChangeRect {
            hunk_id,
            top,
            bottom,
        }
    }

    /// A, B, C, D stacked 0-10, 20-30, 40-50, 60-70 — the shared ids
    /// for every §3 test below (deliberately four, not three: with
    /// only three, a focused change one step from the ids list's
    /// *index* neighbour can coincidentally land on the same hunk
    /// plain `focus_after_move` would reach anyway, hiding a dropped
    /// on-screen check rather than failing on it).
    const ABCD: [HunkId; 4] = [1, 2, 3, 4];

    /// RFC-103 §3: the focused change (B) is on screen — Next/Previous
    /// step from it exactly as §1/§2 already do, geometry or not.
    #[test]
    fn on_screen_focus_steps_normally_when_already_visible() {
        let geo = OnScreenGeometry {
            viewport_top: 15.0,
            viewport_bottom: 35.0,
            rects: vec![rect(2, 20.0, 30.0)],
        };
        assert_eq!(focus_after_move_on_screen(Some(2), &ABCD, &geo, 1), Some(3));
        assert_eq!(
            focus_after_move_on_screen(Some(2), &ABCD, &geo, -1),
            Some(1)
        );
    }

    /// RFC-103 §3's own case, falsified by dropping the on-screen
    /// check: focus is on A (stale — scrolled away) while only C is on
    /// screen. Plain id-stepping from A would land on B
    /// (`focus_after_move(Some(1), &ABCD, 1) == Some(2)`, asserted
    /// below for contrast); the on-screen rule instead starts from C,
    /// the change actually in view, landing on C itself — disagreeing
    /// with plain stepping, which is exactly what dropping the check
    /// would silently revert to.
    #[test]
    fn on_screen_next_starts_from_the_visible_change_not_the_stale_focus() {
        let geo = OnScreenGeometry {
            viewport_top: 35.0,
            viewport_bottom: 55.0,
            rects: vec![rect(3, 40.0, 50.0)],
        };
        assert_eq!(
            focus_after_move_on_screen(Some(1), &ABCD, &geo, 1),
            Some(3),
            "A is off screen; Next must land on C, the only change on \
             screen — not B, which is where plain id-stepping from A \
             would go"
        );
        assert_eq!(
            focus_after_move(Some(1), &ABCD, 1),
            Some(2),
            "contrast: plain stepping from A lands on B, not C — proving \
             the assertion above is exercising the on-screen rule and not \
             coincidentally agreeing with it"
        );
    }

    /// The Previous-direction mirror: focus is on D (stale) while only
    /// B is on screen. Plain stepping from D would land on C; the
    /// on-screen rule instead starts from B.
    #[test]
    fn on_screen_previous_starts_from_the_visible_change_not_the_stale_focus() {
        let geo = OnScreenGeometry {
            viewport_top: 15.0,
            viewport_bottom: 35.0,
            rects: vec![rect(2, 20.0, 30.0)],
        };
        assert_eq!(
            focus_after_move_on_screen(Some(4), &ABCD, &geo, -1),
            Some(2),
            "D is off screen; Previous must land on B, the only change on \
             screen — not C, which is where plain id-stepping from D \
             would go"
        );
        assert_eq!(
            focus_after_move(Some(4), &ABCD, -1),
            Some(3),
            "contrast: plain stepping from D lands on C, not B"
        );
    }

    /// No geometry read yet (or no changes at all): §3 degrades to
    /// plain §1/§2 stepping rather than treating an empty cache as
    /// "nothing is on screen."
    #[test]
    fn on_screen_with_no_geometry_yet_falls_back_to_plain_stepping() {
        let geo = OnScreenGeometry::default();
        assert_eq!(
            focus_after_move_on_screen(Some(1), &ABCD, &geo, 1),
            focus_after_move(Some(1), &ABCD, 1)
        );
    }

    /// RFC-103 §3's own availability rule, at the off-screen boundary:
    /// D is the last change and is on screen, so Next from it is
    /// unavailable exactly as §2 already says — on-screen-ness doesn't
    /// invent availability that plain stepping wouldn't also grant.
    #[test]
    fn on_screen_availability_agrees_with_action_at_the_last_change() {
        let geo = OnScreenGeometry {
            viewport_top: 55.0,
            viewport_bottom: 75.0,
            rects: vec![rect(4, 60.0, 70.0)],
        };
        assert!(!can_move_focus_on_screen(Some(4), &ABCD, &geo, 1));
    }

    // ── RFC-103 §3 round 2 (review 255 §2.2, §2.3, §2.4) ─────────────────

    /// §2.2: a rect naming an id that isn't one of this diff's own change
    /// ids belongs to a different diff entirely (hunk ids are unique
    /// only *within* one `DiffDocument` — RFC-086 §4; a tab switch or a
    /// re-compare can leave one of these behind). It must be ignored —
    /// falling back to plain stepping exactly as an empty
    /// `OnScreenGeometry` would, not treated as real geometry that
    /// happens to have nothing useful in it.
    #[test]
    fn foreign_id_rects_give_the_plain_rule() {
        let geo = OnScreenGeometry {
            viewport_top: 0.0,
            viewport_bottom: 100.0,
            rects: vec![rect(999, 10.0, 20.0)], // 999 is not in ABCD
        };
        assert_eq!(
            focus_after_move_on_screen(Some(1), &ABCD, &geo, 1),
            focus_after_move(Some(1), &ABCD, 1),
            "a rect naming an id this diff doesn't have must be dropped \
             entirely, falling back to plain stepping"
        );
    }

    /// §2.3, Next direction: the focus is off screen and nothing real
    /// is ahead in view (scrolled past every known change) — this must
    /// be unavailable, not a fallback to stepping from the stale focus
    /// (which would silently jump the view back up to it, exactly what
    /// #109 asked to stop).
    #[test]
    fn on_screen_next_is_unavailable_when_nothing_is_ahead_in_view() {
        let geo = OnScreenGeometry {
            viewport_top: 100.0,
            viewport_bottom: 120.0,
            rects: vec![rect(1, 0.0, 10.0)],
        };
        assert_eq!(
            focus_after_move_on_screen(Some(1), &ABCD, &geo, 1),
            None,
            "nothing ahead in view must be unavailable"
        );
        assert_eq!(
            focus_after_move(Some(1), &ABCD, 1),
            Some(2),
            "contrast: plain stepping would move to B, proving the None \
             above is the on-screen rule at work, not a coincidence"
        );
    }

    /// §2.3, Previous direction — the mirror of the test above.
    #[test]
    fn on_screen_previous_is_unavailable_when_nothing_is_behind_in_view() {
        let geo = OnScreenGeometry {
            viewport_top: 0.0,
            viewport_bottom: 20.0,
            rects: vec![rect(4, 100.0, 110.0)],
        };
        assert_eq!(
            focus_after_move_on_screen(Some(4), &ABCD, &geo, -1),
            None,
            "nothing behind in view must be unavailable"
        );
        assert_eq!(
            focus_after_move(Some(4), &ABCD, -1),
            Some(3),
            "contrast: plain stepping would move to C"
        );
    }

    /// The single change this diff has, by itself — RFC-103 §2
    /// (clarified 2026-12-01, review 255 §2.4): "one change makes both
    /// buttons unavailable *while it's on screen*; off screen, §3
    /// applies."
    const SOLO: [HunkId; 1] = [99];

    /// §2.4: the one change is off screen, below the view — Next must
    /// be available and must focus that very change (the same §3 rule
    /// already gives a multi-change diff).
    #[test]
    fn on_screen_one_change_off_screen_below_makes_next_available() {
        let geo = OnScreenGeometry {
            viewport_top: 0.0,
            viewport_bottom: 10.0,
            rects: vec![rect(99, 100.0, 110.0)],
        };
        assert_eq!(
            focus_after_move_on_screen(Some(99), &SOLO, &geo, 1),
            Some(99),
            "the one change, off screen below, must be what Next \
             focuses — not unavailable the way a plain one-change diff \
             always is"
        );
    }

    /// §2.4's other half: the same one change, but already on screen —
    /// both directions must be unavailable, exactly as a plain
    /// one-change diff already is (RFC-103 §2, untouched by §3 here).
    #[test]
    fn on_screen_one_change_on_screen_is_unavailable_both_ways() {
        let geo = OnScreenGeometry {
            viewport_top: 0.0,
            viewport_bottom: 120.0,
            rects: vec![rect(99, 100.0, 110.0)],
        };
        assert!(!can_move_focus_on_screen(Some(99), &SOLO, &geo, 1));
        assert!(!can_move_focus_on_screen(Some(99), &SOLO, &geo, -1));
    }

    // ── RFC-103 round 2 (review 255 §2.2): the geometry cache belongs to
    //    one diff ───────────────────────────────────────────────────────

    /// `current_on_screen_geometry` must refuse a cache read that wasn't
    /// actually taken for the tab asking for it — the `Store`-level half
    /// of §2.2's fix, isolated from the pure id-filtering above (even a
    /// coincidentally-matching rect id must not leak across tabs).
    #[test]
    fn current_on_screen_geometry_ignores_a_cache_read_for_a_different_tab() {
        crate::state::with_test_store(|store| {
            let cached_for = CompareTabId::new(7).unwrap();
            let geometry = OnScreenGeometry {
                viewport_top: 0.0,
                viewport_bottom: 10.0,
                rects: vec![rect(42, 0.0, 10.0)],
            };
            store.on_screen_changes.set(geometry.clone());
            store.on_screen_changes_tab.set(Some(cached_for));

            assert_eq!(
                current_on_screen_geometry(store, cached_for),
                geometry,
                "reading for the tab it was actually cached for must \
                 return it"
            );
            let other = CompareTabId::new(8).unwrap();
            assert_eq!(
                current_on_screen_geometry(store, other),
                OnScreenGeometry::default(),
                "reading for a different tab must be treated as not \
                 read at all, never handed a cache meant for a \
                 different diff — even where a rect's own id would \
                 otherwise happen to match"
            );
        });
    }
}
