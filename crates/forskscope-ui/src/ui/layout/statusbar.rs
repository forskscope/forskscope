//! Status bar: passive context — file names, encoding, diff stats, local-only marker.

use dioxus::prelude::*;

use forskscope_edit::compare_prep::{SaveCapability, SaveCapabilityBlockReason};

use crate::i18n::{t, tf};
use crate::startup_mode::{self, ModeDisplay};
use crate::state::Store;
use crate::ui::view::BidiText;

/// RFC-091 §2/§3, acceptance criterion 7: the exact text for each
/// non-installed mode. `None` for `Installed` — today's behaviour is to
/// show nothing here, the RFC's texts cover every *other* case.
/// RFC-100 §4: the status bar's own words for a file containing one or
/// more of RFC-100 §1's bidirectional control characters — `None` when
/// `n` is `0` (nothing to say). Counts both sides together: the status
/// bar has room for one compact line, not a per-side breakdown (the CLI
/// and JSON output carry that, §4).
fn bidi_notice_text(lang: crate::state::Lang, n: usize) -> Option<String> {
    if n == 0 {
        return None;
    }
    Some(tf(
        lang,
        "contains-direction-control-characters",
        &[],
        Some(n as i64),
    ))
}

fn mode_text(lang: crate::state::Lang, mode: &ModeDisplay) -> Option<String> {
    match mode {
        ModeDisplay::Installed => None,
        ModeDisplay::Portable(_) => Some(t(lang, "portable")),
        ModeDisplay::PortableReadOnly(_) => {
            Some(t(lang, "portable-read-only-changes-are-not-saved"))
        }
        ModeDisplay::Private => Some(t(lang, "private-nothing-is-saved")),
    }
}

#[component]
pub fn StatusBar() -> Element {
    let store = use_context::<Store>();
    let lang = store.lang();
    let active = *store.active.read();

    let context = active.and_then(|i| {
        let tabs = store.tabs.read();
        tabs.get(i).map(|tab| {
            let left = file_name(&tab.left_path);
            let right = file_name(&tab.right_path);
            let enc = tab.right_label();
            let dirty = tab.can_save && tab.merge.is_dirty();
            let stats = &tab.diff.stats;
            let stat_str = if stats.lines_inserted > 0 || stats.lines_deleted > 0 {
                format!("+{} / -{}", stats.lines_inserted, stats.lines_deleted)
            } else {
                String::new()
            };
            // F85/RFC-082 §D6: shown unconditionally *among saveable tabs*
            // — not only when it differs from the right pane — an absence
            // would carry meaning the user has to know to read, and this
            // is the only place $MERGED (mergetool mode) is visible at
            // all. F282 (handoff 163 round 2/3): that's conditioned on
            // `can_save` now — `tab.save_target` stays populated (e.g.
            // `Writable` for a missing right side, RFC-001 §9) even when
            // `save_capability` blocks the save overall (F281's
            // both-missing case; binary/spreadsheet comparisons the same
            // way), and a line naming where a save would go, on a tab
            // with no Save button at all, is its own confusion — *except*
            // when the target itself is the reason
            // (`Blocked(Target(_))`, e.g. a binary/spreadsheet `$MERGED`
            // in mergetool mode): there the warning strip above the panes
            // names no file, so this is the only place the blocked
            // `$MERGED` path is named at all — round 2's "only when
            // `can_save`" hid exactly the one case RFC-082 §D6 exists for.
            let show_save_target = tab.can_save
                || matches!(
                    tab.save_capability,
                    SaveCapability::Blocked(SaveCapabilityBlockReason::Target(_))
                );
            let save_target = show_save_target
                .then_some(tab.save_target.as_ref())
                .flatten()
                .map(|st| {
                    let short = st
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "—".into());
                    // RFC-095 §4.5: beside the save-target line, one short
                    // sentence when this file's backup will be skipped -
                    // never silently, since the backup would otherwise look
                    // like it succeeded. Only means something beside an
                    // actual save, so it stays off the blocked-target case
                    // above even though the path itself is now shown there.
                    let flatpak = forskscope_desktop::platform::flatpak();
                    let no_backup = tab.can_save
                        && forskscope_desktop::platform::is_document_portal_file(
                            &flatpak, &st.path,
                        );
                    (
                        short,
                        forskscope_desktop::platform::display_path(&st.path)
                            .display()
                            .to_string(),
                        no_backup,
                    )
                });
            let bidi_notice = bidi_notice_text(
                lang,
                tab.left_doc.bidi_controls() + tab.right_doc.bidi_controls(),
            );
            (
                format!("{left} ↔ {right}"),
                enc,
                stat_str,
                dirty,
                save_target,
                bidi_notice,
            )
        })
    });

    rsx! {
        div { class: "statusbar", role: "status",
            if let Some((pair, enc, stats, dirty, save_target, bidi_notice)) = context {
                // Review 204 §2.2 (F218): only `.pair` and `.save-target`
                // ever ellipsize (02-layout-shell.css) — `title` keeps each
                // one's full text as an accessible name once it does. `enc`/
                // `stats`/`dirty` never truncate at all (short, fixed-format,
                // and the information itself — a fragment of "UTF-8" or
                // "+2 / -1" is worse than not showing it), so they need no
                // `title`: the visible text is always the whole text.
                // F235: `title` is a plain tooltip string (no markup), so
                // it gets the `<U+XXXX>` escape; the visible text marks
                // any bidi-control character with `BidiText` instead
                // (passing the whole "left ↔ right" string through it is
                // fine — the " ↔ " separator has no control character of
                // its own to mark, and renders as an ordinary plain run).
                span { class: "pair",
                    title: "{forskscope_compare::escape_to_plain_marker(&pair)}",
                    BidiText { text: pair.clone(), lang } }
                if !enc.is_empty() { span { class: "enc", "{enc}" } }
                if !stats.is_empty() { span { class: "stats", "{stats}" } }
                if let Some(ref notice) = bidi_notice {
                    span { class: "bidi-notice", "{notice}" }
                }
                if dirty { span { class: "dirty", {t(lang, "unsaved")} } }
                if let Some((short, full, no_backup)) = save_target {
                    // F235: `title` escapes the full path's name; the
                    // visible text keeps the translated label as plain
                    // text and marks only the name with `BidiText`.
                    span { class: "save-target",
                        title: "{forskscope_compare::escape_to_plain_marker(&full)}",
                        {t(lang, "save-target")}": "
                        BidiText { text: short, lang }
                    }
                    if no_backup {
                        span { class: "save-target-no-backup",
                            title: t(lang, "no-backup-can-be-kept-for-this-file"),
                            "⚠ " {t(lang, "no-backup")}
                        }
                    }
                }
            }
            span { class: "spacer" }
            {
                let mode = startup_mode::mode_display();
                let text = mode_text(lang, &mode);
                let tooltip = match &mode {
                    ModeDisplay::Portable(dir) | ModeDisplay::PortableReadOnly(dir) => {
                        Some(dir.display().to_string())
                    }
                    ModeDisplay::Installed | ModeDisplay::Private => None,
                };
                rsx! {
                    if let Some(text) = text {
                        span { class: "mode-indicator", title: tooltip.unwrap_or_default(), "{text}" }
                    }
                }
            }
            span { class: "local-only", title: t(lang, "files-stay-on-this-computer-forskscope-does-not-upload-them"),
                "🔒 " {t(lang, "local-only")} }
        }
    }
}

fn file_name(path: &Option<std::path::PathBuf>) -> String {
    path.as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "—".into())
}

#[cfg(test)]
mod tests {
    use dioxus::prelude::*;
    use forskscope_compare::{
        BomPresence, DiffOptions, FileKind, LoadedDocument, NewlineStyle, TextDocument,
        TextEncoding, compute_diff,
    };
    use forskscope_edit::MergeSession;
    use forskscope_edit::compare_prep::{
        SaveCapability, SaveCapabilityBlockReason, SaveTargetBlockReason, SaveTargetSnapshot,
        SaveTargetState, TargetExpectation,
    };
    use forskscope_ui_logic::{CompareTabId, LoadGeneration};

    use super::StatusBar;
    use crate::state::tab::CompareLaunchMode;
    use crate::state::{AppSettings, CompareTab, Store, TabState};

    fn text_doc(content: &str) -> LoadedDocument {
        LoadedDocument {
            file_id: None,
            fingerprint_at_load: None,
            kind: FileKind::Text,
            bytes_len: content.len() as u64,
            text: Some(TextDocument {
                content: content.to_string(),
                encoding: TextEncoding::utf8(),
                newline_style: NewlineStyle::Lf,
                had_decode_errors: false,
                bom: BomPresence::Absent,
                raw_bytes: Vec::new(),
            }),
            warnings: Vec::new(),
        }
    }

    /// A tab whose own left/right paths and save target all carry a bidi
    /// control character in their file name (the classic spoofing shape).
    fn bidi_named_tab() -> CompareTab {
        let left = text_doc("one\ntwo\n");
        let right = text_doc("one\nTWO\n");
        let diff_options = DiffOptions::default();
        let diff = compute_diff(left.diff_text(), right.diff_text(), diff_options);
        let merge = MergeSession::from_diff(&diff);

        CompareTab {
            id: CompareTabId::new(1).unwrap(),
            load_generation: LoadGeneration::new(1).unwrap(),
            title: "t".into(),
            left_path: Some(std::path::PathBuf::from("/tmp/invoice\u{202E}fdp.exe")),
            right_path: Some(std::path::PathBuf::from("/tmp/invoice.pdf")),
            state: TabState::Ready,
            left_doc: left,
            right_doc: right,
            merge,
            diff,
            diff_options,
            can_save: true,
            save_capability: SaveCapability::Saveable,
            spreadsheet_warnings: Vec::new(),
            char_mode: false,
            word_wrap: false,
            focused_hunk: None,
            save_target: Some(SaveTargetSnapshot {
                path: std::path::PathBuf::from("/tmp/invoice\u{202E}fdp.exe"),
                state: SaveTargetState::Writable {
                    expectation: TargetExpectation::MustBeAbsent,
                    encoding_label: "UTF-8".to_string(),
                    bom: BomPresence::Absent,
                },
            }),
            launch_mode: CompareLaunchMode::Normal,
        }
    }

    /// F235: a bidi control character in a tab's own left/right path, and
    /// in its save target's own path, never reaches the status bar raw —
    /// `.pair`/`.save-target`'s visible text shows `BidiText`'s own
    /// marker, and both `title` tooltips show the `<U+XXXX>` escape
    /// instead. Falsify by reverting either `BidiText` call site in
    /// `StatusBar` back to a bare interpolation, or either
    /// `escape_to_plain_marker` call back to the bare value: the
    /// corresponding assertion below then fails.
    #[test]
    fn a_bidi_control_character_in_the_status_bars_pair_and_save_target_never_reaches_the_rendered_page_raw()
     {
        fn root() -> Element {
            let store = use_context_provider(|| {
                let mut store = Store::new(AppSettings::default(), Default::default(), false);
                store.tabs.write().push(bidi_named_tab());
                store.active.set(Some(0));
                store
            });
            let _ = store;
            rsx! { StatusBar {} }
        }

        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        let texts: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect();
        for text in &texts {
            assert!(
                !text.chars().any(forskscope_compare::is_bidi_control),
                "a bidi control character reached a rendered text node: {text:?}"
            );
        }
        assert!(
            texts.iter().filter(|t| t.contains("RLO")).count() >= 2,
            "expected the RLO marker token for both .pair and the save \
             target among the rendered text nodes: {texts:?}"
        );

        let title_attrs: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "title",
                    value: dioxus_core::AttributeValue::Text(s),
                    ..
                } => Some(s.clone()),
                _ => None,
            })
            .collect();
        for title in &title_attrs {
            assert!(
                !title.chars().any(forskscope_compare::is_bidi_control),
                "the raw control character must never reach a title attribute either: {title:?}"
            );
        }
        assert!(
            title_attrs
                .iter()
                .filter(|t| t.contains("<U+202E>"))
                .count()
                >= 2,
            "expected the <U+202E> escape for both .pair's and the save \
             target's title among the title attributes: {title_attrs:?}"
        );
    }

    /// F282 (handoff 163 round 2): a tab whose `save_target` is populated
    /// (e.g. `Writable`, `MustBeAbsent` — a missing right side, RFC-001
    /// §9) but whose overall `save_capability` is `Blocked` must not show
    /// the status bar's "Save target: …" line at all — there is no Save
    /// button for it to describe. `can_save` carries the rest of the
    /// tab's fields (the data classifying *why* it can't save) unchanged;
    /// only `can_save`/`save_capability` and the docs vary between the
    /// fixtures below.
    fn tab_with(can_save: bool, left_doc: LoadedDocument, right_doc: LoadedDocument) -> CompareTab {
        tab_with_capability(
            can_save,
            if can_save {
                SaveCapability::Saveable
            } else {
                SaveCapability::Blocked(SaveCapabilityBlockReason::NothingToSave)
            },
            // Populated regardless of `can_save` — the same shape F281's
            // both-missing bug actually had: a writable target with
            // nothing savable behind it.
            SaveTargetSnapshot {
                path: std::path::PathBuf::from("/tmp/right"),
                state: SaveTargetState::Writable {
                    expectation: TargetExpectation::MustBeAbsent,
                    encoding_label: "UTF-8".to_string(),
                    bom: BomPresence::Absent,
                },
            },
            CompareLaunchMode::Normal,
            left_doc,
            right_doc,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn tab_with_capability(
        can_save: bool,
        save_capability: SaveCapability,
        save_target: SaveTargetSnapshot,
        launch_mode: CompareLaunchMode,
        left_doc: LoadedDocument,
        right_doc: LoadedDocument,
    ) -> CompareTab {
        let diff_options = DiffOptions::default();
        let diff = compute_diff(left_doc.diff_text(), right_doc.diff_text(), diff_options);
        let merge = MergeSession::from_diff(&diff);
        CompareTab {
            id: CompareTabId::new(1).unwrap(),
            load_generation: LoadGeneration::new(1).unwrap(),
            title: "t".into(),
            left_path: Some(std::path::PathBuf::from("/tmp/left")),
            right_path: Some(std::path::PathBuf::from("/tmp/right")),
            state: TabState::Ready,
            left_doc,
            right_doc,
            merge,
            diff,
            diff_options,
            can_save,
            save_capability,
            spreadsheet_warnings: Vec::new(),
            char_mode: false,
            word_wrap: false,
            focused_hunk: None,
            save_target: Some(save_target),
            launch_mode,
        }
    }

    fn binary_doc() -> LoadedDocument {
        LoadedDocument {
            file_id: None,
            fingerprint_at_load: None,
            kind: FileKind::Binary,
            bytes_len: 4,
            text: None,
            warnings: Vec::new(),
        }
    }

    fn rendered_texts(root: fn() -> Element) -> Vec<String> {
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

    fn with_tab_active(tab: CompareTab) {
        use_context_provider(|| {
            let mut store = Store::new(AppSettings::default(), Default::default(), false);
            store.tabs.write().push(tab);
            store.active.set(Some(0));
            store
        });
    }

    /// Falsify by reverting the `can_save` gate on `save_target` back to
    /// `tab.save_target.as_ref()` alone: this fails, finding "Save target"
    /// rendered for a tab with no Save button.
    #[test]
    fn save_target_segment_is_hidden_when_both_sides_are_missing() {
        fn root() -> Element {
            with_tab_active(tab_with(
                false,
                LoadedDocument::empty(),
                LoadedDocument::empty(),
            ));
            rsx! { StatusBar {} }
        }
        let texts = rendered_texts(root);
        assert!(!texts.iter().any(|t| t == "Save target"), "got {texts:?}");
    }

    #[test]
    fn save_target_segment_is_hidden_for_a_binary_comparison() {
        fn root() -> Element {
            with_tab_active(tab_with(false, binary_doc(), binary_doc()));
            rsx! { StatusBar {} }
        }
        let texts = rendered_texts(root);
        assert!(!texts.iter().any(|t| t == "Save target"), "got {texts:?}");
    }

    /// The segment must still appear for an ordinary saveable tab — this
    /// fix narrows when it shows, it doesn't remove it.
    #[test]
    fn save_target_segment_is_shown_when_the_tab_can_save() {
        fn root() -> Element {
            with_tab_active(tab_with(true, text_doc("a\n"), text_doc("b\n")));
            rsx! { StatusBar {} }
        }
        let texts = rendered_texts(root);
        assert!(texts.iter().any(|t| t == "Save target"), "got {texts:?}");
    }

    /// F282 round 3 (review 437): a mergetool-shaped tab whose `$MERGED`
    /// target itself is the reason the save is blocked
    /// (`Blocked(Target(_))`, here a binary `$MERGED`) must still show
    /// the segment, naming that file — the warning strip above the panes
    /// names no file in this case, so this is the only place `$MERGED` is
    /// identified at all (RFC-082 §D6's whole reason for existing).
    /// Falsify by reverting `show_save_target` to `tab.can_save` alone
    /// (round 2's version, `c01139cf`): this fails, finding the segment
    /// hidden.
    #[test]
    fn save_target_segment_is_shown_when_the_target_itself_is_blocked() {
        fn root() -> Element {
            let tab = tab_with_capability(
                false,
                SaveCapability::Blocked(SaveCapabilityBlockReason::Target(
                    SaveTargetBlockReason::Binary,
                )),
                SaveTargetSnapshot {
                    path: std::path::PathBuf::from("/tmp/merged.bin"),
                    state: SaveTargetState::Blocked {
                        reason: SaveTargetBlockReason::Binary,
                    },
                },
                CompareLaunchMode::MergeTool {
                    merged: std::path::PathBuf::from("/tmp/merged.bin"),
                },
                text_doc("local\n"),
                text_doc("remote\n"),
            );
            with_tab_active(tab);
            rsx! { StatusBar {} }
        }
        let texts = rendered_texts(root);
        assert!(texts.iter().any(|t| t == "Save target"), "got {texts:?}");
        assert!(
            texts.iter().any(|t| t == "merged.bin"),
            "the blocked target's own name must still be shown: got {texts:?}"
        );
    }
}
