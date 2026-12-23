//! The Explorer's two-pane tree (RFC-054, RFC-061, RFC-068; handoff 071).
//!
//! One component for both layouts. It renders a sequence of row pairs, one
//! `(left, right)` per visual row, and does not know how they were paired:
//! aligned pairs same-name entries with spacers (`compute_aligned_rows`), compact
//! packs each side and pairs by index (`pair_by_index`). Keyboard events go to the
//! focused pane in both layouts.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use dioxus::html::input_data::keyboard_types::{Key, Modifiers};
use dioxus::prelude::*;
use dioxus_swdir_tree::keyboard::TreeKey;
use dioxus_swdir_tree::{DirectoryTree, DirectoryTreeEvent, ScanRequest, SelectionMode};
use forskscope_compare::IgnoreRules;
use forskscope_compare::dir::EqualityEvidence;
use forskscope_ui_logic::{AlignedRow, RowStatusKind};

use super::{DigestKey, FocusedPane, PickKind, Tier1Map, row_evidence, start_tier2_verify};
use crate::i18n::t;
use crate::state::{Lang, Store, open_compare};
use crate::ui::view::digest_epoch::DigestEpoch;
use crate::ui::view::dir_pane::{
    NavHistory, TreeRow, home_dir, navigate_to, navigate_to_from_history,
};

#[allow(clippy::too_many_arguments)]
#[component]
pub fn ExplorerTree(
    lang: Lang,
    rows: Vec<AlignedRow>,
    mut tree_l: Signal<DirectoryTree>,
    mut tree_r: Signal<DirectoryTree>,
    scans_l: Coroutine<ScanRequest>,
    scans_r: Coroutine<ScanRequest>,
    left_dir: Signal<PathBuf>,
    right_dir: Signal<PathBuf>,
    left_hist: Signal<NavHistory>,
    right_hist: Signal<NavHistory>,
    mut left_pick: Signal<Option<PickKind>>,
    mut right_pick: Signal<Option<PickKind>>,
    mut focused_pane: Signal<FocusedPane>,
    mut digest_map: Signal<HashMap<DigestKey, EqualityEvidence>>,
    tier1_map: Signal<Tier1Map>,
    mut binary_cache: Signal<HashMap<PathBuf, bool>>,
    binary_enabled: bool,
    /// RFC-080 tier 2 (handoff 060): the "Verify" control's dependencies —
    /// shared with tier 1 rather than given their own (handoff 060 §1).
    tier1_epoch: Signal<DigestEpoch>,
    tier1_announcement: Signal<String>,
    rules: IgnoreRules,
) -> Element {
    let mut store = use_context::<Store>();
    let l_root = left_dir.read().cloned();
    let r_root = right_dir.read().cloned();

    // Handoff 141 stage 2 (F257, decision 2): the selected row's own DOM
    // id on each side, if any - `None` means that pane has nothing
    // selected, so its fallback element (below) is the Tab stop instead.
    // At most one id per side: `rows.iter()` order, first match, so a
    // multi-selection (Shift+arrow) still yields exactly one roving stop,
    // never two.
    let left_selected_id = rows
        .iter()
        .find_map(|(l, _)| l.as_ref().filter(|d| d.is_selected))
        .map(|d| row_dom_id("l", &d.abs_path));
    let right_selected_id = rows
        .iter()
        .find_map(|(_, r)| r.as_ref().filter(|d| d.is_selected))
        .map(|d| row_dom_id("r", &d.abs_path));

    // Handoff 141 stage 2 round 2 (F257, review 380 finding 1): the
    // selected row's own "Verify" button DOM id, if that row is showing
    // one (`RowStatusKind::MetadataMatch`, RFC-080 tier 2 - the same
    // check `TreeRow` itself makes to render the button) - `None` means
    // that pane's stop has no further control inside it. Mirrors the same
    // per-side digest/tier1 lookup `row_evidence` the row loop below makes
    // for the same row.
    let left_verify_id = rows
        .iter()
        .find_map(|(l, _)| l.as_ref().filter(|d| d.is_selected))
        .and_then(|row| {
            let status = row_evidence(
                digest_map
                    .read()
                    .get(&DigestKey::Common(row.rel_path.clone()))
                    .cloned(),
                &tier1_map.read(),
                &l_root,
                &r_root,
                &row.rel_path,
            );
            let kind = status.as_ref().map(RowStatusKind::from_evidence);
            (kind == Some(RowStatusKind::MetadataMatch))
                .then(|| verify_dom_id(&row_dom_id("l", &row.abs_path)))
        });
    let right_verify_id = rows
        .iter()
        .find_map(|(_, r)| r.as_ref().filter(|d| d.is_selected))
        .and_then(|row| {
            let common = digest_map
                .read()
                .get(&DigestKey::Common(row.rel_path.clone()))
                .cloned();
            let right_only = digest_map
                .read()
                .get(&DigestKey::RightOnly(row.rel_path.clone()))
                .cloned();
            let status = row_evidence(
                common.or(right_only),
                &tier1_map.read(),
                &l_root,
                &r_root,
                &row.rel_path,
            );
            let kind = status.as_ref().map(RowStatusKind::from_evidence);
            (kind == Some(RowStatusKind::MetadataMatch))
                .then(|| verify_dom_id(&row_dom_id("r", &row.abs_path)))
        });

    // Tracks whether DOM focus currently sits on either side's own
    // "Verify" button (`TreeRow`'s new `on_verify_focus`, below) - Tab
    // dispatch (`dispatch_tab_between_panes`) needs this to tell "on the
    // stop" from "on the control inside it" apart, since both live under
    // the same `focused_pane` side.
    let mut focus_on_verify = use_signal(|| None::<FocusedPane>);

    // Moves real DOM focus to the newly-selected row (decision 2's roving
    // focus). `use_effect` watching `rows` never fired past the first
    // render here (the same thing RFC-103 round 3 hit in `diff.rs` - a
    // plain argument is invisible to effect tracking on its own); kept
    // outside Dioxus's reactivity instead, compared directly in the
    // render body (`diff.rs`'s own `last_on_screen_revision` shape).
    let last_selected_ids = use_hook(|| {
        Rc::new(RefCell::new((
            left_selected_id.clone(),
            right_selected_id.clone(),
        )))
    });
    {
        let mut last = last_selected_ids.borrow_mut();
        if last.0 != left_selected_id {
            last.0 = left_selected_id.clone();
            if let Some(id) = left_selected_id.clone() {
                spawn(focus_row_by_id(id));
            }
        }
        if last.1 != right_selected_id {
            last.1 = right_selected_id.clone();
            if let Some(id) = right_selected_id.clone() {
                spawn(focus_row_by_id(id));
            }
        }
    }

    // Clones for `onkeydown`'s own `move` closure, below - the originals
    // are still needed after it, for the fallback divs' `tabindex` and
    // each row's `tab_stop`.
    let left_selected_id_for_tab = left_selected_id.clone();
    let right_selected_id_for_tab = right_selected_id.clone();
    let left_verify_id_for_tab = left_verify_id.clone();
    let right_verify_id_for_tab = right_verify_id.clone();

    rsx! {
        div {
            id: "explorer-tree",
            class: "explorer-tree",
            onkeydown: move |e: Event<KeyboardData>| {
                use dioxus_swdir_tree::keyboard::{Modifiers as CM, handle_key};

                if dispatch_f6(
                    &e,
                    focused_pane,
                    left_selected_id_for_tab.clone(),
                    right_selected_id_for_tab.clone(),
                )
                .is_some()
                {
                    return;
                }
                if dispatch_tab_between_panes(
                    &e,
                    focused_pane,
                    focus_on_verify,
                    left_selected_id_for_tab.clone(),
                    right_selected_id_for_tab.clone(),
                    left_verify_id_for_tab.clone(),
                    right_verify_id_for_tab.clone(),
                ) {
                    return;
                }
                if dispatch_go_up(
                    &e, focused_pane, store, left_hist, left_dir, right_hist, right_dir,
                ) {
                    return;
                }
                if dispatch_pathbar_shortcut(
                    &e, focused_pane, store, left_hist, left_dir, right_hist, right_dir,
                ) {
                    return;
                }
                let (tk, is_select_key) = match e.key() {
                    Key::ArrowUp    => (TreeKey::Up,    false),
                    Key::ArrowDown  => (TreeKey::Down,  false),
                    Key::ArrowLeft  => (TreeKey::Left,  false),
                    Key::ArrowRight => (TreeKey::Right, false),
                    Key::Enter      => (TreeKey::Enter, true),
                    Key::Home       => (TreeKey::Home,  false),
                    Key::End        => (TreeKey::End,   false),
                    Key::Escape     => (TreeKey::Escape,false),
                    Key::Character(ref s) if s == " " => (TreeKey::Space, true),
                    _ => return,
                };
                let mods = CM { shift: e.modifiers().shift(), ctrl: e.modifiers().ctrl() };
                if focused_pane.read().is_left() {
                    // Evaluate the event while holding the read guard, then drop
                    // before calling write (E0502).
                    let tk = cold_start_override(&tree_l.read(), tk);
                    let ev = skip_root_selection(&tree_l.read(), handle_key(&tree_l.read(), tk, mods));
                    if let Some(ev) = ev {
                        e.prevent_default();
                        match ev {
                            DirectoryTreeEvent::Toggled(p) => {
                                if let Some(r) = tree_l.write().on_toggled(&p) { scans_l.send(r); }
                            }
                            DirectoryTreeEvent::Selected { path, is_dir, mode } => {
                                tree_l.write().on_selected(&path, is_dir, mode);
                                if is_select_key {
                                    left_pick.set(Some(if is_dir { PickKind::Dir(path) } else { PickKind::File(path) }));
                                }
                            }
                            DirectoryTreeEvent::Drag(_) => {}
                        }
                    }
                } else {
                    let tk = cold_start_override(&tree_r.read(), tk);
                    let ev = skip_root_selection(&tree_r.read(), handle_key(&tree_r.read(), tk, mods));
                    if let Some(ev) = ev {
                        e.prevent_default();
                        match ev {
                            DirectoryTreeEvent::Toggled(p) => {
                                if let Some(r) = tree_r.write().on_toggled(&p) { scans_r.send(r); }
                            }
                            DirectoryTreeEvent::Selected { path, is_dir, mode } => {
                                tree_r.write().on_selected(&path, is_dir, mode);
                                if is_select_key {
                                    right_pick.set(Some(if is_dir { PickKind::Dir(path) } else { PickKind::File(path) }));
                                }
                            }
                            DirectoryTreeEvent::Drag(_) => {}
                        }
                    }
                }
            },

            // Handoff 141 stage 2 (F257, decision 2): each pane's Tab
            // stop when it has nothing selected - `tabindex="-1"` the
            // moment a row takes the stop instead (`left_selected_id`/
            // `right_selected_id`, above), so a pane never offers two.
            // `.sr-only`: a real, focusable element, just not part of the
            // visible grid. The label reuses the pane's own column-header
            // catalog id (`left-pane`/`right-pane`), so this adds no new
            // text.
            div {
                id: "explorer-tree-fallback-left",
                class: "sr-only",
                tabindex: if left_selected_id.is_none() { "0" } else { "-1" },
                aria_label: t(lang, "left-pane"),
            }
            div {
                id: "explorer-tree-fallback-right",
                class: "sr-only",
                tabindex: if right_selected_id.is_none() { "0" } else { "-1" },
                aria_label: t(lang, "right-pane"),
            }

            if rows.is_empty() {
                div { class: "explorer-empty",
                    div { class: "explorer-empty-icon", "📂" }
                    p { class: "explorer-empty-title", {t(lang, "compare-files-or-folders")} }
                    p { class: "explorer-empty-hint",
                        {t(lang, "choose-a-folder-for-each-side-then-select-items-to-compare")}
                    }
                    p { class: "explorer-empty-local",
                        "🔒 " {t(lang, "nothing-leaves-this-computer")}
                    }
                }
            }

            for (left_row, right_row) in rows.iter() {
                {
                    let lr = left_row.clone();
                    let rr = right_row.clone();
                    // Clone roots so closures can capture them repeatedly (E0507).
                    let l_root_c = l_root.clone();
                    let r_root_c = r_root.clone();
                    rsx! {
                        div { class: "aligned-row",
                            // ── Left half ────────────────────────────────
                            div { class: "pane-half",
                                if let Some(ref row) = lr {
                                    {
                                        let status = row_evidence(
                                            digest_map.read()
                                                .get(&DigestKey::Common(row.rel_path.clone()))
                                                .cloned(),
                                            &tier1_map.read(), &l_root, &r_root, &row.rel_path,
                                        );
                                        let p_tgl = row.abs_path.clone();
                                        let p_sel = row.abs_path.clone();
                                        let p_dbl = row.abs_path.clone();
                                        let p_nav = row.abs_path.clone();
                                        let p_bin = row.abs_path.clone();
                                        let is_dir = row.is_dir;
                                        let is_binary = if is_dir { false } else {
                                            let cached = binary_cache.read().get(&row.abs_path).copied();
                                            cached.unwrap_or_else(|| {
                                                let b = matches!(
                                                    forskscope_compare::file_kind::classify(&p_bin),
                                                    Ok(forskscope_compare::file_kind::FileKind::Binary)
                                                );
                                                binary_cache.write().insert(p_bin, b);
                                                b
                                            })
                                        };
                                        let verify_rel = row.rel_path.clone();
                                        let verify_l_root = l_root.clone();
                                        let verify_r_root = r_root.clone();
                                        let verify_rules = rules.clone();
                                        let this_row_id = row_dom_id("l", &row.abs_path);
                                        let this_tab_stop =
                                            left_selected_id.as_deref() == Some(this_row_id.as_str());
                                        rsx! {
                                            TreeRow {
                                                lang,
                                                path: row.abs_path.clone(),
                                                is_dir, is_expanded: row.is_expanded,
                                                is_selected: row.is_selected, depth: row.depth,
                                                status, is_binary, binary_enabled,
                                                row_id: this_row_id, tab_stop: this_tab_stop,
                                                // F274: no digest_map clear here. DigestKey is
                                                // relative-path-keyed and filesystem-truth-based
                                                // (Final/RightOnly/NeedsDigest), independent of
                                                // either side's expand state - a toggle has
                                                // nothing to invalidate. Clearing used to silently
                                                // discard a tier-2 file Verify result too
                                                // (start_tier2_file_verify writes the same map).
                                                on_toggle: move |_| {
                                                    if let Some(r) = tree_l.write().on_toggled(&p_tgl) { scans_l.send(r); }
                                                },
                                                on_select: move |_| {
                                                    tree_l.write().on_selected(&p_sel, is_dir, SelectionMode::Replace);
                                                    left_pick.set(Some(if is_dir { PickKind::Dir(p_sel.clone()) } else { PickKind::File(p_sel.clone()) }));
                                                    // Handoff 141 round 6 (F257, review 384): a
                                                    // click moves real DOM focus here (the
                                                    // selection effect above does that already),
                                                    // but nothing moved `focused_pane` to match -
                                                    // the same focus/active-pane disagreement F6
                                                    // had, reached a different way.
                                                    focused_pane.set(FocusedPane::Left);
                                                },
                                                on_dblclick: move |_| {
                                                    if is_dir {
                                                        navigate_to(p_nav.clone(), true, store, left_hist, left_dir);
                                                    } else {
                                                        let other_root = right_dir.read().cloned();
                                                        let other_pick = store.right_pick.read().cloned();
                                                        if let Some((l, r)) = dblclick_counterpart(
                                                            true, &p_dbl, other_pick.as_ref(), &l_root_c, &other_root,
                                                        ) {
                                                            open_compare(&mut store, l, r);
                                                        }
                                                    }
                                                },
                                                on_verify: move |_| {
                                                    start_tier2_verify(
                                                        verify_rel.clone(), is_dir,
                                                        verify_l_root.clone(), verify_r_root.clone(),
                                                        verify_rules.clone(), lang,
                                                        tier1_map, digest_map, tier1_epoch, tier1_announcement,
                                                    );
                                                },
                                                on_verify_focus: move |focused: bool| {
                                                    focus_on_verify.set(if focused { Some(FocusedPane::Left) } else { None });
                                                },
                                            }
                                        }
                                    }
                                } else { div { class: "row-spacer" } }
                            }
                            // ── Right half ───────────────────────────────
                            div { class: "pane-half",
                                if let Some(ref row) = rr {
                                    {
                                        let common     = digest_map.read().get(&DigestKey::Common(row.rel_path.clone())).cloned();
                                        let right_only = digest_map.read().get(&DigestKey::RightOnly(row.rel_path.clone())).cloned();
                                        let status = row_evidence(
                                            common.or(right_only),
                                            &tier1_map.read(), &l_root, &r_root, &row.rel_path,
                                        );
                                        let p_tgl = row.abs_path.clone();
                                        let p_sel = row.abs_path.clone();
                                        let p_dbl = row.abs_path.clone();
                                        let p_nav = row.abs_path.clone();
                                        let p_bin = row.abs_path.clone();
                                        let is_dir = row.is_dir;
                                        let is_binary = if is_dir { false } else {
                                            let cached = binary_cache.read().get(&row.abs_path).copied();
                                            cached.unwrap_or_else(|| {
                                                let b = matches!(
                                                    forskscope_compare::file_kind::classify(&p_bin),
                                                    Ok(forskscope_compare::file_kind::FileKind::Binary)
                                                );
                                                binary_cache.write().insert(p_bin, b);
                                                b
                                            })
                                        };
                                        let verify_rel = row.rel_path.clone();
                                        let verify_l_root = l_root.clone();
                                        let verify_r_root = r_root.clone();
                                        let verify_rules = rules.clone();
                                        let this_row_id = row_dom_id("r", &row.abs_path);
                                        let this_tab_stop =
                                            right_selected_id.as_deref() == Some(this_row_id.as_str());
                                        rsx! {
                                            TreeRow {
                                                lang,
                                                path: row.abs_path.clone(),
                                                is_dir, is_expanded: row.is_expanded,
                                                is_selected: row.is_selected, depth: row.depth,
                                                status, is_binary, binary_enabled,
                                                row_id: this_row_id, tab_stop: this_tab_stop,
                                                // F274: see the left pane's own on_toggle.
                                                on_toggle: move |_| {
                                                    if let Some(r) = tree_r.write().on_toggled(&p_tgl) { scans_r.send(r); }
                                                },
                                                on_select: move |_| {
                                                    tree_r.write().on_selected(&p_sel, is_dir, SelectionMode::Replace);
                                                    right_pick.set(Some(if is_dir { PickKind::Dir(p_sel.clone()) } else { PickKind::File(p_sel.clone()) }));
                                                    // Handoff 141 round 6 (F257, review 384): see
                                                    // the left pane's own on_select for why.
                                                    focused_pane.set(FocusedPane::Right);
                                                },
                                                on_dblclick: move |_| {
                                                    if is_dir {
                                                        navigate_to(p_nav.clone(), false, store, right_hist, right_dir);
                                                    } else {
                                                        let other_root = left_dir.read().cloned();
                                                        let other_pick = store.left_pick.read().cloned();
                                                        if let Some((l, r)) = dblclick_counterpart(
                                                            false, &p_dbl, other_pick.as_ref(), &r_root_c, &other_root,
                                                        ) {
                                                            open_compare(&mut store, l, r);
                                                        }
                                                    }
                                                },
                                                on_verify: move |_| {
                                                    start_tier2_verify(
                                                        verify_rel.clone(), is_dir,
                                                        verify_l_root.clone(), verify_r_root.clone(),
                                                        verify_rules.clone(), lang,
                                                        tier1_map, digest_map, tier1_epoch, tier1_announcement,
                                                    );
                                                },
                                                on_verify_focus: move |focused: bool| {
                                                    focus_on_verify.set(if focused { Some(FocusedPane::Right) } else { None });
                                                },
                                            }
                                        }
                                    }
                                } else { div { class: "row-spacer" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Handoff 141 stage 2 (F257, decision 2): a stable DOM id for the row at
/// `abs_path` on `side` ("l"/"r") - built from a hash rather than the raw
/// path, so every character a file name can hold (quotes, unicode, a bidi
/// control) is safe to embed as an HTML `id` and in the `document.
/// getElementById` call `focus_row_by_id` makes from it, with no escaping
/// of its own to get wrong.
fn row_dom_id(side: &str, abs_path: &Path) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    abs_path.hash(&mut hasher);
    format!("tree-row-{side}-{:x}", hasher.finish())
}

/// Handoff 141 stage 2 round 2 (F257, review 380 finding 1): the DOM id of
/// the "Verify" button inside the row `row_id` names - a stable suffix on
/// the row's own id, so it needs no hashing of its own.
fn verify_dom_id(row_id: &str) -> String {
    format!("{row_id}-verify")
}

/// Moves real DOM focus to the row `id` names (decision 2's roving
/// focus, and round 2's Tab jump). `id` is built by [`row_dom_id`]/
/// [`verify_dom_id`] or one of the two fixed fallback ids, never raw
/// path text, so no escaping of its own is needed here.
///
/// Round 3 (F257, review 381): two keys pressed close enough together
/// spawn two of these calls before either's own `eval` round-trip
/// resolves, and nothing guarantees the earlier one's JS reaches the
/// webview and completes before the later one's does - left unguarded,
/// whichever happens to finish last wins, which can leave focus on a
/// now-stale row (confirmed live, reply 230b's own logs: a miss
/// followed by a hit lands two rows past where the miss's own row
/// should have put it). A shared JS-side "latest requested" id guards
/// every call, even one already in flight, against ever winning once
/// superseded. Separately, the target row's own `tabindex="0"` patch
/// (`TreeRow`'s `tab_stop` prop) is applied by this same render but
/// isn't guaranteed to have reached the real DOM yet when this call's
/// `eval` first runs - a single unretried `getElementById` can find
/// nothing and silently no-op, leaving focus wherever it was before
/// (reply 230b's cold-start "still on the Left pane stop" finding). A
/// bounded retry across animation frames covers this.
async fn focus_row_by_id(id: String) {
    let _ = dioxus::document::eval(&focus_row_script(&id)).await;
}

/// The JS `focus_row_by_id` runs, pulled out so its shape (the guard
/// variable, the id, the bounded retry) can be checked without a live
/// webview. The guard/retry logic's own correctness can only be proven
/// live - the race it closes only exists under real async scheduling
/// against a real DOM; see reply 230c.
fn focus_row_script(id: &str) -> String {
    format!(
        "window.__forskscopeFocusTarget = '{id}'; \
         (function tryFocus(n) {{ \
             if (window.__forskscopeFocusTarget !== '{id}') return; \
             const el = document.getElementById('{id}'); \
             if (el) {{ el.focus(); if (document.activeElement === el) return; }} \
             if (n > 0) requestAnimationFrame(function() {{ tryFocus(n - 1); }}); \
         }})(20);"
    )
}

/// F272 (handoff 141 stage 2, decision 3): `dioxus-swdir-tree-core`'s own
/// `handle_key` starts every arrow/Home/End/Enter/Space case but Home/End
/// from `active_idx?` — with nothing selected yet, `Down`/`Up` silently
/// do nothing (measured, reply 230). `true` when `tree` has no row
/// selected, or its selection points at a row that is no longer visible —
/// the same condition `handle_key`'s own `active_idx` computes.
fn has_no_active_row(tree: &DirectoryTree) -> bool {
    let rows = tree.visible_rows();
    tree.selected_path()
        .and_then(|active| rows.iter().position(|(node, _)| node.path == active))
        .is_none()
}

/// From a cold pane (`has_no_active_row`), `Down` acts like `Home` and
/// `Up` acts like `End` — the same first/last-row fallback `Home`/`End`
/// already give, for the two keys a user reaching for arrow navigation
/// tries first. Falsify by removing this: a fresh pane's `Down` is then
/// unchanged, and `handle_key`'s own `active_idx?` returns `None` — the
/// view, and the AT-SPI proof, does not move.
fn cold_start_override(tree: &DirectoryTree, key: TreeKey) -> TreeKey {
    if has_no_active_row(tree) {
        match key {
            TreeKey::Down => return TreeKey::Home,
            TreeKey::Up => return TreeKey::End,
            _ => {}
        }
    }
    key
}

/// Round 3 (F257, review 381): `handle_key`'s own `Home`/`End` reach
/// `rows.first()`/`.last()` on `dioxus_swdir_tree_core`'s own
/// `visible_rows()`, which — by that crate's own documented design
/// ("visiting the root and, beneath every directory that is expanded
/// and loaded, its children") — starts with the tree's own root. This
/// app never renders the root as a row (`explorer.rs`'s own
/// `left_flat`/`right_flat` build filters it out before anything
/// reaches `compute_aligned_rows`; `selected_dirs`'s empty-relative-
/// path filter is the same reason), so a `Selected` event naming the
/// root leaves nothing visibly selected, nothing focusable, and
/// nothing AT-SPI can report. Root-caused live this round (reply
/// 230c's own debug logging): review 381's "lands two rows on" and
/// "still on the Left pane stop" findings were both this — a cold
/// pane's first `Down`, via `cold_start_override`'s own Home mapping,
/// landing on the invisible root — not a harness/timing issue. The
/// same bug reaches literal `Home`/`End` too, cold start or not; this
/// fixes both at once.
///
/// Root is always `visible_rows()`'s first entry, never its last
/// unless it is the only one (an empty expanded directory) — so a
/// `Selected` event naming the root can only have come from `Home`
/// (`End` only reaches root when there is nothing else to be last),
/// and the fix is the same either way: use the first row after it, or
/// `None` if there isn't one, exactly matching `handle_key`'s own
/// `rows.first()?`/`.last()?` behavior for a childless tree.
fn skip_root_selection(
    tree: &DirectoryTree,
    ev: Option<DirectoryTreeEvent>,
) -> Option<DirectoryTreeEvent> {
    let DirectoryTreeEvent::Selected { path, mode, .. } = ev.as_ref()? else {
        return ev;
    };
    if *path != tree.config().root_path {
        return ev;
    }
    let mode = *mode;
    let rows = tree.visible_rows();
    let (node, _) = rows.get(1)?;
    Some(DirectoryTreeEvent::Selected {
        path: node.path.clone(),
        is_dir: node.is_dir,
        mode,
    })
}

/// What a double-click on a file compares it with, in both layouts (handoff 071 §1):
/// the file picked on the other side, if there is one; otherwise the same-named file
/// on the other side, if that exists. The result is always `(left, right)`. `None`
/// means there is nothing to compare, and the double-click does nothing.
fn dblclick_counterpart(
    own_is_left: bool,
    own_path: &std::path::Path,
    other_pick: Option<&PathBuf>,
    own_root: &std::path::Path,
    other_root: &std::path::Path,
) -> Option<(PathBuf, PathBuf)> {
    let other = match other_pick.filter(|p| p.is_file()) {
        Some(picked) => picked.clone(),
        None => {
            let rel = own_path.strip_prefix(own_root).ok()?;
            let same_named = other_root.join(rel);
            if !same_named.is_file() {
                return None;
            }
            same_named
        }
    };
    Some(if own_is_left {
        (own_path.to_path_buf(), other)
    } else {
        (other, own_path.to_path_buf())
    })
}

#[cfg(test)]
mod dblclick_tests {
    use super::*;

    /// A fresh pair of roots, each with one file of the same relative name. Per-process
    /// names, so parallel test runs do not collide.
    fn roots(tag: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("fsk-dblclick-{tag}-{}", std::process::id()));
        let (l, r) = (base.join("l"), base.join("r"));
        std::fs::create_dir_all(&l).unwrap();
        std::fs::create_dir_all(&r).unwrap();
        std::fs::write(l.join("same.txt"), "a").unwrap();
        std::fs::write(r.join("same.txt"), "b").unwrap();
        (l, r)
    }

    /// Handoff 071 §7(4): the fallback is shared by both layouts, and is tested here
    /// through the one helper both layouts call. Falsify by deleting the fallback arm:
    /// the second test fails.
    #[test]
    fn with_nothing_picked_the_same_named_file_on_the_other_side_is_compared() {
        let (l, r) = roots("fallback");
        let got = dblclick_counterpart(true, &l.join("same.txt"), None, &l, &r);
        assert_eq!(got, Some((l.join("same.txt"), r.join("same.txt"))));
    }

    #[test]
    fn with_nothing_picked_and_no_same_named_file_nothing_happens() {
        let (l, r) = roots("missing");
        std::fs::write(l.join("only_left.txt"), "a").unwrap();
        let got = dblclick_counterpart(true, &l.join("only_left.txt"), None, &l, &r);
        assert_eq!(got, None);
    }

    /// The right pane's double-click pairs the same way, with the order kept `(left, right)`.
    #[test]
    fn a_double_click_on_the_right_pane_keeps_left_then_right() {
        let (l, r) = roots("right");
        let got = dblclick_counterpart(false, &r.join("same.txt"), None, &r, &l);
        assert_eq!(got, Some((l.join("same.txt"), r.join("same.txt"))));
    }

    /// A file picked on the other side wins over the same-named file.
    #[test]
    fn a_picked_file_on_the_other_side_wins_over_the_same_named_one() {
        let (l, r) = roots("picked");
        std::fs::write(r.join("picked.txt"), "c").unwrap();
        let pick = r.join("picked.txt");
        let got = dblclick_counterpart(true, &l.join("same.txt"), Some(&pick), &l, &r);
        assert_eq!(got, Some((l.join("same.txt"), r.join("picked.txt"))));
    }
}

/// Handoff 141 round 6 (F257, review 384): `pane`'s own entry point - its
/// selected row, or its named `.sr-only` stop while nothing is selected.
/// Pure, so the id each pane/selection combination resolves to is tested
/// directly rather than only through the async focus move it feeds.
fn pane_entry_point_id(
    pane: FocusedPane,
    left_selected_id: &Option<String>,
    right_selected_id: &Option<String>,
) -> String {
    match pane {
        FocusedPane::Left => left_selected_id
            .clone()
            .unwrap_or_else(|| "explorer-tree-fallback-left".to_string()),
        FocusedPane::Right => right_selected_id
            .clone()
            .unwrap_or_else(|| "explorer-tree-fallback-right".to_string()),
    }
}

/// Handoff 141 round 6 (F257, review 384): moves both `focused_pane` and
/// real DOM focus to `pane`'s own entry point, so the two can never
/// disagree. Shared by F6 (`dispatch_f6`, a direct pane switch) and Tab's
/// own forward jump (below): before this, F6 flipped `focused_pane`
/// alone, so a screen reader announced the new pane's name while arrow
/// keys kept acting on the pane that still held real focus. Returns the
/// id it moved focus to, so a caller (or a test) can tell a removed focus
/// move apart from one that only flips the signal.
fn jump_focus_to_pane(
    mut focused_pane: Signal<FocusedPane>,
    pane: FocusedPane,
    left_selected_id: Option<String>,
    right_selected_id: Option<String>,
) -> String {
    focused_pane.set(pane);
    let target = pane_entry_point_id(pane, &left_selected_id, &right_selected_id);
    spawn(focus_row_by_id(target.clone()));
    target
}

/// Handoff 141 round 6 (F257, review 384): F6 switches which pane the
/// next arrow key acts on. It used to flip `focused_pane` alone, leaving
/// real DOM focus wherever it already sat - a screen reader announced the
/// new pane's name while arrow keys kept acting on the pane that still
/// held real focus (review 384's own diagnosis of the Windows case's
/// failure). `jump_focus_to_pane` is the same function Tab's own forward
/// jump uses (below), so F6 and Tab land on the same target and can't
/// disagree.
///
/// Returns `None` when `e` is not `F6` (unhandled, mirroring
/// `dispatch_tab_between_panes`'s own `bool`); otherwise `Some` of the id
/// focus moved to - a caller only needs `.is_some()`, but a test can then
/// tell "flipped the pane" apart from "and moved focus to the right id",
/// which an F6 that kept only the old flip would get right by accident.
fn dispatch_f6(
    e: &Event<KeyboardData>,
    focused_pane: Signal<FocusedPane>,
    left_selected_id: Option<String>,
    right_selected_id: Option<String>,
) -> Option<String> {
    if e.key() != Key::F6 {
        return None;
    }
    e.prevent_default();
    // Drop the read guard before `jump_focus_to_pane` writes `focused_pane`
    // (E0502).
    let next = focused_pane.read().toggle();
    Some(jump_focus_to_pane(
        focused_pane,
        next,
        left_selected_id,
        right_selected_id,
    ))
}

/// Handoff 141 stage 2 (F257, decision 2; round 2, review 380 finding 1):
/// a pane's Tab group is its own stop (the selected row, or its
/// `.sr-only` fallback), plus the focusable control inside that stop's
/// row, if it has one (today, only the "Verify" button, which review 380
/// found this function had made unreachable by intercepting every Tab
/// unconditionally - on `main` it is a plain `<button>` with no
/// `tabindex`, so native Tab already reaches it and Enter/Space already
/// activate it).
///
/// - **Tab**, from the stop, with a control in its row: left un-prevented
///   - native Tab already reaches the control, since it is the very next
///     focusable element in that row's own DOM order.
/// - **Tab**, from the group's last element (the control, or the stop
///   itself when it has none): jumps to the other pane's stop - or, if
///   this is already the last pane in that direction (the right pane),
///   left un-prevented so native Tab exits the tree.
/// - **Shift+Tab**, from a control: left un-prevented - native Shift+Tab
///   already returns to that control's own row, immediately before it in
///   DOM order.
/// - **Shift+Tab**, from a stop: jumps to the other pane's group, at its
///   *last* element (its control, if it has one, else its stop) - or, if
///   this is already the first pane in that direction (the left pane),
///   left un-prevented so native Shift+Tab exits the tree.
///
/// The native Tab traversal this leans on for the first and third cases
/// above would not, on its own, correctly reach *across* panes either
/// (the two panes' rows interleave in document order, one `.aligned-row`
/// at a time - confirmed live, reply 230a: Tab from a row partway down
/// the list landed on the page's own scroll pane) - only the two jump
/// cases call `e.prevent_default()`; the two "let native handle it" cases
/// are *within* one row's own small, reliable DOM neighborhood, never
/// across the interleaved list.
///
/// `focus_on_verify` tracks which side's control (if any) currently holds
/// real DOM focus (`TreeRow`'s own `on_verify_focus`, set by the button's
/// `onfocus`/`onblur`) - `focused_pane` alone cannot tell "on the stop"
/// from "on the control inside it" apart, since both share the same side.
///
/// Returns `true` whenever `e` is `Tab` - the caller's `TreeKey` dispatch
/// is never reached for it either way, whether or not this function
/// itself calls `e.prevent_default()`.
fn dispatch_tab_between_panes(
    e: &Event<KeyboardData>,
    mut focused_pane: Signal<FocusedPane>,
    focus_on_verify: Signal<Option<FocusedPane>>,
    left_selected_id: Option<String>,
    right_selected_id: Option<String>,
    left_verify_id: Option<String>,
    right_verify_id: Option<String>,
) -> bool {
    if e.key() != Key::Tab {
        return false;
    }
    let shift = e.modifiers().shift();
    let side = *focused_pane.read();
    let on_control = *focus_on_verify.read() == Some(side);
    let current_verify_id = match side {
        FocusedPane::Left => &left_verify_id,
        FocusedPane::Right => &right_verify_id,
    };

    if !shift {
        if !on_control && current_verify_id.is_some() {
            // The stop has its own control, not yet reached: native.
            return true;
        }
        // The group's last element: jump forward, unless this is already
        // the last pane in that direction.
        if side == FocusedPane::Right {
            return true;
        }
        e.prevent_default();
        jump_focus_to_pane(
            focused_pane,
            FocusedPane::Right,
            left_selected_id,
            right_selected_id,
        );
        return true;
    }

    if on_control {
        // Back to this control's own row: native.
        return true;
    }
    // A stop, leaving backward: jump to the other pane's group, at its
    // last element, unless this is already the first pane in that
    // direction.
    if side == FocusedPane::Left {
        return true;
    }
    e.prevent_default();
    focused_pane.set(FocusedPane::Left);
    let target = left_verify_id
        .or(left_selected_id)
        .unwrap_or_else(|| "explorer-tree-fallback-left".to_string());
    spawn(focus_row_by_id(target));
    true
}

/// Alt+↑: go up one directory in the focused pane. Returns `true` when `e` was
/// this binding.
///
/// The parent is read in a `let` of its own, so the signal's read guard is
/// dropped before `navigate_to` writes that signal. Reading it in an `if let`
/// scrutinee holds the guard for the whole body, and the write then panics
/// with `AlreadyBorrowed`. The app aborts on that panic, because it is raised
/// inside a webview callback (F169). The unit test below calls this function
/// directly and does reproduce the panic on the old shape, so it guards the
/// borrow as well as the navigation.
fn dispatch_go_up(
    e: &Event<KeyboardData>,
    focused_pane: Signal<FocusedPane>,
    store: Store,
    left_hist: Signal<NavHistory>,
    left_dir: Signal<PathBuf>,
    right_hist: Signal<NavHistory>,
    right_dir: Signal<PathBuf>,
) -> bool {
    if !(e.modifiers().contains(Modifiers::ALT) && e.key() == Key::ArrowUp) {
        return false;
    }
    e.prevent_default();
    let is_left = focused_pane.read().is_left();
    let (hist, dir) = if is_left {
        (left_hist, left_dir)
    } else {
        (right_hist, right_dir)
    };
    let parent = dir.read().parent().map(|p| p.to_path_buf());
    if let Some(p) = parent {
        navigate_to(p, is_left, store, hist, dir);
    }
    true
}

/// F100: Home directory / Open folder, on `AlignedTree`'s focused pane —
/// extracted from `onkeydown`'s body for direct testing, the same shape
/// `path_input_keydown` (`dir_pane.rs`) established. Returns `true` when
/// `e` was one of these two bindings (already consumed via
/// `e.prevent_default()`), so the caller's `TreeKey` dispatch is not
/// reached for them. Bare `Home` (jump to the first row) is `TreeKey::Home`,
/// handled by that later dispatch, and must not be shadowed here.
///
/// The Open-folder binding's native picker cannot run headlessly — the
/// same limit `export_patch`'s save dialog has (RFC-084) — so this only
/// captures which pane was focused and dispatches the async task; what a
/// completed pick *does* is [`apply_picked_folder`], tested directly.
fn dispatch_pathbar_shortcut(
    e: &Event<KeyboardData>,
    focused_pane: Signal<FocusedPane>,
    store: Store,
    left_hist: Signal<NavHistory>,
    left_dir: Signal<PathBuf>,
    right_hist: Signal<NavHistory>,
    right_dir: Signal<PathBuf>,
) -> bool {
    if e.modifiers().contains(Modifiers::ALT) && e.key() == Key::Home {
        e.prevent_default();
        let is_left = focused_pane.read().is_left();
        apply_picked_folder(
            home_dir(),
            is_left,
            store,
            left_hist,
            left_dir,
            right_hist,
            right_dir,
        );
        return true;
    }
    // F161: Back and Forward. `navigate_to_from_history`, not `navigate_to`:
    // `navigate_to` pushes onto the history, which after `back()` would
    // truncate the forward entry (F72). `prevent_default` keeps the webview's
    // own Alt+← (Back) from also firing.
    if e.modifiers().contains(Modifiers::ALT) && matches!(e.key(), Key::ArrowLeft | Key::ArrowRight)
    {
        e.prevent_default();
        let is_left = focused_pane.read().is_left();
        let (mut hist, dir) = if is_left {
            (left_hist, left_dir)
        } else {
            (right_hist, right_dir)
        };
        let step = if e.key() == Key::ArrowLeft {
            hist.write().back()
        } else {
            hist.write().forward()
        };
        if let Some(p) = step {
            navigate_to_from_history(p, is_left, store, dir);
        }
        return true;
    }
    if e.modifiers().contains(Modifiers::CONTROL)
        && matches!(&e.key(), Key::Character(s) if s.eq_ignore_ascii_case("o"))
    {
        e.prevent_default();
        let is_left = focused_pane.read().is_left();
        spawn(async move {
            let picked = tokio::task::spawn_blocking(|| rfd::FileDialog::new().pick_folder())
                .await
                .ok()
                .flatten();
            if let Some(p) = picked {
                apply_picked_folder(
                    p, is_left, store, left_hist, left_dir, right_hist, right_dir,
                );
            }
        });
        return true;
    }
    false
}

/// Navigates whichever pane `is_left` selects to `picked` — shared by the
/// Home binding (synchronous) and the Open-folder binding's completed
/// async pick.
fn apply_picked_folder(
    picked: PathBuf,
    is_left: bool,
    store: Store,
    left_hist: Signal<NavHistory>,
    left_dir: Signal<PathBuf>,
    right_hist: Signal<NavHistory>,
    right_dir: Signal<PathBuf>,
) {
    if is_left {
        navigate_to(picked, true, store, left_hist, left_dir);
    } else {
        navigate_to(picked, false, store, right_hist, right_dir);
    }
}

/// F272 (handoff 141 stage 2): a real, scanned `DirectoryTree` over a
/// fresh fixture folder, expanded at the root, exactly as `handle_key`'s
/// own crate tests build one (`dioxus-swdir-tree-core`'s
/// `tests/keyboard.rs::expanded_tree`) — `expand_blocking` is a real,
/// synchronous scan, not a stand-in.
#[cfg(test)]
fn cold_start_fixture_tree(tag: &str) -> DirectoryTree {
    let root = std::env::temp_dir().join(format!("fsk-ui-cold-start-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.txt"), "a").unwrap();
    std::fs::write(root.join("b.txt"), "b").unwrap();
    std::fs::write(root.join("c.txt"), "c").unwrap();
    let mut tree = DirectoryTree::new(root.clone());
    tree.expand_blocking(&root).expect("root scan");
    tree
}

#[cfg(test)]
mod cold_start_tests {
    use super::*;

    /// F272 falsification: a fresh tree has nothing selected —
    /// `has_no_active_row` must say so, or `cold_start_override` would
    /// never kick in and `Down` from a cold pane stays silently inert
    /// (the bug reply 230 found).
    #[test]
    fn a_fresh_tree_has_no_active_row() {
        let tree = cold_start_fixture_tree("fresh");
        assert!(has_no_active_row(&tree));
    }

    #[test]
    fn once_a_row_is_selected_it_has_an_active_row() {
        let mut tree = cold_start_fixture_tree("selected");
        let rows = tree.visible_rows();
        let (node, _) = rows.first().unwrap();
        let path = node.path.clone();
        drop(rows);
        tree.on_selected(&path, false, SelectionMode::Replace);
        assert!(!has_no_active_row(&tree));
    }

    /// Decision 3's own wording: from a cold pane, `Down` acts like
    /// `Home`. Falsify by returning `key` unchanged in the `Down` arm:
    /// this fails, since `TreeKey` has no `PartialEq`-free way to pass
    /// silently — the assertion below requires the substitution.
    #[test]
    fn a_cold_pane_turns_down_into_home() {
        let tree = cold_start_fixture_tree("down-to-home");
        assert_eq!(cold_start_override(&tree, TreeKey::Down), TreeKey::Home);
    }

    #[test]
    fn a_cold_pane_turns_up_into_end() {
        let tree = cold_start_fixture_tree("up-to-end");
        assert_eq!(cold_start_override(&tree, TreeKey::Up), TreeKey::End);
    }

    /// F257 round 3 (review 381): the live proof found a cold pane's
    /// *first* `Down` selecting nothing at all — not stale, not off by
    /// one, nothing: `handle_key`'s own `Home` (what cold `Down` maps
    /// to) lands on `visible_rows()`'s own first entry, the tree's own
    /// root — a path this app never renders as a row — so without
    /// `skip_root_selection`'s own fix, this is exactly `rows.first()`,
    /// not the first *real* row. Runs the same chain `onkeydown` does
    /// (`cold_start_override`, `handle_key`, `skip_root_selection`,
    /// then `on_selected`) end to end, with no Dioxus signal/DOM/async
    /// layer in between.
    #[test]
    fn a_cold_panes_first_down_selects_the_first_real_row_not_the_root() {
        use dioxus_swdir_tree::keyboard::{Modifiers as CM, handle_key};
        let mut tree = cold_start_fixture_tree("first-down");
        assert!(has_no_active_row(&tree), "fixture must start cold");
        let root = tree.config().root_path.clone();
        let first_real_row = tree.visible_rows()[1].0.path.clone();

        let tk = cold_start_override(&tree, TreeKey::Down);
        assert_eq!(tk, TreeKey::Home, "cold Down must become Home");
        let ev = skip_root_selection(
            &tree,
            handle_key(
                &tree,
                tk,
                CM {
                    shift: false,
                    ctrl: false,
                },
            ),
        );
        let Some(DirectoryTreeEvent::Selected { path, is_dir, mode }) = ev else {
            panic!("a cold pane's Down must select the first real row, got {ev:?}");
        };
        assert_ne!(path, root, "must not select the tree's own invisible root");
        assert_eq!(path, first_real_row);

        tree.on_selected(&path, is_dir, mode);
        assert!(
            !has_no_active_row(&tree),
            "on_selected(the first real row) must leave the tree with an active row"
        );
    }

    /// Without `skip_root_selection`, `handle_key(Home)` on a cold tree
    /// names the root directly — the exact bug reply 230c found live.
    #[test]
    fn handle_key_home_alone_would_have_selected_the_invisible_root() {
        use dioxus_swdir_tree::keyboard::{Modifiers as CM, handle_key};
        let tree = cold_start_fixture_tree("home-alone");
        let ev = handle_key(
            &tree,
            TreeKey::Home,
            CM {
                shift: false,
                ctrl: false,
            },
        );
        assert_eq!(
            ev,
            Some(DirectoryTreeEvent::Selected {
                path: tree.config().root_path.clone(),
                is_dir: true,
                mode: SelectionMode::Replace,
            }),
            "documents the bug skip_root_selection exists to correct"
        );
    }

    /// A selection that already names a real row is untouched.
    #[test]
    fn skip_root_selection_leaves_a_real_rows_own_selection_alone() {
        let tree = cold_start_fixture_tree("real-row-untouched");
        let real_row = tree.visible_rows()[1].0.path.clone();
        let ev = Some(DirectoryTreeEvent::Selected {
            path: real_row.clone(),
            is_dir: false,
            mode: SelectionMode::Replace,
        });
        assert_eq!(skip_root_selection(&tree, ev.clone()), ev);
    }

    /// `None` (nothing to select) and non-`Selected` events pass through
    /// unchanged — this only ever rewrites a `Selected` naming the root.
    #[test]
    fn skip_root_selection_leaves_none_and_other_events_alone() {
        let tree = cold_start_fixture_tree("none-and-toggle");
        assert_eq!(skip_root_selection(&tree, None), None);
        let root = tree.config().root_path.clone();
        let toggled = Some(DirectoryTreeEvent::Toggled(root));
        assert_eq!(skip_root_selection(&tree, toggled.clone()), toggled);
    }

    /// An expanded directory with no children has no real row to fall
    /// back to — `None`, the same as `handle_key`'s own `rows.first()?`
    /// on an empty tree, not a panic or a silent re-selection of root.
    #[test]
    fn skip_root_selection_is_none_when_the_root_has_no_children() {
        let root = std::env::temp_dir().join(format!(
            "fsk-ui-explorer-tree-skip-root-empty-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut tree = DirectoryTree::new(root.clone());
        tree.expand_blocking(&root).expect("root scan");
        let selected_root = Some(DirectoryTreeEvent::Selected {
            path: root,
            is_dir: true,
            mode: SelectionMode::Replace,
        });
        assert_eq!(skip_root_selection(&tree, selected_root), None);
    }

    /// Once something is selected, `Down`/`Up` must reach
    /// `dioxus-swdir-tree-core`'s own `handle_key` unchanged — this is
    /// F272's own fix, not a general Down/Up remap.
    #[test]
    fn once_selected_down_and_up_pass_through_unchanged() {
        let mut tree = cold_start_fixture_tree("passthrough");
        let rows = tree.visible_rows();
        let (node, _) = rows.first().unwrap();
        let path = node.path.clone();
        drop(rows);
        tree.on_selected(&path, false, SelectionMode::Replace);
        assert_eq!(cold_start_override(&tree, TreeKey::Down), TreeKey::Down);
        assert_eq!(cold_start_override(&tree, TreeKey::Up), TreeKey::Up);
    }

    /// Every other key is untouched by this override, cold pane or not.
    #[test]
    fn keys_other_than_down_and_up_are_never_overridden() {
        let tree = cold_start_fixture_tree("other-keys");
        assert_eq!(cold_start_override(&tree, TreeKey::Home), TreeKey::Home);
        assert_eq!(cold_start_override(&tree, TreeKey::End), TreeKey::End);
        assert_eq!(cold_start_override(&tree, TreeKey::Enter), TreeKey::Enter);
        assert_eq!(cold_start_override(&tree, TreeKey::Left), TreeKey::Left);
        assert_eq!(cold_start_override(&tree, TreeKey::Right), TreeKey::Right);
        assert_eq!(cold_start_override(&tree, TreeKey::Space), TreeKey::Space);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::with_test_store;

    fn key_event(key: Key, modifiers: Modifiers) -> Event<KeyboardData> {
        crate::keyboard::test_support::key_event(key, modifiers)
    }

    /// F237: every navigation test below reaches `apply_navigation`, which
    /// persists settings whenever `remember_explorer_dirs` is on
    /// (`AppSettings::default()`'s value) — without a
    /// `ConfigRootOverrideGuard`, `config_file_path` now panics rather than
    /// resolving the real platform config folder. `tag` keeps each test's
    /// scratch folder distinct, since tests run on separate threads of the
    /// same process.
    fn with_configured_test_store<R>(
        tag: &str,
        f: impl FnOnce(&mut crate::state::Store) -> R,
    ) -> R {
        let config_home =
            std::env::temp_dir().join(format!("fsk-ui-explorer-tree-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&config_home).unwrap();
        let _guard = crate::state::ConfigRootOverrideGuard::set(config_home);
        with_test_store(f)
    }

    // F100 falsification 1: removing the Home binding (or hardcoding it to
    // a no-op) fails this — it asserts the *action* (the focused pane's
    // directory becomes the home directory), not merely that the key was
    // consumed.
    #[test]
    fn alt_home_navigates_the_focused_pane_to_the_home_directory() {
        with_configured_test_store("alt-home", |store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Left, ScopeId::ROOT);
            let left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/somewhere/deep"), ScopeId::ROOT);
            let right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/other"), ScopeId::ROOT);

            let e = key_event(Key::Home, Modifiers::ALT);
            let handled = dispatch_pathbar_shortcut(
                &e,
                focused_pane,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );

            assert!(
                handled,
                "Alt+Home must be recognized as this view's binding"
            );
            assert_eq!(*left_dir.read(), home_dir());
            assert_eq!(
                *right_dir.read(),
                PathBuf::from("/other"),
                "the unfocused pane must not move"
            );
        });
    }

    // F100 falsification 2 — the one that matters: with the *right* pane
    // focused, Alt+Home must navigate the right path bar, not the left
    // one. Falsify by hardcoding `is_left = true` in
    // `dispatch_pathbar_shortcut` and this fails, the same regression
    // `Alt+↑` already guards against.
    #[test]
    fn alt_home_targets_the_right_pane_when_the_right_pane_is_focused() {
        with_configured_test_store("alt-home-right", |store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Right, ScopeId::ROOT);
            let left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/left/unmoved"), ScopeId::ROOT);
            let right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/somewhere/deep"), ScopeId::ROOT);

            let e = key_event(Key::Home, Modifiers::ALT);
            dispatch_pathbar_shortcut(
                &e,
                focused_pane,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );

            assert_eq!(*right_dir.read(), home_dir());
            assert_eq!(
                *left_dir.read(),
                PathBuf::from("/left/unmoved"),
                "the unfocused left pane must not move"
            );
        });
    }

    /// F161: Alt+← goes Back and Alt+→ goes Forward in the focused pane, through
    /// the same history the ◀ ▶ buttons use, and the second step returns to the
    /// page the first one left. Falsify by calling `navigate_to` in the new
    /// branch: `navigate_to` pushes, which truncates the forward entry, so the
    /// Forward step below finds nothing and the assertion fails (F72's bug).
    #[test]
    fn alt_arrows_go_back_then_forward_in_the_focused_pane() {
        with_configured_test_store("alt-arrows", |store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Left, ScopeId::ROOT);
            let mut left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/b"), ScopeId::ROOT);
            let right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/right/unmoved"), ScopeId::ROOT);
            left_hist.write().push(PathBuf::from("/a"));
            left_hist.write().push(PathBuf::from("/b"));

            let back = key_event(Key::ArrowLeft, Modifiers::ALT);
            let handled = dispatch_pathbar_shortcut(
                &back,
                focused_pane,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );
            assert!(handled, "Alt+← must be recognized as this view's binding");
            assert_eq!(*left_dir.read(), PathBuf::from("/a"), "Alt+← is Back");

            let forward = key_event(Key::ArrowRight, Modifiers::ALT);
            dispatch_pathbar_shortcut(
                &forward,
                focused_pane,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );
            assert_eq!(
                *left_dir.read(),
                PathBuf::from("/b"),
                "Alt+→ after Back must return to the page Back left"
            );
            assert_eq!(
                *right_dir.read(),
                PathBuf::from("/right/unmoved"),
                "the unfocused pane must not move"
            );
        });
    }

    /// F161: with the right pane focused, Alt+← moves the right pane's history,
    /// not the left one. Falsify by hardcoding `is_left = true` in the new branch.
    #[test]
    fn alt_left_targets_the_right_pane_when_the_right_pane_is_focused() {
        with_configured_test_store("alt-left-right", |store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Right, ScopeId::ROOT);
            let left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/left/unmoved"), ScopeId::ROOT);
            let mut right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/y"), ScopeId::ROOT);
            right_hist.write().push(PathBuf::from("/x"));
            right_hist.write().push(PathBuf::from("/y"));

            let back = key_event(Key::ArrowLeft, Modifiers::ALT);
            dispatch_pathbar_shortcut(
                &back,
                focused_pane,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );

            assert_eq!(*right_dir.read(), PathBuf::from("/x"));
            assert_eq!(
                *left_dir.read(),
                PathBuf::from("/left/unmoved"),
                "the unfocused left pane must not move"
            );
        });
    }

    /// F169: Alt+↑ reaches the navigation for the focused pane. It also guards
    /// the `AlreadyBorrowed` abort, because it calls `dispatch_go_up` directly:
    /// on the old `if let` shape this test panics with that error (reproduced).
    /// It does not cover the real webview dispatch, which is checked in the app.
    #[test]
    fn alt_up_goes_to_the_parent_of_the_focused_pane() {
        with_configured_test_store("alt-up", |store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Left, ScopeId::ROOT);
            let left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/a/b"), ScopeId::ROOT);
            let right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/r/s"), ScopeId::ROOT);

            let e = key_event(Key::ArrowUp, Modifiers::ALT);
            let handled = dispatch_go_up(
                &e,
                focused_pane,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );

            assert!(handled, "Alt+↑ must be recognized as this view's binding");
            assert_eq!(*left_dir.read(), PathBuf::from("/a"));
        });
    }

    /// F169: the right-pane branch has the same shape and the same abort, so it
    /// is tested on its own. Falsify by calling `navigate_to` on the left pane
    /// in that branch: the right pane stays put and this fails.
    #[test]
    fn alt_up_goes_to_the_parent_of_the_right_pane_when_it_is_focused() {
        with_configured_test_store("alt-up-right", |store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Right, ScopeId::ROOT);
            let left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/l/m"), ScopeId::ROOT);
            let right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/r/s"), ScopeId::ROOT);

            let e = key_event(Key::ArrowUp, Modifiers::ALT);
            dispatch_go_up(
                &e,
                focused_pane,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );

            assert_eq!(*right_dir.read(), PathBuf::from("/r"));
            assert_eq!(
                *left_dir.read(),
                PathBuf::from("/l/m"),
                "the unfocused pane must not move"
            );
        });
    }

    #[test]
    fn ctrl_o_is_recognized_as_this_views_binding() {
        with_test_store(|store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Left, ScopeId::ROOT);
            let left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/a"), ScopeId::ROOT);
            let right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/b"), ScopeId::ROOT);

            let e = key_event(Key::Character("o".into()), Modifiers::CONTROL);
            // `spawn()` inside `dispatch_pathbar_shortcut`'s Ctrl+O branch
            // needs an active scope on the stack, which `with_test_store`'s
            // `in_runtime` alone does not push — same reason
            // `path_input_keydown`'s tests use `Runtime::in_scope` for
            // `EventHandler::new`.
            let handled = dioxus_core::Runtime::current().in_scope(ScopeId::ROOT, || {
                dispatch_pathbar_shortcut(
                    &e,
                    focused_pane,
                    *store,
                    left_hist,
                    left_dir,
                    right_hist,
                    right_dir,
                )
            });

            assert!(handled, "Ctrl+O must be recognized as this view's binding");
        });
    }

    // ── Tab between panes (handoff 141 stage 2, F257, decision 2; round 2,
    //    review 380 finding 1) ───────────────────────────────────────────

    /// Small helper so each test only states the inputs it cares about.
    #[allow(clippy::too_many_arguments)]
    fn run_tab(
        side: FocusedPane,
        shift: bool,
        on_control: Option<FocusedPane>,
        left_selected_id: Option<&str>,
        right_selected_id: Option<&str>,
        left_verify_id: Option<&str>,
        right_verify_id: Option<&str>,
    ) -> (bool, FocusedPane) {
        with_test_store(|_store| {
            let focused_pane = Signal::new_in_scope(side, ScopeId::ROOT);
            let focus_on_verify = Signal::new_in_scope(on_control, ScopeId::ROOT);
            let e = key_event(
                Key::Tab,
                if shift {
                    Modifiers::SHIFT
                } else {
                    Modifiers::empty()
                },
            );
            let handled = dioxus_core::Runtime::current().in_scope(ScopeId::ROOT, || {
                dispatch_tab_between_panes(
                    &e,
                    focused_pane,
                    focus_on_verify,
                    left_selected_id.map(String::from),
                    right_selected_id.map(String::from),
                    left_verify_id.map(String::from),
                    right_verify_id.map(String::from),
                )
            });
            (handled, *focused_pane.read())
        })
    }

    /// Decision 2's own fix: Tab leaving the left pane's stop (no control
    /// in its row) must land in the right pane, so the logical
    /// `focused_pane` follows it too - arrow keys right after a Tab must
    /// act on the pane Tab just moved real focus into. Falsify by
    /// removing the `focused_pane.set(..)` call: this fails (`focused_pane`
    /// still reads `Left`).
    #[test]
    fn tab_from_the_left_pane_moves_the_focused_pane_to_the_right() {
        let (handled, side) = run_tab(
            FocusedPane::Left,
            false,
            None,
            None,
            Some("right-row"),
            None,
            None,
        );
        assert!(handled, "Tab must be recognized as this view's binding");
        assert_eq!(side, FocusedPane::Right);
    }

    /// Review 380 finding 1: a stop whose row shows a "Verify" button (not
    /// yet reached) must be left to native Tab order, not jumped past -
    /// `focused_pane` stays on the left. Falsify by dropping the
    /// `current_verify_id.is_some()` guard: this fails (jumps to the right
    /// pane instead of letting native Tab reach the button).
    #[test]
    fn tab_from_a_stops_own_verify_button_is_left_to_native_tab_order() {
        let (handled, side) = run_tab(
            FocusedPane::Left,
            false,
            None,
            None,
            None,
            Some("left-verify"),
            None,
        );
        assert!(handled);
        assert_eq!(
            side,
            FocusedPane::Left,
            "must not jump while native Tab can still reach the control"
        );
    }

    /// Once focus is already on the control itself (the group's last
    /// element), Tab jumps to the other pane's stop, same as a stop with
    /// no control at all.
    #[test]
    fn tab_from_the_verify_control_itself_still_jumps_to_the_other_pane() {
        let (handled, side) = run_tab(
            FocusedPane::Left,
            false,
            Some(FocusedPane::Left),
            None,
            Some("right-row"),
            Some("left-verify"),
            None,
        );
        assert!(handled);
        assert_eq!(side, FocusedPane::Right);
    }

    /// Tab leaving the pane whose stop is already *last* in that direction
    /// (forward from the right pane) is reported handled but must not
    /// touch `focused_pane` or jump anywhere - the browser's own
    /// traversal exits the widget on its own.
    #[test]
    fn tab_forward_from_the_right_pane_leaves_focused_pane_unchanged() {
        let (handled, side) = run_tab(FocusedPane::Right, false, None, None, None, None, None);
        assert!(handled);
        assert_eq!(side, FocusedPane::Right);
    }

    /// Even from the right pane's own control, forward Tab still exits
    /// natively - there is no further pane to jump to.
    #[test]
    fn tab_forward_from_the_right_panes_own_verify_control_also_exits_natively() {
        let (handled, side) = run_tab(
            FocusedPane::Right,
            false,
            Some(FocusedPane::Right),
            None,
            None,
            None,
            Some("right-verify"),
        );
        assert!(handled);
        assert_eq!(side, FocusedPane::Right);
    }

    /// The reverse direction: Shift+Tab leaving the right pane's stop
    /// moves `focused_pane` back to the left.
    #[test]
    fn shift_tab_from_the_right_pane_moves_the_focused_pane_to_the_left() {
        let (handled, side) = run_tab(
            FocusedPane::Right,
            true,
            None,
            Some("left-row"),
            None,
            None,
            None,
        );
        assert!(handled);
        assert_eq!(side, FocusedPane::Left);
    }

    /// Shift+Tab from a focused control returns to its own row natively -
    /// it must not jump panes.
    #[test]
    fn shift_tab_from_a_verify_control_is_left_to_native_tab_order() {
        let (handled, side) = run_tab(
            FocusedPane::Right,
            true,
            Some(FocusedPane::Right),
            Some("left-row"),
            None,
            None,
            Some("right-verify"),
        );
        assert!(handled);
        assert_eq!(
            side,
            FocusedPane::Right,
            "must not jump while native Shift+Tab can still reach the control's own row"
        );
    }

    /// Shift+Tab leaving the pane whose stop is already *first* in that
    /// direction (the left pane) is reported handled but must not touch
    /// `focused_pane` - the browser's own traversal exits the widget on
    /// its own.
    #[test]
    fn shift_tab_from_the_left_pane_leaves_focused_pane_unchanged() {
        let (handled, side) = run_tab(FocusedPane::Left, true, None, None, None, None, None);
        assert!(handled);
        assert_eq!(side, FocusedPane::Left);
    }

    /// Being on a control always wins over being on the "first pane"
    /// exit rule - Shift+Tab from the left pane's own control is still
    /// native (back to its row), not an exit.
    #[test]
    fn shift_tab_from_the_left_panes_own_verify_control_is_still_native() {
        let (handled, side) = run_tab(
            FocusedPane::Left,
            true,
            Some(FocusedPane::Left),
            None,
            None,
            Some("left-verify"),
            None,
        );
        assert!(handled);
        assert_eq!(side, FocusedPane::Left);
    }

    #[test]
    fn a_key_other_than_tab_is_not_this_bindings_concern() {
        with_test_store(|_store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Left, ScopeId::ROOT);
            let focus_on_verify = Signal::new_in_scope(None, ScopeId::ROOT);
            let e = key_event(Key::ArrowDown, Modifiers::empty());
            let handled = dioxus_core::Runtime::current().in_scope(ScopeId::ROOT, || {
                dispatch_tab_between_panes(
                    &e,
                    focused_pane,
                    focus_on_verify,
                    None,
                    None,
                    None,
                    None,
                )
            });
            assert!(
                !handled,
                "a non-Tab key must not be claimed by this binding"
            );
        });
    }

    /// F257 round 3 (review 381): the script's own guard reads and writes
    /// the *same* target id it later checks itself against — this only
    /// catches a copy-paste/format-string slip between the three
    /// occurrences, not the race the guard exists to close (that needs a
    /// live webview; see reply 230c).
    #[test]
    fn the_focus_script_guards_itself_with_the_same_id_it_targets() {
        let script = focus_row_script("tree-row-l-abc123");
        assert_eq!(
            script.matches("tree-row-l-abc123").count(),
            3,
            "the guard assignment, the guard check, and getElementById should \
             all name the same id: {script}"
        );
    }

    /// The retry exists to cover the target row's own DOM patch not having
    /// landed yet when this first runs (reply 230b's cold-start finding) —
    /// without it, a single early `getElementById` miss would silently
    /// give up.
    #[test]
    fn the_focus_script_retries_across_animation_frames() {
        let script = focus_row_script("tree-row-r-def456");
        assert!(
            script.contains("requestAnimationFrame"),
            "a target not yet in the DOM needs more than one attempt: {script}"
        );
    }

    /// Two different targets must not collide on the same literal script,
    /// or the guard comparison would be meaningless.
    #[test]
    fn the_focus_script_differs_for_a_different_target() {
        assert_ne!(
            focus_row_script("tree-row-l-one"),
            focus_row_script("tree-row-l-two")
        );
    }

    /// Handoff 141 round 6 (F257, review 384): the id F6/Tab's jump moves
    /// focus to is the destination pane's own selected row, never the
    /// other pane's, cold or selected. Falsify by swapping which side's
    /// id this reads for `FocusedPane::Left`/`Right`: this fails.
    #[test]
    fn pane_entry_point_prefers_the_selected_row_over_the_fallback_stop() {
        let left = Some("left-row".to_string());
        let right = Some("right-row".to_string());
        assert_eq!(
            pane_entry_point_id(FocusedPane::Left, &left, &right),
            "left-row"
        );
        assert_eq!(
            pane_entry_point_id(FocusedPane::Right, &left, &right),
            "right-row"
        );
    }

    /// Cold (nothing selected on that side): falls back to the pane's own
    /// named stop, never the other pane's.
    #[test]
    fn pane_entry_point_falls_back_to_the_panes_own_stop_when_cold() {
        assert_eq!(
            pane_entry_point_id(FocusedPane::Left, &None, &None),
            "explorer-tree-fallback-left"
        );
        assert_eq!(
            pane_entry_point_id(FocusedPane::Right, &None, &None),
            "explorer-tree-fallback-right"
        );
    }

    fn run_f6(
        side: FocusedPane,
        left_selected_id: Option<&str>,
        right_selected_id: Option<&str>,
    ) -> (Option<String>, FocusedPane) {
        with_test_store(|_store| {
            let focused_pane = Signal::new_in_scope(side, ScopeId::ROOT);
            let e = key_event(Key::F6, Modifiers::empty());
            let target = dioxus_core::Runtime::current().in_scope(ScopeId::ROOT, || {
                dispatch_f6(
                    &e,
                    focused_pane,
                    left_selected_id.map(String::from),
                    right_selected_id.map(String::from),
                )
            });
            (target, *focused_pane.read())
        })
    }

    /// Review 384's own diagnosis: Tab's forward jump already set
    /// `focused_pane` to Right, so the case's `F6` flipped it back to
    /// Left while real focus stayed on the right pane's stop — focus and
    /// the active pane disagreed. Asserting the *target id*, not only
    /// `focused_pane`, is what makes this falsifiable: reverting `F6` to
    /// its old `focused_pane.set(next)`-only behavior would still flip the
    /// pane correctly here, so only checking `side` would pass by
    /// accident. Falsify by dropping `jump_focus_to_pane`'s call from
    /// `dispatch_f6` (returning `Some(String::new())` or similar instead):
    /// this fails.
    #[test]
    fn f6_from_the_left_pane_moves_focus_to_the_right_panes_stop_when_cold() {
        let (target, side) = run_f6(FocusedPane::Left, None, None);
        assert_eq!(target.as_deref(), Some("explorer-tree-fallback-right"));
        assert_eq!(side, FocusedPane::Right);
    }

    /// Same, from the right pane, cold.
    #[test]
    fn f6_from_the_right_pane_moves_focus_to_the_left_panes_stop_when_cold() {
        let (target, side) = run_f6(FocusedPane::Right, None, None);
        assert_eq!(target.as_deref(), Some("explorer-tree-fallback-left"));
        assert_eq!(side, FocusedPane::Left);
    }

    /// With a row already selected on the destination side, F6 must land
    /// on that row, not the stop - the exact id
    /// `pane_entry_point_prefers_the_selected_row_over_the_fallback_stop`
    /// already covers in isolation; this is the same thing reached through
    /// `dispatch_f6` itself.
    #[test]
    fn f6_from_the_left_pane_moves_focus_to_the_right_panes_selected_row() {
        let (target, side) = run_f6(FocusedPane::Left, None, Some("right-row"));
        assert_eq!(target.as_deref(), Some("right-row"));
        assert_eq!(side, FocusedPane::Right);
    }

    /// Same, from the right pane, landing on the left pane's own selected
    /// row.
    #[test]
    fn f6_from_the_right_pane_moves_focus_to_the_left_panes_selected_row() {
        let (target, side) = run_f6(FocusedPane::Right, Some("left-row"), None);
        assert_eq!(target.as_deref(), Some("left-row"));
        assert_eq!(side, FocusedPane::Left);
    }

    /// A key other than F6 is not this binding's concern.
    #[test]
    fn a_key_other_than_f6_is_not_this_bindings_concern() {
        let (target, side) = with_test_store(|_store| {
            let focused_pane = Signal::new_in_scope(FocusedPane::Left, ScopeId::ROOT);
            let e = key_event(Key::ArrowDown, Modifiers::empty());
            let target = dioxus_core::Runtime::current()
                .in_scope(ScopeId::ROOT, || dispatch_f6(&e, focused_pane, None, None));
            (target, *focused_pane.read())
        });
        assert_eq!(
            target, None,
            "a non-F6 key must not be claimed by this binding"
        );
        assert_eq!(
            side,
            FocusedPane::Left,
            "and must not move the focused pane"
        );
    }

    // F100 falsification 1/2 for Open-folder, on the half that can run
    // without a real display: `apply_picked_folder` is what a completed
    // pick calls — the native `rfd` dialog itself cannot run headlessly
    // (same limit `export_patch`'s save dialog has, RFC-084), so this
    // assumes a folder was already picked and asserts the action targets
    // the focused pane, exactly as `alt_home_targets_the_right_pane_*`
    // does for Home.
    #[test]
    fn apply_picked_folder_targets_the_focused_pane() {
        with_configured_test_store("apply-picked-folder", |store| {
            let left_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let left_dir = Signal::new_in_scope(PathBuf::from("/left/unmoved"), ScopeId::ROOT);
            let right_hist = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let right_dir = Signal::new_in_scope(PathBuf::from("/right/unmoved"), ScopeId::ROOT);

            apply_picked_folder(
                PathBuf::from("/picked"),
                false,
                *store,
                left_hist,
                left_dir,
                right_hist,
                right_dir,
            );

            assert_eq!(*right_dir.read(), PathBuf::from("/picked"));
            assert_eq!(*left_dir.read(), PathBuf::from("/left/unmoved"));
        });
    }

    /// F274 (handoff 145 round 5, review 389): a folder toggle must never
    /// clear `digest_map` - the real regression this guards is a tier-2
    /// file Verify result (`start_tier2_file_verify` writes the same
    /// `DigestKey::Common` map the automatic pass does) silently reverting
    /// when the user expands an unrelated folder. Mounts the real
    /// `ExplorerTree` component - not a copy of its `on_toggle` closures -
    /// and fires a real click on the *one* directory row's own disclosure
    /// triangle (`later/`, left-only so there is exactly one "Expand
    /// folder" button to find, by its `aria-label`, not by DOM position),
    /// leaving `top.txt` untouched throughout. `top.txt`'s own `digest_map`
    /// entry stands in for a Verify result.
    ///
    /// Falsified by reinstating either `digest_map.write().clear();` above:
    /// confirmed to fail (`top.txt`'s entry is gone after the click);
    /// restored.
    #[test]
    fn toggling_an_unrelated_folder_leaves_digest_map_untouched() {
        use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
        use dioxus_swdir_tree::{ThreadExecutor, use_scan_driver};
        use forskscope_ui_logic::explore::align::compute_aligned_rows;
        use std::any::Any;
        use std::rc::Rc;
        use std::sync::Arc;

        set_event_converter(Box::new(SerializedHtmlEventConverter));

        let base = std::env::temp_dir().join(format!("fsk-ui-tree-f274-{}", std::process::id()));
        let left_root = base.join("left");
        let right_root = base.join("right");
        std::fs::create_dir_all(left_root.join("later")).unwrap();
        std::fs::create_dir_all(&right_root).unwrap();
        std::fs::write(left_root.join("top.txt"), "left top").unwrap();
        std::fs::write(right_root.join("top.txt"), "right top").unwrap();
        std::fs::write(left_root.join("later/child.txt"), "child").unwrap();

        let mut tree_l_state = DirectoryTree::new(left_root.clone());
        tree_l_state.expand_blocking(&left_root);
        let mut tree_r_state = DirectoryTree::new(right_root.clone());
        tree_r_state.expand_blocking(&right_root);

        let left_flat: Vec<forskscope_ui_logic::FlatRow> = tree_l_state
            .visible_rows()
            .into_iter()
            .filter(|(n, _)| n.path != left_root)
            .map(|(n, d)| (n.path.clone(), n.is_dir, n.is_expanded, n.is_selected, d))
            .collect();
        let right_flat: Vec<forskscope_ui_logic::FlatRow> = tree_r_state
            .visible_rows()
            .into_iter()
            .filter(|(n, _)| n.path != right_root)
            .map(|(n, d)| (n.path.clone(), n.is_dir, n.is_expanded, n.is_selected, d))
            .collect();
        let rows = compute_aligned_rows(&left_flat, &right_flat, &left_root, &right_root);
        assert_eq!(
            rows.len(),
            2,
            "expected exactly top.txt and later as top-level rows, got {rows:?}"
        );

        // `Signal::new_in_scope` needs an active Dioxus runtime - rather
        // than one built ahead of time (which would belong to a
        // different runtime than the one `Harness` itself renders
        // under), every signal is created inside `Harness`'s own first
        // render via `use_hook`, the same shape `with_test_store`'s own
        // `root()` uses to capture state out through a thread-local.
        use std::cell::RefCell;
        thread_local! {
            static CAPTURED_DIGEST_MAP: RefCell<Option<Signal<HashMap<DigestKey, EqualityEvidence>>>> =
                const { RefCell::new(None) };
        }

        #[derive(Clone, PartialEq, Props)]
        struct HarnessProps {
            rows: Vec<crate::ui::view::explorer::AlignedRow>,
            tree_l_init: DirectoryTree,
            tree_r_init: DirectoryTree,
            left_dir_init: PathBuf,
            right_dir_init: PathBuf,
        }

        #[allow(non_snake_case)]
        fn Harness(props: HarnessProps) -> Element {
            use_context_provider(|| {
                crate::state::Store::new(
                    crate::state::AppSettings::default(),
                    Default::default(),
                    false,
                )
            });
            let tree_l =
                use_hook(|| Signal::new_in_scope(props.tree_l_init.clone(), ScopeId::ROOT));
            let tree_r =
                use_hook(|| Signal::new_in_scope(props.tree_r_init.clone(), ScopeId::ROOT));
            let left_dir =
                use_hook(|| Signal::new_in_scope(props.left_dir_init.clone(), ScopeId::ROOT));
            let right_dir =
                use_hook(|| Signal::new_in_scope(props.right_dir_init.clone(), ScopeId::ROOT));
            let left_hist = use_hook(|| Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT));
            let right_hist =
                use_hook(|| Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT));
            let left_pick: Signal<Option<PickKind>> =
                use_hook(|| Signal::new_in_scope(None, ScopeId::ROOT));
            let right_pick: Signal<Option<PickKind>> =
                use_hook(|| Signal::new_in_scope(None, ScopeId::ROOT));
            let focused_pane = use_hook(|| Signal::new_in_scope(FocusedPane::Left, ScopeId::ROOT));
            let digest_map = use_hook(|| {
                let mut m = Signal::new_in_scope(HashMap::new(), ScopeId::ROOT);
                m.write().insert(
                    DigestKey::Common(PathBuf::from("top.txt")),
                    EqualityEvidence::DigestEqual,
                );
                CAPTURED_DIGEST_MAP.with(|c| *c.borrow_mut() = Some(m));
                m
            });
            let tier1_map: Signal<Tier1Map> =
                use_hook(|| Signal::new_in_scope(Tier1Map::new(), ScopeId::ROOT));
            let binary_cache = use_hook(|| Signal::new_in_scope(HashMap::new(), ScopeId::ROOT));
            let tier1_epoch = use_hook(|| Signal::new_in_scope(DigestEpoch::new(1), ScopeId::ROOT));
            let tier1_announcement =
                use_hook(|| Signal::new_in_scope(String::new(), ScopeId::ROOT));
            let scans_l = use_scan_driver(tree_l, Arc::new(ThreadExecutor));
            let scans_r = use_scan_driver(tree_r, Arc::new(ThreadExecutor));
            rsx! {
                ExplorerTree {
                    lang: crate::state::Lang::En,
                    rows: props.rows.clone(),
                    tree_l, tree_r,
                    scans_l, scans_r,
                    left_dir, right_dir,
                    left_hist, right_hist,
                    left_pick, right_pick,
                    focused_pane,
                    digest_map, tier1_map,
                    binary_cache, binary_enabled: true,
                    tier1_epoch, tier1_announcement,
                    rules: forskscope_compare::IgnoreRules::default(),
                }
            }
        }

        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                rows,
                tree_l_init: tree_l_state,
                tree_r_init: tree_r_state,
                left_dir_init: left_root.clone(),
                right_dir_init: right_root.clone(),
            },
        );
        let first = dom.rebuild_to_vec();
        let digest_map = CAPTURED_DIGEST_MAP
            .with(|c| c.borrow_mut().take())
            .expect("Harness must run synchronously during rebuild_to_vec()");

        // Cross-reference by `aria-label`, not DOM position (position
        // among click listeners would silently break the moment the
        // row/button count here changes) - `later/`'s disclosure
        // triangle is the only element in this fixture carrying
        // "Expand folder".
        let toggle_id = {
            let labelled: Vec<dioxus_core::ElementId> = first
                .edits
                .iter()
                .filter_map(|m| match m {
                    dioxus_core::Mutation::SetAttribute {
                        name: "aria-label",
                        value: dioxus_core::AttributeValue::Text(s),
                        id,
                        ..
                    } if s == "Expand folder" => Some(*id),
                    _ => None,
                })
                .collect();
            assert_eq!(
                labelled.len(),
                1,
                "expected exactly one \"Expand folder\" button, got {labelled:?}"
            );
            let click_ids: std::collections::HashSet<dioxus_core::ElementId> = first
                .edits
                .iter()
                .filter_map(|m| match m {
                    dioxus_core::Mutation::NewEventListener { name, id } if name == "click" => {
                        Some(*id)
                    }
                    _ => None,
                })
                .collect();
            assert!(
                click_ids.contains(&labelled[0]),
                "the \"Expand folder\" button must itself register the click \
                 listener (same element id)"
            );
            labelled[0]
        };

        let event = Event::new(
            Rc::new(PlatformEventData::new(Box::new(
                SerializedMouseData::default(),
            ))) as Rc<dyn Any>,
            true,
        );
        dom.runtime().handle_event("click", event, toggle_id);
        let _ = dom.render_immediate_to_vec();

        dom.in_runtime(|| {
            assert_eq!(
                digest_map
                    .read()
                    .get(&DigestKey::Common(PathBuf::from("top.txt"))),
                Some(&EqualityEvidence::DigestEqual),
                "top.txt's own digest_map entry (standing in for a tier-2 Verify \
                 result) must survive toggling the unrelated later/ folder"
            );
        });

        let _ = std::fs::remove_dir_all(&base);
    }
}
