//! RFC-076 patch 3: runtime adapter tests (implementation sequence step 4,
//! "Add runtime adapter tests before changing `App`").
//!
//! Exercises [`crate::persist::schema::settings::runtime::resolve_and_commit`]
//! and its session mirror end to end against real temp-path repositories:
//! fresh/current pass through unchanged, and unversioned/future/corrupt
//! files resolve to temporary defaults with writes disabled and the
//! original bytes untouched (F248, RFC-076's 2026-12-28 amendment: a v0
//! file is one more unversioned case, no longer migrated).

use std::fs;
use std::path::PathBuf;

use crate::persist::schema::PersistenceError;
use crate::persist::schema::session::runtime::{
    SessionRuntimeOutcome, resolve_and_commit as resolve_session,
};
use crate::persist::schema::session::{PersistedSession, SessionRepository};
use crate::persist::schema::settings::runtime::{
    SettingsRuntimeOutcome, resolve_and_commit as resolve_settings,
};
use crate::persist::schema::settings::{PersistedSettings, SettingsRepository};

fn temp_path(tag: &str, file_name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fsk-persist-v2-runtime-{tag}-{}",
        std::process::id()
    ));
    let _ = fs::create_dir_all(&dir);
    dir.join(file_name)
}

fn pre_v2_backup_path_for(path: &std::path::Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.pre-v2.bak",
        path.file_name().unwrap().to_string_lossy()
    ))
}

fn fixture(name: &str) -> String {
    fs::read_to_string(format!(
        "{}/src/tests/fixtures/persistence/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap_or_else(|e| panic!("failed to read fixture {name}: {e}"))
}

// ── Settings ─────────────────────────────────────────────────────────────

#[test]
fn settings_resolve_missing_is_fresh_and_writable() {
    let path = temp_path("settings-fresh", "settings.json");
    let _ = fs::remove_file(&path);
    let repo = SettingsRepository::new(path);

    let resolved = resolve_settings(&repo);
    assert_eq!(resolved.value, PersistedSettings::default());
    assert!(!resolved.write_disabled);
    assert_eq!(resolved.outcome, SettingsRuntimeOutcome::Fresh);
}

#[test]
fn settings_resolve_current_passes_through_unchanged() {
    let path = temp_path("settings-current", "settings.json");
    let repo = SettingsRepository::new(path);
    let value = PersistedSettings {
        diff_font_size: 22,
        ..PersistedSettings::default()
    };
    repo.save(&value).unwrap();

    let resolved = resolve_settings(&repo);
    assert_eq!(resolved.value, value);
    assert!(!resolved.write_disabled);
    assert_eq!(resolved.outcome, SettingsRuntimeOutcome::Current);
}

/// F248 (RFC-076's 2026-12-28 amendment): the same v0 fixture the old
/// migration test used to feed `resolve_and_commit` now reaches
/// `CorruptPreserved { detail: Unversioned }` instead — write-disabled,
/// bytes untouched, and no `.pre-v2.bak` sibling (that backup belonged to
/// the removed migration, not to this outcome).
#[test]
fn settings_resolve_unversioned_v0_file_disables_writes_and_preserves_bytes() {
    let path = temp_path("settings-unversioned-v0", "settings.json");
    let legacy_raw = fixture("settings-v0.json");
    fs::write(&path, &legacy_raw).unwrap();
    let repo = SettingsRepository::new(path.clone());

    let resolved = resolve_settings(&repo);
    assert!(matches!(
        resolved.outcome,
        SettingsRuntimeOutcome::CorruptPreserved {
            detail: PersistenceError::Unversioned
        }
    ));
    assert!(resolved.write_disabled);
    assert_eq!(fs::read_to_string(&path).unwrap(), legacy_raw);
    assert!(
        !pre_v2_backup_path_for(&path).exists(),
        "an unversioned file must not get a .pre-v2.bak - that belonged to the removed migration"
    );
}

#[test]
fn settings_resolve_future_version_disables_writes_and_preserves_bytes() {
    let path = temp_path("settings-future", "settings.json");
    let raw = serde_json::json!({
        "schema_name": "settings",
        "schema_version": 99,
        "app_version": "0.165.1",
        "created_unix": 0,
        "updated_unix": 0,
        "payload": {},
    })
    .to_string();
    fs::write(&path, &raw).unwrap();
    let repo = SettingsRepository::new(path.clone());

    let resolved = resolve_settings(&repo);
    assert_eq!(resolved.value, PersistedSettings::default());
    assert!(resolved.write_disabled);
    match resolved.outcome {
        SettingsRuntimeOutcome::Incompatible { schema, version } => {
            assert_eq!(schema, "settings");
            assert_eq!(version, 99);
        }
        other => panic!("expected Incompatible, got {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        raw,
        "bytes must be untouched"
    );
}

#[test]
fn settings_resolve_corrupt_disables_writes_and_preserves_bytes() {
    let path = temp_path("settings-corrupt", "settings.json");
    fs::write(&path, "{not valid json").unwrap();
    let repo = SettingsRepository::new(path.clone());

    let resolved = resolve_settings(&repo);
    assert_eq!(resolved.value, PersistedSettings::default());
    assert!(resolved.write_disabled);
    assert!(matches!(
        resolved.outcome,
        SettingsRuntimeOutcome::CorruptPreserved { .. }
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{not valid json");
    // Patch 6: raw_bytes must be populated for Corrupt, or an explicit
    // reset (SettingsRepository::reset_with_backup) has nothing to back up.
    assert_eq!(
        resolved.raw_bytes.as_deref(),
        Some(b"{not valid json".as_slice())
    );
}

// ── Session ──────────────────────────────────────────────────────────────

#[test]
fn session_resolve_missing_is_fresh_and_writable() {
    let path = temp_path("session-fresh", "session.json");
    let _ = fs::remove_file(&path);
    let repo = SessionRepository::new(path);

    let resolved = resolve_session(&repo);
    assert_eq!(resolved.value, PersistedSession::default());
    assert!(!resolved.write_disabled);
    assert_eq!(resolved.outcome, SessionRuntimeOutcome::Fresh);
}

/// F248 (RFC-076's 2026-12-28 amendment): the same v0 fixture the old
/// migration test used to feed `resolve_and_commit` now reaches
/// `CorruptPreserved { detail: Unversioned }` instead — write-disabled,
/// bytes untouched, and no `.pre-v2.bak` sibling (that backup belonged to
/// the removed migration, not to this outcome).
#[test]
fn session_resolve_unversioned_v0_file_disables_writes_and_preserves_bytes() {
    let path = temp_path("session-unversioned-v0", "session.json");
    let legacy_raw = fixture("session-v0.json");
    fs::write(&path, &legacy_raw).unwrap();
    let repo = SessionRepository::new(path.clone());

    let resolved = resolve_session(&repo);
    assert!(matches!(
        resolved.outcome,
        SessionRuntimeOutcome::CorruptPreserved {
            detail: PersistenceError::Unversioned
        }
    ));
    assert!(resolved.write_disabled);
    assert_eq!(fs::read_to_string(&path).unwrap(), legacy_raw);
    assert!(
        !pre_v2_backup_path_for(&path).exists(),
        "an unversioned file must not get a .pre-v2.bak - that belonged to the removed migration"
    );
}

#[test]
fn session_resolve_future_version_disables_writes_and_preserves_bytes() {
    let path = temp_path("session-future", "session.json");
    let raw = serde_json::json!({
        "schema_name": "session",
        "schema_version": 99,
        "app_version": "0.165.1",
        "created_unix": 0,
        "updated_unix": 0,
        "payload": {},
    })
    .to_string();
    fs::write(&path, &raw).unwrap();
    let repo = SessionRepository::new(path.clone());

    let resolved = resolve_session(&repo);
    assert_eq!(resolved.value, PersistedSession::default());
    assert!(resolved.write_disabled);
    assert!(matches!(
        resolved.outcome,
        SessionRuntimeOutcome::Incompatible { .. }
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
}

#[test]
fn session_resolve_corrupt_disables_writes_and_preserves_bytes() {
    let path = temp_path("session-corrupt", "session.json");
    fs::write(&path, "{not valid json").unwrap();
    let repo = SessionRepository::new(path.clone());

    let resolved = resolve_session(&repo);
    assert_eq!(resolved.value, PersistedSession::default());
    assert!(resolved.write_disabled);
    assert!(matches!(
        resolved.outcome,
        SessionRuntimeOutcome::CorruptPreserved { .. }
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{not valid json");
    assert_eq!(
        resolved.raw_bytes.as_deref(),
        Some(b"{not valid json".as_slice())
    );
}
