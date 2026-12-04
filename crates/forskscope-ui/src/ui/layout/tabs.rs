//! Tab bar: Explorer tab + file comparison tabs + directory compare tabs
//! (RFC-087): a real WAI-ARIA **tabs** pattern, automatic activation.
//!
//! The Explorer, every file comparison tab, and every directory compare tab
//! form one ordered list (`state::tab_nav`): the Explorer first, then file
//! tabs, then directory tabs, matching render order. Only the active tab
//! has `tabindex="0"` (roving tabindex) — the list is one `Tab` stop, and
//! ←/→/Home/End move *and select* within it (automatic activation: there is
//! no separate "focused but not yet selected" state). `Delete` closes the
//! focused tab through the exact path its own × button (and `Ctrl+W`) use.
//!
//! RFC-089: this bar also carries the app's *Settings* and *?* controls,
//! the former global header's only working content — the header row itself
//! is removed. They sit after the tab list as its siblings, not inside
//! `role="tablist"`, so the tab list's own arrow-key navigation never
//! reaches them.

use std::path::Path;

use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;

use crate::i18n::{t, tf};
use crate::keyboard::focus_handle;
use crate::state::{self, Lang, Modal, Store, tab_nav};
use crate::ui::view::BidiText;

/// RFC-104 §1: both full paths, one per line - the tab's native tooltip
/// and its accessible description (`aria-describedby`) share this exact
/// text, so hovering and listening never disagree. `merged` is only ever
/// `Some` for a Git mergetool tab (RFC-077); directory tabs never pass it.
///
/// Each line is its own complete catalog message (`tab-tooltip-left`/
/// `-right`/`-result`, each with its own `{ $path }`) joined with
/// `Vec::join`, never spliced together with `format!`/`push_str` -
/// RFC-101 §1 forbids joining two or more translated results in code,
/// and `cargo xtask i18n` enforces it; `.join` is the same shape the
/// Deep Compare summary (`deep_compare.rs`) already uses for its own
/// list of independent counts.
///
/// Plain-string display throughout (`escape_to_plain_marker`, not
/// `BidiText`): neither the native tooltip nor the hidden description
/// element supports markup, same reasoning F235 already applies to
/// `aria_label`.
fn full_paths_text(
    lang: Lang,
    left: Option<&Path>,
    right: Option<&Path>,
    merged: Option<&Path>,
) -> String {
    let shown = |p: &Path| -> String {
        forskscope_compare::escape_to_plain_marker(
            &forskscope_desktop::platform::display_path(p)
                .display()
                .to_string(),
        )
    };
    let display = |p: Option<&Path>| p.map(shown).unwrap_or_else(|| "—".to_string());
    let mut lines = vec![
        tf(lang, "tab-tooltip-left", &[("path", &display(left))], None),
        tf(
            lang,
            "tab-tooltip-right",
            &[("path", &display(right))],
            None,
        ),
    ];
    if let Some(merged) = merged {
        lines.push(tf(
            lang,
            "tab-tooltip-result",
            &[("path", &shown(merged))],
            None,
        ));
    }
    lines.join("\n")
}

#[component]
pub fn TabBar() -> Element {
    let mut store = use_context::<Store>();
    let lang = store.lang();
    let active_file = *store.active.read();
    let active_dir = *store.active_dir.read();
    let file_count = store.tabs.read().len();
    let dir_count = store.dir_tabs.read().len();
    let total = tab_nav::tab_count(file_count, dir_count);

    let explorer_active = active_file.is_none() && active_dir.is_none();

    // RFC-104 §2: computed once per render, for every open tab, so a
    // position here is the one source `FileTabItem`/`DirTabItem` below and
    // the window title (app.rs) both read from - they can never disagree
    // on which tabs currently collide.
    let (file_contexts, dir_contexts) = state::tab_labels::contexts(&store);

    rsx! {
        crate::keyboard::ControlZone { class: "tabbar",
            div {
                class: "tablist",
                role: "tablist",
                aria_label: t(lang, "open-tabs"),
                TabItem {
                    position: 0, total, file_count, dir_count, is_active: explorer_active,
                    aria_label: t(lang, "explorer"),
                    onclick: move |_| state::activate_tab_at(&mut store, 0, file_count, dir_count),
                    span { class: "tab-title",
                        span { class: "tab-title-text", {t(lang, "explorer")} }
                    }
                }
                for i in 0..file_count {
                    FileTabItem {
                        index: i, position: 1 + i, total, file_count, dir_count,
                        is_active: active_file == Some(i) && active_dir.is_none(),
                        context: file_contexts.get(i).cloned().flatten(),
                    }
                }
                for j in 0..dir_count {
                    DirTabItem {
                        index: j, position: 1 + file_count + j, total, file_count, dir_count,
                        is_active: active_dir == Some(j),
                        context: dir_contexts.get(j).cloned().flatten(),
                    }
                }
            }
            // RFC-089 §1: siblings of the tab list, never inside it, so
            // RFC-087's arrow-key navigation (scoped to `role="tablist"`'s
            // own children) cannot reach them — ordinary Tab stops after
            // the tab list instead. They replace the removed `Header`.
            // RFC-089, amended 2026-11-21 (handoff 105): *Settings* takes
            // the far end of the bar, after *? Shortcuts* — the order
            // carried over from the removed header and was never weighed
            // on its own. The DOM order is the Tab order, so this swap is
            // the whole fix; nothing about either button's own label,
            // accessible name, action or style changes.
            span { class: "spacer" }
            button {
                onclick: move |_| store.modal.set(Modal::KeyboardRef),
                aria_label: t(lang, "keyboard-shortcuts-ctrl"),
                "? " {t(lang, "shortcuts")}
            }
            button {
                onclick: move |_| store.modal.set(Modal::Settings),
                {t(lang, "settings")}
            }
        }
    }
}

/// The one `role="tab"` element every tab kind renders — markup, roving
/// tabindex, focus capture and the shared nav/Delete keydown handling live
/// here once; each kind supplies only its label and its own close action.
///
/// `close_button` renders as the tab's **sibling**, inside a plain,
/// role-less `.tab-slot` wrapper — never as the tab's DOM descendant. A
/// wrapper with no ARIA role is pruned from the accessibility tree, so the
/// tab still reaches the tablist as a direct accessible child; a plain
/// `<div>` carries no such exemption for *clickability*. Live AT-SPI
/// testing this release found that WebKitGTK's `do_action` resolves a
/// composite element's default action by walking its DOM descendants for
/// *any* clickable one, not by consulting ARIA roles or `aria-hidden` —
/// with the × button nested inside `role="tab"`, `do_action` on the tab
/// fired the close button instead of selecting the tab. Moving it out of
/// the DOM subtree, not merely out of the accessibility tree, is what
/// actually fixes it.
#[component]
fn TabItem(
    position: usize,
    total: usize,
    file_count: usize,
    dir_count: usize,
    is_active: bool,
    aria_label: String,
    onclick: EventHandler<()>,
    #[props(default)] on_delete: Option<EventHandler<()>>,
    #[props(default)] close_button: Option<Element>,
    /// RFC-104 §1: both full paths, already rendered by [`full_paths_text`].
    /// `None` for the Explorer tab, which this never applies to.
    #[props(default)]
    tooltip: Option<String>,
    children: Element,
) -> Element {
    let mut store = use_context::<Store>();
    let desc_id = format!("tab-desc-{position}");

    rsx! {
        div {
            class: "tab-slot",
            // Review 161: explicit, not relied-on-by-omission — WebKitGTK
            // prunes a role-less div from the accessibility tree on its
            // own (confirmed live, request 152), but Chromium (WebView2)
            // is untested here, and `role="none"` states the same intent
            // without depending on each engine's default for an unstyled
            // div specifically.
            role: "none",
            div {
                id: "tab-{position}",
                role: "tab",
                class: if is_active { "tab active" } else { "tab" },
                tabindex: if is_active { "0" } else { "-1" },
                aria_selected: if is_active { "true" } else { "false" },
                aria_label: "{aria_label}",
                title: if let Some(text) = &tooltip { "{text}" },
                aria_describedby: if tooltip.is_some() { "{desc_id}" },
                onmounted: move |e| { store.tab_handles.write().insert(position, e.data()); },
                onclick: move |_| onclick.call(()),
                onkeydown: move |e: Event<KeyboardData>| {
                    let target = match e.key() {
                        Key::ArrowLeft => Some(tab_nav::prev_position(position, total)),
                        Key::ArrowRight => Some(tab_nav::next_position(position, total)),
                        Key::Home => Some(tab_nav::home_position()),
                        Key::End => Some(tab_nav::end_position(total)),
                        Key::Delete => {
                            e.stop_propagation();
                            if let Some(on_delete) = on_delete {
                                on_delete.call(());
                            }
                            return;
                        }
                        _ => None,
                    };
                    if let Some(target) = target {
                        e.stop_propagation();
                        e.prevent_default();
                        state::activate_tab_at(&mut store, target, file_count, dir_count);
                        focus_handle(store.tab_handles.read().get(&target).cloned());
                    }
                },
                {children}
            }
            if let Some(btn) = close_button { {btn} }
            // RFC-104 §1: visually hidden (`.sr-only`, never display:none -
            // that would also drop it from the accessibility tree the
            // `aria-describedby` above points to), read after the name.
            if let Some(text) = &tooltip {
                span { id: "{desc_id}", class: "sr-only", "{text}" }
            }
        }
    }
}

#[component]
fn FileTabItem(
    index: usize,
    position: usize,
    total: usize,
    file_count: usize,
    dir_count: usize,
    is_active: bool,
    /// RFC-104 §2: the nearest folder that tells this tab apart from
    /// another open tab sharing its title, or `None` when the title alone
    /// is already unique. Computed once, for every open tab, by
    /// `TabBar` — never here, where only this one tab's paths are in
    /// scope.
    #[props(default)]
    context: Option<String>,
) -> Element {
    let mut store = use_context::<Store>();
    let lang = store.lang();

    let (title, is_dirty, is_loading, paths_text) = {
        let tabs = store.tabs.read();
        let Some(tab) = tabs.get(index) else {
            return rsx! {};
        };
        let dirty = tab.can_save && tab.merge.is_dirty();
        let loading = tab.state == crate::state::TabState::Loading;
        let merged = match &tab.launch_mode {
            crate::state::tab::CompareLaunchMode::MergeTool { merged } => Some(merged.as_path()),
            crate::state::tab::CompareLaunchMode::Normal => None,
        };
        let paths_text = full_paths_text(
            lang,
            tab.left_path.as_deref(),
            tab.right_path.as_deref(),
            merged,
        );
        (tab.title.clone(), dirty, loading, paths_text)
    };

    // RFC-087 §1: "not colour alone" — a dot or a spinner is decorative
    // (`aria_hidden`); the accessible name itself carries the state in
    // words, the same split F187's filter dot established.
    //
    // F235: `aria_label` is a plain OS/AT string, like the window title —
    // no markup support, so the name (title and context alike) is escaped
    // with `<U+XXXX>` here, not marked with `BidiText` (that's only for
    // the visible `span`s below). RFC-104 §2: "one label everywhere" - the
    // same `with_context` the window title (app.rs) calls.
    let escaped_title = forskscope_compare::escape_to_plain_marker(&title);
    let escaped_context = context
        .as_deref()
        .map(forskscope_compare::escape_to_plain_marker);
    let display_title = state::tab_labels::with_context(&escaped_title, escaped_context.as_deref());
    let label = if is_loading {
        format!("{display_title}, {}", t(lang, "loading-2"))
    } else if is_dirty {
        format!("{display_title}, {}", t(lang, "unsaved"))
    } else {
        display_title
    };

    rsx! {
        TabItem {
            position, total, file_count, dir_count, is_active,
            aria_label: label,
            tooltip: Some(paths_text),
            onclick: move |_| state::activate_tab_at(&mut store, position, file_count, dir_count),
            on_delete: move |_| {
                state::request_close_file_tab(&mut store, index);
                store.focus_active_tab();
            },
            close_button: rsx! {
                button {
                    class: "tab-close icon-btn",
                    tabindex: "-1",
                    // RFC-087 §1: "stay mouse-only" - see `TabItem`'s own
                    // doc comment for why this button is a sibling of the
                    // tab, not nested inside it.
                    aria_hidden: "true",
                    title: t(lang, "close-tab"),
                    onclick: move |e| {
                        e.stop_propagation();
                        // Loading tabs close without a dirty-check (RFC-065) —
                        // `request_close_file_tab` already makes that call.
                        state::request_close_file_tab(&mut store, index);
                    },
                    "×"
                }
            },
            span { class: "tab-title",
                if is_loading { span { class: "tab-loading-spinner", aria_hidden: "true", "⟳ " } }
                else if is_dirty { span { class: "dirty-dot", aria_hidden: "true", "●" } }
                span { class: "tab-title-text", BidiText { text: title.clone(), lang } }
                if let Some(ctx) = &context {
                    span { class: "tab-context",
                        span { class: "tab-context-sep", aria_hidden: "true", " · " }
                        span { class: "tab-context-text", BidiText { text: ctx.clone(), lang } }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dioxus::prelude::*;
    use forskscope_compare::{
        BomPresence, DiffOptions, FileKind, LoadedDocument, NewlineStyle, TextDocument,
        TextEncoding, compute_diff,
    };
    use forskscope_edit::MergeSession;
    use forskscope_edit::compare_prep::SaveCapability;
    use forskscope_ui_logic::{CompareTabId, LoadGeneration};

    use super::TabBar;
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

    /// A dirty tab titled "t" — mirrors `state::tab::tests::dirty_tab`,
    /// duplicated locally since that helper is private to its own module.
    fn dirty_tab() -> CompareTab {
        let left = text_doc("one\ntwo\n");
        let right = text_doc("one\nTWO\n");
        let diff_options = DiffOptions::default();
        let diff = compute_diff(left.diff_text(), right.diff_text(), diff_options);
        let hunk_id = diff
            .hunks
            .iter()
            .find(|h| h.kind.is_change())
            .expect("fixture must contain a change")
            .hunk_id;
        let mut merge = MergeSession::from_diff(&diff);
        merge.apply_left_to_right(hunk_id).unwrap();

        CompareTab {
            id: CompareTabId::new(1).unwrap(),
            load_generation: LoadGeneration::new(1).unwrap(),
            title: "t".into(),
            left_path: None,
            right_path: None,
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
            save_target: None,
            launch_mode: CompareLaunchMode::Normal,
        }
    }

    /// RFC-087 §1: a dirty tab's accessible name says "unsaved", only the
    /// active tab is a `Tab` stop (roving `tabindex`), and `aria-selected`
    /// marks which one that is. Falsify by removing any of: the ", unsaved"
    /// suffix in `FileTabItem`'s label, the `tabindex` ternary, or the
    /// `aria_selected` ternary in `TabItem` — each breaks a different
    /// assertion below.
    ///
    /// Does NOT cover `role="tab"`/`role="tablist"` themselves: those are
    /// static template content (literal strings in the `rsx!`), which
    /// produce no `Mutation::SetAttribute` for this harness to see — same
    /// limitation `settings::modal::tests::the_about_control_keeps_its_accessible_name`
    /// documents. Confirmed by reading the source (`tabs.rs`'s `rsx!`
    /// blocks) and by the live AT-SPI tree in the review response.
    #[test]
    fn the_tab_bar_marks_selection_and_a_dirty_tabs_name() {
        fn root() -> Element {
            let store = use_context_provider(|| {
                let mut store = Store::new(AppSettings::default(), Default::default(), false);
                store.tabs.write().push(dirty_tab());
                store.active.set(Some(0));
                store
            });
            let _ = store;
            rsx! { TabBar {} }
        }

        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        let attrs: Vec<(String, String)> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute { name, value, .. } => {
                    Some((name.to_string(), format!("{value:?}")))
                }
                _ => None,
            })
            .collect();

        let selected: Vec<&str> = attrs
            .iter()
            .filter(|(n, _)| n == "aria-selected")
            .map(|(_, v)| v.as_str())
            .collect();
        assert!(
            selected.iter().any(|v| v.contains("true")),
            "the active file tab must carry aria-selected=true, got {selected:?}"
        );
        assert!(
            selected.iter().any(|v| v.contains("false")),
            "the Explorer, not active here, must carry aria-selected=false, got {selected:?}"
        );

        let tabindexes: Vec<&str> = attrs
            .iter()
            .filter(|(n, _)| n == "tabindex")
            .map(|(_, v)| v.as_str())
            .collect();
        assert!(
            tabindexes
                .iter()
                .any(|v| v.contains('0') && !v.contains("-1")),
            "the active tab must be the one Tab stop (tabindex=0), got {tabindexes:?}"
        );
        assert!(
            tabindexes.iter().any(|v| v.contains("-1")),
            "the Explorer, not active here, must be tabindex=-1, got {tabindexes:?}"
        );

        let labels: Vec<&str> = attrs
            .iter()
            .filter(|(n, _)| n == "aria-label")
            .map(|(_, v)| v.as_str())
            .collect();
        assert!(
            labels.iter().any(|v| v.contains("unsaved")),
            "a dirty tab's accessible name must say it is unsaved, got {labels:?}"
        );
    }

    /// RFC-097 stage 3 §1: the tab bar's "?" gains visible "Shortcuts" text
    /// while keeping "Keyboard shortcuts (Ctrl+/)" as its accessible name
    /// (unchanged from before this handoff - no separate "Shortcuts"-only
    /// aria_label was introduced). Falsify by removing the explicit
    /// `aria_label` now that the button's text content changed: the
    /// assertion then fails (nothing names "Keyboard shortcuts (Ctrl+/)"
    /// anymore - the accessible name would silently become "? Shortcuts",
    /// the visible text, instead).
    #[test]
    fn the_shortcuts_button_keeps_its_existing_accessible_name() {
        fn root() -> Element {
            use_context_provider(|| Store::new(AppSettings::default(), Default::default(), false));
            rsx! { TabBar {} }
        }

        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        let labels: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "aria-label",
                    value,
                    ..
                } => Some(format!("{value:?}")),
                _ => None,
            })
            .collect();
        assert!(
            labels
                .iter()
                .any(|l| l.contains("Keyboard shortcuts (Ctrl+/)")),
            "got {labels:?}"
        );

        let texts: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|t| t.contains("Shortcuts")),
            "the button must show the word \"Shortcuts\", got {texts:?}"
        );
    }

    /// RFC-089, amended 2026-11-21 (handoff 105): *Settings* is the last of
    /// the two header buttons, after *? Shortcuts* — the DOM order is the
    /// Tab order, so this is checked on the mutation stream's own order:
    /// dioxus emits `CreateTextNode` for each button's dynamic label as it
    /// builds the tree top to bottom, so the "Shortcuts" text node's own
    /// index in the stream must come before "Settings"'s. Falsify by
    /// swapping the two buttons back in `TabBar`'s `rsx!`: the "Settings"
    /// text node would then come first, failing the assertion.
    #[test]
    fn settings_is_the_tab_bars_last_button() {
        fn root() -> Element {
            use_context_provider(|| Store::new(AppSettings::default(), Default::default(), false));
            rsx! { TabBar {} }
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

        let shortcuts_pos = texts
            .iter()
            .position(|t| t.contains("Shortcuts"))
            .expect("the Shortcuts button's own text must be present");
        let settings_pos = texts
            .iter()
            .position(|t| t.contains("Settings"))
            .expect("the Settings button's own text must be present");
        assert!(
            settings_pos > shortcuts_pos,
            "Settings must come after Shortcuts in DOM order, got texts {texts:?}"
        );
    }

    /// F235: a bidi control character in a file tab's own title never
    /// reaches the rendered page raw — the visible `.tab-title` text
    /// shows `BidiText`'s own marker instead, and the tab's `aria-label`
    /// shows the `<U+XXXX>` escape (no markup there, like the window
    /// title). Falsify by reverting `FileTabItem`'s `BidiText { text:
    /// title.clone(), lang }` back to a bare `"{title}"`: the raw
    /// character then reaches a `CreateTextNode` and this fails.
    #[test]
    fn a_bidi_control_character_in_the_file_tab_title_never_reaches_the_rendered_page_raw() {
        fn root() -> Element {
            let store = use_context_provider(|| {
                let mut tab = dirty_tab();
                tab.title = "invoice\u{202E}fdp.exe".to_string();
                let mut store = Store::new(AppSettings::default(), Default::default(), false);
                store.tabs.write().push(tab);
                store.active.set(Some(0));
                store
            });
            let _ = store;
            rsx! { TabBar {} }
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
            texts.iter().any(|t| t.contains("RLO")),
            "expected the RLO marker token among the rendered text nodes: {texts:?}"
        );

        let labels: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "aria-label",
                    value,
                    ..
                } => Some(format!("{value:?}")),
                _ => None,
            })
            .collect();
        assert!(
            !labels.iter().any(|l| l.contains('\u{202E}')),
            "the raw control character must never reach aria-label either: {labels:?}"
        );
        assert!(
            labels.iter().any(|l| l.contains("<U+202E>")),
            "expected the <U+202E> escape among the aria-label values: {labels:?}"
        );
    }

    /// F235: the same coverage, for a directory tab's own title (built by
    /// `state::dir_tab_title` from each root's own `file_name`).
    #[test]
    fn a_bidi_control_character_in_a_directory_tab_title_never_reaches_the_rendered_page_raw() {
        fn root() -> Element {
            let store = use_context_provider(|| {
                let mut store = Store::new(AppSettings::default(), Default::default(), false);
                store.dir_tabs.write().push((
                    std::path::PathBuf::from("/tmp/left"),
                    std::path::PathBuf::from("/tmp/invoice\u{202E}fdp.exe"),
                ));
                store.active_dir.set(Some(0));
                store
            });
            let _ = store;
            rsx! { TabBar {} }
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
            texts.iter().any(|t| t.contains("RLO")),
            "expected the RLO marker token among the rendered text nodes: {texts:?}"
        );

        let labels: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "aria-label",
                    value,
                    ..
                } => Some(format!("{value:?}")),
                _ => None,
            })
            .collect();
        assert!(
            !labels.iter().any(|l| l.contains('\u{202E}')),
            "the raw control character must never reach aria-label either: {labels:?}"
        );
        assert!(
            labels.iter().any(|l| l.contains("<U+202E>")),
            "expected the <U+202E> escape among the aria-label values: {labels:?}"
        );
    }

    /// RFC-104 §2/§Checks: "a bidi control character in a context folder" -
    /// the same F235 coverage as the two tests above, for the context span
    /// itself. Two file tabs share one title ("main.rs") so the labelling
    /// rule gives each a context; the first tab's differing ancestor folder
    /// carries a bidi control character. Falsify by reverting
    /// `FileTabItem`'s `BidiText { text: ctx.clone(), lang }` back to a
    /// bare `"{ctx}"`: the raw character then reaches a `CreateTextNode`
    /// and this fails.
    #[test]
    fn a_bidi_control_character_in_a_context_folder_never_reaches_the_rendered_page_raw() {
        fn root() -> Element {
            let store = use_context_provider(|| {
                let mut tab_a = dirty_tab();
                tab_a.id = CompareTabId::new(1).unwrap();
                tab_a.title = "main.rs".to_string();
                tab_a.left_path = Some(std::path::PathBuf::from(
                    "/tmp/invoice\u{202E}fdp.exe/main.rs",
                ));
                tab_a.right_path = Some(std::path::PathBuf::from("/tmp/b/main.rs"));
                let mut tab_b = dirty_tab();
                tab_b.id = CompareTabId::new(2).unwrap();
                tab_b.title = "main.rs".to_string();
                tab_b.left_path = Some(std::path::PathBuf::from("/tmp/c/main.rs"));
                tab_b.right_path = Some(std::path::PathBuf::from("/tmp/d/main.rs"));
                let mut store = Store::new(AppSettings::default(), Default::default(), false);
                store.tabs.write().push(tab_a);
                store.tabs.write().push(tab_b);
                store.active.set(Some(0));
                store
            });
            let _ = store;
            rsx! { TabBar {} }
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
            texts.iter().any(|t| t.contains("RLO")),
            "expected the RLO marker token among the rendered text nodes: {texts:?}"
        );
    }
}

#[component]
fn DirTabItem(
    index: usize,
    position: usize,
    total: usize,
    file_count: usize,
    dir_count: usize,
    is_active: bool,
    /// RFC-104 §2: see `FileTabItem`'s own doc on this prop - directory
    /// tabs follow the same rule, with the folders themselves.
    #[props(default)]
    context: Option<String>,
) -> Element {
    let mut store = use_context::<Store>();
    let lang = store.lang();

    let (title, paths_text) = {
        let tabs = store.dir_tabs.read();
        let Some((l, r)) = tabs.get(index) else {
            return rsx! {};
        };
        (
            state::dir_tab_title(l, r),
            full_paths_text(lang, Some(l), Some(r), None),
        )
    };

    // F235: `aria_label` is a plain AT string, no markup support, so the
    // name (title and context alike) is escaped with `<U+XXXX>` here; the
    // visible `span`s below mark it with `BidiText` instead. RFC-104 §2:
    // "one label everywhere" - the same `with_context` the window title
    // (app.rs) and `FileTabItem` call.
    let escaped_title = forskscope_compare::escape_to_plain_marker(&title);
    let escaped_context = context
        .as_deref()
        .map(forskscope_compare::escape_to_plain_marker);
    let aria_title = state::tab_labels::with_context(&escaped_title, escaped_context.as_deref());

    rsx! {
        TabItem {
            position, total, file_count, dir_count, is_active,
            aria_label: aria_title,
            tooltip: Some(paths_text),
            onclick: move |_| state::activate_tab_at(&mut store, position, file_count, dir_count),
            on_delete: move |_| {
                crate::state::close_dir_tab(&mut store, index);
                store.focus_active_tab();
            },
            close_button: rsx! {
                button {
                    class: "tab-close icon-btn",
                    tabindex: "-1",
                    // RFC-087 §1 / see `TabItem`'s doc comment.
                    aria_hidden: "true",
                    title: t(lang, "close-tab"),
                    onclick: move |e| {
                        e.stop_propagation();
                        crate::state::close_dir_tab(&mut store, index);
                    },
                    "×"
                }
            },
            span { class: "tab-title",
                "📁 ",
                span { class: "tab-title-text", BidiText { text: title.clone(), lang } }
                if let Some(ctx) = &context {
                    span { class: "tab-context",
                        span { class: "tab-context-sep", aria_hidden: "true", " · " }
                        span { class: "tab-context-text", BidiText { text: ctx.clone(), lang } }
                    }
                }
            }
        }
    }
}
