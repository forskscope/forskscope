//! Settings modal dialog: appearance, advanced options, and compare profiles
//! (RFC-009, RFC-057, RFC-063 C6).

use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;
use forskscope_ui_logic::{
    IgnoreListKind, add_entries, clamp_font_size, contrast_choices, current_entries, remove_entry,
    theme_choices,
};

use super::profile::AddProfileInline;
use super::{lf, lv, tf, tv};
use crate::i18n::t;
use crate::state::settings::{host_os, system_theme_offered};
use crate::state::{Contrast, Lang, Modal, Store};
use crate::ui::component::select_field::{SelectField, SelectFieldName, SelectOption};

/// Review 247 §2.1: every `SelectField` option list this dialog builds,
/// as its own named, pure function - rather than an inline `vec![]` only
/// the rendered page ever saw - so `select_field.rs`'s own test can walk
/// every one of them, for every real language, and fail if an option's
/// label grows past its own cap. One function per picker, named for the
/// picker, each taking only what the option *text* depends on (most take
/// only `lang`; none take live settings state, since the text a picker
/// offers never depends on which one is currently selected).
pub(crate) fn colour_vision_options(lang: Lang) -> Vec<SelectOption> {
    vec![
        SelectOption::new("standard", t(lang, "standard")),
        SelectOption::new("red-green-safe", t(lang, "red-green-safe-blue-and-orange")),
    ]
}

pub(crate) fn language_options() -> Vec<SelectOption> {
    vec![
        SelectOption::new("en", "English"),
        SelectOption::new("ja", "日本語"),
    ]
}

pub(crate) fn diff_font_family_options(lang: Lang) -> Vec<SelectOption> {
    vec![
        SelectOption::new("monospace", t(lang, "monospace-default")),
        SelectOption::new("sans-serif", t(lang, "sans-serif")),
        SelectOption::new("serif", t(lang, "serif")),
        SelectOption::new("courier-new", "Courier New"),
        SelectOption::new("consolas", "Consolas / Menlo"),
    ]
}

pub(crate) fn explorer_layout_options(lang: Lang) -> Vec<SelectOption> {
    vec![
        SelectOption::new("aligned", t(lang, "aligned")),
        SelectOption::new("compact", t(lang, "compact-no-spacer-rows-default")),
    ]
}

pub(crate) fn context_lines_options(lang: Lang) -> Vec<SelectOption> {
    vec![
        SelectOption::new("0", t(lang, "0-show-all")),
        SelectOption::new("3", t(lang, "3-default")),
        SelectOption::new("5", "5"),
        SelectOption::new("10", "10"),
    ]
}

/// RFC-099 §3: one ignore-list field (*Ignore file extensions* or *Ignore
/// directory names*), shown as badges with an input after them. `csv` is
/// this render's own current, committed value (read from `store.settings`
/// by the caller, not held locally) — `on_change` is called with the new
/// text to store and persist on every add or remove; there is nothing
/// left to debounce (F136's own module doc; `forskscope-ui-logic::
/// settings::ignore_list`'s doc comment has the full reasoning), since
/// nothing here writes on a keystroke that isn't itself an add or a
/// remove.
#[component]
fn IgnoreListField(
    lang: Lang,
    label: String,
    label_id: String,
    placeholder: String,
    kind: IgnoreListKind,
    csv: String,
    on_change: EventHandler<String>,
) -> Element {
    let mut typed = use_signal(String::new);
    // RFC-099 §3, round 2 (review 218 §3): two separate signals, not one.
    // `live_message` backs the screen-reader-only region below, which
    // stays mounted (empty) from the very first render — a region
    // inserted together with its own first message is reliably announced
    // as a *change* only the second time onward, found live in review
    // 218's own harness, so the live region itself must already exist
    // before the first add. `duplicate_notice` is sighted-only: the
    // *visible* line is "Already in the list" alone — the badge itself
    // already shows an add or a remove, so repeating that in text is
    // noise a sighted user doesn't need.
    let mut live_message = use_signal(String::new);
    let mut duplicate_notice = use_signal(|| false);
    let entries = current_entries(&csv, kind);

    let mut try_add = move |raw: String, csv: String| {
        let outcome = add_entries(&csv, &raw, kind);
        if !outcome.added.is_empty() {
            on_change.call(outcome.csv);
            live_message.set(format!(
                "{}: {}",
                t(lang, "added"),
                outcome.added.join(", ")
            ));
            duplicate_notice.set(false);
        } else if !outcome.duplicates.is_empty() {
            live_message.set(t(lang, "already-in-the-list"));
            duplicate_notice.set(true);
        }
        typed.set(String::new());
    };

    rsx! {
        div { class: "field ignore-list-field",
            span { id: "{label_id}", {label} }
            div { class: "ignore-badges",
                ul { class: "ignore-badge-list",
                    for entry in entries {
                        li { class: "ignore-badge", key: "{entry}",
                            span { "{entry}" }
                            button {
                                class: "icon-btn",
                                aria_label: format!("{} {entry}", t(lang, "remove")),
                                onclick: {
                                    let entry = entry.clone();
                                    let csv = csv.clone();
                                    move |_| {
                                        on_change.call(remove_entry(&csv, &entry, kind));
                                        live_message.set(format!("{}: {entry}", t(lang, "removed")));
                                        duplicate_notice.set(false);
                                    }
                                },
                                "×"
                            }
                        }
                    }
                }
                input {
                    r#type: "text",
                    "aria-labelledby": "{label_id}",
                    placeholder: "{placeholder}",
                    value: "{typed}",
                    oninput: {
                        let csv = csv.clone();
                        move |e: Event<FormData>| {
                            // Review 218 §3 / review 219 §2: cleared on
                            // every keystroke, not only a successful add —
                            // "Already in the list" describes the text as
                            // typed a moment ago, not the text now being
                            // changed. `live_message` goes with it:
                            // without this, typing the same duplicate
                            // twice in a row (with at least one keystroke
                            // of its own between them, as retyping the
                            // same text always has) left the live
                            // region's text unchanged the second time,
                            // so there was nothing to announce as a
                            // change.
                            duplicate_notice.set(false);
                            live_message.set(String::new());
                            let value = e.value();
                            if value.contains(',') {
                                try_add(value, csv.clone());
                            } else {
                                typed.set(value);
                            }
                        }
                    },
                    onkeydown: {
                        let csv = csv.clone();
                        move |e: Event<KeyboardData>| {
                            // `value` must be its own statement: `peek()`'s
                            // borrow guard is a temporary of the full
                            // enclosing statement, otherwise, so it would
                            // still be held (a live `Ref`) while `try_add`
                            // tries its own `.set()` inside the same call -
                            // found live, a real `AlreadyBorrowed` panic
                            // the type system alone never catches.
                            let value = typed.peek().clone();
                            if e.key() == Key::Enter && !value.trim().is_empty() {
                                e.prevent_default();
                                try_add(value, csv.clone());
                            }
                        }
                    },
                    onblur: {
                        let csv = csv.clone();
                        move |_| {
                            let value = typed.peek().clone();
                            if !value.trim().is_empty() {
                                try_add(value, csv.clone());
                            }
                        }
                    },
                }
            }
            // Always mounted, even with nothing to say yet (review 218
            // §3) — a region a screen reader already knows about is
            // reliably announced on a text *change*; one inserted
            // together with its first message is not.
            p { class: "sr-only", role: "status", "aria-live": "polite", "{live_message}" }
            if *duplicate_notice.read() {
                p { class: "ignore-list-notice", "aria-hidden": "true", {t(lang, "already-in-the-list")} }
            }
        }
    }
}

#[component]
pub fn SettingsModal() -> Element {
    let mut store = use_context::<Store>();
    let lang = store.lang();
    let cur = store.settings.read().cloned();

    let mut show_new_profile = use_signal(|| false);
    // Progressive disclosure: Advanced hidden by default (RFC-063 C6).
    let mut show_advanced = use_signal(|| false);

    rsx! {
        div { class: "scrim", role: "dialog", aria_modal: "true", aria_label: t(lang, "settings"),
            tabindex: "-1",
            onclick: move |_| store.modal.set(Modal::None),
            onkeydown: move |e: Event<KeyboardData>| {
                // RFC-060/handoff 020 §5: swallow every key, not just Escape. This
                // wrapper's own Escape-close is not needed for correctness even
                // without this call: app.rs's own modal-open guard also closes any
                // open, non-recovery modal on Escape. (Review 092 §5: the two
                // mechanisms produce the same outcome — this is not "app.rs already
                // saw the keypress," since the old code's own stop_propagation()
                // meant it never did.) Kept anyway, for construction-based
                // uniformity with the other three surfaces and as a guard against a
                // future key handled here without its own.
                crate::keyboard::swallow_when_typing(&e);
                if e.key() == dioxus::html::input_data::keyboard_types::Key::Escape {
                    store.modal.set(Modal::None);
                }
            },
            div { class: "modal", onclick: move |e| e.stop_propagation(),
                // Header row: title + About button (RFC-057).
                div { class: "modal-header-row",
                    h2 { id: "settings-title", {t(lang, "settings")} }
                    // The control inherits the shared button style on purpose: F150
                    // had cancelled it, so the control was invisible as a button.
                    button {
                        title: t(lang, "about-forskscope"),
                        aria_label: t(lang, "about-forskscope"),
                        onclick: move |_| store.modal.set(Modal::About),
                        "ℹ"
                    }
                }
                // RFC-091 §3: "A Settings change says the same next to it" -
                // the status bar's own "Private: nothing is saved" repeated
                // here, so a change made from inside this dialog is not
                // mistaken for one that will survive the run.
                if crate::startup_mode::is_private() {
                    p { class: "notice", {t(lang, "private-nothing-is-saved")} }
                }

                // ── Appearance ────────────────────────────────────────────────
                // RFC-097 stage 1 (handoff 095 §2): first item of the group.
                // Handoff 095's own measurement (reply 177, review 199)
                // found no *System* choice belongs here — the platform
                // already applies its own text scale automatically, so this
                // is a plain, relative scale on top of whatever that is.
                div { class: "field",
                    label { r#for: "settings-text-size", {t(lang, "text-size")} }
                    SelectField {
                        name: SelectFieldName::LabelledBy("settings-text-size".to_string()),
                        value: cur.text_size.to_string(),
                        aria_describedby: "text-size-help",
                        options: forskscope_desktop::settings::display::TEXT_SIZE_STEPS
                            .iter()
                            .map(|s| SelectOption::new(s.to_string(), format!("{s}%")))
                            .collect::<Vec<_>>(),
                        onchange: move |v: String| {
                            if let Ok(n) = v.parse::<u32>() {
                                store.settings.write().text_size =
                                    forskscope_desktop::settings::display::nearest_text_size_step(n);
                                super::persist(store);
                            }
                        },
                    }
                }
                // RFC-097 stage 3 §6: a visible line, not a `title` tooltip a
                // sighted user who never hovers would never see (review 203).
                p { class: "field-help", id: "text-size-help",
                    {t(lang, "enlarges-everything-in-forskscope-on-top-of-your-system-s")}
                }
                div { class: "field",
                    label { r#for: "settings-theme", {t(lang, "theme")} }
                    SelectField {
                        name: SelectFieldName::LabelledBy("settings-theme".to_string()),
                        value: tv(cur.theme).to_string(),
                        options: {
                            let offered = system_theme_offered(
                                host_os(),
                                store.system_color_scheme.read().is_some(),
                            );
                            // RFC-097 stage 2 §2.1 / review 211 §3: a saved
                            // System that isn't offered *this session* must
                            // still be listed, selected, with a label saying
                            // what actually renders - never silently dropped,
                            // which would show Dark as selected while the
                            // persisted value still says system.
                            let saved_unavailable_system =
                                !offered && cur.theme == crate::state::Theme::System;
                            theme_choices(offered, saved_unavailable_system)
                                .into_iter()
                                .map(|c| SelectOption::new(c.value, t(lang, c.label)))
                                .collect::<Vec<_>>()
                        },
                        onchange: move |v: String| {
                            store.settings.write().theme = tf(&v);
                            super::persist(store);
                        },
                    }
                }
                // RFC-097 stage 2 §2.2, directly under Theme, the same
                // placement RFC-088 gave Colour vision ("a user who needs
                // it must find it without knowing it exists").
                div { class: "field",
                    label { r#for: "settings-contrast", {t(lang, "contrast")} }
                    SelectField {
                        name: SelectFieldName::LabelledBy("settings-contrast".to_string()),
                        value: cur.contrast.as_str().to_string(),
                        options: contrast_choices().into_iter()
                            .map(|c| SelectOption::new(c.value, t(lang, c.label)))
                            .collect::<Vec<_>>(),
                        onchange: move |v: String| {
                            store.settings.write().contrast =
                                Contrast::from_id(&v).unwrap_or_default();
                            super::persist(store);
                        },
                    }
                }
                div { class: "field",
                    label { r#for: "settings-colour-vision", {t(lang, "colour-vision")} }
                    SelectField {
                        name: SelectFieldName::LabelledBy("settings-colour-vision".to_string()),
                        value: cur.colour_vision.as_str().to_string(),
                        options: colour_vision_options(lang),
                        onchange: move |v: String| {
                            store.settings.write().colour_vision =
                                crate::state::ColourVision::from_id(&v).unwrap_or_default();
                            super::persist(store);
                        },
                    }
                }
                div { class: "field",
                    label { r#for: "settings-language", {t(lang, "language")} }
                    SelectField {
                        name: SelectFieldName::LabelledBy("settings-language".to_string()),
                        value: lv(cur.language).to_string(),
                        options: language_options(),
                        onchange: move |v: String| {
                            store.settings.write().language = lf(&v);
                            super::persist(store);
                        },
                    }
                }
                div { class: "field",
                    span { {t(lang, "diff-font-size")} }
                    input {
                        r#type: "number", min: "8", max: "32",
                        value: "{cur.diff_font_size}",
                        onchange: move |e| {
                            if let Ok(n) = e.value().parse::<u32>() {
                                store.settings.write().diff_font_size = u32::from(clamp_font_size(n));
                                super::persist(store);
                            }
                        }
                    }
                }
                div { class: "field",
                    label { r#for: "settings-diff-font-family", {t(lang, "diff-font-family")} }
                    {
                        let ff_value = match cur.diff_font_family {
                            crate::state::DiffFontFamily::Monospace  => "monospace",
                            crate::state::DiffFontFamily::SansSerif  => "sans-serif",
                            crate::state::DiffFontFamily::Serif      => "serif",
                            crate::state::DiffFontFamily::CourierNew => "courier-new",
                            crate::state::DiffFontFamily::Consolas   => "consolas",
                        };
                        rsx! {
                            SelectField {
                                name: SelectFieldName::LabelledBy("settings-diff-font-family".to_string()),
                                value: ff_value.to_string(),
                                options: diff_font_family_options(lang),
                                onchange: move |v: String| {
                                    use crate::state::DiffFontFamily;
                                    let ff = match v.as_str() {
                                        "sans-serif"  => DiffFontFamily::SansSerif,
                                        "serif"       => DiffFontFamily::Serif,
                                        "courier-new" => DiffFontFamily::CourierNew,
                                        "consolas"    => DiffFontFamily::Consolas,
                                        _             => DiffFontFamily::Monospace,
                                    };
                                    store.settings.write().diff_font_family = ff;
                                    super::persist(store);
                                },
                            }
                        }
                    }
                }

                // ── Advanced disclosure toggle ─────────────────────────────────
                button {
                    class: "advanced-toggle",
                    onclick: move |_| { let v = *show_advanced.read(); show_advanced.set(!v); },
                    if *show_advanced.read() { "▾ " {t(lang, "hide-advanced")} }
                    else                     { "▸ " {t(lang, "advanced")} }
                }

                if *show_advanced.read() {
                    // F228: a real `<label for>` names the checkbox (the
                    // words become its accessible name, no bare
                    // "checkbox" announcement) and are part of its own
                    // click target natively, no handler of its own
                    // needed. A `<label>` merely *wrapping* the input
                    // was tried first and reverted: RFC-098's own
                    // hit-area check unions an `<input>` with exactly a
                    // `label[for="<id>"]`, never a wrapping one, so the
                    // finding stayed - `for`/`id` is what the check
                    // (and native screen readers) both already know.
                    div { class: "field",
                        label { r#for: "binary-cmp-checkbox", {t(lang, "enable-binary-comparison")} }
                        input {
                            r#type: "checkbox",
                            id: "binary-cmp-checkbox",
                            checked: cur.enable_binary_comparison,
                            aria_describedby: "binary-cmp-help",
                            onchange: move |e| {
                                store.settings.write().enable_binary_comparison = e.checked();
                                super::persist(store);
                            }
                        }
                    }
                    p { class: "field-help", id: "binary-cmp-help",
                        {t(lang, "when-off-binary-files-cannot-be-compared-and-are-shown-as")}
                    }
                    div { class: "field",
                        label { r#for: "settings-explorer-layout", {t(lang, "explorer-layout")} }
                        {
                            let layout_value = if cur.explorer_compact { "compact" } else { "aligned" };
                            rsx! {
                                SelectField {
                                    name: SelectFieldName::LabelledBy("settings-explorer-layout".to_string()),
                                    value: layout_value.to_string(),
                                    options: explorer_layout_options(lang),
                                    onchange: move |v: String| {
                                        store.settings.write().explorer_compact = v == "compact";
                                        super::persist(store);
                                    },
                                }
                            }
                        }
                    }
                    div { class: "field",
                        label { r#for: "remember-dirs-checkbox", {t(lang, "remember-explorer-directories")} }
                        input {
                            r#type: "checkbox",
                            id: "remember-dirs-checkbox",
                            checked: cur.remember_explorer_dirs,
                            aria_describedby: "remember-dirs-help",
                            onchange: move |e| {
                                let on = e.checked();
                                {
                                    let mut s = store.settings.write();
                                    s.remember_explorer_dirs = on;
                                    // Turning the feature off clears any stored locations so
                                    // they are not silently retained on disk.
                                    if !on {
                                        s.last_left_dir = None;
                                        s.last_right_dir = None;
                                    }
                                }
                                super::persist(store);
                            }
                        }
                    }
                    p { class: "field-help", id: "remember-dirs-help",
                        {t(lang, "when-on-the-explorer-reopens-the-last-directory-shown-in")}
                    }
                    div { class: "field",
                        label { r#for: "settings-context-lines", {t(lang, "context-lines")} }
                        {
                            let context_lines = cur.context_lines;
                            rsx! {
                                SelectField {
                                    name: SelectFieldName::LabelledBy("settings-context-lines".to_string()),
                                    value: context_lines.to_string(),
                                    options: context_lines_options(lang),
                                    onchange: move |v: String| {
                                        if let Ok(n) = v.parse::<usize>() {
                                            store.settings.write().context_lines = n;
                                            super::persist(store);
                                        }
                                    },
                                }
                            }
                        }
                    }

                    // ── Ignore patterns (RFC-056; badges, RFC-099 §3) ──────────
                    IgnoreListField {
                        lang,
                        label: t(lang, "ignore-file-extensions"),
                        label_id: "ignore-extensions-label",
                        placeholder: t(lang, "add-an-extension-no-dot-needed"),
                        kind: IgnoreListKind::Extension,
                        csv: cur.ignore_extensions.clone(),
                        on_change: move |value| {
                            store.settings.write().ignore_extensions = value;
                            super::persist(store);
                        },
                    }
                    IgnoreListField {
                        lang,
                        label: t(lang, "ignore-directory-names"),
                        label_id: "ignore-dirs-label",
                        placeholder: t(lang, "add-a-folder-name-or-pattern"),
                        kind: IgnoreListKind::DirPattern,
                        csv: cur.ignore_dirs.clone(),
                        on_change: move |value| {
                            store.settings.write().ignore_dirs = value;
                            super::persist(store);
                        },
                    }
                    // F149: hidden entries are shown by default; this hides them —
                    // in the Explorer tree and in every comparison that reads a
                    // directory (recursive compare, Deep Compare, RFC-080 tier 1),
                    // not only the tree. The help line below says so, per the
                    // handoff: this is not a display-only setting.
                    div { class: "field",
                        label { r#for: "hide-dotfiles-checkbox", {t(lang, "hide-hidden-files")} }
                        input {
                            r#type: "checkbox",
                            id: "hide-dotfiles-checkbox",
                            checked: cur.hide_dotfiles,
                            aria_describedby: "hide-dotfiles-help",
                            onchange: move |e| {
                                store.settings.write().hide_dotfiles = e.checked();
                                super::persist(store);
                            }
                        }
                    }
                    p { class: "field-help", id: "hide-dotfiles-help",
                        {t(lang, "also-excludes-hidden-files-and-folders-from-comparisons")}
                    }

                    // ── Compare profiles (RFC-087 §3: a radio group) ───────────
                    div { class: "field",
                        span { {t(lang, "compare-profiles")} }
                        div {
                            class: "profile-list",
                            role: "radiogroup",
                            aria_label: t(lang, "active-compare-profile"),
                            for (i, p) in cur.profiles.iter().enumerate() {
                                div {
                                    class: if cur.active_profile == i { "profile-row active" } else { "profile-row" },
                                    input {
                                        r#type: "radio",
                                        class: "profile-radio",
                                        id: "profile-radio-{i}",
                                        name: "active-compare-profile",
                                        checked: cur.active_profile == i,
                                        onchange: move |_| crate::state::select_profile(&mut store, i),
                                    }
                                    label {
                                        class: "profile-name",
                                        r#for: "profile-radio-{i}",
                                        if cur.active_profile == i { "▸ " } else { "  " }
                                        "{p.name}"
                                    }
                                    if !p.built_in {
                                        button {
                                            class: "profile-delete icon-btn",
                                            title: t(lang, "delete-profile"),
                                            aria_label: t(lang, "delete-profile"),
                                            onclick: move |_| crate::state::remove_profile(&mut store, i),
                                            "×"
                                        }
                                    }
                                }
                            }
                            if !*show_new_profile.read() {
                                button {
                                    class: "new-profile-btn",
                                    onclick: move |_| show_new_profile.set(true),
                                    {t(lang, "new-profile")}
                                }
                            } else {
                                AddProfileInline { on_done: move |_| show_new_profile.set(false) }
                            }
                        }
                    }
                } // end show_advanced

                div { class: "actions",
                    button {
                        autofocus: true,
                        onclick: move |_| store.modal.set(Modal::None),
                        {t(lang, "close")}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppSettings;

    /// F150, reversed: the About control keeps its accessible name and title,
    /// which are dynamic attributes this harness can see. Falsify by removing
    /// `aria_label`: the assertion fails. It does NOT cover the absence of a
    /// class, glyph or static style: those are template content, which the
    /// mutations here do not carry (checked by reading the source and in the app).
    #[test]
    fn the_about_control_keeps_its_accessible_name() {
        fn root() -> Element {
            use_context_provider(|| Store::new(AppSettings::default(), Default::default(), false));
            rsx! {
                SettingsModal {}
            }
        }

        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        // `title` carries the same text, so only the `aria-label` attribute
        // itself is checked, by name.
        let labels: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute { name, value, .. }
                    if name.contains("label") =>
                {
                    Some(format!("{value:?}"))
                }
                _ => None,
            })
            .collect();

        assert!(
            labels.iter().any(|a| a.contains("About ForskScope")),
            "the About control must keep its accessible name, got {labels:?}"
        );
    }

    /// Review 200 §4: the *Text size* field must show whatever
    /// `store.settings.text_size` holds — including a value a keyboard
    /// shortcut just wrote, not the modal's own default — since Ctrl+=/
    /// Ctrl+-/Ctrl+0 now work while Settings is open. This checks the half
    /// a unit test can see: the `<select>`'s own `value` attribute (a
    /// dynamic, interpolated string, so it is a real `SetAttribute`
    /// mutation here, the same as `aria-label` above) reflects a
    /// non-default `AppSettings.text_size` at mount, rather than a
    /// hardcoded 100 — a stand-in for "the dialog re-renders after the
    /// shortcut mutates the store", which this harness has no established
    /// way to simulate (no test in this crate re-renders after a later
    /// signal write; every one constructs the initial state it checks, the
    /// same shape `move_together_aria_pressed_is_true_when_sync_is_on` and
    /// its `_off` counterpart use in `explorer/filter.rs`).
    #[test]
    fn the_text_size_field_reflects_a_non_default_setting() {
        fn root() -> Element {
            let settings = AppSettings {
                text_size: 125,
                ..AppSettings::default()
            };
            use_context_provider(|| Store::new(settings, Default::default(), false));
            rsx! {
                SettingsModal {}
            }
        }

        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        let values: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute { name, value, .. } if *name == "value" => {
                    Some(format!("{value:?}"))
                }
                _ => None,
            })
            .collect();

        assert!(
            values.iter().any(|v| v.contains("125")),
            "the Text size select's value must reflect text_size=125, got {values:?}"
        );
    }

    /// RFC-097 stage 3 §6: the *Text size* help sentence is a visible line
    /// linked by `aria-describedby`, not a `title` tooltip - checked
    /// end-to-end (the `<select>`'s own attribute, the id it points at, and
    /// that the `<p>` carrying that id is actually rendered with the help
    /// text), not just that neither attribute is literally named `title`
    /// somewhere in the file. Falsify by reverting `SelectField`'s
    /// `aria_describedby` back to `title`: the first assertion then fails
    /// (no `aria-describedby` attribute at all).
    #[test]
    fn the_text_size_help_is_linked_not_only_a_tooltip() {
        fn root() -> Element {
            use_context_provider(|| Store::new(AppSettings::default(), Default::default(), false));
            rsx! { SettingsModal {} }
        }

        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        let describedby: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "aria-describedby",
                    value,
                    ..
                } => Some(format!("{value:?}")),
                _ => None,
            })
            .collect();
        assert!(
            describedby.iter().any(|v| v.contains("text-size-help")),
            "the Text size select must carry aria-describedby=\"text-size-help\", got {describedby:?}"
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
            texts
                .iter()
                .any(|t| t.starts_with("Enlarges everything in ForskScope")),
            "the linked help text itself must actually be rendered, got {texts:?}"
        );
    }

    /// Review 218 §3: the ignore-list live region is mounted — empty —
    /// from the very first render, and holds the real announcement after
    /// a real add, driven through the actual `oninput` listener (not a
    /// hand call to a private closure), the same `handle_event` mechanism
    /// `dioxus-core`'s own `event_propagation.rs` test uses. Falsify by
    /// reverting the live region to the old `if let Some(msg) = ...`
    /// shape: the first assertion (a `CreateTextNode` with an empty
    /// value, present at the very first mount) fails, since that shape
    /// renders no such node until the first message exists.
    #[test]
    fn the_ignore_list_live_region_is_always_present_and_updates_on_add() {
        use dioxus::html::{PlatformEventData, SerializedFormData};
        use dioxus_core::ElementId;
        use std::any::Any;
        use std::rc::Rc;

        set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));

        fn root() -> Element {
            let csv = use_signal(String::new);
            rsx! {
                IgnoreListField {
                    lang: Lang::En,
                    label: "Ignore file extensions".to_string(),
                    label_id: "test-ignore-extensions".to_string(),
                    placeholder: "Add an extension".to_string(),
                    kind: IgnoreListKind::Extension,
                    csv: csv.read().clone(),
                    on_change: move |v: String| csv.clone().set(v),
                }
            }
        }

        let mut dom = VirtualDom::new(root);
        let first = dom.rebuild_to_vec();

        // The live region exists, with an empty text node, before any
        // add — not absent, the way the old `if let Some(msg)` shape
        // left it until the first message.
        let empty_text_ids: Vec<ElementId> = first
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::CreateTextNode { value, id } if value.is_empty() => {
                    Some(*id)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            empty_text_ids.len(),
            1,
            "expected exactly one empty text node (the live region) at first mount, got {:?}",
            first.edits
        );
        let live_region_text_id = empty_text_ids[0];

        let input_id = first
            .edits
            .iter()
            .find_map(|m| match m {
                dioxus_core::Mutation::NewEventListener { name, id } if name == "input" => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("the input must register an oninput listener");

        // Drive the real listener, as the browser would: an `input`
        // event carrying a comma, which `IgnoreListField`'s own
        // `oninput` routes straight to `try_add`.
        let event = Event::new(
            Rc::new(PlatformEventData::new(Box::new(SerializedFormData::new(
                "tmp, log".to_string(),
                Vec::new(),
            )))) as Rc<dyn Any>,
            true,
        );
        dom.runtime().handle_event("input", event, input_id);
        let after_add = dom.render_immediate_to_vec();

        let live_region_text_after_add = after_add.edits.iter().find_map(|m| match m {
            dioxus_core::Mutation::SetText { value, id } if *id == live_region_text_id => {
                Some(value.clone())
            }
            _ => None,
        });
        assert_eq!(
            live_region_text_after_add.as_deref(),
            Some("Added: tmp, log"),
            "the live region must hold the real announcement after a real add, got {after_add:?}"
        );
    }

    /// Review 219 §2: typing the same duplicate twice left the live
    /// region's own text unchanged the second time ("Already in the
    /// list" both times), so there was nothing for a screen reader to
    /// announce as a change. `oninput` now clears `live_message` (not
    /// only `duplicate_notice`) on every keystroke, so retyping the same
    /// text — at least one keystroke of its own, every real retype has
    /// one — commits the clear in its own render before the repeated
    /// add's own render sets the message again. Falsify by reverting
    /// that one line: the second `SetText` assertion below finds none
    /// (the signal's value never actually changes from the first
    /// duplicate's, so Dioxus emits no mutation for it).
    ///
    /// Scope: this covers retyping, the realistic path (every `onblur`/
    /// `onkeydown` add is already preceded by an `oninput` of its own,
    /// which is where the clear lives). It does *not* cover two whole-
    /// string `oninput` events back to back with no keystroke between
    /// them (e.g. two full pastes) — the clear and the re-set then both
    /// land in the one render Dioxus coalesces, so the net value never
    /// changes and nothing is announced the second time. Found and left
    /// open; narrow enough, and distant enough from how a person
    /// actually types, not to hold up this fix.
    #[test]
    fn the_ignore_list_live_region_announces_a_repeated_duplicate() {
        use dioxus::html::{PlatformEventData, SerializedFormData};
        use std::any::Any;
        use std::rc::Rc;

        set_event_converter(Box::new(dioxus::html::SerializedHtmlEventConverter));

        fn root() -> Element {
            // Seeded with "tmp" already in the list, so every add below is
            // a duplicate from the first one.
            let csv = use_signal(|| "tmp".to_string());
            rsx! {
                IgnoreListField {
                    lang: Lang::En,
                    label: "Ignore file extensions".to_string(),
                    label_id: "test-ignore-extensions".to_string(),
                    placeholder: "Add an extension".to_string(),
                    kind: IgnoreListKind::Extension,
                    csv: csv.read().clone(),
                    on_change: move |v: String| csv.clone().set(v),
                }
            }
        }

        let mut dom = VirtualDom::new(root);
        let first = dom.rebuild_to_vec();
        let live_region_text_id = first
            .edits
            .iter()
            .find_map(|m| match m {
                dioxus_core::Mutation::CreateTextNode { value, id } if value.is_empty() => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("the live region's own empty text node must exist at first mount");
        let input_id = first
            .edits
            .iter()
            .find_map(|m| match m {
                dioxus_core::Mutation::NewEventListener { name, id } if name == "input" => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("the input must register an oninput listener");

        // Each keystroke is its own `input` event, as a real browser sends
        // them — "t", "tm", "tmp", "tmp," — not one event with the whole
        // string, so the clear-then-set each do happen in their own render.
        let mut send = |value: &str| {
            let event = Event::new(
                Rc::new(PlatformEventData::new(Box::new(SerializedFormData::new(
                    value.to_string(),
                    Vec::new(),
                )))) as Rc<dyn Any>,
                true,
            );
            dom.runtime().handle_event("input", event, input_id);
            dom.render_immediate_to_vec()
        };

        for partial in ["t", "tm", "tmp"] {
            send(partial);
        }
        let after_first_duplicate = send("tmp,");
        let first_text = after_first_duplicate.edits.iter().find_map(|m| match m {
            dioxus_core::Mutation::SetText { value, id } if *id == live_region_text_id => {
                Some(value.clone())
            }
            _ => None,
        });
        assert_eq!(
            first_text.as_deref(),
            Some("Already in the list"),
            "the first duplicate must announce, got {after_first_duplicate:?}"
        );

        for partial in ["t", "tm", "tmp"] {
            send(partial);
        }
        let after_second_duplicate = send("tmp,");
        let second_text = after_second_duplicate.edits.iter().find_map(|m| match m {
            dioxus_core::Mutation::SetText { value, id } if *id == live_region_text_id => {
                Some(value.clone())
            }
            _ => None,
        });
        assert_eq!(
            second_text.as_deref(),
            Some("Already in the list"),
            "the second, repeated duplicate must announce too (a real SetText \
             mutation, not just an unchanged value), got {after_second_duplicate:?}"
        );
    }

    /// Clicks the real *Advanced*/*Hide advanced* toggle through its own
    /// registered `onclick` listener (`dom.runtime().handle_event`, the
    /// same mechanism the ignore-list live-region test above already
    /// uses for `oninput`) - never a direct call to `show_advanced.set`,
    /// which would prove the signal works, not that the button's own
    /// listener is wired to it. Returns the mutations from opening it,
    /// which is when the three checkboxes below first render at all.
    fn open_advanced(
        dom: &mut VirtualDom,
        first: &dioxus_core::Mutations,
    ) -> dioxus_core::Mutations {
        use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
        use std::any::Any;
        use std::rc::Rc;

        set_event_converter(Box::new(SerializedHtmlEventConverter));

        // At first mount (before Advanced ever opens), the `onclick`
        // listeners appear in this exact DOM order: the scrim, the
        // modal's own `stop_propagation`, the *About* control, the
        // *Advanced* toggle itself, then the bottom *Close* button -
        // nothing else is clickable yet (every other control inside
        // Advanced doesn't exist until it opens). The second-to-last one
        // is always the toggle, regardless of how many non-`onclick`
        // fields (`SelectField`s, mostly) sit between the top of the
        // dialog and it.
        let click_ids: Vec<dioxus_core::ElementId> = first
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::NewEventListener { name, id } if name == "click" => {
                    Some(*id)
                }
                _ => None,
            })
            .collect();
        let toggle_id =
            *click_ids.iter().rev().nth(1).expect(
                "expected at least the scrim, About, the toggle and Close to register onclick",
            );
        let event = Event::new(
            Rc::new(PlatformEventData::new(Box::new(
                SerializedMouseData::default(),
            ))) as Rc<dyn Any>,
            true,
        );
        dom.runtime().handle_event("click", event, toggle_id);
        dom.render_immediate_to_vec()
    }

    /// F228 (handoff 104): each checkbox's own accessible name comes from
    /// its wrapping `<label>`'s own text (RFC-009 §7's own i18n layer,
    /// `t(lang, ...)`), not a bare `aria-label` this harness could check
    /// directly — the words are a dynamic `CreateTextNode`, present once
    /// *Advanced* opens, in both languages the real i18n table carries.
    /// Falsify by renaming the English key with no matching Japanese
    /// entry added: `t()` falls back to the English key itself, making
    /// the Japanese assertion fail (a literal, untranslated string, not
    /// `i18n.rs`'s own Japanese text).
    #[test]
    fn each_checkbox_label_carries_its_own_words_in_both_languages() {
        fn text_nodes(m: &dioxus_core::Mutations) -> Vec<String> {
            m.edits
                .iter()
                .filter_map(|e| match e {
                    dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.clone()),
                    _ => None,
                })
                .collect()
        }

        for (lang, binary_cmp, remember_dirs, hide_dotfiles) in [
            (
                Lang::En,
                "Enable binary comparison",
                "Remember Explorer directories",
                "Hide hidden files",
            ),
            (
                Lang::Ja,
                "バイナリ比較を有効にする",
                "エクスプローラーのディレクトリを記憶する",
                "隠しファイルを非表示にする",
            ),
        ] {
            fn root(lang: Lang) -> Element {
                let settings = AppSettings {
                    language: lang,
                    ..AppSettings::default()
                };
                use_context_provider(|| Store::new(settings, Default::default(), false));
                rsx! { SettingsModal {} }
            }
            let mut vdom = VirtualDom::new_with_props(root, lang);
            let first = vdom.rebuild_to_vec();
            let opened = open_advanced(&mut vdom, &first);
            let texts = text_nodes(&opened);
            for (label, words) in [
                ("binary comparison", binary_cmp),
                ("remember dirs", remember_dirs),
                ("hide dotfiles", hide_dotfiles),
            ] {
                assert!(
                    texts.iter().any(|t| t == words),
                    "{label} ({lang:?}): expected {words:?} among the words Advanced \
                     renders, got {texts:?}"
                );
            }
        }
    }

    /// F228: the existing `onchange` handler on `enable_binary_comparison`
    /// still flips the real setting when a real `change` event reaches it
    /// — unchanged behaviour, re-confirmed here because the markup around
    /// it changed (a bare `<span>` named by nothing, to a real `<label
    /// for>` that is both its accessible name and, via RFC-098's own
    /// hit-area union, part of its own click target - the actual fix):
    /// giving the input an `id` and pairing it with the label's own
    /// `for` must not have detached the listener from the input itself.
    /// Falsify by wrapping the checkbox's own `onchange` in a condition
    /// that never fires: `enable_binary_comparison` then stays `false`
    /// after a real `change` event says `true`, failing the assertion.
    #[test]
    fn the_labelled_checkbox_still_toggles_the_real_setting() {
        use dioxus::html::{PlatformEventData, SerializedFormData};
        use std::any::Any;
        use std::rc::Rc;

        // F237: the real onchange handler below persists settings; without
        // this, config_file_path now panics instead of resolving the real
        // platform config folder.
        let config_home = std::env::temp_dir().join(format!(
            "fsk-ui-settings-modal-checkbox-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&config_home).unwrap();
        let _config_root = crate::state::ConfigRootOverrideGuard::set(config_home);

        // `Store::new` creates `Signal`s "in scope" at `ScopeId::ROOT`,
        // which needs a live runtime to register against - built inside
        // `root`, same as every other test in this file, never before
        // `VirtualDom::new` exists (a bare `fn() -> Element` besides,
        // with no capture allowed). `Store` is `Clone + Copy` (every
        // field is a `Signal`), so this thread-local - set once, the
        // first and only time `root` itself runs - hands back a handle
        // to the exact same underlying signals the real `onchange`
        // handler writes to, not a copy taken before the event ran;
        // each test runs on its own thread (`cargo test`'s own default),
        // so nothing else ever touches this cell.
        thread_local! {
            static STORE: std::cell::Cell<Option<Store>> = const { std::cell::Cell::new(None) };
        }
        fn root() -> Element {
            let store = Store::new(AppSettings::default(), Default::default(), false);
            STORE.set(Some(store));
            use_context_provider(move || store);
            rsx! { SettingsModal {} }
        }

        let mut vdom = VirtualDom::new(root);
        let first = vdom.rebuild_to_vec();
        let opened = open_advanced(&mut vdom, &first);

        let checkbox_id = opened
            .edits
            .iter()
            .find_map(|m| match m {
                dioxus_core::Mutation::NewEventListener { name, id } if name == "change" => {
                    Some(*id)
                }
                _ => None,
            })
            .expect("the binary-comparison checkbox must register an onchange listener");

        // `FormData::checked()` (dioxus-html) is `value().parse::<bool>()
        // .unwrap_or(false)` - "true" is how a real checked change event
        // communicates it, the same `SerializedFormData` shape the
        // ignore-list live-region test above already uses for `oninput`.
        let event = Event::new(
            Rc::new(PlatformEventData::new(Box::new(SerializedFormData::new(
                "true".to_string(),
                Vec::new(),
            )))) as Rc<dyn Any>,
            true,
        );
        vdom.runtime().handle_event("change", event, checkbox_id);
        let _ = vdom.render_immediate_to_vec();

        // Reading a `Signal` needs an active `RuntimeGuard`, which
        // `in_runtime` provides - a bare read outside it panics with
        // "must be called from inside a Dioxus runtime".
        let enabled = vdom.in_runtime(|| {
            let store = STORE.get().expect("root must have run and set STORE");
            store.settings.read().enable_binary_comparison
        });
        assert!(
            enabled,
            "a real change event (checked: true) must flip enable_binary_comparison"
        );
    }

    /// F231 (handoff 104): the fix itself is pure CSS (`.profile-name`'s
    /// own `min-height`/`align-self: stretch`, `03-components.css`) -
    /// the radio's own `onchange` handler was never touched, so this
    /// re-confirms it still selects the right profile through a real
    /// event, the same shape as
    /// `the_labelled_checkbox_still_toggles_the_real_setting` above for
    /// F228. The row filling to become the actual click target (what
    /// the fix changes) is a rendered-layout claim, not an event-wiring
    /// one — RFC-098's own hit-area check is the evidence
    /// for that half, named in this handoff's own evidence plan, not a
    /// unit test's to repeat.
    #[test]
    fn selecting_the_second_profile_still_updates_the_real_setting() {
        use dioxus::html::{PlatformEventData, SerializedFormData};
        use std::any::Any;
        use std::rc::Rc;

        // F237: the real onchange handler below persists settings; without
        // this, config_file_path now panics instead of resolving the real
        // platform config folder.
        let config_home = std::env::temp_dir().join(format!(
            "fsk-ui-settings-modal-profile-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&config_home).unwrap();
        let _config_root = crate::state::ConfigRootOverrideGuard::set(config_home);

        thread_local! {
            static STORE2: std::cell::Cell<Option<Store>> = const { std::cell::Cell::new(None) };
        }
        fn root() -> Element {
            let mut settings = AppSettings::default();
            // Exactly two profiles, regardless of how many built-in ones
            // `AppSettings::default()` ships today - the second profile's
            // own radio is then unambiguously index 1, the assertion
            // below.
            settings.profiles.truncate(1);
            let mut second = settings
                .profiles
                .first()
                .expect("AppSettings::default() ships at least one built-in profile")
                .clone();
            second.name = "Second".to_string();
            second.built_in = false;
            settings.profiles.push(second);
            let store = Store::new(settings, Default::default(), false);
            STORE2.set(Some(store));
            use_context_provider(move || store);
            rsx! { SettingsModal {} }
        }

        let mut vdom = VirtualDom::new(root);
        let first = vdom.rebuild_to_vec();
        let opened = open_advanced(&mut vdom, &first);

        // The two profile radios' own `onchange` listeners are the last
        // "change" listeners Advanced registers (every checkbox and
        // `SelectField` above the profile list in DOM order registers
        // one too) - the second profile's own radio is the very last.
        let radio_ids: Vec<dioxus_core::ElementId> = opened
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::NewEventListener { name, id } if name == "change" => {
                    Some(*id)
                }
                _ => None,
            })
            .collect();
        let second_radio_id = *radio_ids
            .last()
            .expect("the second profile's own radio must register an onchange listener");

        let event = Event::new(
            Rc::new(PlatformEventData::new(Box::new(SerializedFormData::new(
                "true".to_string(),
                Vec::new(),
            )))) as Rc<dyn Any>,
            true,
        );
        vdom.runtime()
            .handle_event("change", event, second_radio_id);
        let _ = vdom.render_immediate_to_vec();

        let active_profile = vdom.in_runtime(|| {
            let store = STORE2.get().expect("root must have run and set STORE2");
            store.settings.read().active_profile
        });
        assert_eq!(
            active_profile, 1,
            "a real change event on the second profile's own radio must select it"
        );
    }
}
