//! Spreadsheet comparison security mitigation tests.

use std::fs;
use std::path::PathBuf;

use crate::error::CoreError;
use crate::file_kind::FileKind;
use crate::xlsx::{derive_pair_text, diff_xlsx, load_placeholder};

/// Rewrites one entry of an in-memory `.xlsx` (a ZIP archive), leaving every
/// other entry byte-for-byte unchanged. The same technique `sheets-diff`'s
/// own test suite uses (`tests/support.rs::patch_xlsx_xml`) to reach a cell
/// shape `rust_xlsxwriter`'s public API cannot write — here, an Excel error
/// value calamine doesn't recognise, which `Formula::set_result` refuses to
/// place in a `t="e"` cell.
fn patch_xlsx_xml(
    xlsx_bytes: &[u8],
    entry_path: &str,
    patch: impl Fn(String) -> String,
) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(xlsx_bytes)).unwrap();
    let mut out_buf = Vec::new();
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut out_buf));
    let mut patched = false;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry
            .name()
            .unwrap_or_else(|e| panic!("entry {i} of the archive has an unreadable name: {e}"))
            .to_string();
        let mut contents = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut contents).unwrap();

        let options: zip::write::FileOptions<()> = zip::write::FileOptions::default();
        writer.start_file(&name, options).unwrap();

        if name == entry_path {
            let text = String::from_utf8(contents).unwrap();
            let patched_text = patch(text);
            std::io::Write::write_all(&mut writer, patched_text.as_bytes()).unwrap();
            patched = true;
        } else {
            std::io::Write::write_all(&mut writer, &contents).unwrap();
        }
    }
    writer.finish().unwrap();

    assert!(patched, "entry {entry_path} not found in xlsx archive");
    out_buf
}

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

/// F252: calamine 0.39 (`sheets-diff` 3.7.0) reads an error value it doesn't
/// recognise — `#SPILL!` among them — as its own cell shape, instead of
/// failing the whole sheet the way calamine 0.38 did. What a user sees is
/// `display_string()`'s rendering of that cell (`xlsx.rs`'s `convert_legs`),
/// so this is the cheapest level that proves it: no code change was needed
/// in this crate, and none should be. Falsified against 3.6.1, see this
/// test's own comment below.
#[test]
fn a_newly_recognised_error_value_compares_instead_of_failing_the_sheet() {
    let base_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/xlsx/basic/old.xlsx");
    let base = fs::read(&base_path).unwrap_or_else(|e| panic!("{}: {e}", base_path.display()));

    let with_spill = patch_xlsx_xml(&base, "xl/worksheets/sheet1.xml", |xml| {
        let needle = "</sheetData>";
        assert!(xml.contains(needle), "unexpected worksheet xml: {xml}");
        xml.replacen(
            needle,
            r#"<row r="2"><c r="A2" t="e"><v>#SPILL!</v></c></row></sheetData>"#,
            1,
        )
    });

    let dir = std::env::temp_dir().join(format!("fsk-xlsx-f252-spill-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let old = dir.join("old.xlsx");
    let new = dir.join("new.xlsx");
    fs::write(&old, &base).unwrap();
    fs::write(&new, &with_spill).unwrap();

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

    let _ = fs::remove_dir_all(&dir);
}

// F252: falsification, against sheets-diff 3.6.1 (calamine 0.38) — quoted,
// not kept as a runnable test, since it needs the pre-bump dependency tree:
//
// A scratch `git worktree` of this repository at `507ed98a` (HEAD before
// this bump; `sheets-diff = "3.6.1"` still in the workspace Cargo.toml) ran
// this same test, unmodified but for a local `zip` dev-dependency the
// worktree didn't yet have declared. It panicked:
//
//   expected the pair to compare under sheets-diff 3.7.0 (calamine 0.39),
//   got: unsupported: could not diff workbook '.../old.xlsx': cannot read
//   sheet 'Sheet1' from new workbook: sheet is malformed
//
// — confirming the sheet failed to read at all under 3.6.1 (`CoreError::
// Unsupported`), where 3.7.0 reads it as an ordinary changed cell. The
// worktree was removed afterward; nothing was committed there.
