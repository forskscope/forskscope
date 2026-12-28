//! Runtime resolution for the settings file (RFC-076 §"User-facing behavior",
//! implementation sequence step 4: "Add runtime adapter tests before changing
//! `App`").
//!
//! [`resolve_and_commit`] decides what value a run should actually use. Pure
//! data out: no dialog text, no Dioxus/GTK dependency.
//! `forskscope_ui::ui::view::settings::load` calls this directly at startup;
//! `app_json_settings::ConfigManager` is no longer called from production
//! code.

use super::{PersistedSettings, SettingsRepository};
use crate::persist::schema::{PersistenceError, PersistenceLoad};

/// What happened when resolving a settings file at startup.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsRuntimeOutcome {
    /// No file existed; the resolved value is defaults.
    Fresh,
    /// A current v2 file was loaded as-is.
    Current,
    /// The file's schema is newer than this build understands. The original
    /// bytes are untouched on disk; the resolved value is temporary
    /// defaults.
    Incompatible { schema: String, version: u32 },
    /// The file could not be parsed as any recognized shape (including an
    /// unversioned file — F248, RFC-076's 2026-12-28 amendment). The
    /// original bytes are untouched on disk; the resolved value is
    /// temporary defaults.
    CorruptPreserved { detail: PersistenceError },
}

/// The resolved settings state for this run.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsRuntimeResolution {
    pub value: PersistedSettings,
    /// `true` whenever this run must not write the file back: a
    /// future/corrupt (including unversioned) source (RFC-076
    /// "persistence_write_disabled") — nothing has established that
    /// overwriting the file is safe.
    pub write_disabled: bool,
    pub outcome: SettingsRuntimeOutcome,
    /// The exact bytes read at load time, when a file was present.
    /// Patch 6: a `CorruptPreserved` outcome's explicit, user-confirmed
    /// "reset" action needs these to back up the corrupt file before
    /// replacing it.
    pub raw_bytes: Option<Vec<u8>>,
}

/// Loads `repo`. Never writes — every outcome here is read-only by
/// definition.
pub fn resolve_and_commit(repo: &SettingsRepository) -> SettingsRuntimeResolution {
    let (load, raw) = repo.load_with_raw();
    match load {
        PersistenceLoad::Missing { defaults } => SettingsRuntimeResolution {
            value: defaults,
            write_disabled: false,
            outcome: SettingsRuntimeOutcome::Fresh,
            raw_bytes: raw,
        },
        PersistenceLoad::Current { value } => SettingsRuntimeResolution {
            value,
            write_disabled: false,
            outcome: SettingsRuntimeOutcome::Current,
            raw_bytes: raw,
        },
        PersistenceLoad::FutureVersion { schema, version } => SettingsRuntimeResolution {
            value: PersistedSettings::default(),
            write_disabled: true,
            outcome: SettingsRuntimeOutcome::Incompatible { schema, version },
            raw_bytes: raw,
        },
        PersistenceLoad::Corrupt { detail } => SettingsRuntimeResolution {
            value: PersistedSettings::default(),
            write_disabled: true,
            outcome: SettingsRuntimeOutcome::CorruptPreserved { detail },
            raw_bytes: raw,
        },
    }
}
