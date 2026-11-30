//! Diff/merge workspace: coordination, snapshot, and loading/error states.
//! Hunk rendering lives in [`crate::ui::view::hunk`].
//! Toolbar lives in [`diff::toolbar`].

pub mod toolbar;

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::i18n::t;
use crate::state::Store;
use crate::ui::component::notice::{Notice, NoticeKind};
use crate::ui::view::diff_actions::trunc;
pub use crate::ui::view::diff_actions::{
    SaveAsPrecheck, apply_focused_hunk, confirm_overwrite, move_focus, precheck_save_as_target,
    save_as, save_tab,
};
use crate::ui::view::hunk::{HunkBlock, HunkCol};
use crate::ui::view::search::{SearchBar, SearchCtx, scroll_to_focused};
use forskscope_ui_logic::MatchIndex;
use toolbar::Toolbar;

type HunkSearchRows<'a> = Vec<(u64, Vec<(Option<&'a str>, Option<&'a str>)>)>;

// ── Workspace component ───────────────────────────────────────────────────────

#[component]
pub fn DiffWorkspace(index: usize) -> Element {
    let store = use_context::<Store>();
    let lang = store.lang();
    let font_size = store.settings.read().diff_font_size;
    let font_family = store.settings.read().diff_font_family.css_value();
    let context_lines = store.settings.read().context_lines;
    // RFC-103 §3: bumped on every scroll of `.diff-scroll`; a read 100ms
    // later only refreshes `store.on_screen_changes` if nothing bumped
    // it again in the meantime — "recomputed ~100ms after the last
    // scroll event, not on every scroll event."
    let mut scroll_generation = use_signal(|| 0u64);

    // Loading / Error states (RFC-065).
    // Important: extract state and title *then drop the guard* before returning.
    // Holding the read guard across the return boundary prevents Dioxus from
    // registering this component as a subscriber, so the signal write from the
    // background task never triggers a re-render.
    {
        let (state, title) = {
            let tabs = store.tabs.read();
            let state = tabs.get(index).map(|t| t.state.clone());
            let title = tabs.get(index).map(|t| t.title.clone()).unwrap_or_default();
            (state, title)
        };
        match state {
            None => return rsx! { Notice { kind: NoticeKind::Info, {t(lang, "no-comparison")} } },
            Some(crate::state::TabState::Loading) => {
                return rsx! {
                    div { class: "diff-loading",
                        span { class: "diff-loading-spinner", "⟳" }
                        span { {t(lang, "loading")} " " {title} "…" }
                    }
                };
            }
            Some(crate::state::TabState::Error(msg)) => {
                return rsx! { TabError { lang, msg } };
            }
            Some(crate::state::TabState::Ready) => {}
        }
    }

    let snap = {
        let tabs = store.tabs.read();
        match tabs.get(index) {
            Some(tab) => TabSnapshot::from_tab(
                tab,
                font_size,
                font_family,
                context_lines,
                lang,
                &store.on_screen_changes.read(),
            ),
            None => return rsx! { Notice { kind: NoticeKind::Info, {t(lang, "no-comparison")} } },
        }
    };

    let mut search_ctx: Signal<SearchCtx> =
        use_context_provider(|| Signal::new(SearchCtx::default()));
    let mut expanded: Signal<HashSet<u64>> = use_signal(HashSet::new);

    // Rebuild match index on query change; auto-expand hunks containing matches.
    {
        let query = search_ctx.read().query.clone();
        let active = search_ctx.read().active;
        if active && !query.is_empty() {
            let hunk_rows: HunkSearchRows<'_> = snap
                .hunks
                .iter()
                .map(|h| {
                    let rows = h
                        .rows
                        .iter()
                        .map(|r| {
                            (
                                r.left.as_ref().map(|l| l.content.as_str()),
                                r.right.as_ref().map(|r| r.content.as_str()),
                            )
                        })
                        .collect();
                    (h.hunk_id, rows)
                })
                .collect();
            let new_index = MatchIndex::build(
                hunk_rows.iter().map(|(id, rows)| (*id, rows.as_slice())),
                &query,
            );
            for id in new_index.matching_hunk_ids() {
                expanded.write().insert(id);
            }
            let prev_len = search_ctx.read().index.len();
            if new_index.len() != prev_len || search_ctx.read().index.focused_number() == Some(1) {
                let ctx_snap = search_ctx.read();
                scroll_to_focused(&ctx_snap);
                drop(ctx_snap);
            }
            search_ctx.write().index = new_index;
        } else if !active {
            search_ctx.write().index = MatchIndex::default();
        }
    }

    let wrap_class = if snap.word_wrap {
        "diff-scroll wrap"
    } else {
        "diff-scroll"
    };

    rsx! {
        div {
            class: "diff-wrap",
            role: "region",
            aria_label: t(lang, "file-comparison"),
            DiffHeader { index }
            Toolbar { index, snap: snap.clone(), lang }
            SearchBar {}
            for w in snap.warnings.iter() {
                Notice { kind: NoticeKind::Warning, "⚠ {w}" }
            }
            if !snap.can_save {
                Notice { kind: NoticeKind::Info, {snap.readonly_notice.clone()} }
            }
            if snap.identical {
                Notice { kind: NoticeKind::Ok, {t(lang, "files-are-identical")} }
            }
            div { class: "diff-pane-labels", aria_hidden: "true",
                span { class: "pane-label-left", id: "pane-label-left-{index}", {t(lang, "left-old")} }
                span { class: "pane-label-act" }
                span { class: "pane-label-right", id: "pane-label-right-{index}", {t(lang, "right-new")} }
            }
            div {
                class: "{wrap_class}",
                style: "--diff-fs:{snap.font_size}px; --diff-ff:{snap.font_family};",
                // RFC-103 §3: the initial read, before any scroll happens
                // at all, so Next/Previous and the toolbar's own
                // availability already account for what's on screen from
                // the moment this diff first renders.
                onmounted: move |_| {
                    spawn(refresh_on_screen_geometry(store, index));
                },
                // RFC-103 §3: debounced via `scroll_generation` — only the
                // read that's still current ~100ms after its own scroll
                // event actually refreshes `on_screen_changes`, per the
                // RFC's own "not on every scroll event."
                onscroll: move |_| {
                    let my_generation = {
                        let mut g = scroll_generation.write();
                        *g += 1;
                        *g
                    };
                    spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        if *scroll_generation.peek() != my_generation {
                            return;
                        }
                        refresh_on_screen_geometry(store, index).await;
                    });
                },
                // .diff-columns: inner grid that places the three parallel columns.
                // .diff-scroll owns vertical scrolling; .diff-columns sets column widths;
                // left and right columns each own their own horizontal scroll, kept
                // in sync by install_hscroll_sync (mirrors scrollLeft between panes).
                div {
                    class: "diff-columns",
                    onmounted: move |_| { install_hscroll_sync(index); },
                    // Review 203 §2 (F217): below 720px, `.diff-columns` stacks
                    // the three columns vertically and the external, side-by-
                    // side `.diff-pane-labels` header stops making sense (both
                    // labels end up stacked *above* both columns, so the label
                    // directly over the left column's own lines reads "Right /
                    // New" - wrong). `.pane-label-inline` (hidden at every
                    // width but this one, 90-responsive.css) lives inside each
                    // column's own wrapper instead, so it is the stacked
                    // layout's own per-column label - sticky there, so it
                    // stays above that column's lines while they scroll -
                    // and never participates in the wide layout at all, which
                    // keeps the external `.diff-pane-labels` row exactly as it
                    // was there (confirmed: review 203's own regression check,
                    // pixel-exact at 100% in 1000x700).
                    div { class: "diff-col-left-wrap",
                    span { class: "pane-label-inline", id: "pane-label-left-inline-{index}", aria_hidden: "true", {t(lang, "left-old")} }
                    div {
                        class: "diff-col-left", id: "diff-col-left-{index}",
                        // Review 220 §4 (F217): the two candidate labels for
                        // this column - the side-by-side header
                        // (`pane-label-left-{index}`) and the stacked
                        // layout's own per-column label
                        // (`pane-label-left-inline-{index}`) - exactly one
                        // of which CSS shows at any given width
                        // (90-responsive.css's own `display: none` pair).
                        // `aria-labelledby` would need to name just one
                        // (both reference the same text regardless of
                        // visibility, so naming both reads as "Left / Old
                        // Left / Old" - duplicated, not a real screen-
                        // reader improvement) and isn't the thing the
                        // probe's own geometry check needs anyway: it has
                        // to examine whichever label is *visible right
                        // now*, which differs by layout. A data attribute,
                        // not `aria-labelledby`, for that reason -
                        // `layout_probe.rs`'s own label_placement check
                        // reads it, picks whichever referenced id has a
                        // non-zero box, and checks that one's position.
                        "data-layout-labels": "pane-label-left-{index} pane-label-left-inline-{index}",
                    div { class: "diff-col-table",
                    for hunk in snap.hunks.iter() {
                        HunkBlock {
                            index, hunk: hunk.clone(), col: HunkCol::Left,
                            char_mode: snap.char_mode, context_lines: snap.context_lines,
                            focused: snap.focused_id == Some(hunk.hunk_id),
                            can_save: snap.can_save,
                            is_expanded: expanded.read().contains(&hunk.hunk_id),
                            on_expand: move |id: u64| { expanded.write().insert(id); },
                        }
                    }
                    } // .diff-col-table
                    } // .diff-col-left
                    } // .diff-col-left-wrap
                div { class: "diff-col-act",
                    div { class: "diff-col-table",
                    for hunk in snap.hunks.iter() {
                        HunkBlock {
                            index, hunk: hunk.clone(), col: HunkCol::Act,
                            char_mode: snap.char_mode, context_lines: snap.context_lines,
                            focused: snap.focused_id == Some(hunk.hunk_id),
                            can_save: snap.can_save,
                            is_expanded: expanded.read().contains(&hunk.hunk_id),
                            on_expand: move |id: u64| { expanded.write().insert(id); },
                        }
                    }
                    } // .diff-col-table
                }
                    div { class: "diff-col-right-wrap",
                    span { class: "pane-label-inline", id: "pane-label-right-inline-{index}", aria_hidden: "true", {t(lang, "right-new")} }
                    div {
                        class: "diff-col-right", id: "diff-col-right-{index}",
                        "data-layout-labels": "pane-label-right-{index} pane-label-right-inline-{index}",
                    div { class: "diff-col-table",
                    for hunk in snap.hunks.iter() {
                        HunkBlock {
                            index, hunk: hunk.clone(), col: HunkCol::Right,
                            char_mode: snap.char_mode, context_lines: snap.context_lines,
                            focused: snap.focused_id == Some(hunk.hunk_id),
                            can_save: snap.can_save,
                            is_expanded: expanded.read().contains(&hunk.hunk_id),
                            on_expand: move |id: u64| { expanded.write().insert(id); },
                        }
                    }
                    } // .diff-col-table
                    } // .diff-col-right
                    } // .diff-col-right-wrap
                } // .diff-columns
            }
        }
    }
}

// ── Horizontal scroll synchronisation ────────────────────────────────────────

/// Install a horizontal scroll-sync binding between the left and right diff
/// panes for the tab at `index`.
///
/// The two panes (`#diff-col-left-{index}` and `#diff-col-right-{index}`) are
/// independent horizontal scroll containers. This mirrors each pane's
/// `scrollLeft` onto the other so matched content stays horizontally aligned.
///
/// Implementation notes:
/// - A re-entrancy guard (`__fsLocked`) prevents the programmatic scroll of one
///   pane from triggering a feedback loop back through the other's listener.
/// - A `data-fs-hsync` marker makes the binding idempotent: if the component
///   re-mounts and re-runs this, the listeners are not attached twice.
/// - Only `scrollLeft` is synced; vertical scrolling is owned by the shared
///   `.diff-scroll` container and needs no per-pane sync.
fn install_hscroll_sync(index: usize) {
    let js = format!(
        r#"
        (function() {{
            var L = document.getElementById('diff-col-left-{index}');
            var R = document.getElementById('diff-col-right-{index}');
            if (!L || !R) return;
            if (L.dataset.fsHsync === '1') return;   // already bound
            L.dataset.fsHsync = '1';
            R.dataset.fsHsync = '1';
            var locked = false;
            function mirror(src, dst) {{
                if (locked) return;
                locked = true;
                dst.scrollLeft = src.scrollLeft;
                locked = false;
            }}
            L.addEventListener('scroll', function() {{ mirror(L, R); }}, {{ passive: true }});
            R.addEventListener('scroll', function() {{ mirror(R, L); }}, {{ passive: true }});
        }})();
        "#
    );
    spawn(async move {
        let _ = dioxus::document::eval(&js).await;
    });
}

/// RFC-103 §3: one-shot refresh of `store.on_screen_changes` for `index`'s
/// own change hunks — shared by the initial read (`.diff-scroll`'s own
/// `onmounted`) and every debounced scroll-stop (`onscroll` below).
async fn refresh_on_screen_geometry(mut store: Store, index: usize) {
    let all_ids: Vec<u64> = {
        let tabs = store.tabs.read();
        let Some(tab) = tabs.get(index) else {
            return;
        };
        tab.merge
            .hunks()
            .iter()
            .filter(|h| h.kind.is_change())
            .map(|h| h.hunk_id)
            .collect()
    };
    if let Some(geometry) = crate::ui::view::diff_actions::read_change_rects(&all_ids).await {
        store.on_screen_changes.set(geometry);
    }
}

// ── Diff file header ──────────────────────────────────────────────────────────

#[component]
fn DiffHeader(index: usize) -> Element {
    let store = use_context::<Store>();
    let lang = store.lang();
    let (left, right, merged) = {
        let tabs = store.tabs.read();
        let tab = match tabs.get(index) {
            Some(t) => t,
            None => return rsx! {},
        };
        let merged = match &tab.launch_mode {
            crate::state::tab::CompareLaunchMode::MergeTool { merged } => Some(
                forskscope_desktop::platform::display_path(merged)
                    .display()
                    .to_string(),
            ),
            crate::state::tab::CompareLaunchMode::Normal => None,
        };
        (
            tab.left_path
                .as_ref()
                .map(|p| {
                    forskscope_desktop::platform::display_path(p)
                        .display()
                        .to_string()
                })
                .unwrap_or_else(|| "—".into()),
            tab.right_path
                .as_ref()
                .map(|p| {
                    forskscope_desktop::platform::display_path(p)
                        .display()
                        .to_string()
                })
                .unwrap_or_else(|| "—".into()),
            merged,
        )
    };
    rsx! {
        div { class: "diff-file-header",
            span { class: "path-old", title: "{left}",  {trunc(&left)} }
            span { class: "arrow", "↔" }
            span { class: "path-new", title: "{right}", {trunc(&right)} }
        }
        // RFC-077: a quiet, non-interactive line naming the save
        // destination for a Git mergetool tab. Never a button/link — the
        // normal save guards (conflict/backup/no-clobber) are the only path
        // to writing here.
        if let Some(merged) = merged {
            div { class: "diff-mergetool-result", title: "{merged}",
                {t(lang, "result")}
                " "
                span { class: "result-path", {trunc(&merged)} }
            }
        }
    }
}

/// The error tab (F122): the message, and nothing else. It used to append
/// "Check that the file exists and you have read permission." to every error —
/// under a size refusal, a binary-versus-text error, and a workbook that exists
/// and is readable. Guidance belongs to the error that earns it and is part of
/// its message (`compare.rs`'s `open_error`), so a bare message stays bare.
///
/// `msg` stays structured (review 238 §1.3) all the way to here, so a
/// placeholder holding user data (a file name, a path, raw OS error text)
/// is isolated through `TranslatedText` rather than spliced into one
/// opaque string the moment the error was built.
#[component]
pub(crate) fn TabError(lang: crate::state::Lang, msg: crate::i18n::TranslatableMessage) -> Element {
    rsx! {
        div { class: "diff-error",
            Notice { kind: NoticeKind::Error,
                "⚠ "
                crate::ui::view::TranslatedText {
                    lang,
                    id: msg.id,
                    args: msg.args.clone(),
                    isolate: msg.isolate.clone(),
                }
            }
        }
    }
}

// ── Tab snapshot ──────────────────────────────────────────────────────────────

/// Whether the toolbar's Inline diff toggle may be used on a tab with these
/// options. `inline_mode == None` has two causes: the load guard forcing it
/// off for a file over the size `decide_load` warns about (F120), or a
/// profile whose character-level highlighting is set to "Never" (F168
/// §2.2). Either way the toggle must stay disabled, so the two are not
/// distinguished here — `TabSnapshot::inline_available`'s tooltip is worded
/// to stay true for both rather than naming a specific cause.
pub(crate) fn inline_available(opts: &forskscope_compare::DiffOptions) -> bool {
    opts.inline_mode != forskscope_compare::diff::InlineMode::None
}

#[derive(Clone, PartialEq)]
pub struct TabSnapshot {
    pub hunks: Vec<forskscope_edit::merge::MergeHunk>,
    pub identical: bool,
    pub char_mode: bool,
    /// `false` when inline diff is unavailable for this tab — see
    /// [`inline_available`] for the two causes. The toolbar toggle is then
    /// disabled.
    pub inline_available: bool,
    pub word_wrap: bool,
    pub can_save: bool,
    pub is_dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub font_size: u32,
    pub font_family: &'static str,
    pub focused_id: Option<u64>,
    /// RFC-103 §1 (F245): `focused_id`'s own position among `changes`,
    /// for the toolbar's `n / m` counter — derived from the tab's own
    /// `focused_hunk` id, not the other way around. `0` when nothing is
    /// focused (no changes at all).
    pub focused_change: usize,
    pub changes: usize,
    /// RFC-103 §2/§3: whether pressing *Previous change*/*Next change*
    /// (F7/F8) would do anything from here, accounting for what's on
    /// screen — the toolbar's own `aria-disabled` state, and nothing
    /// else, so availability and action can never disagree
    /// (`diff_actions::can_move_focus_on_screen`).
    pub previous_available: bool,
    pub next_available: bool,
    pub ignore_whitespace: bool,
    pub ignore_case: bool,
    pub context_lines: usize,
    pub algorithm: forskscope_compare::DiffAlgorithm,
    pub warnings: Vec<String>,
    pub readonly_notice: String,
    /// RFC-083 §3: whether the right side is `FileKind::Text` — the
    /// encoding override control only makes sense where there's a decoded
    /// text with a possibly-wrong label. Independent of `can_save`: a
    /// target-writability problem shouldn't hide the ability to fix a
    /// misdetected encoding on a side that is genuinely text.
    pub right_is_text: bool,
    pub right_encoding_label: String,
}

/// At most this many sheet names are listed in one warning; the rest are a count.
const MAX_SHEETS_NAMED: usize = 5;

/// One localised line for a spreadsheet warning: what may be wrong, then the
/// sheets it concerns (F131).
/// RFC-101 stage B, item 18 (reply 198 §2): not flagged - one whole-
/// sentence catalog message per (kind, detail?, names?) combination,
/// never the kind's own translated sentence glued to a second translated
/// "Sheets:" word by `push_str`. `names`/`detail` are raw, untranslated
/// data either way (a sheet name, the parser's own message), so they
/// stay ordinary `{ $name }`-style placeholders throughout.
fn spreadsheet_warning_text(
    lang: crate::state::Lang,
    warning: &forskscope_compare::xlsx::SpreadsheetWarning,
) -> String {
    use crate::i18n::{t, tf};
    use forskscope_compare::xlsx::SpreadsheetWarningKind as K;

    let mut names: Vec<String> = warning
        .sheets
        .iter()
        .take(MAX_SHEETS_NAMED)
        .map(|s| format!("‘{s}’"))
        .collect();
    if warning.sheets.len() > MAX_SHEETS_NAMED {
        names.push(format!("(+{})", warning.sheets.len() - MAX_SHEETS_NAMED));
    }
    let names_text = names.join(", ");
    let has_names = !names.is_empty();

    match warning.kind {
        K::DuplicateAlignmentKey if has_names => tf(
            lang,
            "warning-duplicate-alignment-key-with-sheets",
            &[("names", &names_text)],
            None,
        ),
        K::DuplicateAlignmentKey => t(
            lang,
            "some-rows-share-an-alignment-key-so-rows-may-be-paired",
        ),
        K::AlignmentFellBack if has_names => tf(
            lang,
            "warning-alignment-fell-back-with-sheets",
            &[("names", &names_text)],
            None,
        ),
        K::AlignmentFellBack => t(lang, "a-sheet-was-too-large-to-align-rows-and-was-compared"),
        K::AmbiguousSheetMatch if has_names => tf(
            lang,
            "warning-ambiguous-sheet-match-with-sheets",
            &[("names", &names_text)],
            None,
        ),
        K::AmbiguousSheetMatch => t(
            lang,
            "several-sheets-could-have-been-renamed-so-none-was-matched",
        ),
        K::SheetNotCompared if has_names => tf(
            lang,
            "warning-sheet-not-compared-with-sheets",
            &[("names", &names_text)],
            None,
        ),
        K::SheetNotCompared => t(lang, "not-compared-not-a-worksheet"),
        K::Other => match (&warning.detail, has_names) {
            (Some(detail), true) => tf(
                lang,
                "warning-other-detail-with-sheets",
                &[("detail", detail), ("names", &names_text)],
                None,
            ),
            (Some(detail), false) => tf(lang, "warning-other-detail", &[("detail", detail)], None),
            (None, true) => tf(
                lang,
                "warning-other-with-sheets",
                &[("names", &names_text)],
                None,
            ),
            (None, false) => t(lang, "the-comparison-reported-a-warning"),
        },
    }
}

impl TabSnapshot {
    pub fn from_tab(
        tab: &crate::state::CompareTab,
        font_size: u32,
        font_family: &'static str,
        context_lines: usize,
        lang: crate::state::Lang,
        on_screen: &crate::ui::view::diff_actions::OnScreenGeometry,
    ) -> Self {
        use crate::i18n::t;
        use forskscope_compare::diff::DiffWarning;
        use forskscope_compare::file_kind::FileKind;

        let hunks = tab.merge.hunks().to_vec();
        let ids: Vec<u64> = hunks
            .iter()
            .filter(|h| h.kind.is_change())
            .map(|h| h.hunk_id)
            .collect();
        let mut warnings: Vec<String> = tab
            .diff
            .warnings
            .iter()
            .map(|w| match w {
                DiffWarning::LargeFilePolicyApplied => t(
                    lang,
                    "large-file-inline-diff-disabled-and-deadline-shortened",
                ),
                DiffWarning::DeadlineExpired => t(lang, "diff-timed-out-result-may-be-approximate"),
                DiffWarning::InlineSkippedHunkTooLarge => {
                    t(lang, "some-hunks-were-too-large-for-character-level-diff")
                }
            })
            .collect();
        // F120: character mode skips a pair over the length limit. Say so
        // here as well as on the row, or a skipped pair reads as "no
        // character-level differences".
        if tab.char_mode && forskscope_compare::diff::skipped_inline_pairs(&tab.diff) > 0 {
            warnings.push(t(
                lang,
                "some-hunks-were-too-large-for-character-level-diff",
            ));
        }
        // F131: what the spreadsheet parser doubted, in the strip that already
        // sits above the panes and reads as "this result may be wrong", not as
        // a row of the diff. One line per kind, naming its sheets.
        warnings.extend(
            tab.spreadsheet_warnings
                .iter()
                .map(|w| spreadsheet_warning_text(lang, w)),
        );
        let both_missing = matches!(tab.left_doc.kind, FileKind::Missing)
            && matches!(tab.right_doc.kind, FileKind::Missing);
        let readonly_notice = if tab.can_save {
            String::new()
        } else {
            match (&tab.left_doc.kind, &tab.right_doc.kind) {
                (FileKind::Missing, FileKind::Missing) => t(lang, "both-files-not-found-read-only"),
                (FileKind::Binary, _) | (_, FileKind::Binary) => {
                    t(lang, "binary-file-read-only-comparison-hex-preview")
                }
                (FileKind::ExcelXlsx, _) | (_, FileKind::ExcelXlsx) => {
                    t(lang, "spreadsheet-comparison-is-read-only")
                }
                (FileKind::Missing, _) | (_, FileKind::Missing) => {
                    t(lang, "one-side-is-missing-read-only")
                }
                (FileKind::Unsupported { .. }, _) | (_, FileKind::Unsupported { .. }) => {
                    t(lang, "file-type-not-supported-for-merge-read-only")
                }
                _ => t(lang, "merge-save-unavailable-for-this-file-type"),
            }
        };
        Self {
            // A green "Files are identical" beside "a sheet was not compared" is
            // a claim the comparison cannot make, so a warned pair never says it.
            identical: tab.diff.is_identical()
                && !both_missing
                && tab.spreadsheet_warnings.is_empty(),
            char_mode: tab.char_mode,
            inline_available: inline_available(&tab.diff_options),
            word_wrap: tab.word_wrap,
            can_save: tab.can_save,
            is_dirty: tab.merge.is_dirty(),
            can_undo: tab.merge.can_undo(),
            can_redo: tab.merge.can_redo(),
            font_size,
            font_family,
            focused_id: tab.focused_hunk,
            focused_change: tab
                .focused_hunk
                .and_then(|id| ids.iter().position(|&x| x == id))
                .unwrap_or(0),
            changes: ids.len(),
            previous_available: crate::ui::view::diff_actions::can_move_focus_on_screen(
                tab.focused_hunk,
                &ids,
                on_screen,
                -1,
            ),
            next_available: crate::ui::view::diff_actions::can_move_focus_on_screen(
                tab.focused_hunk,
                &ids,
                on_screen,
                1,
            ),
            ignore_whitespace: tab.diff_options.ignore_whitespace,
            ignore_case: tab.diff_options.ignore_case,
            algorithm: tab.diff_options.algorithm,
            context_lines,
            hunks,
            warnings,
            readonly_notice,
            right_is_text: matches!(tab.right_doc.kind, FileKind::Text),
            right_encoding_label: tab.right_label(),
        }
    }
}

#[cfg(test)]
mod inline_available_tests {
    use super::*;
    use forskscope_compare::DiffOptions;
    use forskscope_compare::diff::InlineMode;

    fn opts_with(inline_mode: InlineMode) -> DiffOptions {
        DiffOptions {
            inline_mode,
            ..DiffOptions::default()
        }
    }

    /// F120: the load guard's reason for `None`.
    #[test]
    fn lazy_and_eager_are_available_none_is_not() {
        assert!(inline_available(&opts_with(InlineMode::Lazy)));
        assert!(inline_available(&opts_with(InlineMode::EagerForSmallHunks)));
        assert!(!inline_available(&opts_with(InlineMode::None)));
    }

    /// F168 §2.2: a profile's own "Never" reaches `DiffOptions` as the same
    /// `InlineMode::None` the load guard would have forced — `inline_available`
    /// does not need to (and, per its doc comment, deliberately does not) know
    /// which of the two caused it; both must disable the toggle.
    #[test]
    fn a_profile_set_to_never_also_disables_the_toggle() {
        let profile = crate::state::settings::DiffProfile {
            name: "Never".into(),
            whitespace: forskscope_compare::WhitespaceMode::Significant,
            ignore_case: false,
            algorithm: crate::state::DiffAlgorithmSetting::Myers,
            newlines: forskscope_compare::NewlineCompareMode::Significant,
            inline_mode: InlineMode::None,
            built_in: false,
        };
        assert!(!inline_available(&profile.to_diff_options()));
    }
}

#[cfg(test)]
mod tab_error_tests {
    use super::*;

    fn rendered_text(root: fn() -> Element) -> Vec<String> {
        let mut vdom = VirtualDom::new(root);
        vdom.rebuild_to_vec()
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect()
    }

    /// F122: the error tab shows the message and nothing else. Falsify by
    /// putting the old unconditional advice `Notice` back into `TabError`
    /// (the one that rendered the "check that the file exists" sentence
    /// through `t`). The text nodes collected here are the *dynamic* ones — the
    /// message and anything passed through `t` — which is how the old advice
    /// was written; a bare string literal would sit in the static template
    /// and not be seen.
    #[test]
    fn the_error_tab_shows_the_message_and_no_advice_of_its_own() {
        fn root() -> Element {
            let msg =
                crate::i18n::TranslatableMessage::new("could-not-compare-the-spreadsheets-detail")
                    .arg("detail", "too large")
                    .isolating("detail");
            rsx! { TabError { lang: crate::state::Lang::En, msg } }
        }
        let text = rendered_text(root).join("|");
        assert!(text.contains("too large"), "{text}");
        assert!(
            !text.contains("Check that the file exists"),
            "advice belongs to the error, not the tab: {text}"
        );
    }
}

#[cfg(test)]
mod spreadsheet_warning_tests {
    use super::*;
    use crate::state::Lang;
    use forskscope_compare::xlsx::{SpreadsheetWarning, SpreadsheetWarningKind as K};

    fn warning(kind: K, sheets: &[&str]) -> SpreadsheetWarning {
        SpreadsheetWarning {
            kind,
            sheets: sheets.iter().map(|s| s.to_string()).collect(),
            detail: None,
        }
    }

    /// A present (not `Missing`) side, so "identical" is decided by the diff.
    fn text_doc() -> forskscope_compare::document::LoadedDocument {
        let mut d = forskscope_compare::document::LoadedDocument::empty();
        d.kind = forskscope_compare::file_kind::FileKind::Text;
        d
    }

    fn snapshot_with(warnings: Vec<SpreadsheetWarning>, lang: Lang) -> TabSnapshot {
        use crate::state::tab::{CompareLaunchMode, TabState};
        use forskscope_compare::{DiffDocument, DiffOptions};
        use forskscope_edit::MergeSession;
        use forskscope_edit::compare_prep::{SaveCapability, SaveCapabilityBlockReason};
        use forskscope_ui_logic::{CompareTabId, LoadGeneration};

        let tab = crate::state::CompareTab {
            id: CompareTabId::new(1).unwrap(),
            load_generation: LoadGeneration::new(1).unwrap(),
            title: "t".into(),
            left_path: None,
            right_path: None,
            state: TabState::Ready,
            left_doc: text_doc(),
            right_doc: text_doc(),
            diff: DiffDocument::empty(),
            merge: MergeSession::empty(),
            diff_options: DiffOptions::default(),
            can_save: false,
            save_capability: SaveCapability::Blocked(SaveCapabilityBlockReason::NotMergeableText),
            spreadsheet_warnings: warnings,
            char_mode: false,
            word_wrap: false,
            focused_hunk: None,
            save_target: None,
            launch_mode: CompareLaunchMode::Normal,
        };
        TabSnapshot::from_tab(
            &tab,
            14,
            "monospace",
            3,
            lang,
            &crate::ui::view::diff_actions::OnScreenGeometry::default(),
        )
    }

    /// The warning is in the strip that renders above the panes (the same one
    /// as "Diff timed out"), one line per kind, with the sheets named; and a
    /// warned pair never claims to be identical. Falsify by dropping the
    /// `warnings.extend` in `from_tab`: the first assertion fails; by dropping
    /// the `is_empty()` test on `identical`: the second fails.
    #[test]
    fn a_spreadsheet_warning_is_in_the_warning_strip_and_a_warned_pair_is_not_identical() {
        let snap = snapshot_with(
            vec![
                warning(K::AmbiguousSheetMatch, &["Gamma", "Delta"]),
                warning(K::SheetNotCompared, &["Chart1"]),
            ],
            Lang::En,
        );
        assert_eq!(
            snap.warnings,
            vec![
                "Several sheets could have been renamed, so none was matched; they appear as added and removed. Sheets: ‘Gamma’, ‘Delta’".to_string(),
                "Not compared (not a worksheet): ‘Chart1’".to_string(),
            ]
        );
        // An empty DiffDocument is identical; the warning is what stops the
        // green "Files are identical".
        assert!(!snap.identical);
        assert!(snapshot_with(vec![], Lang::En).identical);
    }

    #[test]
    fn the_warning_is_localised() {
        let snap = snapshot_with(vec![warning(K::SheetNotCompared, &["Chart1"])], Lang::Ja);
        assert_eq!(
            snap.warnings,
            vec!["比較されていません（ワークシートではありません）: ‘Chart1’".to_string()]
        );
    }

    /// Fifty sheets is one line naming five and counting the rest, not fifty.
    #[test]
    fn many_sheets_are_one_line_with_a_count() {
        let names: Vec<String> = (1..=50).map(|n| format!("S{n}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let snap = snapshot_with(vec![warning(K::AlignmentFellBack, &refs)], Lang::En);
        assert_eq!(snap.warnings.len(), 1);
        let line = &snap.warnings[0];
        assert!(
            line.ends_with("‘S1’, ‘S2’, ‘S3’, ‘S4’, ‘S5’, (+45)"),
            "{line}"
        );
    }

    #[test]
    fn an_unknown_warning_shows_the_parsers_own_message() {
        let mut w = warning(K::Other, &[]);
        w.detail = Some("something new upstream".into());
        let snap = snapshot_with(vec![w], Lang::En);
        assert_eq!(
            snap.warnings,
            vec!["The comparison reported a warning: something new upstream".to_string()]
        );
    }
}
