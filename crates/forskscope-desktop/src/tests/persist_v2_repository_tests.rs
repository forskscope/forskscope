//! RFC-076 patch 2/3: explicit-path repository safe-write tests.
//!
//! Covers the handoff's "Repository and safe-write tests" acceptance:
//! `Missing` on an absent file, save/load round-trip, reset-backup semantics
//! (created once, never overwritten by a retry, refuses to proceed when the
//! file changed since the caller's `load_with_raw` — review 037 N1), and
//! that an ordinary save leaves no stray temp file behind. Every path here
//! is a temporary explicit path — never the developer's real config
//! directory. The migration-commit backup semantics this file used to
//! cover (`commit_migration`, `.pre-v2.bak`) were removed by F248 (RFC-076's
//! 2026-12-28 amendment): v0 is no longer migrated, so there is nothing left
//! to commit.

use std::fs;
use std::path::PathBuf;

use crate::persist::schema::session::{PersistedSession, SessionRepository};
use crate::persist::schema::settings::{PersistedSettings, SettingsRepository};
use crate::persist::schema::{PersistenceCommitError, PersistenceLoad};

fn temp_path(tag: &str, file_name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fsk-persist-v2-{tag}-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir.join(file_name)
}

fn backup_path_for(path: &std::path::Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.pre-v2.bak",
        path.file_name().unwrap().to_string_lossy()
    ))
}

fn reset_backup_path_for(path: &std::path::Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.reset.bak",
        path.file_name().unwrap().to_string_lossy()
    ))
}

// ── Settings ─────────────────────────────────────────────────────────────

#[test]
fn settings_missing_file_returns_defaults() {
    let path = temp_path("settings-missing", "settings.json");
    let _ = fs::remove_file(&path);
    let repo = SettingsRepository::new(path);
    match repo.load() {
        PersistenceLoad::Missing { defaults } => {
            assert_eq!(defaults, PersistedSettings::default())
        }
        other => panic!("expected Missing, got {other:?}"),
    }
}

#[test]
fn settings_save_then_load_round_trips() {
    let path = temp_path("settings-roundtrip", "settings.json");
    let repo = SettingsRepository::new(path);
    let value = PersistedSettings {
        diff_font_size: 20,
        ignore_extensions: "o, tmp".into(),
        ..PersistedSettings::default()
    };
    repo.save(&value).expect("save must succeed");
    match repo.load() {
        PersistenceLoad::Current { value: loaded } => assert_eq!(loaded, value),
        other => panic!("expected Current, got {other:?}"),
    }
}

/// F89/RFC-082 §D5 §3a: `atomic_replace` itself must not create parent
/// directories — that stays `atomic_write_envelope`'s job, deliberately
/// (F61/F62: the first write a fresh install makes, into
/// `~/.config/forskscope`, which nothing else creates beforehand). This is
/// the caller-level proof that the split still holds: a settings write into
/// a directory that does not exist yet — not even created by `temp_path`'s
/// usual `create_dir_all` — must still succeed, via the repository's own
/// parent-creation call.
#[test]
fn settings_save_into_a_missing_parent_directory_still_succeeds() {
    let dir = std::env::temp_dir().join(format!(
        "fsk-persist-v2-settings-fresh-install-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    assert!(
        !dir.exists(),
        "test setup: the directory must not exist yet"
    );

    let path = dir.join("settings.json");
    let repo = SettingsRepository::new(path.clone());
    repo.save(&PersistedSettings::default())
        .expect("save into a missing parent directory must still succeed");

    match repo.load() {
        PersistenceLoad::Current { value } => assert_eq!(value, PersistedSettings::default()),
        other => panic!("expected Current, got {other:?}"),
    }
}

#[test]
fn settings_save_leaves_no_stray_temp_file() {
    // F89/RFC-082 §D5: filtering by name for "fsk-tmp" would now be
    // vacuous — `atomic_replace`'s temp file has a random `tempfile`-
    // generated name (verified empirically: a real save's directory
    // listing mid-flight shows no "fsk-tmp" substring anywhere), so that
    // filter would always find nothing regardless of whether a stray file
    // is actually left behind. Assert against every entry that isn't the
    // target file instead — a check that doesn't depend on knowing the
    // implementation's temp-naming scheme.
    let path = temp_path("settings-notemp", "settings.json");
    let repo = SettingsRepository::new(path.clone());
    repo.save(&PersistedSettings::default()).unwrap();
    let dir = path.parent().unwrap();
    let target_name = path.file_name().unwrap().to_string_lossy().into_owned();
    let stray: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| *name != target_name)
        .collect();
    assert!(
        stray.is_empty(),
        "stray file(s) left behind besides the target: {stray:?}"
    );
}

#[test]
fn settings_resave_preserves_created_unix() {
    let path = temp_path("settings-created", "settings.json");
    let repo = SettingsRepository::new(path.clone());
    repo.save(&PersistedSettings::default()).unwrap();
    let first_raw = fs::read_to_string(&path).unwrap();
    let first_created = created_unix_of(&first_raw);

    // A second save, with different content, should not reset created_unix.
    let changed = PersistedSettings {
        context_lines: 9,
        ..PersistedSettings::default()
    };
    repo.save(&changed).unwrap();
    let second_raw = fs::read_to_string(&path).unwrap();
    assert_eq!(created_unix_of(&second_raw), first_created);
}

#[test]
fn settings_reset_with_backup_creates_a_distinct_backup_and_writes_the_value() {
    let path = temp_path("settings-reset", "settings.json");
    let corrupt = b"{not valid json";
    fs::write(&path, corrupt).unwrap();

    let repo = SettingsRepository::new(path.clone());
    let outcome = repo
        .reset_with_backup(&PersistedSettings::default(), corrupt)
        .expect("reset_with_backup must succeed");

    let backup_path = outcome.backup_path.expect("backup path must be reported");
    assert_eq!(backup_path, reset_backup_path_for(&path));
    assert_ne!(
        backup_path,
        backup_path_for(&path),
        "a reset backup must not reuse the .pre-v2.bak migration-backup name"
    );
    assert_eq!(fs::read(&backup_path).unwrap(), corrupt);
    match repo.load() {
        PersistenceLoad::Current { value } => assert_eq!(value, PersistedSettings::default()),
        other => panic!("expected Current after reset, got {other:?}"),
    }
}

#[test]
fn settings_reset_with_backup_does_not_overwrite_existing_backup() {
    let path = temp_path("settings-reset-retry", "settings.json");
    let corrupt = b"{not valid json";
    fs::write(&path, corrupt).unwrap();
    let backup_path = reset_backup_path_for(&path);
    let stale_backup = b"a reset backup already on disk from a prior attempt";
    fs::write(&backup_path, stale_backup).unwrap();

    let repo = SettingsRepository::new(path.clone());
    let outcome = repo
        .reset_with_backup(&PersistedSettings::default(), corrupt)
        .expect("reset_with_backup must succeed");

    assert_eq!(outcome.backup_path.as_deref(), Some(backup_path.as_path()));
    assert_eq!(fs::read(&backup_path).unwrap(), stale_backup);
}

#[test]
fn settings_reset_with_backup_rejects_stale_bytes_after_external_change() {
    let path = temp_path("settings-reset-conflict", "settings.json");
    let corrupt = b"{not valid json";
    fs::write(&path, corrupt).unwrap();
    let repo = SettingsRepository::new(path.clone());

    let changed = b"changed after load, before reset";
    fs::write(&path, changed).unwrap();

    let err = repo
        .reset_with_backup(&PersistedSettings::default(), corrupt)
        .expect_err("must reject stale original_bytes");
    assert_eq!(err, PersistenceCommitError::Conflict);
    assert_eq!(
        fs::read(&path).unwrap(),
        changed,
        "target must be untouched"
    );
    assert!(
        !reset_backup_path_for(&path).exists(),
        "no backup should be created for a rejected reset"
    );
}

#[test]
fn settings_load_with_raw_pairs_bytes_with_the_loaded_value() {
    let path = temp_path("settings-load-raw", "settings.json");
    let repo = SettingsRepository::new(path.clone());
    repo.save(&PersistedSettings::default()).unwrap();

    let (load, raw) = repo.load_with_raw();
    match load {
        PersistenceLoad::Current { value } => assert_eq!(value, PersistedSettings::default()),
        other => panic!("expected Current, got {other:?}"),
    }
    assert_eq!(raw.unwrap(), fs::read(&path).unwrap());
}

#[test]
fn settings_load_with_raw_returns_no_bytes_when_missing() {
    let path = temp_path("settings-load-raw-missing", "settings.json");
    let _ = fs::remove_file(&path);
    let repo = SettingsRepository::new(path);
    let (_, raw) = repo.load_with_raw();
    assert_eq!(raw, None);
}

fn created_unix_of(raw: &str) -> u64 {
    let value: serde_json::Value = serde_json::from_str(raw).unwrap();
    value.get("created_unix").unwrap().as_u64().unwrap()
}

// ── Session ──────────────────────────────────────────────────────────────

#[test]
fn session_missing_file_returns_defaults() {
    let path = temp_path("session-missing", "session.json");
    let _ = fs::remove_file(&path);
    let repo = SessionRepository::new(path);
    match repo.load() {
        PersistenceLoad::Missing { defaults } => {
            assert_eq!(defaults, PersistedSession::default())
        }
        other => panic!("expected Missing, got {other:?}"),
    }
}

#[test]
fn session_save_then_load_round_trips() {
    let path = temp_path("session-roundtrip", "session.json");
    let repo = SessionRepository::new(path);
    let value = PersistedSession::default();
    repo.save(&value).expect("save must succeed");
    match repo.load() {
        PersistenceLoad::Current { value: loaded } => assert_eq!(loaded, value),
        other => panic!("expected Current, got {other:?}"),
    }
}

#[test]
fn session_reset_with_backup_creates_a_distinct_backup_and_writes_the_value() {
    let path = temp_path("session-reset", "session.json");
    let corrupt = b"{not valid json";
    fs::write(&path, corrupt).unwrap();

    let repo = SessionRepository::new(path.clone());
    let outcome = repo
        .reset_with_backup(&PersistedSession::default(), corrupt)
        .expect("reset_with_backup must succeed");

    let backup_path = outcome.backup_path.expect("backup path must be reported");
    assert_eq!(backup_path, reset_backup_path_for(&path));
    assert_ne!(
        backup_path,
        backup_path_for(&path),
        "a reset backup must not reuse the .pre-v2.bak migration-backup name"
    );
    assert_eq!(fs::read(&backup_path).unwrap(), corrupt);
    match repo.load() {
        PersistenceLoad::Current { value } => assert_eq!(value, PersistedSession::default()),
        other => panic!("expected Current after reset, got {other:?}"),
    }
}

#[test]
fn session_reset_with_backup_does_not_overwrite_existing_backup() {
    let path = temp_path("session-reset-retry", "session.json");
    let corrupt = b"{not valid json";
    fs::write(&path, corrupt).unwrap();
    let backup_path = reset_backup_path_for(&path);
    let stale_backup = b"a reset backup already on disk from a prior attempt";
    fs::write(&backup_path, stale_backup).unwrap();

    let repo = SessionRepository::new(path.clone());
    let outcome = repo
        .reset_with_backup(&PersistedSession::default(), corrupt)
        .expect("reset_with_backup must succeed");

    assert_eq!(outcome.backup_path.as_deref(), Some(backup_path.as_path()));
    assert_eq!(fs::read(&backup_path).unwrap(), stale_backup);
}

#[test]
fn session_reset_with_backup_rejects_stale_bytes_after_external_change() {
    let path = temp_path("session-reset-conflict", "session.json");
    let corrupt = b"{not valid json";
    fs::write(&path, corrupt).unwrap();
    let repo = SessionRepository::new(path.clone());

    let changed = b"changed after load, before reset";
    fs::write(&path, changed).unwrap();

    let err = repo
        .reset_with_backup(&PersistedSession::default(), corrupt)
        .expect_err("must reject stale original_bytes");
    assert_eq!(err, PersistenceCommitError::Conflict);
    assert_eq!(
        fs::read(&path).unwrap(),
        changed,
        "target must be untouched"
    );
    assert!(
        !reset_backup_path_for(&path).exists(),
        "no backup should be created for a rejected reset"
    );
}

#[test]
fn session_load_with_raw_pairs_bytes_with_the_loaded_value() {
    let path = temp_path("session-load-raw", "session.json");
    let repo = SessionRepository::new(path.clone());
    repo.save(&PersistedSession::default()).unwrap();

    let (load, raw) = repo.load_with_raw();
    match load {
        PersistenceLoad::Current { value } => assert_eq!(value, PersistedSession::default()),
        other => panic!("expected Current, got {other:?}"),
    }
    assert_eq!(raw.unwrap(), fs::read(&path).unwrap());
}

#[test]
fn session_load_with_raw_returns_no_bytes_when_missing() {
    let path = temp_path("session-load-raw-missing", "session.json");
    let _ = fs::remove_file(&path);
    let repo = SessionRepository::new(path);
    let (_, raw) = repo.load_with_raw();
    assert_eq!(raw, None);
}
