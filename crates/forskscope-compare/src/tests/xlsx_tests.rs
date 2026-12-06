//! Spreadsheet comparison security mitigation tests.

use std::fs;
use std::path::PathBuf;

use crate::error::CoreError;
use crate::file_kind::FileKind;
use crate::xlsx::{derive_pair_text, diff_xlsx, load_placeholder};

#[test]
fn diff_xlsx_fails_closed_without_parsing_workbook_content() {
    let dir = std::env::temp_dir().join(format!("fsk-xlsx-disabled-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("old.xlsx");
    let new = dir.join("new.xlsx");
    fs::write(&old, b"not a real workbook").unwrap();
    fs::write(&new, b"also not a real workbook").unwrap();

    let err = diff_xlsx(&old, &new, None).unwrap_err();
    assert!(matches!(err, CoreError::Unsupported { .. }));

    let _ = fs::remove_dir_all(&dir);
}

/// F117: an unreadable pair must be an error, not two empty documents. Two
/// empty sides diff as identical, so the old behaviour (asserted here until
/// F117) showed "these workbooks match" for a file that was never read.
#[test]
fn derive_pair_text_reports_an_unreadable_pair_instead_of_two_empty_sides() {
    let dir = std::env::temp_dir().join(format!("fsk-xlsx-pair-corrupt-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("old.xlsx");
    let new = dir.join("new.xlsx");
    fs::write(&old, b"old").unwrap();
    fs::write(&new, b"new").unwrap();

    let err = derive_pair_text(&old, &new).expect_err("a corrupt pair must not derive empty text");
    assert!(matches!(err, CoreError::Unsupported { .. }));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_placeholder_preserves_metadata_without_reading_workbook_xml() {
    let dir = std::env::temp_dir().join(format!("fsk-xlsx-placeholder-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("book.xlsx");
    fs::write(&path, b"local workbook bytes").unwrap();

    let doc = load_placeholder(&path).unwrap();
    assert_eq!(doc.kind, FileKind::ExcelXlsx);
    assert_eq!(doc.bytes_len, "local workbook bytes".len() as u64);
    assert!(doc.text.is_none());
    assert!(doc.fingerprint_at_load.is_some());

    let _ = fs::remove_dir_all(&dir);
}

/// F252: under calamine 0.38 (`sheets-diff` 3.6.1) a `#SPILL!` cell failed the
/// whole sheet ("sheet is malformed"); calamine 0.39 (`sheets-diff` 3.7.0)
/// reads it as its own error kind. What a user sees is `display_string()`'s
/// rendering of that cell (`xlsx.rs`'s `convert_legs`), so this is the
/// cheapest level that proves it: no code change was needed in this crate.
/// The pair is the committed fixture `fixtures/xlsx/spill_error_value/` (see
/// its own README: how it was built, from what, and its sha256). Falsified
/// against 3.6.1 below.
#[test]
fn a_newly_recognised_error_value_compares_instead_of_failing_the_sheet() {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/xlsx/spill_error_value");
    let old = dir.join("old.xlsx");
    let new = dir.join("new.xlsx");

    let diff = diff_xlsx(&old, &new, None).unwrap_or_else(|e| {
        panic!("expected the pair to compare under sheets-diff 3.7.0 (calamine 0.39), got: {e}")
    });

    assert_eq!(
        diff.cells.len(),
        1,
        "expected one sheet with cell changes: {diff:?}"
    );
    let sheet = &diff.cells[0];
    assert_eq!(sheet.sheet, "Sheet1");
    let added = sheet
        .cells
        .iter()
        .find(|c| c.addr == "A2")
        .unwrap_or_else(|| panic!("expected an A2 change, got {:?}", sheet.cells));
    assert_eq!(added.old_value, None, "A2 did not exist on the old side");
    assert_eq!(added.new_value.as_deref(), Some("#SPILL!"));
    assert!(added.value_changed);
}

// F252: falsification, against sheets-diff 3.6.1 (calamine 0.38) — quoted,
// not kept as a runnable test, since it needs the pre-bump dependency tree:
//
// A scratch `git worktree` of this repository at `ab5147aa` (this unit's own
// commit, round 1) ran this same test, pointed at the same committed
// fixture, with `sheets-diff = "3.6.1"` restored in the workspace
// `Cargo.toml` (`cargo update -p sheets-diff` back to it). It panicked:
//
//   expected the pair to compare under sheets-diff 3.7.0 (calamine 0.39),
//   got: unsupported: could not diff workbook '.../old.xlsx': cannot read
//   sheet 'Sheet1' from new workbook: sheet is malformed
//
// — confirming the sheet failed to read at all under 3.6.1 (`CoreError::
// Unsupported`), where 3.7.0 reads it as an ordinary changed cell. The
// worktree was removed afterward; nothing was committed there.
