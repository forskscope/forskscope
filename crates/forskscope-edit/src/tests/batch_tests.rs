//! Batch copy and restore manifest tests (RFC-023 §"Batch operation manifest").
//!
//! Tests validate the RFC-023 acceptance criteria: successful batch creates a
//! manifest with accurate entries, stop-on-first terminates correctly, continue
//! policy collects all outcomes, backups are created, restore recovers files,
//! and the manifest JSON is valid.

use std::fs;
use std::path::PathBuf;

use crate::dir::{BatchFailurePolicy, BatchItem, EntryOutcome, batch_copy, restore_from_manifest};
use crate::save::BackupPolicy;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fsk-batch-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn items(
    pairs: &[(&str, &str)],
    src_dir: &std::path::Path,
    dst_dir: &std::path::Path,
) -> Vec<BatchItem> {
    pairs
        .iter()
        .map(|(s, d)| BatchItem {
            src: src_dir.join(s),
            dst: dst_dir.join(d),
        })
        .collect()
}

// ── Success path ──────────────────────────────────────────────────────────────

#[test]
fn all_copies_succeed_and_manifest_records_correct_counts() {
    let base = tmp("allok");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("a.txt"), "alpha").unwrap();
    fs::write(src.join("b.txt"), "beta").unwrap();

    let items = items(&[("a.txt", "a.txt"), ("b.txt", "b.txt")], &src, &dst);
    let m = batch_copy(
        &items,
        BackupPolicy::None,
        BatchFailurePolicy::StopOnFirst,
        None,
    )
    .unwrap();

    assert_eq!(m.succeeded(), 2);
    assert_eq!(m.failed(), 0);
    assert_eq!(m.attempted(), 2);
    assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "alpha");
    assert_eq!(fs::read_to_string(dst.join("b.txt")).unwrap(), "beta");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn backup_is_created_for_overwritten_destination() {
    let base = tmp("backup");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("f.txt"), "new content").unwrap();
    fs::write(dst.join("f.txt"), "old content").unwrap(); // existing destination

    let items = items(&[("f.txt", "f.txt")], &src, &dst);
    let m = batch_copy(
        &items,
        BackupPolicy::SiblingBak,
        BatchFailurePolicy::StopOnFirst,
        None,
    )
    .unwrap();

    assert_eq!(m.succeeded(), 1);
    let bak_paths = m.backup_paths();
    assert_eq!(bak_paths.len(), 1, "one backup should be created");
    assert!(bak_paths[0].exists(), "backup file must exist on disk");
    assert_eq!(fs::read_to_string(bak_paths[0]).unwrap(), "old content");
    assert_eq!(
        fs::read_to_string(dst.join("f.txt")).unwrap(),
        "new content"
    );
    let _ = fs::remove_dir_all(&base);
}

// ── Failure policies ──────────────────────────────────────────────────────────

#[test]
fn stop_on_first_marks_remaining_as_skipped() {
    let base = tmp("stopfirst");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    // Only the first file exists — second file missing causes a failure.
    fs::write(src.join("good.txt"), "ok").unwrap();
    // missing.txt intentionally absent from src.

    let items = vec![
        BatchItem {
            src: src.join("missing.txt"),
            dst: dst.join("missing.txt"),
        },
        BatchItem {
            src: src.join("good.txt"),
            dst: dst.join("good.txt"),
        },
    ];
    let m = batch_copy(
        &items,
        BackupPolicy::None,
        BatchFailurePolicy::StopOnFirst,
        None,
    )
    .unwrap();

    assert_eq!(m.failed(), 1);
    assert!(matches!(m.entries[0].outcome, EntryOutcome::Failed { .. }));
    // Second item must be Skipped, not attempted.
    assert!(matches!(m.entries[1].outcome, EntryOutcome::Skipped { .. }));
    assert!(
        !dst.join("good.txt").exists(),
        "skipped item must not be copied"
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn continue_on_failure_collects_all_outcomes() {
    let base = tmp("continueall");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("ok1.txt"), "one").unwrap();
    // missing.txt absent
    fs::write(src.join("ok2.txt"), "two").unwrap();

    let items = vec![
        BatchItem {
            src: src.join("ok1.txt"),
            dst: dst.join("ok1.txt"),
        },
        BatchItem {
            src: src.join("missing.txt"),
            dst: dst.join("missing.txt"),
        },
        BatchItem {
            src: src.join("ok2.txt"),
            dst: dst.join("ok2.txt"),
        },
    ];
    let m = batch_copy(
        &items,
        BackupPolicy::None,
        BatchFailurePolicy::ContinueOnFailure,
        None,
    )
    .unwrap();

    assert_eq!(m.succeeded(), 2);
    assert_eq!(m.failed(), 1);
    // No Skipped entries under ContinueOnFailure.
    assert!(
        !m.entries
            .iter()
            .any(|e| matches!(e.outcome, EntryOutcome::Skipped { .. }))
    );
    assert!(
        dst.join("ok2.txt").exists(),
        "ok2 should be copied despite earlier failure"
    );
    let _ = fs::remove_dir_all(&base);
}

// ── Manifest persistence ──────────────────────────────────────────────────────

#[test]
fn manifest_is_written_to_directory_when_provided() {
    let base = tmp("manifest");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    let mdir = base.join("manifests");
    fs::write(src.join("x.txt"), "data").unwrap();

    let items = items(&[("x.txt", "x.txt")], &src, &dst);
    let m = batch_copy(
        &items,
        BackupPolicy::None,
        BatchFailurePolicy::StopOnFirst,
        Some(&mdir),
    )
    .unwrap();

    assert!(m.manifest_path.is_some(), "manifest_path must be set");
    let path = m.manifest_path.as_ref().unwrap();
    assert!(path.exists(), "manifest file must exist on disk");
    assert!(
        path.extension().map(|e| e == "json").unwrap_or(false),
        "must be JSON"
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn manifest_json_contains_operation_id_and_entry_outcomes() {
    let base = tmp("jsoncheck");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("file.txt"), "hello").unwrap();

    let items = items(&[("file.txt", "file.txt")], &src, &dst);
    let m = batch_copy(
        &items,
        BackupPolicy::None,
        BatchFailurePolicy::StopOnFirst,
        None,
    )
    .unwrap();
    let json = m.to_json();

    assert!(
        json.contains("\"operation_id\""),
        "must have operation_id field"
    );
    assert!(
        json.contains("\"app_version\""),
        "must have app_version field"
    );
    assert!(json.contains("\"entries\""), "must have entries array");
    assert!(
        json.contains("\"copied\""),
        "successful copy must show outcome=copied"
    );
    // Basic JSON structure: starts with { ends with }
    assert!(json.trim().starts_with('{'));
    assert!(json.trim().ends_with('}'));
    let _ = fs::remove_dir_all(&base);
}

/// F279 (RFC-023 amendment, 2026-12-29): replaces
/// `operation_id_is_unique_across_two_calls`, which never actually checked
/// uniqueness - its own comment said the two IDs it made "may be equal".
/// Generates many IDs in a tight loop (all within the same wall-clock
/// second, same PID) and requires every one distinct - the per-process
/// sequence number is what makes that true now.
#[test]
fn operation_id_is_unique_within_one_process() {
    use crate::dir::OperationId;
    use std::collections::HashSet;
    let ids: HashSet<String> = (0..1000).map(|_| OperationId::new().0).collect();
    assert_eq!(
        ids.len(),
        1000,
        "1000 IDs generated in a tight loop by one process must all be distinct"
    );
}

/// F279: two `batch_copy` calls back to back (the same process, almost
/// certainly the same wall-clock second) must each get their own manifest
/// file - not one call's write silently replacing the other's.
#[test]
fn two_batch_copy_calls_back_to_back_leave_two_manifests() {
    let base = tmp("twocalls");
    let manifests = base.join("manifests");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("a.txt"), "alpha").unwrap();
    fs::write(src.join("b.txt"), "beta").unwrap();

    let items_a = items(&[("a.txt", "a.txt")], &src, &dst);
    let m1 = batch_copy(
        &items_a,
        BackupPolicy::None,
        BatchFailurePolicy::StopOnFirst,
        Some(&manifests),
    )
    .unwrap();

    let items_b = items(&[("b.txt", "b.txt")], &src, &dst);
    let m2 = batch_copy(
        &items_b,
        BackupPolicy::None,
        BatchFailurePolicy::StopOnFirst,
        Some(&manifests),
    )
    .unwrap();

    let p1 = m1.manifest_path.clone().expect("first manifest written");
    let p2 = m2.manifest_path.clone().expect("second manifest written");
    assert_ne!(
        p1, p2,
        "back-to-back batch_copy calls must not share a manifest file"
    );

    let json1 = fs::read_to_string(&p1).unwrap();
    let json2 = fs::read_to_string(&p2).unwrap();
    assert!(json1.contains("a.txt") && !json1.contains("b.txt"));
    assert!(json2.contains("b.txt") && !json2.contains("a.txt"));
    let _ = fs::remove_dir_all(&base);
}

/// F279: `write_to_dir` must never replace an existing manifest. Builds the
/// collision directly (a file already sitting at the exact name the next
/// write would use) rather than depending on two calls landing in the same
/// second by luck.
#[test]
fn write_to_dir_never_replaces_an_existing_manifest() {
    use crate::dir::{BatchManifest, OperationId};

    let base = tmp("noreplace");
    let manifests = base.join("manifests");
    fs::create_dir_all(&manifests).unwrap();

    let colliding_id = OperationId::new();
    let colliding_path = manifests.join(format!("{}.json", colliding_id.0));
    fs::write(&colliding_path, "PRE-EXISTING, UNTOUCHED").unwrap();

    let mut manifest = BatchManifest {
        operation_id: colliding_id,
        app_version: "test".into(),
        created_unix_sec: 0,
        entries: Vec::new(),
        manifest_path: None,
    };
    manifest.write_to_dir(&manifests).unwrap();

    assert_eq!(
        fs::read_to_string(&colliding_path).unwrap(),
        "PRE-EXISTING, UNTOUCHED",
        "the file already at the colliding name must be left untouched"
    );
    let written_path = manifest
        .manifest_path
        .clone()
        .expect("manifest_path set after a successful write");
    assert_ne!(
        written_path, colliding_path,
        "the manifest must land under a different name than the colliding one"
    );
    let file_stem = written_path.file_stem().unwrap().to_str().unwrap();
    let json = fs::read_to_string(&written_path).unwrap();
    assert!(
        json.contains(&format!("\"operation_id\": {file_stem:?}")),
        "the JSON's own operation_id must match the file name it landed under: {json}"
    );
    let _ = fs::remove_dir_all(&base);
}

// ── Restore ───────────────────────────────────────────────────────────────────

#[test]
fn restore_from_manifest_recovers_overwritten_files() {
    let base = tmp("restore");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    fs::write(src.join("f.txt"), "new version").unwrap();
    fs::write(dst.join("f.txt"), "original").unwrap();

    let items = items(&[("f.txt", "f.txt")], &src, &dst);
    let m = batch_copy(
        &items,
        BackupPolicy::SiblingBak,
        BatchFailurePolicy::StopOnFirst,
        None,
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(dst.join("f.txt")).unwrap(),
        "new version"
    );

    let restored = restore_from_manifest(&m);
    assert_eq!(restored, 1, "one file should be restored");
    assert_eq!(
        fs::read_to_string(dst.join("f.txt")).unwrap(),
        "original",
        "restored file must match pre-copy content"
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn restore_skips_entries_without_backup() {
    let base = tmp("norestore");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    // New file — no existing destination, so no backup created.
    fs::write(src.join("new.txt"), "fresh").unwrap();

    let items = items(&[("new.txt", "new.txt")], &src, &dst);
    let m = batch_copy(
        &items,
        BackupPolicy::SiblingBak,
        BatchFailurePolicy::StopOnFirst,
        None,
    )
    .unwrap();
    assert_eq!(m.backup_paths().len(), 0, "no backup for new file");

    let restored = restore_from_manifest(&m);
    assert_eq!(restored, 0, "nothing to restore");
    // The copied file remains.
    assert!(dst.join("new.txt").exists());
    let _ = fs::remove_dir_all(&base);
}

// ── F110: a batch copy into an unreadable destination root ──────────────────
//
// This is the determination handoff 059 asked for: does a copy into a root
// that `RecursiveScan` found unreadable *actually* write anything, or does it
// fail? Run directly against a real `chmod 000` destination rather than read
// from the call graph - a batch copy already fails per-item on a permission
// error (every other test above proves `copy_file` surfaces I/O errors as
// `Failed`), and a directory with no execute bit cannot be written into any
// more than it can be listed, so nothing here should ever report `Copied`.
// This is what makes F110 a display defect (a wrong but harmless `LeftOnly`)
// rather than a data-safety one (a batch copy believing an unreadable root is
// empty and silently overwriting or filling it) - see `deep_filter.rs`'s
// `demote_entries_under_an_unreadable_root` for the display-side fix.
#[cfg(unix)]
#[test]
fn a_batch_copy_into_an_unreadable_root_fails_every_item_not_silently() {
    use std::os::unix::fs::PermissionsExt;

    let base = tmp("unreadable-dest-root");
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.txt"), "left a").unwrap();
    fs::write(src.join("b.txt"), "left b").unwrap();
    let dst = base.join("dst");
    fs::create_dir_all(&dst).unwrap();
    fs::set_permissions(&dst, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&dst).is_ok() {
        super::support::permission_guard_failed();
        fs::set_permissions(&dst, fs::Permissions::from_mode(0o755)).unwrap();
        let _ = fs::remove_dir_all(&base);
        return;
    }

    let items = items(&[("a.txt", "a.txt"), ("b.txt", "b.txt")], &src, &dst);
    let m = batch_copy(
        &items,
        BackupPolicy::SiblingBak,
        BatchFailurePolicy::ContinueOnFailure,
        None,
    )
    .unwrap();

    assert_eq!(
        m.succeeded(),
        0,
        "nothing can be written into an unreadable root: {:?}",
        m.entries
    );
    assert_eq!(m.failed(), 2);
    assert!(
        m.entries.iter().all(|e| matches!(
            &e.outcome,
            EntryOutcome::Failed { error } if !error.is_empty()
        )),
        "every entry must fail with a real error, not be silently dropped: {:?}",
        m.entries
    );

    fs::set_permissions(&dst, fs::Permissions::from_mode(0o755)).unwrap();
    let _ = fs::remove_dir_all(&base);
}
