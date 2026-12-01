//! F246 (handoff 130): `settings.json`/`session.json` moved one folder
//! deeper in `0.200.0`–`0.203.x` — `config_file_path` (forskscope-ui's
//! own root resolver) added an extra `forskscope/` join on top of a root
//! that already ended in `forskscope` (Installed mode) or was the user's
//! own chosen folder (Portable mode, which never takes that subfolder at
//! all per RFC-091 §2). So every write in those releases landed one
//! folder deeper than any version before or after reads from — every
//! upgrade started with default settings and no restored session,
//! without a word.
//!
//! This module brings each file back, once, at startup (review 256 §3,
//! handoff 130 §2) — a plain, I/O-performing function, not a schema
//! concern, which is why it lives beside [`super::repository`]'s own
//! file-write mechanics rather than inside [`super::settings`] or
//! [`super::session`] (neither file type's own schema changed; only
//! where the bytes live on disk did).

use std::fs;
use std::path::{Path, PathBuf};

/// What happened resolving one config file's own location, decided
/// independently for `settings.json` and `session.json` — handoff 130
/// §2's rule, exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelocateOutcome {
    /// Nothing at either location — a fresh install.
    Neither,
    /// Only the correct, current-release path has a file. Nothing to do.
    AlreadyCorrect,
    /// Only the pre-`0.204.0` misplaced path had a file.
    Misplaced {
        /// `true` once it has actually been moved into place; `false`
        /// when `writable` was `false` (read-only Portable — the rule
        /// still decides which path to *read*, see [`Self::read_path`],
        /// without anything being written) or the move itself failed
        /// (see [`Self::MoveFailed`] for why this variant doesn't carry
        /// that case instead).
        moved: bool,
    },
    /// Both existed. The misplaced one — written by `0.200.0`–`0.203.x`,
    /// which never read the other back — wins: it holds the user's more
    /// recent choices. The file it replaces is kept, never deleted.
    Both {
        moved: bool,
        /// Where the replaced (correct-path) file was preserved, once
        /// `moved` — `<file name>.<backup_suffix>`, or `<file
        /// name>.<backup_suffix>-2`, `-3`, … if an earlier attempt (or an
        /// older ForskScope writing the misplaced path again after a
        /// first migration already ran) already left one: every replaced
        /// file is kept, under a name not yet used, never overwriting an
        /// earlier backup (review 257 §2.1).
        backup_path: Option<PathBuf>,
    },
    /// A move that should have happened failed — both files are left
    /// exactly as they were (handoff 130 §2: "a failure leaves both
    /// files as they were, and the app reads the one the rule picks,
    /// without writing"). `error` is kept for whoever logs or reports
    /// this; the normal settings/session load/recovery machinery takes
    /// it from here — no separate failure UI (handoff 130 §2: "a
    /// failure goes through the existing recovery messages only").
    MoveFailed { error: String },
}

impl RelocateOutcome {
    /// Which path this run's repository should actually read from.
    /// `correct` whenever a move has landed the file there (or there was
    /// never anything to move); `misplaced` when read-only, or when a
    /// move that should have happened failed — never claim a write
    /// happened that didn't.
    pub fn read_path<'a>(&self, correct: &'a Path, misplaced: &'a Path) -> &'a Path {
        match self {
            RelocateOutcome::Neither | RelocateOutcome::AlreadyCorrect => correct,
            RelocateOutcome::Misplaced { moved } | RelocateOutcome::Both { moved, .. } => {
                if *moved { correct } else { misplaced }
            }
            RelocateOutcome::MoveFailed { .. } => misplaced,
        }
    }
}

/// Brings `misplaced` back to `correct`, once, following handoff 130 §2's
/// rule exactly: only `misplaced` exists → move it; only `correct`
/// exists, or neither does → nothing to do; both exist → `misplaced`
/// wins (it holds the more recent choices — `0.200.0`–`0.203.x` never
/// read `correct` back), and the file it replaces is kept, renamed
/// `<file name>.<backup_suffix>`, never deleted.
///
/// `writable` is `false` for a read-only Portable location (RFC-091 §2:
/// "reads what it can… saves nothing") — the rule still decides which
/// file [`RelocateOutcome::read_path`] says to read, but nothing is
/// written. Callers never call this at all for Private mode (RFC-091
/// §3: it reads and writes nothing — checked before this is reached, the
/// same way every other settings/session read or write site already
/// checks it first).
///
/// Idempotent: once a move has landed, the next call (the next launch)
/// finds only `correct` and returns [`RelocateOutcome::AlreadyCorrect`]
/// — safe to call on every startup, not just the first one after
/// upgrading.
pub fn relocate_misplaced_config_file(
    correct: &Path,
    misplaced: &Path,
    backup_suffix: &str,
    writable: bool,
) -> RelocateOutcome {
    let correct_exists = correct.is_file();
    let misplaced_exists = misplaced.is_file();

    if !misplaced_exists {
        return if correct_exists {
            RelocateOutcome::AlreadyCorrect
        } else {
            RelocateOutcome::Neither
        };
    }

    if !correct_exists {
        if !writable {
            return RelocateOutcome::Misplaced { moved: false };
        }
        return match move_file(misplaced, correct) {
            Ok(()) => {
                remove_if_empty(misplaced.parent());
                RelocateOutcome::Misplaced { moved: true }
            }
            Err(error) => RelocateOutcome::MoveFailed { error },
        };
    }

    // Both exist.
    if !writable {
        return RelocateOutcome::Both {
            moved: false,
            backup_path: None,
        };
    }
    match replace_with_backup(correct, misplaced, backup_suffix) {
        Ok(backup_path) => {
            remove_if_empty(misplaced.parent());
            RelocateOutcome::Both {
                moved: true,
                backup_path: Some(backup_path),
            }
        }
        Err(error) => RelocateOutcome::MoveFailed { error },
    }
}

/// Moves `from` to `to`, creating `to`'s own parent directory first (a
/// fresh install's `~/.config/forskscope` may not exist yet either, same
/// reasoning as [`super::repository::atomic_write_envelope`]'s own doc).
/// `fs::rename` first (atomic, the common case — both paths share the
/// same platform config root); a cross-filesystem `rename` failure falls
/// back to [`forskscope_edit::save::atomic_replace`] — the same
/// temp-file-then-rename primitive the repositories' own atomic writes
/// use (handoff 130 §2: "the existing atomic write and rename
/// primitives") — rather than a plain `fs::copy`, which truncates `to`
/// in place: in the "both exist" case `to` is the *correct*, still-live
/// file, so a failure part-way through a plain copy would have left it
/// half-written (review 257 §2.2).
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let bytes = fs::read(from).map_err(|e| e.to_string())?;
    forskscope_edit::save::atomic_replace(to, &bytes).map_err(|e| e.to_string())?;
    fs::remove_file(from).map_err(|e| e.to_string())
}

/// The "both exist" case: backs up `correct` under a name not yet used
/// (never overwriting an earlier backup, however it got there — an
/// interrupted first attempt, or a second "both exist" round because
/// something older wrote the misplaced path again), then moves
/// `misplaced` into `correct`'s place.
fn replace_with_backup(
    correct: &Path,
    misplaced: &Path,
    backup_suffix: &str,
) -> Result<PathBuf, String> {
    let backup = next_available_backup_path(correct, backup_suffix);
    fs::copy(correct, &backup).map_err(|e| e.to_string())?;
    move_file(misplaced, correct)?;
    Ok(backup)
}

/// `<file name>.<suffix>` if nothing is there yet, otherwise
/// `<file name>.<suffix>-2`, `-3`, … — the first name not already taken,
/// so every replaced file gets its own, never overwriting a backup a
/// previous call already left (review 257 §2.1).
fn next_available_backup_path(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let parent = path.parent();
    let mut attempt = 1u32;
    loop {
        let backup_name = if attempt == 1 {
            format!("{name}.{suffix}")
        } else {
            format!("{name}.{suffix}-{attempt}")
        };
        let candidate = match parent {
            Some(parent) => parent.join(&backup_name),
            None => PathBuf::from(&backup_name),
        };
        if !candidate.exists() {
            return candidate;
        }
        attempt += 1;
    }
}

/// Removes `dir` only if it exists and is genuinely empty — never a
/// folder with anything else left in it (handoff 130 §2). Best-effort: a
/// failure here (permissions, a race with something else) is not
/// reported — an empty folder staying behind is harmless, unlike losing
/// user data, which this function never touches.
fn remove_if_empty(dir: Option<&Path>) {
    let Some(dir) = dir else { return };
    if let Ok(mut entries) = fs::read_dir(dir)
        && entries.next().is_none()
    {
        let _ = fs::remove_dir(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fsk-relocate-{tag}-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A fresh install: neither file exists anywhere. Nothing to move,
    /// and the repository reads from `correct` (where `Missing` is the
    /// normal, expected outcome).
    #[test]
    fn neither_file_exists_is_a_no_op() {
        let dir = scratch("neither");
        let correct = dir.join("correct").join("settings.json");
        let misplaced = dir
            .join("misplaced")
            .join("forskscope")
            .join("settings.json");

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        assert_eq!(outcome, RelocateOutcome::Neither);
        assert_eq!(outcome.read_path(&correct, &misplaced), correct);
        assert!(!correct.exists());
        assert!(!misplaced.exists());
    }

    /// Already on the current release, or a launch after a previous
    /// successful migration: only `correct` exists. Nothing to do.
    #[test]
    fn only_correct_exists_is_a_no_op() {
        let dir = scratch("only-correct");
        let correct = dir.join("settings.json");
        fs::write(&correct, b"{\"right\":true}").unwrap();
        let misplaced = dir.join("forskscope").join("settings.json");

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        assert_eq!(outcome, RelocateOutcome::AlreadyCorrect);
        assert_eq!(outcome.read_path(&correct, &misplaced), correct);
        assert_eq!(fs::read(&correct).unwrap(), b"{\"right\":true}");
        assert!(!misplaced.exists());
    }

    /// `0.200.0`–`0.203.x` wrote only the misplaced path (a fresh install
    /// under one of those releases, or an upgrade from before `0.200.0`
    /// whose own correct-path file was never written again). Moved into
    /// place; the now-empty misplaced folder is removed with it.
    #[test]
    fn only_misplaced_exists_moves_it_into_place() {
        let dir = scratch("only-misplaced");
        let correct = dir.join("correct-root").join("settings.json");
        let misplaced_dir = dir.join("correct-root").join("forskscope");
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");
        fs::write(&misplaced, b"{\"misplaced\":true}").unwrap();

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        assert_eq!(outcome, RelocateOutcome::Misplaced { moved: true });
        assert_eq!(outcome.read_path(&correct, &misplaced), correct);
        assert_eq!(fs::read(&correct).unwrap(), b"{\"misplaced\":true}");
        assert!(!misplaced.exists(), "the misplaced file must be gone");
        assert!(
            !misplaced_dir.exists(),
            "the now-empty misplaced folder must be removed with it"
        );
    }

    /// Read-only Portable (RFC-091 §2): the rule still decides which file
    /// to read from this run, but nothing on disk is written.
    #[test]
    fn only_misplaced_exists_read_only_reads_from_it_without_writing() {
        let dir = scratch("only-misplaced-ro");
        let correct = dir.join("correct-root").join("settings.json");
        let misplaced_dir = dir.join("correct-root").join("forskscope");
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");
        fs::write(&misplaced, b"{\"misplaced\":true}").unwrap();

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", false);
        assert_eq!(outcome, RelocateOutcome::Misplaced { moved: false });
        assert_eq!(outcome.read_path(&correct, &misplaced), misplaced);
        assert!(!correct.exists(), "read-only must never write");
        assert!(misplaced.exists(), "read-only must never remove the source");
    }

    /// Both exist: `0.200.0`–`0.203.x` wrote the misplaced path and never
    /// read the correct one back, so the misplaced file holds the more
    /// recent choices and wins — the file it replaces is kept, never
    /// deleted.
    #[test]
    fn both_exist_misplaced_wins_and_the_old_one_is_kept() {
        let dir = scratch("both");
        let root = dir.join("correct-root");
        let correct = root.join("settings.json");
        fs::create_dir_all(&root).unwrap();
        fs::write(&correct, b"{\"old\":true}").unwrap();
        let misplaced_dir = root.join("forskscope");
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");
        fs::write(&misplaced, b"{\"newer\":true}").unwrap();

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        let RelocateOutcome::Both {
            moved: true,
            backup_path: Some(backup),
        } = &outcome
        else {
            panic!("expected Both {{ moved: true, backup_path: Some(_) }}, got {outcome:?}");
        };
        assert_eq!(outcome.read_path(&correct, &misplaced), correct);
        assert_eq!(
            fs::read(&correct).unwrap(),
            b"{\"newer\":true}",
            "the misplaced (more recent) content must win at the correct path"
        );
        assert_eq!(
            fs::read(backup).unwrap(),
            b"{\"old\":true}",
            "the replaced file must be preserved, not discarded"
        );
        assert_eq!(backup.file_name().unwrap(), "settings.json.before-0.204");
        assert!(!misplaced.exists());
        assert!(!misplaced_dir.exists());
    }

    /// Read-only Portable, both exist: the rule picks the misplaced file
    /// to read from, but neither file nor the backup is written.
    #[test]
    fn both_exist_read_only_reads_from_misplaced_without_writing() {
        let dir = scratch("both-ro");
        let root = dir.join("correct-root");
        let correct = root.join("settings.json");
        fs::create_dir_all(&root).unwrap();
        fs::write(&correct, b"{\"old\":true}").unwrap();
        let misplaced_dir = root.join("forskscope");
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");
        fs::write(&misplaced, b"{\"newer\":true}").unwrap();

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", false);
        assert_eq!(
            outcome,
            RelocateOutcome::Both {
                moved: false,
                backup_path: None
            }
        );
        assert_eq!(outcome.read_path(&correct, &misplaced), misplaced);
        assert_eq!(fs::read(&correct).unwrap(), b"{\"old\":true}", "untouched");
        assert_eq!(
            fs::read(&misplaced).unwrap(),
            b"{\"newer\":true}",
            "untouched"
        );
    }

    /// The misplaced folder is removed only once it is genuinely empty —
    /// never a folder with anything else left in it.
    #[test]
    fn the_misplaced_folder_is_kept_if_anything_else_is_in_it() {
        let dir = scratch("folder-not-empty");
        let correct = dir.join("correct-root").join("settings.json");
        let misplaced_dir = dir.join("correct-root").join("forskscope");
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");
        fs::write(&misplaced, b"{\"misplaced\":true}").unwrap();
        // session.json also sits in the same misplaced folder - a
        // second file this call was never asked to move.
        fs::write(misplaced_dir.join("session.json"), b"{\"other\":true}").unwrap();

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        assert_eq!(outcome, RelocateOutcome::Misplaced { moved: true });
        assert!(
            misplaced_dir.exists(),
            "the folder must survive while session.json is still in it"
        );
        assert_eq!(
            fs::read(misplaced_dir.join("session.json")).unwrap(),
            b"{\"other\":true}",
            "the other file must be left completely alone"
        );
    }

    /// An earlier, interrupted migration attempt's own backup is never
    /// overwritten by a second attempt — this time's replaced file is
    /// kept too, under `-2`, not discarded just because `before-0.204`
    /// was already taken (review 257 §2.1).
    #[test]
    fn an_existing_backup_is_never_overwritten() {
        let dir = scratch("backup-exists");
        let root = dir.join("correct-root");
        let correct = root.join("settings.json");
        fs::create_dir_all(&root).unwrap();
        fs::write(&correct, b"{\"current-correct\":true}").unwrap();
        fs::write(
            root.join("settings.json.before-0.204"),
            b"{\"first-attempt-backup\":true}",
        )
        .unwrap();
        let misplaced_dir = root.join("forskscope");
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");
        fs::write(&misplaced, b"{\"newer\":true}").unwrap();

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        let RelocateOutcome::Both {
            moved: true,
            backup_path: Some(backup),
        } = &outcome
        else {
            panic!("expected Both {{ moved: true, backup_path: Some(_) }}, got {outcome:?}");
        };
        assert_eq!(
            fs::read(root.join("settings.json.before-0.204")).unwrap(),
            b"{\"first-attempt-backup\":true}",
            "a pre-existing backup must never be clobbered by a later attempt"
        );
        assert_eq!(
            backup.file_name().unwrap(),
            "settings.json.before-0.204-2",
            "this run's own replaced file must be kept too, not silently dropped"
        );
        assert_eq!(
            fs::read(backup).unwrap(),
            b"{\"current-correct\":true}",
            "the file this run actually replaced must be the one found at -2"
        );
    }

    /// Both exist twice in a row — an older ForskScope (or an older
    /// binary on a portable drive used on another machine) writes the
    /// misplaced path again after a first migration already ran. All
    /// three versions of the content must survive, each under its own
    /// name, none silently destroyed (review 257 §2.1 — this is the
    /// scenario the earlier fix got wrong: `before-0.204` already
    /// existing used to mean *no* backup was taken, and the misplaced
    /// file replaced the correct one with nothing kept).
    #[test]
    fn both_exist_twice_in_a_row_keeps_every_replaced_version() {
        let dir = scratch("both-twice");
        let root = dir.join("correct-root");
        let correct = root.join("settings.json");
        let misplaced_dir = root.join("forskscope");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");

        // Run 1: only misplaced exists (a fresh 0.200.0-0.203.x install).
        fs::write(&misplaced, b"{\"version\":1}").unwrap();
        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        assert_eq!(outcome, RelocateOutcome::Misplaced { moved: true });
        assert_eq!(fs::read(&correct).unwrap(), b"{\"version\":1}");

        // The user changes settings under 0.204 - now in the correct file.
        fs::write(&correct, b"{\"version\":2}").unwrap();

        // An older version writes the misplaced path again.
        fs::create_dir_all(&misplaced_dir).unwrap();
        fs::write(&misplaced, b"{\"version\":3}").unwrap();

        // Run 2: both exist again.
        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        let RelocateOutcome::Both {
            moved: true,
            backup_path: Some(backup),
        } = &outcome
        else {
            panic!("expected Both {{ moved: true, backup_path: Some(_) }}, got {outcome:?}");
        };
        assert_eq!(
            fs::read(&correct).unwrap(),
            b"{\"version\":3}",
            "the second misplaced write wins at the correct path"
        );
        // Run 1 was "only misplaced" (nothing to back up yet), so this is
        // the first backup actually taken - it gets the plain name.
        assert_eq!(
            backup.file_name().unwrap(),
            "settings.json.before-0.204",
            "the first backup actually taken gets the plain name"
        );
        assert_eq!(
            fs::read(backup).unwrap(),
            b"{\"version\":2}",
            "the user's own 0.204 settings must survive this run, not be destroyed"
        );

        // A third round, now that a backup already exists: the next one
        // must land at -2, not collide with or replace it.
        fs::write(&correct, b"{\"version\":4}").unwrap();
        fs::create_dir_all(&misplaced_dir).unwrap();
        fs::write(&misplaced, b"{\"version\":5}").unwrap();
        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        let RelocateOutcome::Both {
            moved: true,
            backup_path: Some(backup_2),
        } = &outcome
        else {
            panic!("expected Both {{ moved: true, backup_path: Some(_) }}, got {outcome:?}");
        };
        assert_eq!(
            backup_2.file_name().unwrap(),
            "settings.json.before-0.204-2"
        );
        assert_eq!(fs::read(backup_2).unwrap(), b"{\"version\":4}");
        assert_eq!(
            fs::read(root.join("settings.json.before-0.204")).unwrap(),
            b"{\"version\":2}",
            "the first backup must still be exactly what it was"
        );
        assert_eq!(fs::read(&correct).unwrap(), b"{\"version\":5}");
    }

    /// A move that should have happened fails: `correct`'s own parent is
    /// forced to be a plain *file*, not a directory, so `create_dir_all`
    /// cannot succeed — both files are left exactly as they were, and the
    /// caller reads from the one the rule picked (`misplaced`), never
    /// pretending a write happened that didn't.
    #[test]
    fn a_failed_move_leaves_both_files_as_they_were() {
        let dir = scratch("failed-move");
        let blocker = dir.join("blocker");
        fs::write(&blocker, b"not a directory").unwrap();
        let correct = blocker.join("settings.json"); // blocker is a file, not a dir
        let misplaced_dir = dir.join("forskscope");
        fs::create_dir_all(&misplaced_dir).unwrap();
        let misplaced = misplaced_dir.join("settings.json");
        fs::write(&misplaced, b"{\"misplaced\":true}").unwrap();

        let outcome = relocate_misplaced_config_file(&correct, &misplaced, "before-0.204", true);
        assert!(
            matches!(outcome, RelocateOutcome::MoveFailed { .. }),
            "expected MoveFailed, got {outcome:?}"
        );
        assert_eq!(outcome.read_path(&correct, &misplaced), misplaced);
        assert!(!correct.exists(), "the failed target must not exist");
        assert!(
            misplaced.exists(),
            "the source must still be there after a failed move"
        );
        assert_eq!(fs::read(&misplaced).unwrap(), b"{\"misplaced\":true}");
    }
}
