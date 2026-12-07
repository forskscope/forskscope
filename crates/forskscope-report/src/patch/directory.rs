//! Build a directory-scope [`PatchDocument`] from a recursive comparison
//! (RFC-039, RFC-037).
//!
//! Given two directory roots, this assembles one patch covering every
//! differing file: `Modify` for files that exist on both sides, `Add` /
//! `Delete` for one-sided files, and optional `BinaryNotice` entries for
//! files that cannot be decoded as text. The walk reuses `recursive_diff`
//! so the file set and ordering match the Directory Report.

use std::path::Path;

use forskscope_compare::diff::{DiffOptions, compute_diff};
use forskscope_compare::dir::{RecStatus, recursive_diff, recursive_diff_with_rules};
use forskscope_compare::document::{LoadOptions, load_path};
use forskscope_compare::error::{CoreError, IoErrorKind, IoOperation, Result};
use forskscope_compare::file_kind::FileKind;
use forskscope_compare::{CancellationToken, IgnoreRules};

use super::build::{PatchOptions, Side, hunks_from_diff, whole_side_lines};
use super::model::{PatchDocument, PatchFileChange, PatchFormat, PatchSummary};

/// Build a patch transforming the left tree into the right tree.
///
/// `diff_options` controls the text diff for modified files; `patch_options`
/// controls context size and whether creation/deletion and binary entries
/// are included.
///
/// F79: a patch document claims to be a complete, trustworthy record of the
/// difference between two trees, and (unlike Deep Compare) has no reader
/// surface to carry a per-entry caveat through to whatever consumes the
/// patch. Rather than silently omitting content a reader cannot know is
/// missing - the defect this handoff exists to close - an unreadable root
/// or entry fails patch generation outright, through the `Result` this
/// function already returns for every other failure mode here.
pub fn patch_from_directories(
    left_root: &Path,
    right_root: &Path,
    diff_options: DiffOptions,
    patch_options: PatchOptions,
) -> Result<PatchDocument> {
    let scan = recursive_diff(left_root, right_root);
    patch_from_scan(left_root, right_root, scan, diff_options, patch_options)
}

/// Like [`patch_from_directories`] but skips what `rules` ignore, the same
/// relationship `recursive_diff_with_rules` has to `recursive_diff`
/// (RFC-094 §2: `forskscope compare`'s `--ignore-ext`/`--ignore-dir`/
/// `--hide-dotfiles` must shape every output format alike, `patch`
/// included - the file set a patch covers must be the same one a text,
/// JSON or HTML report of the same comparison would show).
pub fn patch_from_directories_with_rules(
    left_root: &Path,
    right_root: &Path,
    diff_options: DiffOptions,
    patch_options: PatchOptions,
    rules: &IgnoreRules,
) -> Result<PatchDocument> {
    let scan = recursive_diff_with_rules(left_root, right_root, &CancellationToken::new(), rules);
    patch_from_scan(left_root, right_root, scan, diff_options, patch_options)
}

fn patch_from_scan(
    left_root: &Path,
    right_root: &Path,
    scan: forskscope_compare::dir::RecursiveScan,
    diff_options: DiffOptions,
    patch_options: PatchOptions,
) -> Result<PatchDocument> {
    if scan.left_root_unreadable {
        // F259: the scan only records that the root was unreadable, not
        // the std::io::Error that said so - `Other` is the honest kind
        // when the real one is already lost, not a guess at it.
        return Err(CoreError::Io {
            path: Some(left_root.to_path_buf()),
            operation: IoOperation::ListDir,
            kind: IoErrorKind::Other,
            message: "left root could not be read; the patch would be incomplete".to_string(),
        });
    }
    if scan.right_root_unreadable {
        return Err(CoreError::Io {
            path: Some(right_root.to_path_buf()),
            operation: IoOperation::ListDir,
            kind: IoErrorKind::Other,
            message: "right root could not be read; the patch would be incomplete".to_string(),
        });
    }

    let mut files = Vec::new();

    for entry in scan.entries {
        let rel = entry.rel_path;
        match entry.status {
            RecStatus::Equal | RecStatus::Computing => {}
            RecStatus::Unreadable => {
                // Same loss as the two root checks above: `RecStatus` keeps
                // only that the entry was unreadable, not the original
                // error's kind.
                return Err(CoreError::Io {
                    path: Some(rel),
                    operation: IoOperation::Read,
                    kind: IoErrorKind::Other,
                    message:
                        "entry could not be read during the directory scan; the patch would be incomplete"
                            .to_string(),
                });
            }
            RecStatus::Symlink => {
                // Symlinks are not text-diffable; emit a notice if requested.
                if patch_options.include_binary_notices {
                    files.push(PatchFileChange::BinaryNotice {
                        path: rel.to_path_buf(),
                    });
                }
            }
            RecStatus::Changed => {
                let left = left_root.join(&rel);
                let right = right_root.join(&rel);
                if let Some(change) =
                    modify_entry(&rel, &left, &right, diff_options, patch_options)?
                {
                    files.push(change);
                }
            }
            RecStatus::RightOnly => {
                if patch_options.include_creation_deletion {
                    let right = right_root.join(&rel);
                    if let Some(change) = add_entry(&rel, &right, patch_options)? {
                        files.push(change);
                    }
                }
            }
            RecStatus::LeftOnly => {
                if patch_options.include_creation_deletion {
                    let left = left_root.join(&rel);
                    if let Some(change) = delete_entry(&rel, &left, patch_options)? {
                        files.push(change);
                    }
                }
            }
            // F135: an empty directory on one side only has no content to
            // add or delete - there is no text patch that could represent
            // it. Visible as a `BinaryNotice` whenever creation/deletion
            // entries are wanted at all, never silently dropped: a patch
            // that omits a difference it was handed without saying so is
            // the F79 family this function's own doc comment already
            // refuses for every other entry kind.
            RecStatus::LeftOnlyDir | RecStatus::RightOnlyDir => {
                if patch_options.include_creation_deletion {
                    files.push(PatchFileChange::BinaryNotice {
                        path: rel.to_path_buf(),
                    });
                }
            }
        }
    }

    let mut doc = PatchDocument {
        format: PatchFormat::Unified,
        files,
        summary: PatchSummary::default(),
    };
    doc.recompute_summary();
    Ok(doc)
}

fn modify_entry(
    rel: &Path,
    left: &Path,
    right: &Path,
    diff_options: DiffOptions,
    patch_options: PatchOptions,
) -> Result<Option<PatchFileChange>> {
    let left_doc = load_path(left, LoadOptions::default())?;
    let right_doc = load_path(right, LoadOptions::default())?;
    if !is_textual(&left_doc.kind) || !is_textual(&right_doc.kind) {
        return Ok(patch_options
            .include_binary_notices
            .then(|| PatchFileChange::BinaryNotice {
                path: rel.to_path_buf(),
            }));
    }
    let diff = compute_diff(left_doc.diff_text(), right_doc.diff_text(), diff_options);
    let hunks = hunks_from_diff(&diff, patch_options);
    if hunks.is_empty() {
        return Ok(None);
    }
    Ok(Some(PatchFileChange::Modify {
        path: rel.to_path_buf(),
        hunks,
    }))
}

fn add_entry(
    rel: &Path,
    right: &Path,
    patch_options: PatchOptions,
) -> Result<Option<PatchFileChange>> {
    let right_doc = load_path(right, LoadOptions::default())?;
    if !is_textual(&right_doc.kind) {
        return Ok(patch_options
            .include_binary_notices
            .then(|| PatchFileChange::BinaryNotice {
                path: rel.to_path_buf(),
            }));
    }
    // Diff against an empty left side to obtain a clean insert-only stream.
    let diff = compute_diff("", right_doc.diff_text(), DiffOptions::default());
    let lines = whole_side_lines(&diff, Side::Right);
    if lines.is_empty() {
        return Ok(None);
    }
    Ok(Some(PatchFileChange::Add {
        path: rel.to_path_buf(),
        lines,
    }))
}

fn delete_entry(
    rel: &Path,
    left: &Path,
    patch_options: PatchOptions,
) -> Result<Option<PatchFileChange>> {
    let left_doc = load_path(left, LoadOptions::default())?;
    if !is_textual(&left_doc.kind) {
        return Ok(patch_options
            .include_binary_notices
            .then(|| PatchFileChange::BinaryNotice {
                path: rel.to_path_buf(),
            }));
    }
    let diff = compute_diff(left_doc.diff_text(), "", DiffOptions::default());
    let lines = whole_side_lines(&diff, Side::Left);
    if lines.is_empty() {
        return Ok(None);
    }
    Ok(Some(PatchFileChange::Delete {
        path: rel.to_path_buf(),
        lines,
    }))
}

fn is_textual(kind: &FileKind) -> bool {
    matches!(kind, FileKind::Text)
}
