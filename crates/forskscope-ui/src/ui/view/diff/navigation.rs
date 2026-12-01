//! Stepping through changes (RFC-103): the pure Next/Previous/Enter
//! decisions, the on-screen geometry they read, and the one place that
//! reads it from a live page. Review 255 §3 (round 2): split out of
//! `diff_actions.rs` once RFC-103's own tests there grew to about 1,200
//! of that file's lines — no behaviour change in this move itself.

use dioxus::prelude::*;

use forskscope_compare::diff::HunkId;
use forskscope_ui_logic::CompareTabId;

use crate::state::Store;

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
    // A JS string, not a number: see `read_change_rects`'s own doc for
    // why a bare JS number literal loses precision for a `HunkId` this
    // large (fnv1a64 output, uniformly distributed across the full u64
    // range — virtually always past Number.MAX_SAFE_INTEGER).
    id: String,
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
    // Quoted: `HunkId` is `fnv1a64`'s own output (RFC-086 §4), uniformly
    // distributed across the full u64 range, so it is past
    // `Number.MAX_SAFE_INTEGER` (2^53) for all but a vanishing fraction
    // of real hunks. A *bare* JS number literal that large silently
    // rounds to the nearest representable double the moment the engine
    // parses it — found live while building RFC-103 round 3's own
    // resize check (review 256 §2): `'h-' + id` on the rounded value
    // never matched the real element's exact `id="h-{hunk_id}"`
    // attribute, so `getElementById` always returned null, `container`
    // was always null, and this function has returned `None` for every
    // hunk id past that threshold since §3 first shipped — §3's own
    // on-screen rule degraded to plain stepping every time, silently.
    // Kept as a JS *string* end to end (the ids array, the lookup
    // concatenation, and the id sent back in each rect) sidesteps this
    // entirely — exact string equality, never a numeric round trip.
    let ids_js = all_change_ids
        .iter()
        .map(|id| format!("\"{id}\""))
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
            .filter_map(|r| {
                Some(ChangeRect {
                    hunk_id: r.id.parse().ok()?,
                    top: r.top,
                    bottom: r.bottom,
                })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tab::CompareTab;
    use forskscope_compare::encoding::BomPresence;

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
