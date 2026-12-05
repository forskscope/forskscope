//! Settings view: persistence helpers, modal dispatcher, and submodules.
//!
//! - `modal.rs`   — `SettingsModal` dialog (appearance, advanced, profiles)
//! - `profile.rs` — `AddProfileInline` form

pub mod modal;
pub mod profile;

use dioxus::prelude::*;
use forskscope_desktop::persist::schema::settings::runtime::{
    SettingsRuntimeOutcome, SettingsRuntimeResolution, resolve_and_commit,
};
use forskscope_desktop::persist::schema::settings::{PersistedSettings, SettingsRepository};
use forskscope_desktop::persist::schema::{PersistenceCommitError, PersistenceIoError};
use forskscope_ui_logic::SettingsRecoveryView;

use crate::state::{
    AppSettings, Lang, Modal, Notice, Store, Theme, config_file_path, misplaced_config_file_path,
};
use crate::ui::overlay::keybindings::KeyboardRefModal;
use crate::ui::overlay::modals::{
    AboutModal, BatchCopyModal, BatchResultModal, CloseTabModal, ConfirmDiffOptionChangeModal,
    ConfirmDirOpModal, ConfirmEncodingChangeModal, ConfirmSaveAsOverwriteModal, ExportReportModal,
    LargeLoadModal, OverwriteModal, ReloadModal, SaveAsModal, SaveErrorModal, SessionRecoveryModal,
    SettingsRecoveryModal, SwapModal,
};
use modal::SettingsModal;

#[cfg(test)]
mod tests;

// ── Persistence (RFC-076) ─────────────────────────────────────────────────────

fn repository() -> SettingsRepository {
    SettingsRepository::new(config_file_path("settings.json"))
}

/// F246 (handoff 130): the repository [`load`] reads through — once, at
/// startup, brings `settings.json` back from its pre-`0.204.0` misplaced
/// location first (handoff 130 §2's own rule), then reads from wherever
/// that rule says to. Every *other* call site (`persist`, by way of
/// [`repository`]) wants the plain, current-release path: by the time a
/// save can happen this run, `load` has already run once, so there is
/// nothing left to relocate.
///
/// `writable` is a parameter, not read from
/// [`crate::startup_mode::is_portable_read_only`] here, so a test can
/// drive both branches directly — that query reads a process-wide
/// `OnceLock` no test can safely set without racing every other test in
/// the same binary.
fn repository_for_load(writable: bool) -> SettingsRepository {
    let correct = config_file_path("settings.json");
    let misplaced = misplaced_config_file_path("settings.json");
    let outcome = forskscope_desktop::persist::schema::relocate::relocate_misplaced_config_file(
        &correct,
        &misplaced,
        "before-0.204",
        writable,
    );
    SettingsRepository::new(outcome.read_path(&correct, &misplaced).to_path_buf())
}

/// Merges `store.settings`'s UI-editable fields onto the cached canonical
/// value and writes it, unless `store.settings_write_disabled` is set — a
/// future/corrupt/unwritable source this run could not establish is safe to
/// overwrite (RFC-076 "persistence_write_disabled"). F62: a write failure is
/// shown to the user as an error toast rather than discarded.
pub fn persist(mut store: Store) {
    if *store.settings_write_disabled.read() {
        return;
    }
    let merged = build_save_payload(&store.settings.read(), &store.settings_v2_base.read());
    store.settings_v2_base.set(merged.clone());
    if let Err(e) = persist_settings(&merged, &repository()) {
        store.notify(
            crate::i18n::TranslatableMessage::new("could-not-save-settings")
                .arg("error", e.to_string())
                .isolating("error"),
        );
    }
}

/// The Store-independent half of [`persist`]: what gets written and where.
/// Split out so a test can exercise it against a temp-path repository
/// without needing a running Dioxus runtime to construct a `Store`.
pub fn build_save_payload(settings: &AppSettings, base: &PersistedSettings) -> PersistedSettings {
    settings.merge_into_v2(base)
}

/// Writes `payload` via `repo` — the exact repository call `persist` makes,
/// exposed for direct testing (handoff §6: "targeted tests proving the
/// actual UI startup and save functions use the new repositories"). F62:
/// returns the write's `Result` instead of discarding it.
pub fn persist_settings(
    payload: &PersistedSettings,
    repo: &SettingsRepository,
) -> Result<(), PersistenceIoError> {
    repo.save(payload)
}

/// Loads settings via the RFC-076 repository, durably committing any legacy
/// migration. Returns the UI-facing view alongside the full resolution, so
/// callers can decide what (if anything) to tell the user and whether
/// writes should start out disabled.
///
/// RFC-091 §3: private mode reads nothing — not even a real settings file
/// sitting at the installed location — so this never constructs a
/// repository, let alone reads through it, when
/// [`crate::startup_mode::is_private`]. The synthesized resolution is
/// `Fresh` (silent: no recovery toast or modal, exactly as a real first
/// launch would be) with `write_disabled: true`, which already makes
/// [`persist`] a no-op for the rest of this run — no second gate needed
/// there.
///
/// RFC-091 §2's "Read-only data location" is different: it still reads
/// normally (a settings file there was written while the folder *was*
/// writable, or came pre-populated), so the load below is unchanged; only
/// `write_disabled` is forced `true` afterward when
/// [`crate::startup_mode::is_portable_read_only`], overriding whatever the
/// resolution would otherwise have decided — "reads what it can... saves
/// nothing", not "starts from defaults" the way Private does.
pub fn load() -> (
    AppSettings,
    SettingsRuntimeResolution,
    Option<crate::state::SystemColorScheme>,
) {
    if crate::startup_mode::is_private() {
        let resolution = SettingsRuntimeResolution {
            value: PersistedSettings::default(),
            write_disabled: true,
            outcome: SettingsRuntimeOutcome::Fresh,
            raw_bytes: None,
        };
        let settings = AppSettings::from_v2(&resolution.value);
        return (settings, resolution, None);
    }
    let (settings, mut resolution, initial_system_color_scheme) = load_settings(
        &repository_for_load(!crate::startup_mode::is_portable_read_only()),
    );
    if crate::startup_mode::is_portable_read_only() {
        resolution.write_disabled = true;
    }
    (settings, resolution, initial_system_color_scheme)
}

/// The repository-explicit half of [`load`], exposed for direct testing.
///
/// Review 211 §3: the Linux portal is read synchronously, with a short
/// bound, *before* settings resolve here - only when it can actually
/// change the outcome (the saved theme is `System`, or the install is
/// `Fresh`), not on every Linux launch regardless of theme. This fixes
/// two things measured live in reply 185's own captures:
/// - **the flash:** a saved `System` used to render `Dark` for one frame
///   (the async portal reader, `state::settings::
///   spawn_system_preference_bridges`, only starts after the app mounts)
///   before snapping to the real value;
/// - **the fresh-install default:** `44830f7`'s own fix could only ever
///   answer `true`/`false` for Windows (synchronous there with no portal
///   at all) - Linux now gets a real answer too, instead of always
///   falling back to Dark.
///
/// The async reader still starts afterward regardless (`app.rs`'s
/// `onmounted`) and takes over for any *later* change — this is a
/// one-time seed for first paint, not a replacement for it.
pub fn load_settings(
    repo: &SettingsRepository,
) -> (
    AppSettings,
    SettingsRuntimeResolution,
    Option<crate::state::SystemColorScheme>,
) {
    let mut resolution = resolve_and_commit(repo);
    let is_fresh = matches!(resolution.outcome, SettingsRuntimeOutcome::Fresh);
    let saved_is_system = resolution.value.theme == forskscope_desktop::settings::ThemeId::System;

    let initial_system_color_scheme = if is_fresh || saved_is_system {
        crate::state::settings::synchronous_linux_color_scheme_read()
    } else {
        None
    };

    // RFC-097 stage 2 §2.1: "System is the default only for a settings
    // file that never saved a theme" - `Fresh` is exactly that (no file
    // existed at all; `Incompatible`/`CorruptPreserved` also resolve to
    // temporary defaults, but an actual theme choice may be sitting
    // unreadable in that file, so neither counts). Not applied to a
    // persisted `ThemeId::System` already on disk - that's handled by
    // `resolved_theme_css_class` at render time regardless of how it was
    // reached.
    if is_fresh
        && crate::state::settings::system_theme_offered(
            crate::state::settings::host_os(),
            initial_system_color_scheme.is_some(),
        )
    {
        resolution.value.theme = forskscope_desktop::settings::ThemeId::System;
    }
    let settings = AppSettings::from_v2(&resolution.value);
    (settings, resolution, initial_system_color_scheme)
}

/// Maps a settings load's resolution to a one-time startup toast: an
/// informational notice for a durably-committed migration. An outcome that
/// needs a blocking dialog (`Incompatible`/`CorruptPreserved`/
/// `Migrated(Failed)`) is no longer surfaced as a toast — see
/// [`recovery_modal`], patch 6's replacement for the interim toast this
/// function used to also produce.
pub fn recovery_notice(resolution: &SettingsRuntimeResolution) -> Option<Notice> {
    let view = SettingsRecoveryView::from_resolution(resolution);
    view.migration_notice
        .map(|n| Notice::success(crate::i18n::TranslatableMessage::new(n.message_id)))
}

/// The blocking-dialog counterpart of [`recovery_notice`] (RFC-076 patch 6):
/// `Some` exactly when [`SettingsRecoveryView::dialog`] is set, wrapping
/// `resolution` for [`crate::ui::overlay::modals::SettingsRecoveryModal`] to
/// render and act on.
pub fn recovery_modal(resolution: &SettingsRuntimeResolution) -> Option<Modal> {
    let view = SettingsRecoveryView::from_resolution(resolution);
    view.dialog
        .is_some()
        .then(|| Modal::SettingsRecovery(resolution.clone()))
}

/// Explicit, user-confirmed reset of a `Corrupt` settings file
/// (`RecoveryDialogAction::ResetAndBackupOriginal`): backs up
/// `original_bytes` then writes `value`. Thin wrapper so the recovery modal
/// doesn't need to know the repository's on-disk path.
pub fn reset_settings_with_backup(
    value: &PersistedSettings,
    original_bytes: &[u8],
) -> Result<(), PersistenceCommitError> {
    reset_settings(value, original_bytes, &repository())
}

/// The repository-explicit half of [`reset_settings_with_backup`], exposed
/// for direct testing (same split as [`load`]/[`load_settings`]).
pub fn reset_settings(
    value: &PersistedSettings,
    original_bytes: &[u8],
    repo: &SettingsRepository,
) -> Result<(), PersistenceCommitError> {
    repo.reset_with_backup(value, original_bytes).map(|_| ())
}

// ── Modal dispatcher ──────────────────────────────────────────────────────────

/// Handoff 135 round 3 (review 278 §1): round 2's guards redirected
/// through a Rust `onfocus` handler, which `spawn`s a task, which sends a
/// script back to the page - two hops between the page and Rust for one
/// key press. Until the script arrived, the guard itself held focus, so
/// a second quick `Tab` from the after-guard left the web view again -
/// the exact gap round 2 set out to close, never measured because every
/// run pressed one key and waited. These spans now carry no behavior of
/// their own at all: [`dialog_focus_guard_bridge`], installed once for
/// the app's whole lifetime (`app.rs`'s own `use_hook`, same precedent
/// as `resize_bridge`/`spawn_media_query_bridge`), redirects in the
/// same `focusin` event, with no hop to Rust.
///
/// `inert` on `main-content` (`app.rs`) is what traps focus inside a
/// dialog, but it also removes *everything after the dialog in the
/// document* - so `Tab` from the dialog's own last control had nowhere
/// to go: it left the web view for one press (AT-SPI finds no element
/// focused at all, confirmed live), before the window handed focus back
/// on the next one. Never inert itself (unlike `main-content`), so the
/// browser's native Tab order still reaches it.
///
/// These two empty spans sit immediately before and after the one open
/// dialog, both inside `ModalLayer` - `data-focus-guard` names which
/// side, so the bridge can find the dialog through the guard's own
/// sibling (`previousElementSibling`/`nextElementSibling`) rather than
/// "the first `[role=\"dialog\"]` in the document" (round 2's query,
/// wrong the moment more than one dialog-shaped thing exists). Landing
/// on either (`Tab` wrapping forward past the dialog's last control, or
/// `Shift+Tab` wrapping back past its first) redirects focus into the
/// dialog - so `Tab` and `Shift+Tab` both just wrap within the dialog's
/// own controls, the same as a native `<dialog>` already does.
/// Deliberately no `role` and no text (the handoff's own words) - this
/// is a focus relay, never a control a screen reader should describe,
/// and giving it `aria-hidden` instead would hide the very moment the
/// live keyboard check (handoff 135 §Show) needs to measure: whether
/// AT-SPI ever reports *this* element focused, even briefly, rather
/// than nothing.
#[component]
fn DialogFocusGuard(to_last: bool) -> Element {
    rsx! {
        span {
            tabindex: "0",
            "data-focus-guard": if to_last { "before" } else { "after" },
        }
    }
}

/// The one selector both the guard's own query and [`dialog_focus_guard_bridge`]
/// below agree on - kept as the one copy (review 278 §1), the same
/// standard focusable-element shape round 2 used.
const FOCUSABLE_SELECTOR: &str = "a[href], button:not([disabled]), input:not([disabled]), \
     select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex=\"-1\"])";

/// Installed exactly once, from `app.rs`'s own `use_hook` - `App` is
/// mounted once and never remounted by ordinary navigation (same
/// precedent as `resize_bridge`/`spawn_media_query_bridge`:
/// `document::eval` to add a persistent page-side listener, not a
/// per-render Rust handler). A capture-phase `focusin` listener on
/// `document` catches a guard gaining focus (`Tab`/`Shift+Tab` wrapping
/// past the dialog's last/first control) and redirects *in the same
/// event* - no `spawn`, no round trip to Rust, so there is no window
/// where the guard itself holds focus for a second key press to escape
/// through.
///
/// Finds the dialog through the guard's own sibling, never a document-
/// wide `[role="dialog"]` query (round 2's bug once more than one
/// dialog-shaped element could exist) - `modal_layer_body` below always
/// renders the guards as the dialog's immediate siblings, in that
/// order. Skips a focusable match with no on-screen box
/// (`getClientRects().length === 0`) - a `.focus()` call on one fails
/// silently and would otherwise leave focus sitting on the guard.
pub(crate) async fn dialog_focus_guard_bridge() {
    let js = format!(
        "document.addEventListener('focusin', (e) => {{ \
             const guard = e.target.closest('[data-focus-guard]'); \
             if (!guard) return; \
             const before = guard.dataset.focusGuard === 'before'; \
             const dialog = before ? guard.nextElementSibling : guard.previousElementSibling; \
             if (!dialog) return; \
             const f = Array.from(dialog.querySelectorAll('{FOCUSABLE_SELECTOR}')) \
                 .filter((el) => el.getClientRects().length > 0); \
             if (!f.length) return; \
             (before ? f[f.length - 1] : f[0]).focus(); \
         }}, true);"
    );
    let _ = dioxus::document::eval(&js).await;
}

#[component]
pub fn ModalLayer() -> Element {
    let store = use_context::<Store>();
    let modal = store.modal.read().cloned();
    modal_layer_body(modal)
}

/// The real work, split out from [`ModalLayer`] as a thin dispatcher over
/// it (same split as `app.rs`'s `onkeydown`/`global_key_action`) so a
/// test can drive every `Modal` value directly, through a `VirtualDom`,
/// without a `Store` or its context in the loop at all. A plain function
/// rather than a second `#[component]` - `Modal` (`state.rs`) carries no
/// `PartialEq` for `#[component]`'s own prop-memoization to require, and
/// adding one just for this would be a wider, unrelated change.
fn modal_layer_body(modal: Modal) -> Element {
    if matches!(modal, Modal::None) {
        return rsx! {};
    }
    rsx! {
        DialogFocusGuard { to_last: true }
        {modal_dialog(modal)}
        DialogFocusGuard { to_last: false }
    }
}

fn modal_dialog(modal: Modal) -> Element {
    match modal {
        Modal::None => rsx! {},
        Modal::Settings => rsx! { SettingsModal {} },
        Modal::ConfirmOverwrite(i, target) => rsx! { OverwriteModal { index: i, target } },
        Modal::SaveAs(i, path) => rsx! { SaveAsModal       { index: i, initial_path: path } },
        Modal::ConfirmSaveAsOverwrite(i, target) => rsx! {
            ConfirmSaveAsOverwriteModal { index: i, target }
        },
        Modal::ConfirmReload(i) => rsx! { ReloadModal       { index: i } },
        Modal::ConfirmSwap(i) => rsx! { SwapModal         { index: i } },
        Modal::ConfirmDiffOptionChange(i, options) => rsx! {
            ConfirmDiffOptionChangeModal { index: i, options }
        },
        Modal::ConfirmEncodingChange(i, label) => rsx! {
            ConfirmEncodingChangeModal { index: i, label }
        },
        Modal::ConfirmDirOp(op) => rsx! { ConfirmDirOpModal  { op } },
        Modal::ConfirmClose(i) => rsx! { CloseTabModal      { index: i } },
        Modal::About => rsx! { AboutModal         {} },
        Modal::ConfirmBatchCopy(spec) => rsx! { BatchCopyModal   { spec } },
        Modal::BatchResult(spec) => rsx! { BatchResultModal { spec } },
        Modal::KeyboardRef => rsx! { KeyboardRefModal {} },
        Modal::SettingsRecovery(resolution) => rsx! { SettingsRecoveryModal { resolution } },
        Modal::SessionRecovery(resolution) => rsx! { SessionRecoveryModal { resolution } },
        Modal::ConfirmLargeLoad(prompt) => rsx! { LargeLoadModal { prompt } },
        Modal::SaveError(i, target, view) => rsx! {
            SaveErrorModal { index: i, target, view }
        },
        Modal::ExportReport(i) => rsx! { ExportReportModal { index: i } },
        Modal::ExportDirReport(l, r, entries, initial_format) => rsx! {
            crate::ui::view::export_dir_report::ExportDirReportModal {
                left_root: l, right_root: r, entries, initial_format,
            }
        },
    }
}

// ── Type helpers (used by modal.rs and settings tests) ───────────────────────

pub(crate) fn tv(t: Theme) -> &'static str {
    match t {
        Theme::Dark => "dark",
        Theme::Light => "light",
        Theme::Night => "night",
        Theme::System => "system",
    }
}
pub(crate) fn tf(s: &str) -> Theme {
    match s {
        "light" => Theme::Light,
        "night" => Theme::Night,
        "system" => Theme::System,
        _ => Theme::Dark,
    }
}
pub(crate) fn lv(l: Lang) -> &'static str {
    match l {
        Lang::En => "en",
        Lang::Ja => "ja",
        // Never actually reached: the Settings dialog's own language
        // `<select>` offers only "en"/"ja" (a hardcoded two-option
        // list, not driven by `Lang`'s own variants), so this value is
        // never read back from it.
        #[cfg(feature = "layout-probe")]
        Lang::Pseudo => "pseudo",
    }
}
pub(crate) fn lf(s: &str) -> Lang {
    match s {
        "ja" => Lang::Ja,
        _ => Lang::En,
    }
}

#[cfg(test)]
mod modal_layer_tests {
    use dioxus::prelude::*;

    use super::modal_layer_body;
    use crate::state::{AppSettings, Modal, Store};

    /// How many elements this render set a `data-focus-guard` value onto.
    /// `tabindex="0"` itself is a static literal - like `PassiveLiveRegion`'s
    /// `role="status"` (`app.rs`'s own doc comment on that component), it
    /// is baked into the compiled `Template` and never appears as its own
    /// `SetAttribute` mutation. `data-focus-guard`'s own value (`"before"`/
    /// `"after"`, chosen by the `to_last` prop at each call site) *is*
    /// dynamic, the same way `app.rs`'s `inert: if dialog_open { "true" }`
    /// is - handoff 135 round 3 (review 278 §1) asks this to count that
    /// attribute directly, now that the guard carries no `onfocus`
    /// listener at all (the redirect moved entirely into
    /// [`dialog_focus_guard_bridge`], installed once from `app.rs`).
    fn focus_guard_count(mutations: &dioxus_core::Mutations) -> usize {
        mutations
            .edits
            .iter()
            .filter(|m| matches!(m, dioxus_core::Mutation::SetAttribute { name, .. } if *name == "data-focus-guard"))
            .count()
    }

    /// Handoff 135 round 2 (review 276 §1): with no dialog open, there is
    /// nothing to wrap focus around, so `ModalLayer` renders neither
    /// focus guard. Falsify by moving the two `DialogFocusGuard`s outside
    /// the `Modal::None` early return: this assertion then finds two.
    #[test]
    fn no_dialog_open_renders_no_focus_guard() {
        fn root() -> Element {
            modal_layer_body(Modal::None)
        }
        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();
        assert_eq!(
            focus_guard_count(&mutations),
            0,
            "with no dialog open, ModalLayer must render no focus guard"
        );
    }

    /// The same round: an open dialog is bracketed by exactly two focus
    /// guards, one before and one after. Falsify by dropping the second
    /// `DialogFocusGuard { to_last: false }` (the "after" guard review
    /// 276 §1 asks for): this assertion then finds one, not two.
    #[test]
    fn a_dialog_open_is_bracketed_by_exactly_two_focus_guards() {
        fn root() -> Element {
            // `AboutModal` (the body `Modal::About` dispatches to) reads
            // `Store` from context on its own - this provides one, same
            // default as every other test that mounts a real modal.
            use_context_provider(|| Store::new(AppSettings::default(), Default::default(), false));
            modal_layer_body(Modal::About)
        }
        let mut vdom = VirtualDom::new(root);
        let mutations = vdom.rebuild_to_vec();
        assert_eq!(
            focus_guard_count(&mutations),
            2,
            "an open dialog must be bracketed by exactly two focus guards"
        );
    }
}
