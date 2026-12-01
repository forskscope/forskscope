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

#[component]
pub fn ModalLayer() -> Element {
    let store = use_context::<Store>();
    let modal = store.modal.read().cloned();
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
