//! Runtime resolution for the session file (RFC-076 §"User-facing behavior",
//! implementation sequence step 4: "Add runtime adapter tests before changing
//! `App`"). Mirrors [`super::super::settings::runtime`]; see its module doc
//! for the full rationale.

use super::{PersistedSession, SessionRepository};
use crate::persist::schema::{PersistenceError, PersistenceLoad};

/// What happened when resolving a session file at startup.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionRuntimeOutcome {
    /// No file existed; the resolved value is defaults (no restorable tabs).
    Fresh,
    /// A current v2 file was loaded as-is.
    Current,
    /// The file's schema is newer than this build understands. The original
    /// bytes are untouched on disk; the resolved value is temporary
    /// defaults (no restorable tabs).
    Incompatible { schema: String, version: u32 },
    /// The file could not be parsed as any recognized shape (including an
    /// unversioned file — F248, RFC-076's 2026-12-28 amendment). The
    /// original bytes are untouched on disk; the resolved value is
    /// temporary defaults (no restorable tabs).
    CorruptPreserved { detail: PersistenceError },
}

/// The resolved session state for this run.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionRuntimeResolution {
    pub value: PersistedSession,
    /// `true` whenever this run must not write the file back: a
    /// future/corrupt (including unversioned) source (RFC-076
    /// "persistence_write_disabled") — nothing has established that
    /// overwriting the file is safe.
    pub write_disabled: bool,
    pub outcome: SessionRuntimeOutcome,
    /// The exact bytes read at load time, when a file was present.
    /// Patch 6: a `CorruptPreserved` outcome's explicit, user-confirmed
    /// "reset" action needs these to back up the corrupt file before
    /// replacing it.
    pub raw_bytes: Option<Vec<u8>>,
}

/// Loads `repo`. Never writes — every outcome here is read-only by
/// definition.
pub fn resolve_and_commit(repo: &SessionRepository) -> SessionRuntimeResolution {
    let (load, raw) = repo.load_with_raw();
    match load {
        PersistenceLoad::Missing { defaults } => SessionRuntimeResolution {
            value: defaults,
            write_disabled: false,
            outcome: SessionRuntimeOutcome::Fresh,
            raw_bytes: raw,
        },
        PersistenceLoad::Current { value } => SessionRuntimeResolution {
            value,
            write_disabled: false,
            outcome: SessionRuntimeOutcome::Current,
            raw_bytes: raw,
        },
        PersistenceLoad::FutureVersion { schema, version } => SessionRuntimeResolution {
            value: PersistedSession::default(),
            write_disabled: true,
            outcome: SessionRuntimeOutcome::Incompatible { schema, version },
            raw_bytes: raw,
        },
        PersistenceLoad::Corrupt { detail } => SessionRuntimeResolution {
            value: PersistedSession::default(),
            write_disabled: true,
            outcome: SessionRuntimeOutcome::CorruptPreserved { detail },
            raw_bytes: raw,
        },
    }
}
