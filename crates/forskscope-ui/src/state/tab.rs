//! Comparison tab model: `CompareTab`, `TabState`, and tab-level mutations.

use std::path::PathBuf;

use dioxus::prelude::*;
use forskscope_compare::diff::{DiffDocument, HunkId};
use forskscope_compare::document::LoadedDocument;
use forskscope_compare::{DiffOptions, compute_diff};
use forskscope_edit::MergeSession;
use forskscope_edit::compare_prep::{
    SaveCapability, SaveTargetSnapshot, save_capability, save_target_from_loaded,
};
use forskscope_ui_logic::{CompareTabId, LoadGeneration};

use crate::state::save_session;
use crate::state::settings::Lang;

/// Lifecycle state of a comparison tab (RFC-065).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TabState {
    /// Background load is in progress. Tab shows a spinner.
    Loading,
    /// Load and diff complete. Tab shows the diff view.
    Ready,
    /// Load or diff failed. Tab shows a recoverable error message.
    ///
    /// Review 238 §1.3: kept structured (`crate::i18n::TranslatableMessage`,
    /// not a pre-rendered `String`) so a placeholder carrying user data (a
    /// file name, a path) reaches its own `<bdi>` when the error tab
    /// finally renders it, instead of being spliced into one opaque
    /// string the moment the error is built.
    Error(crate::i18n::TranslatableMessage),
}

/// How a tab was launched, and — for Git mergetool mode — the distinct
/// output path a save writes to (RFC-077). Carrying `merged` here (rather
/// than a separate field on `CompareTab`) means `launch_mode` alone is
/// enough to reconstruct the tab's `SaveDestination` on reload.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CompareLaunchMode {
    /// Two-argument CLI / `git difftool`: save target is the right input.
    Normal,
    /// Three-argument CLI / `git mergetool`: `left_path`/`right_path` are
    /// the compared local/remote inputs; save writes to `merged`, a
    /// genuinely distinct path never aliased to either compared input.
    MergeTool { merged: PathBuf },
}

#[derive(Clone)]
pub struct CompareTab {
    /// Process-local identity; never persisted or derived from vector position.
    pub id: CompareTabId,
    /// Identity of the current file-I/O load attempt for this tab.
    pub load_generation: LoadGeneration,
    pub title: String,
    pub left_path: Option<PathBuf>,
    pub right_path: Option<PathBuf>,
    /// Lifecycle state — `Loading` until background task completes (RFC-065).
    pub state: TabState,
    pub left_doc: LoadedDocument,
    pub right_doc: LoadedDocument,
    pub diff: DiffDocument,
    pub merge: MergeSession,
    pub diff_options: DiffOptions,
    /// Derived from `save_capability.is_saveable()` — kept as its own field
    /// since most call sites only need this yes/no answer (F88/RFC-082 §D3).
    pub can_save: bool,
    /// One source of truth for whether, and how, a save is possible
    /// (F88/RFC-082 §D3) — `can_save` above is this collapsed to a bool for
    /// the many call sites that only need that; `build_request` reads this
    /// field directly to decide whether a save must be blocked and
    /// explained instead of attempted.
    pub save_capability: SaveCapability,
    /// What the spreadsheet parser doubted about this comparison (F131): every
    /// `Warning`-level diagnostic, grouped. Empty for anything but `.xlsx`. Kept
    /// on the tab, not in the diff, because the diff is recomputed when options
    /// change and these belong to the load.
    pub spreadsheet_warnings: Vec<forskscope_compare::xlsx::SpreadsheetWarning>,
    pub char_mode: bool,
    pub word_wrap: bool,
    /// RFC-103 §1 (F245): the focused change's own hunk id, not an index
    /// into any list — an index changes meaning the moment a change
    /// before it is applied (the highlight/counter/Next/Previous side
    /// counts every change; `apply_focused_hunk` used to count only
    /// *pending* ones, with the same index into both — so Enter could
    /// apply a different change from the one highlighted). A hunk keeps
    /// its id across apply/undo/redo; an index does not. `None` for no
    /// changes, or before one has ever been focused.
    pub focused_hunk: Option<HunkId>,
    /// Where a save on this tab will go, and under what precondition
    /// (RFC-077). `None` while `state == TabState::Loading` — the same
    /// prepared-comparison commit that installs `left_doc`/`right_doc`/
    /// `diff`/`merge` installs this too, so a tab is never left with some
    /// pieces from an old load and others from a new one.
    pub save_target: Option<SaveTargetSnapshot>,
    /// How this tab was launched (RFC-077). Set once at tab creation and
    /// never mutated afterward — reload derives its `CompareRequest` from
    /// this rather than re-deciding launch mode.
    pub launch_mode: CompareLaunchMode,
}

impl CompareTab {
    pub fn right_label(&self) -> String {
        self.right_doc
            .text
            .as_ref()
            .map(|t| t.encoding.label.clone())
            .unwrap_or_else(|| "—".into())
    }
}

/// RFC-103 §1: "a new comparison or a reload focuses the first change" —
/// the one definition every reset to the start uses, read off the tab's
/// own current `merge` (so it reflects whichever diff is live right now,
/// never a stale list). `None` when there are no changes at all.
pub fn first_change_id(tab: &CompareTab) -> Option<HunkId> {
    tab.merge
        .hunks()
        .iter()
        .find(|h| h.kind.is_change())
        .map(|h| h.hunk_id)
}

pub fn recompute_diff(tab: &mut CompareTab) {
    let diff = compute_diff(
        tab.left_doc.diff_text(),
        tab.right_doc.diff_text(),
        tab.diff_options,
    );
    tab.merge = MergeSession::from_diff(&diff);
    tab.diff = diff;
    tab.focused_hunk = first_change_id(tab);
    tab.char_mode = false;
}

pub fn swap_sides(store: &mut crate::state::Store, index: usize) {
    {
        let mut tabs = store.tabs.write();
        let Some(tab) = tabs.get_mut(index) else {
            return;
        };
        std::mem::swap(&mut tab.left_doc, &mut tab.right_doc);
        std::mem::swap(&mut tab.left_path, &mut tab.right_path);
        recompute_diff(tab);
        // save_target must be refreshed before recomputing save_capability
        // — the capability's third input is the *current* target state.
        refresh_save_target(tab);
        refresh_save_capability(tab);
    }
    // F61: swap_sides changes left_path/right_path, which is exactly what
    // session persistence needs to reflect - see open_compare_request's
    // save_session call for why this is now explicit rather than reactive.
    save_session(store);
}

/// F85/RFC-082 §D2: `save_target` is a function of `save_destination`
/// (`launch_mode`), re-derived exactly when the inputs it derives from
/// change — never left stale after a mutation of the compared panes.
///
/// `Normal` mode's destination *is* the right input, already loaded — the
/// same `save_target_from_loaded` call `load_and_diff` uses, re-run here
/// against the (now swapped) `right_path`/`right_doc`, no extra I/O.
///
/// `MergeTool` mode's destination is `$MERGED`, independent of both panes —
/// deliberately a no-op here, not "re-derive unconditionally" (§3a): calling
/// `inspect_save_target($MERGED)` on every swap would refresh its
/// `MustMatch` fingerprint against a file this tab has not re-read, so an
/// external change to `$MERGED` between load and swap would be silently
/// adopted as expected — destroying the external-modification detection
/// mergetool mode exists to provide for that file.
fn refresh_save_target(tab: &mut CompareTab) {
    if let CompareLaunchMode::Normal = tab.launch_mode {
        let right_path = tab.right_path.clone().unwrap_or_default();
        tab.save_target = Some(save_target_from_loaded(&right_path, &tab.right_doc));
    }
}

/// F88/RFC-082 §D3: recomputes `save_capability` (and the `can_save` bool
/// derived from it) from the tab's *current* `left_doc`/`right_doc`/
/// `save_target` — the same composed function `load_and_diff` uses, so a
/// mutation of the compared panes never leaves either field stale. A no-op
/// if `save_target` is `None` (not expected for a `Ready` tab, the only
/// state this is ever called from, but left both fields exactly as they
/// were rather than guessing at a value if it somehow were).
fn refresh_save_capability(tab: &mut CompareTab) {
    let Some(save_target) = tab.save_target.clone() else {
        return;
    };
    tab.save_capability = save_capability(
        &tab.left_doc.kind,
        &tab.right_doc.kind,
        tab.left_doc.editability(),
        tab.right_doc.editability(),
        tab.left_doc.had_decode_errors(),
        tab.right_doc.had_decode_errors(),
        &save_target.state,
    );
    tab.can_save = tab.save_capability.is_saveable();
}

/// The F85/RFC-082 §D2 invariant in `Normal` launch mode: `save_target`
/// equals what `save_target_from_loaded` derives from the tab's *current*
/// `right_path`/`right_doc` — the exact formula both `refresh_save_target`
/// (above) and the load path (`compare::load_and_diff`) use. Shared by the
/// swap test (`tab::tests`) and the load/reload test (`compare::tests`), so
/// a regression in either path is caught by the same assertion, per the
/// handoff's "write the test against the invariant, not against
/// `swap_sides`" (§3b).
#[cfg(test)]
pub(crate) fn assert_save_target_matches_right_input(tab: &CompareTab) {
    let right_path = tab.right_path.clone().unwrap_or_default();
    let expected = save_target_from_loaded(&right_path, &tab.right_doc);
    assert_eq!(
        tab.save_target.as_ref(),
        Some(&expected),
        "save_target must equal save_target_from_loaded(right_path, right_doc) \
         in Normal launch mode"
    );
}

/// Installs `next` and recomputes the diff immediately, discarding any
/// applied merge work and undo/redo history without asking. Used when a tab
/// isn't dirty, and by `ConfirmDiffOptionChangeModal`'s confirm button after
/// the user has already been warned (F40) — never call this from anywhere
/// that hasn't already checked `is_dirty()` or gotten explicit confirmation.
pub fn set_diff_options(store: &mut crate::state::Store, index: usize, next: DiffOptions) {
    let mut tabs = store.tabs.write();
    if let Some(tab) = tabs.get_mut(index) {
        tab.diff_options = next;
        recompute_diff(tab);
    }
}

/// Changes a tab's diff options, guarding against silently discarding
/// applied merge work and the undo/redo stack (F40): `set_diff_options`
/// rebuilds `MergeSession` from scratch, so a dirty tab would otherwise
/// need to defer to `Modal::ConfirmDiffOptionChange` instead of applying
/// `next` immediately — the same class of hazard `swap_sides`'s
/// `ConfirmSwap` guard already covers for side-swapping. `next` is
/// computed by the caller (at click time, from the tab's current
/// `diff_options`) so this function stays agnostic to which control was
/// used.
///
/// RFC-086 (amending RFC-015 §8 rule 4): hunk identity is now stable
/// across a recompute of the *same* document — `hunk_id` no longer
/// depends on a process-global counter, only on each hunk's own position,
/// kind, and ranges. So before deciding whether to prompt at all, this
/// speculatively recomputes with `next` and checks whether every hunk the
/// tab's session currently tracks still exists by id in the result
/// (`MergeSession::is_compatible_with`). When it does — the option change
/// did not move any hunk boundary — the new diff is installed and the
/// existing session (applied hunks, undo/redo stacks) is left untouched
/// entirely: no prompt, nothing lost, regardless of whether the tab was
/// dirty. Only when a hunk boundary actually moved does this fall back to
/// the original guard: prompt if dirty, apply immediately (discarding,
/// since there was nothing to lose) if clean.
///
/// What this still does not do, per RFC-086 §5's explicit rejection:
/// rebase the undo/redo log onto hunks that do not match by id. A
/// structural change always discards rather than guessing which new hunk
/// a stored transaction was meant for — the amended rule 4 only promises
/// preservation when the hunks are unchanged, not survival across an edit.
pub fn change_diff_options(store: &mut crate::state::Store, index: usize, next: DiffOptions) {
    let candidate_state = {
        let tabs = store.tabs.read();
        tabs.get(index).map(|tab| {
            let candidate = compute_diff(tab.left_doc.diff_text(), tab.right_doc.diff_text(), next);
            let compatible = tab.merge.is_compatible_with(&candidate);
            (candidate, compatible, tab.merge.is_dirty())
        })
    };
    let Some((candidate, compatible, dirty)) = candidate_state else {
        return;
    };

    if compatible {
        let mut tabs = store.tabs.write();
        if let Some(tab) = tabs.get_mut(index) {
            tab.diff_options = next;
            tab.diff = candidate;
        }
    } else if dirty {
        store
            .modal
            .set(crate::state::Modal::ConfirmDiffOptionChange(index, next));
    } else {
        set_diff_options(store, index, next);
    }
}

/// Re-decodes the right side's already-loaded bytes with an explicit,
/// user-chosen encoding label (RFC-083 §3) — no re-read: `right_doc.raw_bytes`
/// is exactly what was decoded at load time, kept in memory for this. A
/// no-op if the right side isn't `Text` (e.g. Binary/Missing/ExcelXlsx have
/// no meaningful "wrong encoding" to correct) or has no `text` at all.
///
/// The chosen label replaces whatever `chardetng` guessed; BOM presence is
/// reset to `Absent` rather than carried forward — a BOM is an assertion
/// about a *specific* encoding (a UTF-16LE BOM implies UTF-16LE content),
/// and keeping a stale one after overriding to an unrelated encoding would
/// prepend bytes that no longer describe what follows them. `save_target`
/// is re-derived from the tab's current `right_doc` afterward — the same
/// `save_target_from_loaded` call `load_and_diff` and `swap_sides` use — so
/// the save label follows the choice (F87's Save-as-UTF-8 established the
/// same relationship); `save_capability` follows for the same reason
/// `swap_sides` refreshes it: `had_decode_errors`/`encoding_label` are two
/// of its own inputs, and a mutation of the compared panes must never leave
/// it stale.
pub fn set_encoding(store: &mut crate::state::Store, index: usize, label: String) {
    let mut tabs = store.tabs.write();
    let Some(tab) = tabs.get_mut(index) else {
        return;
    };
    if !matches!(tab.right_doc.kind, forskscope_compare::FileKind::Text) {
        return;
    }
    let Some(text) = tab.right_doc.text.as_mut() else {
        return;
    };
    let (content, encoding, had_errors) =
        forskscope_compare::encoding::decode_with_label(&text.raw_bytes, &label);
    text.content = content;
    text.newline_style = forskscope_compare::encoding::detect_newline_style(&text.content);
    text.encoding = encoding;
    text.had_decode_errors = had_errors;
    text.bom = forskscope_compare::BomPresence::Absent;
    recompute_diff(tab);
    refresh_save_target(tab);
    refresh_save_capability(tab);
}

/// Changes the right side's encoding, guarding against silently discarding
/// applied merge work and the undo/redo stack (F40) — the same hazard
/// `change_diff_options` guards, since `set_encoding` also calls
/// `recompute_diff`. `next_label` is the value read from the toolbar's
/// `<select>` at click time.
pub fn change_encoding(store: &mut crate::state::Store, index: usize, next_label: String) {
    let dirty = store
        .tabs
        .read()
        .get(index)
        .map(|t| t.merge.is_dirty())
        .unwrap_or(false);
    if dirty {
        store.modal.set(crate::state::Modal::ConfirmEncodingChange(
            index, next_label,
        ));
    } else {
        set_encoding(store, index, next_label);
    }
}

/// Derive a human-readable tab title from the two file paths.
pub(crate) fn tab_title(l: &std::path::Path, r: &std::path::Path, lang: Lang) -> String {
    use crate::i18n::t;
    let ln = l.file_name().map(|n| n.to_string_lossy().into_owned());
    let rn = r.file_name().map(|n| n.to_string_lossy().into_owned());
    match (ln, rn) {
        (Some(a), Some(b)) if a == b => a,
        (Some(a), Some(b)) => format!("{a} ↔ {b}"),
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => t(lang, "comparison"),
    }
}

#[cfg(test)]
mod tests;
