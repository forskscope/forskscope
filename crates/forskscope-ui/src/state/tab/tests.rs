use super::{
    CompareLaunchMode, CompareTab, TabState, assert_save_target_matches_right_input,
    change_encoding, recompute_diff, save_target_from_loaded, set_encoding, swap_sides, tab_title,
};
use crate::state::settings::Lang;
use dioxus::prelude::{ReadableExt, WritableExt};
use forskscope_compare::document::FileFingerprint;
use forskscope_compare::{
    BomPresence, DiffOptions, FileKind, LoadedDocument, NewlineStyle, TextDocument, TextEncoding,
    compute_diff,
};
use forskscope_edit::MergeSession;
use forskscope_edit::compare_prep::{
    SaveCapability, SaveTargetSnapshot, SaveTargetState, TargetExpectation,
};
use forskscope_ui_logic::{CompareTabId, LoadGeneration};
use std::path::{Path, PathBuf};

fn text_doc(content: &str) -> LoadedDocument {
    LoadedDocument {
        file_id: None,
        fingerprint_at_load: None,
        kind: FileKind::Text,
        bytes_len: content.len() as u64,
        text: Some(TextDocument {
            content: content.to_string(),
            encoding: TextEncoding::utf8(),
            newline_style: NewlineStyle::Lf,
            had_decode_errors: false,
            bom: BomPresence::Absent,
            raw_bytes: Vec::new(),
        }),
        warnings: Vec::new(),
    }
}

/// Documents `recompute_diff`'s destructive contract (F40): it always
/// rebuilds `MergeSession::from_diff` from scratch, discarding any applied
/// merge work and the entire undo/redo stack, regardless of whether the
/// underlying content or diff options actually changed. This is why every
/// call site — `swap_sides`, `change_diff_options` — must check
/// `merge.is_dirty()` and get confirmation *before* ever calling this,
/// rather than this function being safe to call unconditionally.
#[test]
fn recompute_diff_discards_applied_merge_work_and_undo_history() {
    let mut tab = dirty_tab();
    assert!(tab.merge.is_dirty());
    assert!(tab.merge.can_undo());

    recompute_diff(&mut tab);

    assert!(
        !tab.merge.is_dirty(),
        "recompute_diff produces a genuinely fresh, non-dirty session"
    );
    assert!(
        !tab.merge.can_undo(),
        "recompute_diff discards the undo stack -- every call site must \
         guard on is_dirty() before reaching it (F40)"
    );
}

/// A tab with one applied hunk (`is_dirty() == true`), for guard tests that
/// need a real dirty tab rather than a fresh one.
fn dirty_tab() -> CompareTab {
    let left = text_doc("one\ntwo\n");
    let right = text_doc("one\nTWO\n");
    let diff_options = DiffOptions::default();
    let diff = compute_diff(left.diff_text(), right.diff_text(), diff_options);
    let hunk_id = diff
        .hunks
        .iter()
        .find(|h| h.kind.is_change())
        .expect("fixture must contain a change")
        .hunk_id;
    let mut merge = MergeSession::from_diff(&diff);
    merge.apply_left_to_right(hunk_id).unwrap();

    CompareTab {
        id: CompareTabId::new(1).unwrap(),
        load_generation: LoadGeneration::new(1).unwrap(),
        title: "t".into(),
        left_path: None,
        right_path: None,
        state: TabState::Ready,
        left_doc: left,
        right_doc: right,
        merge,
        diff,
        diff_options,
        can_save: true,
        save_capability: SaveCapability::Saveable,
        spreadsheet_warnings: Vec::new(),
        char_mode: false,
        word_wrap: false,
        focused_hunk: None,
        save_target: None,
        launch_mode: CompareLaunchMode::Normal,
    }
}

fn text_doc_with_fingerprint(content: &str, fp: FileFingerprint) -> LoadedDocument {
    let mut doc = text_doc(content);
    doc.fingerprint_at_load = Some(fp);
    doc
}

fn fp(seed: u64) -> FileFingerprint {
    FileFingerprint {
        len: seed,
        modified_unix_nanos: None,
        digest: Some(seed),
    }
}

/// A `Normal`-mode tab with distinguishable left/right paths, docs, and
/// fingerprints — for F85's swap tests, where "did the right thing actually
/// get re-derived" must be checkable, not just "did something change".
fn normal_mode_tab() -> CompareTab {
    let left_path = PathBuf::from("/tmp/f85-left.txt");
    let right_path = PathBuf::from("/tmp/f85-right.txt");
    let left = text_doc_with_fingerprint("left content\n", fp(1));
    let right = text_doc_with_fingerprint("right content\n", fp(2));
    let diff_options = DiffOptions::default();
    let diff = compute_diff(left.diff_text(), right.diff_text(), diff_options);
    let merge = MergeSession::from_diff(&diff);
    let save_target = Some(save_target_from_loaded(&right_path, &right));

    CompareTab {
        id: CompareTabId::new(1).unwrap(),
        load_generation: LoadGeneration::new(1).unwrap(),
        title: "t".into(),
        left_path: Some(left_path),
        right_path: Some(right_path),
        state: TabState::Ready,
        left_doc: left,
        right_doc: right,
        merge,
        diff,
        diff_options,
        can_save: true,
        save_capability: SaveCapability::Saveable,
        spreadsheet_warnings: Vec::new(),
        char_mode: false,
        word_wrap: false,
        focused_hunk: None,
        save_target,
        launch_mode: CompareLaunchMode::Normal,
    }
}

/// F85/RFC-082 §D2: after `swap_sides`, `save_target` must be re-derived
/// from the *new* right input, not left pointing at the pre-swap one. The
/// exact defect (handoff 015 §2): the old target's `MustMatch` fingerprint
/// still matched disk because that file was never touched by the swap, so
/// no conflict fired — Save silently wrote A's content over B.
#[test]
fn swap_sides_rederives_save_target_from_the_new_right_input() {
    use crate::state::with_test_store;

    let tab = normal_mode_tab();
    let original_right_path = tab.right_path.clone().unwrap();
    let original_left_path = tab.left_path.clone().unwrap();
    // F237: swap_sides below saves the session; without this,
    // config_file_path now panics instead of resolving the real folder.
    let config_home = std::env::temp_dir().join(format!(
        "fsk-ui-swap-sides-rederives-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&config_home).unwrap();
    let _config_root = crate::state::ConfigRootOverrideGuard::set(config_home);

    with_test_store(|store| {
        store.tabs.write().push(tab);
        swap_sides(store, 0);

        let tabs = store.tabs.read();
        let swapped = &tabs[0];

        assert_eq!(
            swapped.right_path.as_deref(),
            Some(original_left_path.as_path()),
            "test setup: swap must actually swap the paths"
        );
        assert_eq!(
            swapped.save_target.as_ref().map(|st| &st.path),
            Some(&original_left_path),
            "save_target.path must follow the swap to the new right input, \
             not remain pinned to {}",
            original_right_path.display()
        );
        assert_save_target_matches_right_input(swapped);
    });
}

/// F85/RFC-082 §D2 + §3a: in Git mergetool mode, `$MERGED` is independent
/// of both compared panes, so a swap must leave `save_target` completely
/// untouched — path *and* the exact `MustMatch` fingerprint, not just the
/// path. Asserting only the path would pass even if the fingerprint were
/// silently refreshed against a `$MERGED` this tab never re-read (§3a's
/// trap: that would destroy external-modification detection for the one
/// file the mergetool contract exists to protect).
#[test]
fn swap_sides_leaves_save_target_untouched_in_mergetool_mode() {
    use crate::state::with_test_store;

    let mut tab = normal_mode_tab();
    let merged = PathBuf::from("/tmp/f85-merged.txt");
    let original_save_target = SaveTargetSnapshot {
        path: merged.clone(),
        state: SaveTargetState::Writable {
            expectation: TargetExpectation::MustMatch(fp(99)),
            encoding_label: "UTF-8".into(),
            bom: BomPresence::Absent,
        },
    };
    tab.launch_mode = CompareLaunchMode::MergeTool {
        merged: merged.clone(),
    };
    tab.save_target = Some(original_save_target.clone());
    // F237: swap_sides below saves the session; without this,
    // config_file_path now panics instead of resolving the real folder.
    let config_home = std::env::temp_dir().join(format!(
        "fsk-ui-swap-sides-mergetool-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&config_home).unwrap();
    let _config_root = crate::state::ConfigRootOverrideGuard::set(config_home);

    with_test_store(|store| {
        store.tabs.write().push(tab);
        swap_sides(store, 0);

        let tabs = store.tabs.read();
        assert_eq!(
            tabs[0].save_target.as_ref(),
            Some(&original_save_target),
            "mergetool mode: swap must not touch save_target at all — path, \
             expectation, and fingerprint must all stay byte-identical"
        );
    });
}

/// F40's guard, tested directly against a real `Store` (F36) rather than
/// only through AT-SPI runtime evidence: a dirty tab must defer a diff-
/// option change to the confirm dialog instead of applying it and
/// discarding the applied hunk immediately — when the option actually
/// moves a hunk boundary (RFC-086 §5's "structural change still discards"
/// falsification). `ignore_case` on `dirty_tab()`'s "two"/"TWO" fixture
/// collapses the only hunk to Equal, a genuine boundary change, not just a
/// relabeling — falsify by having `change_diff_options` treat any dirty
/// change as compatible, and this fails because `Modal::None` is set
/// instead.
#[test]
fn change_diff_options_defers_to_confirmation_when_the_tab_is_dirty() {
    use crate::state::Modal;
    use crate::state::tab::change_diff_options;
    use crate::state::with_test_store;

    with_test_store(|store| {
        let tab = dirty_tab();
        let diff_options = tab.diff_options;
        store.tabs.write().push(tab);

        let mut next = diff_options;
        next.ignore_case = true;
        change_diff_options(store, 0, next);

        assert!(
            matches!(*store.modal.read(), Modal::ConfirmDiffOptionChange(0, _)),
            "a dirty tab must show the confirm dialog, not apply immediately"
        );
        assert!(
            store.tabs.read()[0].merge.is_dirty(),
            "the guard must not touch merge state before confirmation"
        );
    });
}

/// RFC-086 §4/§5: the other half of the amended rule 4 — a dirty tab whose
/// option change does *not* move any hunk boundary must apply immediately,
/// without prompting, and without disturbing the applied hunk or the undo
/// stack. `inline_mode` never affects hunk classification or ranges (it
/// only controls inline-span decoration within a hunk), so it is
/// compatible by construction for any content. Falsify by reverting
/// `change_diff_options` to always prompt when dirty (the pre-RFC-086
/// behavior): the confirm modal would appear instead of `Modal::None`, and
/// this assertion fails.
#[test]
fn change_diff_options_applies_without_prompting_when_dirty_but_hunks_are_unchanged() {
    use crate::state::Modal;
    use crate::state::tab::change_diff_options;
    use crate::state::with_test_store;
    use forskscope_compare::diff::InlineMode;

    with_test_store(|store| {
        let tab = dirty_tab();
        let diff_options = tab.diff_options;
        assert!(tab.merge.is_dirty(), "fixture must start dirty");
        assert!(tab.merge.can_undo(), "fixture must have applied a hunk");
        let result_before = tab.merge.result_text();
        store.tabs.write().push(tab);

        let mut next = diff_options;
        next.inline_mode = if next.inline_mode == InlineMode::Lazy {
            InlineMode::EagerForSmallHunks
        } else {
            InlineMode::Lazy
        };
        change_diff_options(store, 0, next);

        assert!(
            matches!(*store.modal.read(), Modal::None),
            "hunks are unchanged, so no confirmation should be needed"
        );
        let tabs = store.tabs.read();
        let tab = &tabs[0];
        assert_eq!(tab.diff_options, next, "the new options must be installed");
        assert!(
            tab.merge.is_dirty() && tab.merge.can_undo(),
            "the existing merge session must be preserved untouched, not rebuilt"
        );
        assert_eq!(
            tab.merge.result_text(),
            result_before,
            "the applied hunk's content must survive the recompute"
        );
    });
}

/// The other half of F40's guard: a clean tab applies immediately, no
/// confirmation needed.
#[test]
fn change_diff_options_applies_immediately_when_the_tab_is_clean() {
    use crate::state::Modal;
    use crate::state::tab::change_diff_options;
    use crate::state::with_test_store;

    with_test_store(|store| {
        let mut tab = dirty_tab();
        tab.merge.mark_saved();
        assert!(!tab.merge.is_dirty(), "fixture must start clean");
        let diff_options = tab.diff_options;
        store.tabs.write().push(tab);

        let mut next = diff_options;
        next.ignore_whitespace = true;
        change_diff_options(store, 0, next);

        assert!(
            matches!(*store.modal.read(), Modal::None),
            "a clean tab must not show any confirmation dialog"
        );
        assert_eq!(store.tabs.read()[0].diff_options, next);
    });
}

#[test]
fn same_filename_both_sides_shows_single_name() {
    assert_eq!(
        tab_title(
            Path::new("/old/src/main.rs"),
            Path::new("/new/src/main.rs"),
            Lang::En
        ),
        "main.rs"
    );
}

#[test]
fn different_filenames_shows_both_with_arrow() {
    assert_eq!(
        tab_title(
            Path::new("/old/foo.txt"),
            Path::new("/new/bar.txt"),
            Lang::En
        ),
        "foo.txt ↔ bar.txt"
    );
}

#[test]
fn left_only_filename_shows_left() {
    assert_eq!(
        tab_title(Path::new("/project/README.md"), Path::new("/"), Lang::En),
        "README.md"
    );
}

#[test]
fn both_missing_filenames_shows_fallback() {
    assert_eq!(
        tab_title(Path::new("/"), Path::new("/"), Lang::En),
        "comparison"
    );
}

#[test]
fn hidden_dotfile_names_match_correctly() {
    assert_eq!(
        tab_title(
            Path::new("/a/.gitignore"),
            Path::new("/b/.gitignore"),
            Lang::En
        ),
        ".gitignore"
    );
}

#[test]
fn deeply_nested_same_filename_shows_single_name() {
    assert_eq!(
        tab_title(
            Path::new("/home/alice/projectA/src/lib/core/mod.rs"),
            Path::new("/home/bob/projectB/src/lib/core/mod.rs"),
            Lang::En,
        ),
        "mod.rs"
    );
}

// ── RFC-083 §3/§4: encoding override ────────────────────────────────────────

/// A tab whose right side was loaded as if `windows-1252` had been
/// (mis)detected for genuinely Shift_JIS bytes — `windows-1252` decodes any
/// byte sequence without error, so this is exactly the shape a real
/// misdetection produces: no decode errors, wrong text. `raw_bytes` is the
/// undecoded body `set_encoding` re-decodes from.
fn misdetected_tab() -> CompareTab {
    // Shift_JIS for "あいう" (the same fixture bytes `encoding_tests.rs`
    // already uses for a legitimate Shift_JIS decode).
    let sjis_bytes: Vec<u8> = vec![0x82, 0xA0, 0x82, 0xA2, 0x82, 0xA4];
    let (misdetected_content, _, _) =
        forskscope_compare::encoding::decode_with_label(&sjis_bytes, "windows-1252");

    let right_path = PathBuf::from("/tmp/f90-right.txt");
    let mut right_doc = text_doc(&misdetected_content);
    {
        let text = right_doc.text.as_mut().unwrap();
        text.raw_bytes = sjis_bytes;
        text.encoding = TextEncoding {
            label: "windows-1252".into(),
        };
    }
    let left_doc = text_doc("left\n");
    let diff_options = DiffOptions::default();
    let diff = compute_diff(left_doc.diff_text(), right_doc.diff_text(), diff_options);
    let merge = MergeSession::from_diff(&diff);
    let save_target = Some(save_target_from_loaded(&right_path, &right_doc));

    CompareTab {
        id: CompareTabId::new(1).unwrap(),
        load_generation: LoadGeneration::new(1).unwrap(),
        title: "t".into(),
        left_path: Some(PathBuf::from("/tmp/f90-left.txt")),
        right_path: Some(right_path),
        state: TabState::Ready,
        left_doc,
        right_doc,
        merge,
        diff,
        diff_options,
        can_save: true,
        save_capability: SaveCapability::Saveable,
        spreadsheet_warnings: Vec::new(),
        char_mode: false,
        word_wrap: false,
        focused_hunk: None,
        save_target,
        launch_mode: CompareLaunchMode::Normal,
    }
}

/// Handoff 023 §6 test 4: choosing an encoding re-decodes without re-reading
/// (`raw_bytes` never leaves memory) and the save label follows the choice
/// — the same relationship F87 established for Save-as-UTF-8.
#[test]
fn set_encoding_redecodes_and_updates_the_save_label() {
    use crate::state::with_test_store;

    let tab = misdetected_tab();
    assert_ne!(
        tab.right_doc.diff_text(),
        "あいう",
        "test setup: windows-1252 must actually misdecode these bytes"
    );

    with_test_store(|store| {
        store.tabs.write().push(tab);
        set_encoding(store, 0, "Shift_JIS".into());

        let tabs = store.tabs.read();
        let tab = &tabs[0];
        assert_eq!(tab.right_doc.diff_text(), "あいう");
        assert_eq!(tab.right_label(), "Shift_JIS");
        match tab.save_target.as_ref().map(|st| &st.state) {
            Some(forskscope_edit::compare_prep::SaveTargetState::Writable {
                encoding_label,
                ..
            }) => {
                assert_eq!(
                    encoding_label, "Shift_JIS",
                    "the save label must follow the chosen encoding"
                );
            }
            other => panic!("expected Writable, got {other:?}"),
        }
    });
}

#[test]
fn change_encoding_on_a_dirty_tab_shows_a_confirmation_instead_of_applying() {
    use crate::state::with_test_store;

    let tab = dirty_tab();
    assert!(tab.merge.is_dirty(), "test setup: fixture must be dirty");
    let original_content = tab.right_doc.diff_text().to_string();

    with_test_store(|store| {
        store.tabs.write().push(tab);
        change_encoding(store, 0, "Shift_JIS".into());

        assert!(
            matches!(
                &*store.modal.read(),
                crate::state::Modal::ConfirmEncodingChange(0, label) if label == "Shift_JIS"
            ),
            "a dirty tab must defer to confirmation, not apply immediately"
        );
        let tabs = store.tabs.read();
        assert_eq!(
            tabs[0].right_doc.diff_text(),
            original_content,
            "nothing must change until the user confirms"
        );
    });
}
