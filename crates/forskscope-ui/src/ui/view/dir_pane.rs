//! Dir-pane building blocks used by the Explorer aligned view (RFC-054).
//!
//! This module provides the types, helper functions, and leaf components
//! (`PathBar`, `TreeRow`) used by `explorer.rs`.  The `DirPane` monolith that
//! managed its own tree state is gone; tree ownership now lives in Explorer so
//! both panes can be rendered in an aligned structure.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;
use dioxus_core::spawn_forever;

use crate::i18n::{t, tf};
use crate::keyboard::focus_handle;
use crate::state::Lang;
use crate::ui::view::BidiText;
use dioxus_swdir_tree::ThreadExecutor;
use dioxus_swdir_tree::{LoadPayload, ScanExecutor, ScanFuture, ScanJob};

use forskscope_compare::IgnoreRules;
use forskscope_compare::dir::{EqualityEvidence, ErrorSide};
use forskscope_ui_logic::RowStatusKind;
use forskscope_ui_logic::explore::failed_row::{failed_row_catalog_id, side_catalog_id};

// ── Public types ──────────────────────────────────────────────────────────────

/// Handoff 007/RFC-009 §7: the accessible label for `kind`, in `lang` -
/// every variant must yield a non-empty string, since a bare glyph with no
/// `title` gives a screen reader nothing to announce. `RowStatusKind`'s own
/// `aria_label()` is fixed English (`ui-logic` has no i18n system); this is
/// the `Lang`-aware layer above it, replacing `dir_pane.rs`'s old
/// `status_label` over the now-deleted `DigestState`.
///
/// Review 077 §4b: `LeftOnly`/`RightOnly` render distinct glyphs (`←`/`→`)
/// but used to share one label ("Only on this side") - not a regression
/// (the old `·` glyph never distinguished direction either), but a newly
/// opened gap between what a sighted user sees and what a screen reader
/// announces, which RFC-009 §7 exists to close. Distinct labels now.
///
/// RFC-080 §4: the same state carries **different words on the two row kinds**,
/// because the evidence differs — a file pair is already matched by name, so only
/// its size was checked; a directory pair had names and sizes compared. Hence
/// `is_dir`. Only `MetadataMatch` reads it.
pub(crate) fn status_kind_label(kind: RowStatusKind, lang: Lang, is_dir: bool) -> String {
    match kind {
        // RFC-080 §3/§4 (handoff 060, settled, not to be re-opened): the same
        // wording on both row kinds — a file reaches this only via a real
        // digest read (`DigestEqual`), a directory only via tier 2
        // (`TreeIdentical`), so both have equal claim to the longer form.
        RowStatusKind::Equal => t(lang, "identical-contents-compared"),
        RowStatusKind::Different => t(lang, "different"),
        RowStatusKind::LeftOnly => t(lang, "only-on-the-left"),
        RowStatusKind::RightOnly => t(lang, "only-on-the-right"),
        RowStatusKind::Computing => t(lang, "comparing"),
        RowStatusKind::Error => t(lang, "comparison-failed"),
        RowStatusKind::NotCompared => t(lang, "directory-contents-not-compared-use-deep-compare"),
        RowStatusKind::MetadataMatch if is_dir => {
            t(lang, "names-and-sizes-match-contents-not-compared")
        }
        RowStatusKind::MetadataMatch => t(lang, "size-matches-contents-not-compared"),
    }
}

/// Handoff 145 Part 3 (F259): a failed **file** row's full status label,
/// from `EqualityEvidence::Error`'s own `kind`/`side` — `status_kind_label`
/// only sees the collapsed `RowStatusKind::Error`, which has lost that
/// detail by the time it gets there. Folder rows don't call this; they keep
/// `status_kind_label`'s own generic "comparison failed" (the amendment's
/// text names a file, and folder wording isn't accepted — see
/// `row_status_label` below, this function's only caller).
///
/// `ui-logic`'s `failed_row_catalog_id`/`side_catalog_id` name the catalog
/// ids; this is the one place that looks them up, the same split every
/// other `ui-logic` rule in this view keeps (RFC-093 crate boundaries).
fn failed_row_label(kind: forskscope_compare::IoErrorKind, side: ErrorSide, lang: Lang) -> String {
    let id = failed_row_catalog_id(kind, side);
    match side_catalog_id(side) {
        Some(side_id) => tf(lang, id, &[("side", &t(lang, side_id))], None),
        None => t(lang, id),
    }
}

/// Handoff 145 Part 3 (F259): `status_kind_label`, except a failed file row
/// gets its own kind/side-specific sentence instead of the generic
/// "comparison failed" — the only place `status` (the raw evidence, not
/// just its collapsed `kind`) matters to a label. Both of `TreeRow`'s own
/// label call sites (the row's accessible name, and the status glyph's
/// tooltip) go through this, not `status_kind_label` directly, so the two
/// never drift apart (the amendment's own requirement: the tooltip, the
/// status image's name, and the row's name from F257 all carry the same
/// label).
fn row_status_label(
    status: Option<&EqualityEvidence>,
    kind: RowStatusKind,
    lang: Lang,
    is_dir: bool,
) -> String {
    if !is_dir
        && let Some(EqualityEvidence::Error {
            kind: io_kind,
            side,
            ..
        }) = status
    {
        return failed_row_label(*io_kind, *side, lang);
    }
    status_kind_label(kind, lang, is_dir)
}

/// Per-pane navigation history (back/forward).
#[derive(Clone, Default)]
pub struct NavHistory {
    pub entries: Vec<PathBuf>,
    pub idx: usize,
}

impl NavHistory {
    pub fn push(&mut self, path: PathBuf) {
        if self.entries.last().map(|p| p == &path).unwrap_or(false) {
            return;
        }
        self.entries.truncate(self.idx + 1);
        self.entries.push(path);
        self.idx = self.entries.len() - 1;
    }
    pub fn can_back(&self) -> bool {
        self.idx > 0
    }
    pub fn can_forward(&self) -> bool {
        self.idx + 1 < self.entries.len()
    }
    pub fn back(&mut self) -> Option<PathBuf> {
        if self.can_back() {
            self.idx -= 1;
            Some(self.entries[self.idx].clone())
        } else {
            None
        }
    }
    pub fn forward(&mut self) -> Option<PathBuf> {
        if self.can_forward() {
            self.idx += 1;
            Some(self.entries[self.idx].clone())
        } else {
            None
        }
    }
}

// ── Filtering executor ────────────────────────────────────────────────────────

/// The ignore rules a running Explorer scans with (F112).
///
/// A handle, not a snapshot. `use_scan_driver` keeps the executor it is given
/// at mount and drops every later one, so an executor that *owned* the rules
/// filtered with whatever they were when the tab opened, whatever the settings
/// said afterwards. The Explorer updates this handle when the settings change,
/// and the executor reads it each time a scan is requested. Cloning shares the
/// same rules; the lock is held only to copy them.
#[derive(Clone, Default)]
pub struct SharedIgnoreRules(Arc<RwLock<IgnoreRules>>);

impl SharedIgnoreRules {
    pub fn new(rules: IgnoreRules) -> Self {
        Self(Arc::new(RwLock::new(rules)))
    }

    /// The rules in force now.
    pub fn get(&self) -> IgnoreRules {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Replace the rules; the next scan request sees them.
    pub fn set(&self, rules: IgnoreRules) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = rules;
    }
}

pub struct FilteringExecutor {
    pub rules: SharedIgnoreRules,
}

impl ScanExecutor for FilteringExecutor {
    fn spawn_blocking(&self, job: ScanJob) -> ScanFuture {
        // Read at the moment the scan is requested, not when the executor was
        // built: this is what makes a settings change reach a running tree.
        let rules = self.rules.get();
        let f: ScanJob = Box::new(move || {
            let mut p: LoadPayload = job();
            if !rules.is_empty()
                && let Ok(ref mut entries) = p.result
            {
                entries.retain(|e| {
                    let name = e.file_name().to_str().unwrap_or("");
                    if e.is_dir {
                        !rules.is_dir_ignored(name)
                    } else {
                        !rules.is_file_ignored(name)
                    }
                });
            }
            p
        });
        ThreadExecutor.spawn_blocking(f)
    }
}

// ── PathBar component ─────────────────────────────────────────────────────────

/// Full-featured path navigation bar.
///
/// Layout (single row, never wraps):
/// `← → ↑ │ /path/segments/current │ ⋯`
///
/// F185 (handoff 074): ⌂, 📁 and ✎ no longer sit in the bar as their own
/// buttons — they live in the **⋯** menu (`Home folder`, `Open folder…`,
/// `Edit path`), a small WAI-ARIA menu button local to this component (not
/// a reusable framework — #111's context menus are a separate decision).
/// Clicking the current folder name still opens the path editor directly,
/// unchanged.
///
/// The breadcrumb uses `direction: rtl` via CSS so that when the path is too
/// long for the available space, the LEADING segments (ancestors) overflow
/// invisibly to the left while the CURRENT directory stays visible on the right.
#[component]
pub fn PathBar(
    path: PathBuf,
    can_back: bool,
    can_forward: bool,
    on_back: EventHandler<()>,
    on_forward: EventHandler<()>,
    on_navigate: EventHandler<PathBuf>,
    lang: Lang,
    /// Renders the accent underline/tint (RFC-061 amendment, F185): this
    /// bar replaces the removed pane-root cell as the focus indicator.
    is_focused: bool,
    /// Clicking anywhere on this bar — background, buttons, or a path
    /// segment — focuses this pane. F6 still switches (unchanged).
    on_focus: EventHandler<()>,
    /// This pane's side name ("Left pane" / "Right pane"), already
    /// translated by the caller. Combined with the current folder's short
    /// name, this is the bar's own accessible group name — the job the
    /// removed `role="heading"` cell used to do, kept current as the pane
    /// navigates because it is computed from `path` on every render.
    side_label: String,
    /// F240 (review 241 §3): a plain ASCII slug ("left"/"right"), never
    /// translated — used only to give this pane's `.path-segments` a
    /// stable DOM `id` the overflow bridge's JS can look up by. Two
    /// `PathBar`s render per `Explorer`, so a bare literal id would
    /// collide between them.
    pane_id: &'static str,
) -> Element {
    // Pre-compute everything before closures consume values.
    let segs = path_segs(&path);
    let n = segs.len();
    let path_str = path.display().to_string();
    let path_str_reset = path_str.clone();
    let path_str_blur = path_str.clone();
    // F235: `aria_label` is a plain AT string, no markup support, so the
    // folder name is escaped with `<U+XXXX>` here rather than marked with
    // `BidiText` (used below for the bar's own visible breadcrumb text).
    let group_label = format!(
        "{side_label} — {}",
        forskscope_compare::escape_to_plain_marker(&short_name(&path))
    );

    let mut edit_mode: Signal<bool> = use_signal(|| false);
    let mut input_val: Signal<String> = use_signal(|| path_str.clone());
    let mut input_err: Signal<bool> = use_signal(|| false);
    let mut menu_open: Signal<bool> = use_signal(|| false);
    // F240 (review 241 §3, option A): whether `.path-segments` is
    // currently clipping something - driven live by the JS bridge
    // started from its own `onmounted` below, the same
    // spawn+eval+`dioxus.send`/`recv()` loop shape
    // `state/settings.rs`'s `spawn_media_query_bridge` already uses for
    // `matchMedia`, here watching `ResizeObserver` (the bar's own width
    // changing) and `MutationObserver` (navigation changing which
    // segments are rendered) instead. Starts `false`: the first real
    // measurement arrives a tick after mount, same as every other
    // JS-sourced signal in this codebase (RFC-102's `PassiveLiveRegion`,
    // the contrast/colour-scheme bridges).
    let mut is_truncated: Signal<bool> = use_signal(|| false);
    let path_segments_id = format!("path-segments-{pane_id}");

    // F185 §2.1's menu: each focusable target's own `MountedData` handle,
    // captured via its `onmounted` (the same mechanism
    // `ui/overlay/modals.rs`'s `focus_autofocus_button` uses, there via a
    // raw `document::eval` lookup because it only ever needs *today's*
    // autofocused element; here every target is reused across opens, so
    // each keeps its own handle). `set_focus` on a handle works
    // immediately for an already-mounted target — which covers ↑/↓ moving
    // onto any of the three items, and Esc returning to ⋯ — *except* the
    // one case where the target is being created in the very same render
    // pass that is opening the menu (item 0, the moment the menu first
    // opens): calling `set_focus` on a handle captured before that render
    // cannot win a race against the mount it is racing, and silently does
    // nothing when it loses (confirmed live, AT-SPI, while building this).
    // Item 0's `onmounted` therefore also focuses *itself*, which has no
    // such race — by the time an element's own `onmounted` fires, it is
    // already in the DOM.
    let mut more_btn_handle: Signal<Option<Rc<MountedData>>> = use_signal(|| None);
    let mut item_handles: Signal<[Option<Rc<MountedData>>; 3]> = use_signal(|| [None, None, None]);

    // F197: this used to be a `use_effect` syncing `input_val` from
    // `path_str` whenever not editing. Driven live (AT-SPI), it lagged:
    // navigating via Back/Forward and immediately clicking the breadcrumb's
    // current segment to edit it showed the *previous* directory, not the
    // one just navigated to, in 9 of 10 repeats. `path_str` is recomputed
    // fresh every render from the `path` prop, so the sync belongs in the
    // render itself, guarded against re-writing an unchanged value.
    let sync = path_input_sync(*edit_mode.read(), &input_val.read(), &path_str);
    if let Some(v) = sync {
        input_val.set(v);
    }

    let home_item = move |_| {
        on_focus.call(());
        on_navigate.call(home_dir());
        menu_open.set(false);
        focus_handle(more_btn_handle.read().clone());
    };
    let open_folder_item = move |_| {
        on_focus.call(());
        menu_open.set(false);
        focus_handle(more_btn_handle.read().clone());
        let nav = on_navigate;
        spawn(async move {
            let r = tokio::task::spawn_blocking(|| rfd::FileDialog::new().pick_folder())
                .await
                .ok()
                .flatten();
            if let Some(p) = r {
                nav.call(p);
            }
        });
    };
    let edit_path_item = move |_| {
        on_focus.call(());
        menu_open.set(false);
        edit_mode.set(true);
    };

    rsx! {
        div { class: "pathbar-wrapper",
            div {
                class: if is_focused { "path-bar pane-focused" } else { "path-bar" },
                role: "group",
                aria_label: "{group_label}",
                onclick: move |_| on_focus.call(()),
                button { class: "path-btn", title: t(lang, "back"), aria_label: t(lang, "back"), disabled: !can_back,    onclick: move |_| on_back.call(()),    "←" }
                button { class: "path-btn", title: t(lang, "forward"), aria_label: t(lang, "forward"), disabled: !can_forward, onclick: move |_| on_forward.call(()), "→" }
                button { class: "path-btn", title: t(lang, "go-up-one-directory"), aria_label: t(lang, "go-up-one-directory"),
                    onclick: move |_| {
                        let p = path.parent().map(|p| p.to_path_buf());
                        if let Some(p) = p { on_navigate.call(p); }
                    }, "↑" }

                div {
                    // F240 (review 242 §2): `.truncated` (the right-
                    // anchoring, root-side-clipping rule) applies only
                    // while `is_truncated` - found live, the first
                    // version applied it unconditionally and pushed
                    // every *shallow*, uncut path away from the root
                    // button with a blank gap instead of starting right
                    // after it.
                    class: if *is_truncated.read() { "path-segments truncated" } else { "path-segments" },
                    id: "{path_segments_id}",
                    // F240 (review 243 §2): read only by the
                    // `layout-probe` build's own `seed_not_applied`
                    // check (`layout_probe.rs`) - a plan's seeded
                    // `last_left_dir`/`last_right_dir` silently going
                    // unread (`205e`'s own finding: `$HOME` opened
                    // instead of the deep-path fixture, for every run
                    // since `205c`) left no visible sign in any
                    // previous finding, since `$HOME` happened to be
                    // deep enough to still exercise `current_folder_
                    // clipped`/`overflow_button_mismatch` by accident.
                    // `cfg!(...)`, not a real `#[cfg]` attribute - never
                    // compiled into a release build either way, but
                    // this keeps the whole expression one ordinary Rust
                    // value instead of two different attribute lists
                    // under an attribute macro.
                    "data-full-path": if cfg!(feature = "layout-probe") { "{path_str}" },
                    // F240 (review 241 §3): starts the live overflow
                    // bridge exactly once - `onmounted` fires once per
                    // element mount (the same guarantee `app.rs`'s own
                    // `#app-root` `onmounted` relies on for
                    // `spawn_system_preference_bridges`), and this div
                    // is never recreated by a plain navigation (its
                    // `id` and position in the tree don't change), so
                    // the bridge outlives every path change within one
                    // `PathBar` instance. `plain spawn`, not
                    // `spawn_forever`: this task genuinely should stop
                    // if the pane itself unmounts, unlike the one-shot
                    // evals `spawn_forever`'s own call sites use.
                    onmounted: move |_| {
                        let el_id = path_segments_id.clone();
                        spawn(async move {
                            let js = format!(
                                "const el = document.getElementById('{el_id}'); \
                                 if (el) {{ \
                                   const check = () => dioxus.send(el.scrollWidth > el.clientWidth + 1); \
                                   check(); \
                                   new ResizeObserver(check).observe(el); \
                                   new MutationObserver(check).observe(el, {{ childList: true, subtree: true, characterData: true }}); \
                                 }}"
                            );
                            let mut eval = dioxus::document::eval(&js);
                            while let Ok(truncated) = eval.recv::<bool>().await {
                                is_truncated.set(truncated);
                            }
                        });
                    },
                    if *edit_mode.read() {
                        input {
                            class: if *input_err.read() { "path-input error" } else { "path-input" },
                            r#type: "text", value: "{input_val}", autofocus: true,
                            oninput:  move |e| { input_val.set(e.value()); input_err.set(false); },
                            onkeydown: move |e| path_input_keydown(
                                &e, edit_mode, input_val, input_err, on_navigate, &path_str_reset,
                            ),
                            onblur: move |_| {
                                let v = PathBuf::from(input_val.read().cloned());
                                if v.is_dir() { edit_mode.set(false); on_navigate.call(v); }
                                else { input_val.set(path_str_blur.clone()); edit_mode.set(false); input_err.set(false); }
                            },
                        }
                    } else {
                        // F240 (review 241 §3, option A): shown exactly
                        // when `is_truncated` is true - never an inert
                        // leading space, never absent while something
                        // really is cut (the probe check in
                        // `layout_probe.rs` falsifies both directions
                        // live). Opens the same inline edit mode
                        // *Edit path* already gives keyboard/mouse
                        // access to: the simplest way to make every
                        // segment, hidden or not, reachable, since it
                        // shows the whole path as plain, selectable
                        // text rather than a second menu to build and
                        // maintain.
                        if *is_truncated.read() {
                            button { class: "bc-overflow-btn",
                                title: t(lang, "show-full-path"),
                                aria_label: t(lang, "show-full-path"),
                                onclick: move |_| edit_mode.set(true),
                                "…" }
                        }
                        // Root prefix icon — navigates to filesystem root on click.
                        if path.has_root() {
                            { let root = PathBuf::from("/");
                              rsx! { button { class: "bc-root", title: "/",
                                  tabindex: if *is_truncated.read() { "-1" },
                                  onclick: move |_| on_navigate.call(root.clone()),
                                  "/" } } }
                            if n > 0 { span { class: "bc-sep", " " } }
                        }
                        for (idx, (seg_path, label)) in segs.iter().enumerate() {
                            if idx > 0 { span { class: "bc-sep", " / " } }
                            if idx == n - 1 {
                                // F235: `title` is a plain tooltip string (no
                                // markup), so it gets the `<U+XXXX>` escape;
                                // the visible segment text uses `BidiText`.
                                span { class: "bc-current",
                                    title: "{forskscope_compare::escape_to_plain_marker(label)}",
                                    onclick: move |_| edit_mode.set(true),
                                    BidiText { text: trunc_label(label, 20), lang } }
                            } else {
                                // F239 (review 239 §4, handoff 117): the
                                // visible text goes in its own child
                                // (`.bc-seg-label`, a real block/inline-
                                // block the CSS ellipsis can act on,
                                // `03-components.css`) - `.bc-seg` itself
                                // keeps only its flex centring and 24px
                                // target. `aria_label` carries the whole,
                                // untruncated name (same text as
                                // `title`'s own tooltip), so a screen
                                // reader reads it complete even once
                                // CSS, or `trunc_label`'s own 20-
                                // character cap, visually truncates it.
                                //
                                // F240 (review 241 §3): `tabindex="-1"`
                                // exactly while `is_truncated` - an
                                // ancestor segment that isn't currently
                                // visible (clipped at the root side,
                                // `03-components.css`) would otherwise
                                // still sit in the Tab order with
                                // nothing on screen to show focus
                                // landed on it. The "…" button above
                                // (and *Edit path*, which it opens)
                                // reaches every segment instead, while
                                // this is active.
                                { let t = seg_path.clone(); let full = label.clone();
                                  let full_escaped = forskscope_compare::escape_to_plain_marker(&full);
                                  rsx! { button { class: "bc-seg",
                                      title: "{full_escaped}",
                                      aria_label: "{full_escaped}",
                                      tabindex: if *is_truncated.read() { "-1" },
                                      onclick: move |_| on_navigate.call(t.clone()),
                                      span { class: "bc-seg-label",
                                          BidiText { text: trunc_label(&full, 20), lang } } } } }
                            }
                        }
                    }
                }

                button {
                    class: "path-btn path-more-btn",
                    title: t(lang, "more"), aria_label: t(lang, "more"),
                    aria_haspopup: "menu",
                    aria_expanded: if *menu_open.read() { "true" } else { "false" },
                    onmounted: move |e| more_btn_handle.set(Some(e.data())),
                    onclick: move |_| {
                        if *menu_open.read() {
                            menu_open.set(false);
                        } else {
                            open_pathbar_menu(menu_open);
                        }
                    },
                    onkeydown: move |e| more_btn_keydown(&e, menu_open),
                    "⋯"
                }
            }
            if *menu_open.read() {
                div { class: "pathbar-menu-catcher", onclick: move |_| menu_open.set(false) }
                div { class: "pathbar-menu", role: "menu", aria_label: t(lang, "more"),
                    button {
                        role: "menuitem", class: "pathbar-menu-item",
                        onmounted: move |e| {
                            let h = e.data();
                            item_handles.write()[0] = Some(h.clone());
                            // The only item that must also focus itself the
                            // instant it exists — see the handle-field doc
                            // comment above.
                            focus_handle(Some(h));
                        },
                        onkeydown: move |e| { menu_item_keydown(&e, 0, menu_open, item_handles, more_btn_handle); },
                        onclick: home_item,
                        span { class: "pathbar-menu-label", {t(lang, "home-folder")} }
                        span { class: "pathbar-menu-shortcut", "Alt+Home" }
                    }
                    button {
                        role: "menuitem", class: "pathbar-menu-item",
                        onmounted: move |e| item_handles.write()[1] = Some(e.data()),
                        onkeydown: move |e| { menu_item_keydown(&e, 1, menu_open, item_handles, more_btn_handle); },
                        onclick: open_folder_item,
                        span { class: "pathbar-menu-label", {t(lang, "open-folder")} }
                        span { class: "pathbar-menu-shortcut", "Ctrl+O" }
                    }
                    button {
                        role: "menuitem", class: "pathbar-menu-item",
                        onmounted: move |e| item_handles.write()[2] = Some(e.data()),
                        onkeydown: move |e| { menu_item_keydown(&e, 2, menu_open, item_handles, more_btn_handle); },
                        onclick: edit_path_item,
                        span { class: "pathbar-menu-label", {t(lang, "edit-path")} }
                        span { class: "pathbar-menu-shortcut", {t(lang, "click-the-name")} }
                    }
                }
            }
        }
    }
}

// ── ⋯ menu: keyboard model (F185, handoff 074 §2.1) ────────────────────────────
//
// A small WAI-ARIA menu button, local to `PathBar` — not a framework for
// #111's future context menus. Enter/Space on ⋯ open it via the native
// button click the browser already fires; only ↓ needs its own keydown
// case, since arrow keys are not native button-activation keys.

/// Opens the menu. Item 0 focuses itself on mount (see the handle-field
/// doc comment on `PathBar`); this function only ever needs to flip the
/// one signal that makes that mount happen — the ⋯ button's onclick
/// (mouse, or Enter/Space via native button activation) and its onkeydown
/// (↓) both call this one function, so "opens with focus on the first
/// item" is asserted once, against what both input paths actually run.
fn open_pathbar_menu(mut menu_open: Signal<bool>) {
    menu_open.set(true);
}

/// The ⋯ button's own keydown: ↓ opens the menu (Enter/Space already reach
/// `onclick` natively via the browser's own button-activation behaviour, so
/// they need no case here — and `ControlZone`'s `controls_keep_enter`
/// already keeps Enter from reaching the global handler besides). Only ↓ is
/// stopped: this is a plain button, not a text field, so every other key
/// (Tab included) keeps its ordinary behaviour.
fn more_btn_keydown(e: &Event<KeyboardData>, menu_open: Signal<bool>) {
    if e.key() == Key::ArrowDown {
        e.stop_propagation();
        open_pathbar_menu(menu_open);
    }
}

/// A menu item's keydown. Swallows every key first (RFC-060/`swallow_when_typing`'s
/// own rule, restated by the handoff as "keys in the open menu reach
/// nothing behind it") — arrows must not move the tree's row focus, and
/// Enter must not open a row underneath. `own_idx` is this item's own
/// position in `item_handles` (all three items' handles, captured by all
/// three — every item can be wrapped onto from any other, so each needs
/// every handle, not just its immediate neighbours'). `Esc` closes the
/// menu and returns focus to ⋯. Enter/Space activate via the item's own
/// native `onclick`, which closes the menu itself (see each item's closure
/// in `PathBar`).
///
/// Returns the index arrow navigation moved to, so a test can assert the
/// wrap-around math directly against this function's own return value —
/// no signal needs to exist purely to make that observable.
fn menu_item_keydown(
    e: &Event<KeyboardData>,
    own_idx: usize,
    mut menu_open: Signal<bool>,
    item_handles: Signal<[Option<Rc<MountedData>>; 3]>,
    more_btn_handle: Signal<Option<Rc<MountedData>>>,
) -> Option<usize> {
    crate::keyboard::swallow_when_typing(e);
    const LEN: usize = 3;
    match e.key() {
        Key::ArrowDown => {
            let next = (own_idx + 1) % LEN;
            focus_handle(item_handles.read()[next].clone());
            Some(next)
        }
        Key::ArrowUp => {
            let next = (own_idx + LEN - 1) % LEN;
            focus_handle(item_handles.read()[next].clone());
            Some(next)
        }
        Key::Escape => {
            menu_open.set(false);
            focus_handle(more_btn_handle.read().clone());
            None
        }
        // Review 156: Tab (and Shift+Tab, the same key value) must close the
        // menu and let focus move on natively, as the WAI-ARIA menu pattern
        // does — never `prevent_default`, or the browser's own Tab-order
        // traversal never runs and the `.pathbar-menu-catcher` is left
        // covering the window, silently absorbing the user's next click.
        Key::Tab => {
            menu_open.set(false);
            None
        }
        _ => None,
    }
}

/// F197: whether this render should overwrite `PathBar`'s `input_val` from
/// `path_str` — never while editing (the user's in-progress text wins), and
/// never with a value already in sync (an unconditional `Signal::set` here
/// would re-trigger subscribers, including this same check, every render).
/// Called directly in the render body rather than from a `use_effect`: see
/// that call site's comment for why — a `use_effect`-driven version of this
/// exact guard lagged a navigation by one step when driven live.
fn path_input_sync(editing: bool, current: &str, path_str: &str) -> Option<String> {
    if !editing && current != path_str {
        Some(path_str.to_string())
    } else {
        None
    }
}

/// Review 092 §2: `PathBar`'s `onkeydown` calls this exact function, so a
/// falsification against it (deleting the `swallow_when_typing` call) tests
/// the shipped path, not a copy. RFC-060/handoff 020 §5: swallow every key
/// first, not just Enter/Escape — a Ctrl+S typed while editing this path
/// must not save the active tab behind it either.
fn path_input_keydown(
    e: &Event<KeyboardData>,
    mut edit_mode: Signal<bool>,
    mut input_val: Signal<String>,
    mut input_err: Signal<bool>,
    on_navigate: EventHandler<PathBuf>,
    path_str_reset: &str,
) {
    crate::keyboard::swallow_when_typing(e);
    if e.key() == Key::Enter {
        let v = PathBuf::from(input_val.read().cloned());
        if v.is_dir() {
            edit_mode.set(false);
            on_navigate.call(v);
        } else {
            input_err.set(true);
        }
    }
    if e.key() == Key::Escape {
        input_val.set(path_str_reset.to_string());
        edit_mode.set(false);
        input_err.set(false);
    }
}

// ── TreeRow component ─────────────────────────────────────────────────────────

#[component]
pub fn TreeRow(
    lang: Lang,
    path: PathBuf,
    is_dir: bool,
    is_expanded: bool,
    is_selected: bool,
    depth: u32,
    status: Option<EqualityEvidence>,
    /// Handoff 141 stage 2 (F257, decision 2): a stable DOM id for this
    /// row, so roving focus (`ExplorerTree`'s own `use_hook`) can move
    /// real focus to it by id once it becomes `tab_stop`.
    row_id: String,
    /// `true` when this row is its pane's one roving-focus Tab stop
    /// (decision 2: the selected row if there is one, `false` on every
    /// other row — the pane's own fallback element takes the stop
    /// instead when nothing is selected).
    tab_stop: bool,
    /// `true` when this file was sniffed as binary (RFC-066).
    #[props(default = false)]
    is_binary: bool,
    /// `true` when binary comparison is enabled in Settings (RFC-066).
    #[props(default = true)]
    binary_enabled: bool,
    on_toggle: EventHandler<()>,
    on_select: EventHandler<()>,
    on_dblclick: EventHandler<()>,
    /// RFC-080 tier 2 (handoff 060): starts a tier-2 verify for this row.
    /// Only called from the "Verify" button, which renders only at the
    /// tier-1 match state (`RowStatusKind::MetadataMatch`) — see §3's
    /// placement rule in `start_tier2_verify`'s caller.
    on_verify: EventHandler<()>,
    /// Handoff 141 stage 2 round 2 (F257, review 380 finding 1): fires
    /// `true` when the "Verify" button gains real DOM focus, `false` when
    /// it loses it - `ExplorerTree`'s own Tab dispatch
    /// (`dispatch_tab_between_panes`) needs this to tell "on the stop"
    /// from "on the control inside it" apart.
    on_verify_focus: EventHandler<bool>,
) -> Element {
    let indent = depth * 16;
    let caret = if !is_dir {
        "\u{00A0}"
    } else if is_expanded {
        "▾"
    } else {
        "▸"
    };
    let icon = if is_dir { "📁" } else { "📄" };
    let name = path
        .file_name()
        .unwrap_or(OsStr::new(""))
        .to_string_lossy()
        .into_owned();

    // Binary badge / disabled treatment (RFC-066).
    let binary_blocked = is_binary && !is_dir && !binary_enabled;
    let rc = if binary_blocked {
        if is_selected {
            "tree-row selected binary-blocked"
        } else {
            "tree-row binary-blocked"
        }
    } else if is_selected {
        "tree-row selected"
    } else {
        "tree-row"
    };

    // F74/handoff 007: every status carries an accessible label, routed
    // through `t(lang, …)` like the `bin` badge three lines below -
    // RFC-009 §7 forbids status by styling/glyph alone, and a bare glyph
    // with no `title` gave a screen reader nothing to announce. Rendered
    // through `RowStatusKind` (core's `EqualityEvidence`, mapped by
    // `ui-logic`) rather than the deleted ad-hoc `DigestState` - its
    // `glyph()`/`css_class()` are directly unit-tested in `status.rs`;
    // `status_kind_label` above is the `Lang`-aware layer this file still
    // owns.
    let status_kind = status.as_ref().map(RowStatusKind::from_evidence);

    // Handoff 141 stage 2 (F257, decision 5): the row's own accessible
    // name, "file name, status" - built once, here, so every row (binary-
    // blocked, a real status, or none yet) gets the same shape. Decision
    // 6: a status that hasn't arrived yet (`status_kind` is `None` - the
    // digest scan hasn't reached this row, reply 230's "changed.txt" case)
    // still gets a status half, never an empty one - the same wording a
    // row already shows once it's confirmed still computing.
    let status_label_for_name = if binary_blocked {
        t(
            lang,
            "binary-file-binary-comparison-is-off-enable-it-in-settings",
        )
    } else if let Some(kind) = status_kind {
        row_status_label(status.as_ref(), kind, lang, is_dir)
    } else {
        t(lang, "comparing")
    };
    let accessible_name =
        forskscope_ui_logic::explore::row_name::row_accessible_name(&name, &status_label_for_name);
    let row_tabindex = if tab_stop { "0" } else { "-1" };

    rsx! {
        div {
            class: "{rc}", role: "row", style: "padding-left: {indent}px",
            id: "{row_id}",
            tabindex: "{row_tabindex}",
            aria_label: "{accessible_name}",
            aria_expanded: if is_dir { if is_expanded { "true" } else { "false" } },
            onclick:       move |_| { if !binary_blocked { on_select.call(()); } },
            ondoubleclick: move |_| { if !binary_blocked { on_dblclick.call(()); } },
            if is_dir {
                // F212: an accessible button, not a bare `span` with an
                // `onclick` - that gave a screen-reader user no name, no
                // role and no expanded/collapsed state for a folder, even
                // though keyboard users could already reach it via the
                // arrow keys (dioxus-swdir-tree-core's own `Right`/`Left`
                // handling). `role: "button"` on the `span`, not a real
                // `<button>` element: a real button's native platform
                // chrome (WebKit's own `-webkit-appearance`, measured, not
                // assumed - `magick compare -metric AE` on the Explorer
                // before/after this change, same demo folder, same
                // backend, same size) imposed intrinsic sizing no CSS
                // reset fully closed, drifting every row's height by a
                // sub-pixel amount that compounded down the list.
                // `tabindex="-1"` keeps it out of Tab order - arrow-key
                // navigation inside the tree stays the keyboard path, and
                // nothing here needs native Enter/Space activation (the
                // caret has no form semantics to begin with); this only
                // adds the accessible name/state for AT-SPI/screen readers
                // and a mouse/touch target with a real role.
                span {
                    class: "tree-caret", role: "button", tabindex: "-1",
                    aria_label: if is_expanded { t(lang, "collapse-folder") } else { t(lang, "expand-folder") },
                    aria_expanded: if is_expanded { "true" } else { "false" },
                    onclick: move |e| { e.stop_propagation(); on_toggle.call(()); },
                    "{caret}"
                }
            } else {
                span { class: "tree-caret", aria_hidden: "true", "{caret}" }
            }
            span { class: "tree-icon",  "{icon}" }
            // F235: marking the visible label with `BidiText` keeps a bidi
            // control from reordering the text a sighted user reads.
            // Handoff 141 stage 2 (F257, decision 5): the row's own
            // accessible *name* is the `aria_label` set above, not this
            // span's content (`role="row"` doesn't compute a name from
            // descendants on every platform this app targets, measured
            // reply 230) - this is the visible rendering only.
            span { class: "tree-label", BidiText { text: name.clone(), lang } }
            // F273 (handoff 154): Verify now comes *before* the status
            // column in DOM order, not after - the status mark is always
            // this row's last flex child, so it always lands in the same
            // fixed-width trailing column regardless of whether a row also
            // shows a button (visual order and Tab order agree; the button
            // isn't itself in Tab order - see its own comment above).
            // RFC-080 tier 2 (handoff 060 §3): offered only on a row already
            // at the tier-1 match state — a row proven `Different` needs no
            // verification, and a row at `NotCompared` has no tier-1 result
            // to escalate from. `stop_propagation` so the click starts a
            // verify rather than also firing the row's own `on_select`.
            if status_kind == Some(RowStatusKind::MetadataMatch) {
                button {
                    id: "{row_id}-verify",
                    class: "tree-verify-btn",
                    title: t(lang, "read-every-byte-to-find-out-for-certain"),
                    onclick: move |e| { e.stop_propagation(); on_verify.call(()); },
                    onfocus: move |_| on_verify_focus.call(true),
                    onblur: move |_| on_verify_focus.call(false),
                    {t(lang, "verify")}
                }
            }
            if binary_blocked {
                // Handoff 141 stage 2 (F257, decision 4): hidden from the
                // accessibility tree - the row's own name (above) already
                // says the status, so a screen reader stepping into the
                // row's children would hear it twice. `title` kept for the
                // mouse tooltip.
                div { class: "tree-status-col",
                    span {
                        class: "tree-status st-binary",
                        aria_hidden: "true",
                        title: t(lang, "binary-file-binary-comparison-is-off-enable-it-in-settings"),
                        "bin"
                    }
                }
            } else if let Some(kind) = status_kind {
                {
                    let label = row_status_label(status.as_ref(), kind, lang, is_dir);
                    let cls = kind.css_class();
                    let glyph = kind.glyph();
                    rsx! {
                        div { class: "tree-status-col",
                            span {
                                class: "tree-status {cls}",
                                aria_hidden: "true",
                                title: "{label}",
                                "{glyph}"
                            }
                        }
                    }
                }
            }
        }
    }
}

// ── Helper functions (pub for explorer.rs) ────────────────────────────────────

pub fn path_segs(path: &Path) -> Vec<(PathBuf, String)> {
    let mut acc = PathBuf::new();
    path.components()
        .filter_map(|c| {
            acc.push(c);
            let lbl = match &c {
                Component::RootDir => return None, // handled by root icon prefix
                Component::Prefix(p) => p.as_os_str().to_string_lossy().into_owned(),
                Component::Normal(name) => name.to_string_lossy().into_owned(),
                Component::CurDir => ".".into(),
                Component::ParentDir => "..".into(),
            };
            Some((acc.clone(), lbl))
        })
        .collect()
}

pub fn trunc_label(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.into()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn short_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// Persist the new root in settings and update current_dir - the part of a
/// navigation that is the same whether the path is a fresh destination or a
/// history replay. Does **not** touch `history`: pushing is only correct for
/// a fresh destination (F72 - see `navigate_to`/`navigate_to_from_history`).
fn apply_navigation(
    path: PathBuf,
    is_left: bool,
    mut store: crate::state::Store,
    mut current_dir: Signal<PathBuf>,
) {
    {
        let mut s = store.settings.write();
        // Only remember the location when the user opted in (RFC-009 explorer
        // setting). When off, the panes always start at home next launch.
        if s.remember_explorer_dirs {
            if is_left {
                s.last_left_dir = Some(path.clone());
            } else {
                s.last_right_dir = Some(path.clone());
            }
        }
    }
    // Persist so the remembered directory survives a restart. No-op effect on
    // disk content when remember_explorer_dirs is off (last_* left unchanged).
    if store.settings.read().remember_explorer_dirs {
        crate::ui::view::settings::persist(store);
    }
    current_dir.set(path);
    // Scroll the aligned tree to top after navigation. `spawn_forever`, not
    // `spawn`: this one-shot eval has no dependency on the calling scope's
    // lifetime, and `spawn` requires a "current scope" only real event
    // dispatch provides (same constraint `with_test_store`'s Store signals
    // sidestep via `ScopeId::ROOT` - F36/F61) - calling `apply_navigation`
    // outside of one, as F72's regression test does, would otherwise panic
    // on a concern this function's actual behavior does not depend on.
    // Review 070 §4.2: `spawn_forever` means this task is NOT cancelled if
    // the calling component unmounts mid-flight - harmless *here* only
    // because this eval is one-shot and completes immediately, a property
    // of this particular eval, not a guarantee `spawn_forever` gives in
    // general. Do not copy this call site's choice for a task that does
    // real, possibly-long-running work without re-checking that it stays
    // safe to outlive whatever triggered it.
    spawn_forever(async move {
        let _ = dioxus::document::eval(
            "var t = document.getElementById('explorer-tree'); if(t) t.scrollTop = 0;",
        )
        .await;
    });
}

/// Persist the new root in settings, push history, and update current_dir -
/// for a **fresh** destination (a click on a folder, a typed path, Home,
/// Up). Every navigation site except Back/Forward wants this.
pub fn navigate_to(
    path: PathBuf,
    is_left: bool,
    store: crate::state::Store,
    mut history: Signal<NavHistory>,
    current_dir: Signal<PathBuf>,
) {
    history.write().push(path.clone());
    apply_navigation(path, is_left, store, current_dir);
}

/// Re-visits a path Back/Forward already found in `history` - everything
/// `navigate_to` does except the push. F72: `path` here *is* a `history`
/// entry, so pushing it back in is not a no-op the way it looks - `push`'s
/// duplicate guard compares against `entries.last()`, which after
/// `NavHistory::back()` is still the not-yet-truncated forward entry, not
/// `path`. `push` truncates from the current index and re-appends `path`,
/// destroying whatever was ahead of it. Back/Forward navigating through
/// history must never call `push` at all, not just avoid duplicating the
/// current entry.
pub fn navigate_to_from_history(
    path: PathBuf,
    is_left: bool,
    store: crate::state::Store,
    current_dir: Signal<PathBuf>,
) {
    apply_navigation(path, is_left, store, current_dir);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::with_test_store;

    // F72: navigate A → B, press Back (expect a return to A with Forward to
    // B still available), then Forward (expect a return to B). Exercises
    // the real `navigate_to`/`navigate_to_from_history` functions, not just
    // `NavHistory` in isolation - `NavHistory` itself was never the bug;
    // `navigate_to`'s unconditional `history.write().push(...)` on every
    // call, including a Back/Forward replay, was.
    #[test]
    fn back_then_forward_returns_to_the_page_that_was_left() {
        // F237: apply_navigation below persists settings (remember_explorer_dirs
        // defaults on); without this, config_file_path now panics instead of
        // resolving the real folder.
        let config_home = std::env::temp_dir().join(format!(
            "fsk-ui-dir-pane-back-forward-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&config_home).unwrap();
        let _config_root = crate::state::ConfigRootOverrideGuard::set(config_home);

        with_test_store(|store| {
            let mut history = Signal::new_in_scope(NavHistory::default(), ScopeId::ROOT);
            let current_dir = Signal::new_in_scope(PathBuf::from("/a"), ScopeId::ROOT);
            history.write().push(PathBuf::from("/a"));

            navigate_to(PathBuf::from("/b"), true, *store, history, current_dir);
            assert_eq!(*current_dir.read(), PathBuf::from("/b"));
            assert!(!history.read().can_forward());

            let back_target = history.write().back();
            assert_eq!(back_target, Some(PathBuf::from("/a")));
            navigate_to_from_history(back_target.unwrap(), true, *store, current_dir);
            assert_eq!(*current_dir.read(), PathBuf::from("/a"));

            assert!(
                history.read().can_forward(),
                "F72: Back must not destroy the Forward entry"
            );
            let fwd_target = history.write().forward();
            assert_eq!(
                fwd_target,
                Some(PathBuf::from("/b")),
                "Forward must return to the page Back just left"
            );
        });
    }

    // F74/RFC-009 §7/handoff 007: every `RowStatusKind` variant must yield
    // a non-empty accessible label, in every supported language - a bare
    // glyph with no `title` gives a screen reader nothing to announce.
    // `RowStatusKind` itself has no `Lang` concept (`ui-logic` has no i18n
    // system); this exercises `dir_pane.rs`'s own `Lang`-aware layer over
    // it.
    #[test]
    fn every_row_status_kind_has_a_non_empty_label_in_every_language() {
        let kinds = [
            RowStatusKind::Computing,
            RowStatusKind::Equal,
            RowStatusKind::Different,
            RowStatusKind::LeftOnly,
            RowStatusKind::RightOnly,
            RowStatusKind::Error,
            RowStatusKind::NotCompared,
            RowStatusKind::MetadataMatch,
        ];
        for kind in kinds {
            for lang in [Lang::En, Lang::Ja] {
                for is_dir in [true, false] {
                    let label = status_kind_label(kind, lang, is_dir);
                    assert!(
                        !label.is_empty(),
                        "{kind:?} (dir: {is_dir}) has an empty accessible label for {lang:?}"
                    );
                }
                let label = status_kind_label(kind, lang, true);
                assert!(
                    !label.is_empty(),
                    "{kind:?} has an empty accessible label for {lang:?}"
                );
            }
        }
    }

    // RFC-080 criterion 6: the tier-1 state's wording differs by row kind (the
    // evidence differs), each is non-empty, and the Japanese differs from the
    // English so the translation is actually present. Falsify by dropping a
    // Japanese entry in `i18n.rs`: the `assert_ne!` for it fails.
    #[test]
    fn the_tier_1_match_has_kind_specific_localised_labels() {
        let en_dir = status_kind_label(RowStatusKind::MetadataMatch, Lang::En, true);
        let en_file = status_kind_label(RowStatusKind::MetadataMatch, Lang::En, false);
        let ja_dir = status_kind_label(RowStatusKind::MetadataMatch, Lang::Ja, true);
        let ja_file = status_kind_label(RowStatusKind::MetadataMatch, Lang::Ja, false);
        assert_eq!(en_dir, "Names and sizes match; contents not compared");
        assert_eq!(en_file, "Size matches; contents not compared");
        assert_ne!(en_dir, en_file);
        assert_ne!(ja_dir, ja_file);
        assert_ne!(ja_dir, en_dir);
        assert_ne!(ja_file, en_file);
        // ...and never the wording of equality.
        assert_ne!(
            en_dir,
            status_kind_label(RowStatusKind::Equal, Lang::En, true)
        );
    }

    // F74: `NotCompared` must use its own glyph/class - not silently fall
    // back to `Equal`'s (which would recreate the false-equal claim this
    // state exists to replace) or to `Computing`'s (a spinner that never
    // resolves, handoff 007 §4's first defect). The glyph/class contract
    // itself is `status.rs`'s (tested there); this confirms `dir_pane.rs`'s
    // label layer keeps `NotCompared` distinct from `Equal` too.
    #[test]
    fn not_compared_has_a_distinct_label_from_equal() {
        let label = status_kind_label(RowStatusKind::NotCompared, Lang::En, true);
        assert_ne!(
            label,
            status_kind_label(RowStatusKind::Equal, Lang::En, true)
        );
    }

    // Review 077 §4b: `LeftOnly`/`RightOnly` render distinct glyphs
    // (`←`/`→`) and must announce distinct labels too - RFC-009 §7
    // requires symbol and screen-reader text to carry the same meaning,
    // and a shared "only on this side" label for both left this direction
    // sighted-only.
    #[test]
    fn left_only_and_right_only_have_distinct_labels() {
        for lang in [Lang::En, Lang::Ja] {
            let left = status_kind_label(RowStatusKind::LeftOnly, lang, false);
            let right = status_kind_label(RowStatusKind::RightOnly, lang, false);
            assert_ne!(
                left, right,
                "LeftOnly and RightOnly must have distinct labels for {lang:?}"
            );
        }
    }

    // ── row_status_label / failed_row_label (handoff 145 Part 3, F259) ──────

    fn io_err(side: ErrorSide, kind: forskscope_compare::IoErrorKind) -> EqualityEvidence {
        EqualityEvidence::Error {
            kind,
            side,
            message: "x".into(),
        }
    }

    /// A failed *file* row's label names the kind and the side, not the
    /// generic "comparison failed" `status_kind_label` alone would give -
    /// falsify by calling `status_kind_label` instead of
    /// `row_status_label`: this fails, since `status_kind_label` has no
    /// `status` to read the kind/side from.
    #[test]
    fn a_failed_file_rows_label_names_the_kind_and_the_side() {
        let status = io_err(ErrorSide::Left, forskscope_compare::IoErrorKind::NotFound);
        let label = row_status_label(Some(&status), RowStatusKind::Error, Lang::En, false);
        assert_ne!(
            label,
            status_kind_label(RowStatusKind::Error, Lang::En, false)
        );
        assert!(label.contains("left"), "{label:?} should name the side");
    }

    /// The same error, both sides: the two labels must differ (the side
    /// actually reaches the text) and neither collapses to the generic
    /// label.
    #[test]
    fn a_failed_file_rows_label_differs_by_side() {
        let generic = status_kind_label(RowStatusKind::Error, Lang::En, false);
        let left = io_err(ErrorSide::Left, forskscope_compare::IoErrorKind::InUse);
        let right = io_err(ErrorSide::Right, forskscope_compare::IoErrorKind::InUse);
        let left_label = row_status_label(Some(&left), RowStatusKind::Error, Lang::En, false);
        let right_label = row_status_label(Some(&right), RowStatusKind::Error, Lang::En, false);
        assert_ne!(left_label, right_label);
        assert_ne!(left_label, generic);
        assert_ne!(right_label, generic);
    }

    /// `NotKnown` stays the generic "comparison failed" - round 2's own
    /// decision (review 378): any filler for an unknown side would be a
    /// guess.
    #[test]
    fn a_failed_file_rows_label_with_an_unknown_side_stays_generic() {
        let generic = status_kind_label(RowStatusKind::Error, Lang::En, false);
        let status = io_err(ErrorSide::NotKnown, forskscope_compare::IoErrorKind::Other);
        let label = row_status_label(Some(&status), RowStatusKind::Error, Lang::En, false);
        assert_eq!(label, generic);
    }

    /// A folder row with an error keeps the generic label even when the
    /// evidence carries a real side - the amendment's text names a file,
    /// and folder wording isn't accepted (handoff 145 Part 3's own scope
    /// limit). Falsify by dropping the `!is_dir` guard in
    /// `row_status_label`: this fails.
    #[test]
    fn a_failed_folder_rows_label_stays_generic_even_with_a_known_side() {
        let generic = status_kind_label(RowStatusKind::Error, Lang::En, true);
        let status = io_err(ErrorSide::Left, forskscope_compare::IoErrorKind::NotFound);
        let label = row_status_label(Some(&status), RowStatusKind::Error, Lang::En, true);
        assert_eq!(label, generic);
    }

    /// Every kind reaches a distinct, non-empty label, in both languages -
    /// the same falsifiable-by-construction shape as
    /// `every_row_status_kind_has_a_non_empty_label_in_every_language`
    /// above, but through the real evidence rather than only the collapsed
    /// `RowStatusKind`.
    #[test]
    fn every_failed_row_kind_has_a_non_empty_distinct_label_in_every_language() {
        use forskscope_compare::IoErrorKind;
        let kinds = [
            IoErrorKind::PermissionDenied,
            IoErrorKind::NotFound,
            IoErrorKind::InUse,
            IoErrorKind::LocationUnavailable,
            IoErrorKind::Other,
        ];
        for lang in [Lang::En, Lang::Ja] {
            let mut labels = Vec::new();
            for kind in kinds {
                let status = io_err(ErrorSide::Left, kind);
                let label = row_status_label(Some(&status), RowStatusKind::Error, lang, false);
                assert!(
                    !label.is_empty(),
                    "{kind:?} has an empty label for {lang:?}"
                );
                labels.push(label);
            }
            let unique: std::collections::HashSet<_> = labels.iter().collect();
            assert_eq!(
                unique.len(),
                labels.len(),
                "every kind must have a distinct label for {lang:?}: {labels:?}"
            );
        }
    }

    // ── path_input_keydown (review 092 §2) ──────────────────────────────────

    /// `PathBar`'s `onkeydown` calls this exact function, so a falsification
    /// against it (deleting the `swallow_when_typing` call) tests the
    /// shipped path, not a copy.
    #[test]
    fn path_input_keydown_swallows_every_key() {
        with_test_store(|_store| {
            let edit_mode = Signal::new_in_scope(true, ScopeId::ROOT);
            let input_val = Signal::new_in_scope(String::from("/some/path"), ScopeId::ROOT);
            let input_err = Signal::new_in_scope(false, ScopeId::ROOT);
            // `Callback::new` needs an active scope on the stack, which
            // `with_test_store`'s `in_runtime` alone does not push (unlike
            // `Signal::new_in_scope`, which takes the scope explicitly) —
            // `Runtime::in_scope` supplies one just for this construction.
            let on_navigate: EventHandler<PathBuf> = dioxus_core::Runtime::current()
                .in_scope(ScopeId::ROOT, || EventHandler::new(|_: PathBuf| {}));
            let e = crate::keyboard::test_support::key_event(
                Key::Character("s".into()),
                dioxus::html::input_data::keyboard_types::Modifiers::CONTROL,
            );
            assert!(e.propagates(), "test setup: a fresh event must propagate");
            path_input_keydown(&e, edit_mode, input_val, input_err, on_navigate, "/reset");
            assert!(
                !e.propagates(),
                "typing in the path input must not let Ctrl+S (or any \
                 other key) reach the global keyboard handler behind it"
            );
        });
    }

    #[test]
    fn escape_resets_the_path_input_to_the_value_it_had_before_editing() {
        with_test_store(|_store| {
            let edit_mode = Signal::new_in_scope(true, ScopeId::ROOT);
            let input_val = Signal::new_in_scope(String::from("/typed/garbage"), ScopeId::ROOT);
            let input_err = Signal::new_in_scope(true, ScopeId::ROOT);
            // `Callback::new` needs an active scope on the stack, which
            // `with_test_store`'s `in_runtime` alone does not push (unlike
            // `Signal::new_in_scope`, which takes the scope explicitly) —
            // `Runtime::in_scope` supplies one just for this construction.
            let on_navigate: EventHandler<PathBuf> = dioxus_core::Runtime::current()
                .in_scope(ScopeId::ROOT, || EventHandler::new(|_: PathBuf| {}));
            let e = crate::keyboard::test_support::key_event(
                Key::Escape,
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            path_input_keydown(
                &e,
                edit_mode,
                input_val,
                input_err,
                on_navigate,
                "/original",
            );
            assert_eq!(*input_val.read(), "/original");
            assert!(!*edit_mode.read());
            assert!(!*input_err.read());
        });
    }

    // ── F197: `input_val` tracks `path_str` without an effect's lag ─────────
    //
    // Driven live (AT-SPI): clicking Back/Forward then immediately clicking
    // the breadcrumb's current segment to edit it showed the *previous*
    // directory in the input, not the one just navigated to, in 9 of 10
    // repeats — the `use_effect` syncing `input_val` from `path_str` had not
    // run yet by the time the click handler read `input_val`. Falsify by
    // reverting `path_input_sync`'s call site to a `use_effect`: these tests
    // of the pure guard keep passing (it is called the same way either way),
    // but restoring the effect reintroduces the lag these tests cannot see —
    // which is exactly why the fix is "call this synchronously in render",
    // not "keep calling it from somewhere".

    #[test]
    fn path_input_sync_updates_when_not_editing_and_the_path_changed() {
        assert_eq!(
            path_input_sync(false, "/old", "/new"),
            Some("/new".to_string())
        );
    }

    #[test]
    fn path_input_sync_does_nothing_while_editing_even_if_the_path_changed() {
        assert_eq!(path_input_sync(true, "/old", "/new"), None);
    }

    #[test]
    fn path_input_sync_does_nothing_once_already_in_sync() {
        assert_eq!(path_input_sync(false, "/same", "/same"), None);
    }

    // F99/C3: PathBar's Back/Forward/Up/Home/Open-folder buttons carried a
    // `title` tooltip but their content was a bare glyph — a screen reader
    // announces the character, not the action (F74/F80's defect class, in
    // the one view that hadn't been touched). `aria_label` now reuses the
    // same translated string `title` already used, so no new i18n key was
    // needed. Whether the attribute actually reaches the platform
    // accessibility tree is an AT-SPI/UIA assertion, not a unit test —
    // F74 recorded that same limit, and it still holds (the same shape as
    // review 093's disclosed-but-untestable toolbar `<select>`). What this
    // test can and does assert: the rendered element carries an
    // `aria-label` attribute with the expected translated text — falsify
    // by removing any one `aria_label:` from `PathBar` and the
    // corresponding assertion below fails.
    fn path_bar_aria_labels() -> Vec<String> {
        fn root() -> Element {
            rsx! {
                PathBar {
                    path: PathBuf::from("/tmp"),
                    can_back: true,
                    can_forward: true,
                    on_back: move |_| {},
                    on_forward: move |_| {},
                    on_navigate: move |_: PathBuf| {},
                    lang: Lang::En,
                    is_focused: false,
                    on_focus: move |_| {},
                    side_label: "Left pane".to_string(),
                    pane_id: "left",
                }
            }
        }
        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "aria-label",
                    value: dioxus_core::AttributeValue::Text(s),
                    ..
                } => Some(s.clone()),
                _ => None,
            })
            .collect()
    }

    /// F185: the path bar's always-visible buttons — ⌂/📁/✎ moved into the
    /// ⋯ menu, which is not in this list because it only renders while
    /// `menu_open` is true, and this just mounts the component fresh.
    #[test]
    fn path_bar_buttons_carry_the_expected_aria_label() {
        let aria_labels = path_bar_aria_labels();
        for expected in ["Back", "Forward", "Go up one directory", "More"] {
            assert!(
                aria_labels.iter().any(|l| l == expected),
                "expected an aria-label {expected:?} among the rendered \
                 attributes {aria_labels:?}"
            );
        }
    }

    /// F185/RFC-061 amendment: the path bar itself is now the labelled
    /// group the removed `role="heading"` pane-root cell used to be —
    /// "{side} — {current folder name}", kept current because it is
    /// computed from `path` on every render, not cached at mount.
    #[test]
    fn path_bar_group_label_names_the_side_and_the_current_folder() {
        let aria_labels = path_bar_aria_labels();
        assert!(
            aria_labels.iter().any(|l| l == "Left pane — tmp"),
            "expected the group aria-label \"Left pane — tmp\" among \
             {aria_labels:?}"
        );
    }

    /// F240 (review 241 §3, option A): `is_truncated` starts `false` (the
    /// real measurement only arrives once the JS bridge's `eval` resolves,
    /// which never happens in this `VirtualDom`-only harness — no real
    /// document to measure), so a fresh mount is exactly the
    /// "nothing is cut" case the "…" button must stay out of. Falsified:
    /// temporarily rendered the button unconditionally, confirmed this
    /// assertion fails, reverted.
    #[test]
    fn the_show_full_path_button_does_not_render_when_nothing_is_truncated() {
        let aria_labels = path_bar_aria_labels();
        assert!(
            !aria_labels.iter().any(|l| l == "Show full path"),
            "the overflow button must not render while nothing is \
             truncated, found among {aria_labels:?}"
        );
    }

    /// F240 (review 241 §3, option A): same reasoning as the test above —
    /// a fresh mount has `is_truncated == false`, so no breadcrumb button
    /// should be taken out of the Tab order. Falsified: temporarily made
    /// the root/`.bc-seg` buttons' `tabindex` unconditional `"-1"`,
    /// confirmed this assertion fails, reverted.
    #[test]
    fn no_breadcrumb_button_is_detabbed_when_nothing_is_truncated() {
        fn root() -> Element {
            rsx! {
                PathBar {
                    path: PathBuf::from("/home/a/b/c"),
                    can_back: true,
                    can_forward: true,
                    on_back: move |_| {},
                    on_forward: move |_| {},
                    on_navigate: move |_: PathBuf| {},
                    lang: Lang::En,
                    is_focused: false,
                    on_focus: move |_| {},
                    side_label: "Left pane".to_string(),
                    pane_id: "left",
                }
            }
        }
        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();
        let tabindexes: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "tabindex",
                    value: dioxus_core::AttributeValue::Text(s),
                    ..
                } => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert!(
            tabindexes.is_empty(),
            "expected no tabindex=-1 attribute while nothing is \
             truncated, found {tabindexes:?}"
        );
    }

    /// F239 (review 239 §4, handoff 117): a `.bc-seg` breadcrumb segment's
    /// accessible name is its own `aria-label`, carrying the whole,
    /// untruncated folder name — never the visible text content alone,
    /// which both `trunc_label`'s 20-character cap and (now fixed)
    /// `.bc-seg-label`'s own CSS ellipsis can shorten. Falsify by
    /// removing `aria_label` from the `.bc-seg` button: `title`'s
    /// value would still be found (unaffected), but no `aria-label`
    /// would carry the long name, and this assertion fails.
    #[test]
    fn a_long_breadcrumb_segment_names_itself_fully_in_aria_label() {
        fn root() -> Element {
            rsx! {
                PathBar {
                    path: PathBuf::from("/home/a-folder-name-well-past-twenty-characters-long/leaf"),
                    can_back: true,
                    can_forward: true,
                    on_back: move |_| {},
                    on_forward: move |_| {},
                    on_navigate: move |_: PathBuf| {},
                    lang: Lang::En,
                    is_focused: false,
                    on_focus: move |_| {},
                    side_label: "Left pane".to_string(),
                    pane_id: "left",
                }
            }
        }
        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();
        let aria_labels: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "aria-label",
                    value: dioxus_core::AttributeValue::Text(s),
                    ..
                } => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert!(
            aria_labels
                .iter()
                .any(|l| l == "a-folder-name-well-past-twenty-characters-long"),
            "expected the full, untruncated folder name among the rendered \
             aria-label attributes {aria_labels:?}"
        );
    }

    // ── TreeRow's caret accessibility (F212) ─────────────────────────────────
    //
    // Before this fix, a folder's expand/collapse caret was a bare `<span>`
    // with an `onclick` - no name, no role, no expanded/collapsed state for
    // a screen reader, even though sighted mouse users and keyboard users
    // (the arrow keys, handled in `dioxus-swdir-tree-core`) could both
    // already reach it. Falsify by reverting the `button`/`aria_label`/
    // `aria_expanded` change in `TreeRow` and re-running these.

    fn root_collapsed_folder() -> Element {
        rsx! {
            TreeRow {
                lang: Lang::En, path: PathBuf::from("/tmp/folder"),
                is_dir: true, is_expanded: false, is_selected: false, depth: 0,
                status: None,
                row_id: "test-row".to_string(), tab_stop: false,
                on_toggle: move |_| {}, on_select: move |_| {},
                on_dblclick: move |_| {}, on_verify: move |_| {}, on_verify_focus: move |_| {},
            }
        }
    }

    fn root_expanded_folder() -> Element {
        rsx! {
            TreeRow {
                lang: Lang::En, path: PathBuf::from("/tmp/folder"),
                is_dir: true, is_expanded: true, is_selected: false, depth: 0,
                status: None,
                row_id: "test-row".to_string(), tab_stop: false,
                on_toggle: move |_| {}, on_select: move |_| {},
                on_dblclick: move |_| {}, on_verify: move |_| {}, on_verify_focus: move |_| {},
            }
        }
    }

    fn root_file_row() -> Element {
        rsx! {
            TreeRow {
                lang: Lang::En, path: PathBuf::from("/tmp/file.txt"),
                is_dir: false, is_expanded: false, is_selected: false, depth: 0,
                status: None,
                row_id: "test-row".to_string(), tab_stop: false,
                on_toggle: move |_| {}, on_select: move |_| {},
                on_dblclick: move |_| {}, on_verify: move |_| {}, on_verify_focus: move |_| {},
            }
        }
    }

    fn tree_row_attrs(root: fn() -> Element) -> Vec<(&'static str, String)> {
        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();

        mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name,
                    value: dioxus_core::AttributeValue::Text(s),
                    ..
                } => Some((*name, s.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_collapsed_folder_row_announces_expand_folder_collapsed() {
        let attrs = tree_row_attrs(root_collapsed_folder);
        assert!(
            attrs
                .iter()
                .any(|(n, v)| *n == "aria-label" && v == "Expand folder"),
            "expected an aria-label \"Expand folder\" among {attrs:?}"
        );
        assert!(
            attrs
                .iter()
                .any(|(n, v)| *n == "aria-expanded" && v == "false"),
            "expected aria-expanded \"false\" among {attrs:?}"
        );
    }

    #[test]
    fn an_expanded_folder_row_announces_collapse_folder_expanded() {
        let attrs = tree_row_attrs(root_expanded_folder);
        assert!(
            attrs
                .iter()
                .any(|(n, v)| *n == "aria-label" && v == "Collapse folder"),
            "expected an aria-label \"Collapse folder\" among {attrs:?}"
        );
        assert!(
            attrs
                .iter()
                .any(|(n, v)| *n == "aria-expanded" && v == "true"),
            "expected aria-expanded \"true\" among {attrs:?}"
        );
    }

    // `aria-hidden="true"` on a file row's caret placeholder (`dir_pane.rs`'s
    // non-`is_dir` branch) is a literal, not an `if`-computed value, so
    // dioxus bakes it into the compiled template rather than emitting it as
    // a `SetAttribute` mutation here — the same limit `path_bar_aria_labels`
    // already notes: whether a *static* attribute reaches the rendered DOM
    // is an AT-SPI/UIA assertion, not something this mutation stream can
    // see. What this test asserts instead is the substantive contract: a
    // file row carries none of the folder caret's expand/collapse
    // semantics.
    #[test]
    fn a_file_row_carries_no_expand_state() {
        let attrs = tree_row_attrs(root_file_row);
        assert!(
            !attrs.iter().any(|(n, _)| *n == "aria-expanded"),
            "a file row has nothing to expand/collapse; found aria-expanded among {attrs:?}"
        );
        assert!(
            !attrs.iter().any(
                |(n, v)| *n == "aria-label" && (v == "Expand folder" || v == "Collapse folder")
            ),
            "a file row must not carry a folder caret label; found one among {attrs:?}"
        );
    }

    /// F235: a bidi control character in a file's own name never reaches
    /// the rendered tree row raw — `.tree-label` shows `BidiText`'s own
    /// marker instead. Falsify by reverting `TreeRow`'s `BidiText { text:
    /// name.clone(), lang }` back to a bare `"{name}"`: the raw character
    /// then reaches a `CreateTextNode` and this fails.
    #[test]
    fn a_bidi_control_character_in_a_tree_rows_own_name_never_reaches_the_rendered_page_raw() {
        fn root() -> Element {
            rsx! {
                TreeRow {
                    lang: Lang::En, path: PathBuf::from("/tmp/invoice\u{202E}fdp.exe"),
                    is_dir: false, is_expanded: false, is_selected: false, depth: 0,
                    status: None,
                    row_id: "test-row".to_string(), tab_stop: false,
                    on_toggle: move |_| {}, on_select: move |_| {},
                    on_dblclick: move |_| {}, on_verify: move |_| {}, on_verify_focus: move |_| {},
                }
            }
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

    // ── TreeRow's own accessible name and roving focus (handoff 141 stage 2,
    //    F257) ──────────────────────────────────────────────────────────────

    fn tree_row_with(row_id: &str, tab_stop: bool, is_dir: bool, is_expanded: bool) -> Element {
        rsx! {
            TreeRow {
                lang: Lang::En, path: PathBuf::from("/tmp/report.txt"),
                is_dir, is_expanded, is_selected: false, depth: 0,
                status: None,
                row_id: row_id.to_string(), tab_stop,
                on_toggle: move |_| {}, on_select: move |_| {},
                on_dblclick: move |_| {}, on_verify: move |_| {}, on_verify_focus: move |_| {},
            }
        }
    }

    /// Decision 5: the row's own name is "file name, status" - here with
    /// no status evidence yet (decision 6's fallback), "report.txt,
    /// Comparing…"-shaped text, never just the file name alone. Falsify
    /// by reverting the row's `aria_label` to nothing: this fails to find
    /// any `aria-label` naming the file at all.
    #[test]
    fn the_rows_own_name_carries_both_the_file_name_and_a_status() {
        fn root() -> Element {
            tree_row_with("test-row", false, false, false)
        }
        let attrs = tree_row_attrs(root);
        let name = attrs
            .iter()
            .find(|(n, v)| *n == "aria-label" && v.starts_with("report.txt"))
            .map(|(_, v)| v.clone());
        assert!(
            name.as_deref()
                .is_some_and(|n| n.len() > "report.txt, ".len()),
            "expected the row's own aria-label to carry \"report.txt\" and a \
             status after it, got {name:?} among {attrs:?}"
        );
    }

    /// Decision 2: `tab_stop` is the only thing that puts this row in Tab
    /// order (`tabindex="0"`) - every other row stays `"-1"`, reachable
    /// only by the roving-focus `document.getElementById` call, never by
    /// Tab.
    #[test]
    fn tab_stop_controls_the_rows_own_tabindex() {
        fn stop() -> Element {
            tree_row_with("test-row", true, false, false)
        }
        fn not_stop() -> Element {
            tree_row_with("test-row", false, false, false)
        }
        assert!(
            tree_row_attrs(stop)
                .iter()
                .any(|(n, v)| *n == "tabindex" && v == "0"),
            "a row that is its pane's tab stop must have tabindex=\"0\""
        );
        assert!(
            tree_row_attrs(not_stop)
                .iter()
                .any(|(n, v)| *n == "tabindex" && v == "-1"),
            "a row that is not its pane's tab stop must have tabindex=\"-1\""
        );
    }

    /// Decision 2: the row's own DOM `id` is exactly the `row_id` prop,
    /// so `ExplorerTree`'s roving-focus `document.getElementById` call
    /// reaches the right element.
    #[test]
    fn the_rows_dom_id_is_the_row_id_prop() {
        fn root() -> Element {
            tree_row_with("tree-row-l-deadbeef", false, false, false)
        }
        assert!(
            tree_row_attrs(root)
                .iter()
                .any(|(n, v)| *n == "id" && v == "tree-row-l-deadbeef"),
            "expected id=\"tree-row-l-deadbeef\" on the row"
        );
    }

    /// Decision 1: a folder row carries `aria-expanded` on the row
    /// itself (not only its caret button), reflecting `is_expanded`.
    #[test]
    fn a_folder_row_carries_aria_expanded_matching_is_expanded() {
        fn expanded() -> Element {
            tree_row_with("test-row", false, true, true)
        }
        fn collapsed() -> Element {
            tree_row_with("test-row", false, true, false)
        }
        assert!(
            tree_row_attrs(expanded)
                .iter()
                .any(|(n, v)| *n == "aria-expanded" && v == "true"),
            "an expanded folder row must carry aria-expanded=\"true\""
        );
        assert!(
            tree_row_attrs(collapsed)
                .iter()
                .any(|(n, v)| *n == "aria-expanded" && v == "false"),
            "a collapsed folder row must carry aria-expanded=\"false\""
        );
    }

    /// F235: the path bar's own current breadcrumb segment and its
    /// `title` tooltip both treat a bidi control character in the
    /// current folder's name — the visible text with `BidiText`'s own
    /// marker, the plain-text `title` with the `<U+XXXX>` escape.
    #[test]
    fn a_bidi_control_character_in_the_path_bars_current_folder_never_reaches_the_rendered_page_raw()
     {
        fn root() -> Element {
            rsx! {
                PathBar {
                    path: PathBuf::from("/tmp/invoice\u{202E}fdp.exe"),
                    can_back: true,
                    can_forward: true,
                    on_back: move |_| {},
                    on_forward: move |_| {},
                    on_navigate: move |_: PathBuf| {},
                    lang: Lang::En,
                    is_focused: false,
                    on_focus: move |_| {},
                    side_label: "Left pane".to_string(),
                    pane_id: "left",
                }
            }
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
        assert!(
            !title_attrs.iter().any(|t| t.contains('\u{202E}')),
            "the raw control character must never reach a title attribute either: {title_attrs:?}"
        );
        assert!(
            title_attrs.iter().any(|t| t.contains("<U+202E>")),
            "expected the <U+202E> escape among the title attributes: {title_attrs:?}"
        );
    }

    // ── ⋯ menu keyboard model (F185) ─────────────────────────────────────────
    //
    // `item_handles`/`more_btn_handle` are left `None` throughout: these
    // tests exercise the index math and the key-swallowing contract, not
    // `set_focus` itself (a real `MountedData` handle needs a live
    // renderer — `focus_handle`'s own doc comment covers why a `None`
    // handle is a safe no-op).

    #[test]
    fn more_btn_arrow_down_opens_the_menu() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(false, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::ArrowDown,
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            assert!(e.propagates(), "test setup");
            more_btn_keydown(&e, menu_open);
            assert!(*menu_open.read(), "↓ on ⋯ must open the menu");
            assert!(!e.propagates(), "↓ must not reach anything behind ⋯ either");
        });
    }

    #[test]
    fn more_btn_other_keys_do_not_open_the_menu_or_get_swallowed() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(false, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::Tab,
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            assert!(e.propagates(), "test setup");
            more_btn_keydown(&e, menu_open);
            assert!(!*menu_open.read(), "Tab must not open the menu");
            assert!(
                e.propagates(),
                "a plain button must keep its ordinary Tab behaviour"
            );
        });
    }

    #[test]
    fn open_pathbar_menu_opens_it() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(false, ScopeId::ROOT);
            open_pathbar_menu(menu_open);
            assert!(*menu_open.read());
        });
    }

    /// Wrap-around math, asserted against `menu_item_keydown`'s own return
    /// value — no signal needs to exist purely to make this observable.
    #[test]
    fn menu_item_arrow_down_wraps_from_the_last_item_to_the_first() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(true, ScopeId::ROOT);
            let item_handles = Signal::new_in_scope([None, None, None], ScopeId::ROOT);
            let more_btn_handle = Signal::new_in_scope(None, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::ArrowDown,
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            let next = menu_item_keydown(&e, 2, menu_open, item_handles, more_btn_handle);
            assert_eq!(next, Some(0), "must wrap from the last item to the first");
            assert!(
                *menu_open.read(),
                "arrow navigation must not close the menu"
            );
        });
    }

    #[test]
    fn menu_item_arrow_up_wraps_from_the_first_item_to_the_last() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(true, ScopeId::ROOT);
            let item_handles = Signal::new_in_scope([None, None, None], ScopeId::ROOT);
            let more_btn_handle = Signal::new_in_scope(None, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::ArrowUp,
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            let next = menu_item_keydown(&e, 0, menu_open, item_handles, more_btn_handle);
            assert_eq!(next, Some(2), "must wrap from the first item to the last");
        });
    }

    /// Handoff 074 §2.1: "Esc closes the menu and returns focus to ⋯." The
    /// focus-return itself needs a real `MountedData` handle (a live
    /// renderer) to observe — this is the half a unit test can: the menu
    /// closes.
    #[test]
    fn menu_item_escape_closes_the_menu() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(true, ScopeId::ROOT);
            let item_handles = Signal::new_in_scope([None, None, None], ScopeId::ROOT);
            let more_btn_handle = Signal::new_in_scope(None, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::Escape,
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            let next = menu_item_keydown(&e, 1, menu_open, item_handles, more_btn_handle);
            assert!(!*menu_open.read());
            assert_eq!(next, None);
        });
    }

    /// Review 156: Tab must close the menu (so its full-viewport
    /// `.pathbar-menu-catcher` does not linger and absorb the user's next
    /// click) but must leave the browser's own Tab-order traversal alone —
    /// the WAI-ARIA menu pattern, not a focus trap. Falsify by calling
    /// `e.prevent_default()` in the `Key::Tab` arm: this fails on the second
    /// assertion even though the menu still closes correctly.
    #[test]
    fn menu_item_tab_closes_the_menu_without_preventing_the_default_action() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(true, ScopeId::ROOT);
            let item_handles = Signal::new_in_scope([None, None, None], ScopeId::ROOT);
            let more_btn_handle = Signal::new_in_scope(None, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::Tab,
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            assert!(e.default_action_enabled(), "test setup");
            let next = menu_item_keydown(&e, 1, menu_open, item_handles, more_btn_handle);
            assert!(!*menu_open.read(), "Tab must close the menu");
            assert!(
                e.default_action_enabled(),
                "Tab's own focus-order traversal must not be prevented"
            );
            assert_eq!(next, None);
        });
    }

    /// Shift+Tab is the same key value with a modifier; the modifier must
    /// not change which arm handles it.
    #[test]
    fn menu_item_shift_tab_also_closes_the_menu_without_preventing_the_default_action() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(true, ScopeId::ROOT);
            let item_handles = Signal::new_in_scope([None, None, None], ScopeId::ROOT);
            let more_btn_handle = Signal::new_in_scope(None, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::Tab,
                dioxus::html::input_data::keyboard_types::Modifiers::SHIFT,
            );
            let next = menu_item_keydown(&e, 1, menu_open, item_handles, more_btn_handle);
            assert!(!*menu_open.read(), "Shift+Tab must close the menu");
            assert!(e.default_action_enabled());
            assert_eq!(next, None);
        });
    }

    /// "Keys in the open menu reach nothing behind it" (handoff 074 §2.1):
    /// every key on a menu item is swallowed, not only the ones this
    /// function gives a specific meaning to — the same
    /// `swallow_when_typing` discipline `path_input_keydown` and
    /// `filter_input_keydown` already follow. Falsify by removing the
    /// `swallow_when_typing` call: this fails on a plain character key that
    /// none of the `match` arms handle.
    #[test]
    fn menu_item_swallows_every_key_not_just_the_ones_it_acts_on() {
        with_test_store(|_store| {
            let menu_open = Signal::new_in_scope(true, ScopeId::ROOT);
            let item_handles = Signal::new_in_scope([None, None, None], ScopeId::ROOT);
            let more_btn_handle = Signal::new_in_scope(None, ScopeId::ROOT);
            let e = crate::keyboard::test_support::key_event(
                Key::Character("x".into()),
                dioxus::html::input_data::keyboard_types::Modifiers::empty(),
            );
            assert!(e.propagates(), "test setup");
            menu_item_keydown(&e, 0, menu_open, item_handles, more_btn_handle);
            assert!(!e.propagates());
        });
    }
}

#[cfg(test)]
mod filtering_executor_tests {
    use super::*;
    use dioxus_swdir_tree::LoadedEntry;

    fn payload() -> LoadPayload {
        let entry = |name: &str, is_dir: bool| LoadedEntry {
            path: PathBuf::from("/root").join(name),
            is_dir,
            is_hidden: false,
        };
        LoadPayload {
            path: PathBuf::from("/root"),
            generation: 1,
            depth: 0,
            result: Ok(vec![
                entry(".git", true),
                entry("build.log", false),
                entry("keep.txt", false),
            ]),
        }
    }

    /// Run one scan through the executor and return the names it listed.
    fn scan(exec: &FilteringExecutor) -> Vec<String> {
        let fut = exec.spawn_blocking(Box::new(payload));
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let payload = rt.block_on(fut);
        payload
            .result
            .unwrap()
            .iter()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    }

    /// F112: an executor built once — which is what `use_scan_driver` keeps —
    /// filters by the rules in force *when each scan is requested*, not the ones
    /// it was built with. Falsify by making `spawn_blocking` read the rules once
    /// at construction (a snapshot, the old shape): the second and third
    /// assertions fail.
    #[test]
    fn a_settings_change_reaches_the_next_scan_of_an_executor_built_earlier() {
        let shared = SharedIgnoreRules::new(IgnoreRules::default());
        let exec = FilteringExecutor {
            rules: shared.clone(),
        };
        assert_eq!(scan(&exec), vec![".git", "build.log", "keep.txt"]);

        shared.set(IgnoreRules::from_settings("", ".git"));
        assert_eq!(scan(&exec), vec!["build.log", "keep.txt"]);

        shared.set(IgnoreRules::from_settings("log", ".git"));
        assert_eq!(scan(&exec), vec!["keep.txt"]);

        shared.set(IgnoreRules::default());
        assert_eq!(scan(&exec), vec![".git", "build.log", "keep.txt"]);
    }

    /// Both panes' executors share one handle, so one settings change covers both.
    #[test]
    fn two_executors_sharing_a_handle_change_together() {
        let shared = SharedIgnoreRules::new(IgnoreRules::default());
        let left = FilteringExecutor {
            rules: shared.clone(),
        };
        let right = FilteringExecutor {
            rules: shared.clone(),
        };
        shared.set(IgnoreRules::from_settings("", ".git"));
        assert!(!scan(&left).contains(&".git".to_string()));
        assert!(!scan(&right).contains(&".git".to_string()));
    }
}
