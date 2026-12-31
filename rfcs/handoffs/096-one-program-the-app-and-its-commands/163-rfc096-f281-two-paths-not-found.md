# Handoff 163: F281, a launch whose files weren't found says so

**RFC:** 096 (one program: the launch arguments) and RFC-001 §9 (one side may be empty).
**Finding:** F281 (review 435). **Date:** 2026-12-31.

## What's wrong

`forskscope <left> <right>` with two paths that don't exist opens a tab with:
- empty panes;
- **no notice**;
- Save disabled, but **Save As enabled**;
- "Save target: <right>".

This happens on the native build and in the Flatpak, with absolute and relative paths alike
(B4 round 8, reply 235bx).

**By the code, it shouldn't happen:**
- `load_path` with `allow_missing` returns `LoadedDocument::empty()`, whose kind is
  `FileKind::Missing`.
- `Editability::from_kind(Missing)` gives `ReadOnly`.
- `diff.rs` shows `both-files-not-found-read-only` ("Both files not found — read-only.") when
  `!tab.can_save`.

So some step between the load and `tab.can_save`, or between `can_save` and the toolbar,
doesn't follow `ReadOnly`.

**Second gap:** with relative paths, the session file stored the bare strings. A session
restored from another folder points somewhere else.

## Do

1. **Find the step, with a failing test first.** Put the test at the cheapest level that
   shows it: `state/compare.rs` or the diff view's own tests. A tab whose two paths are both
   missing must end up with:
   - `can_save == false`;
   - the `both-files-not-found-read-only` notice;
   - **Save As disabled.** There's nothing to save.

   Show the test failing on the current code, then passing.
2. **One side missing:** keep RFC-001 §9's behavior, but test what it is today. If a tab with
   one missing side shows no notice either, fix that the same way so `one-side-is-missing-read-only`
   appears, unless the code shows a deliberate saveable path (for example mergetool writing a
   new file). In that case, say which path and leave it.
3. **Relative launch arguments:** make every positional path absolute against the launch
   folder at startup, before the session, the title or the load see it. Use
   `std::path::absolute`, which resolves no symlinks. This applies to two-file and three-file
   (mergetool) launches. Test that the session stores absolute paths.
4. **Evidence:**
   - the unit tests, with the old code failing them (the positive control);
   - **one** real-UI check on the native build in a nested niri, with a scratch home: two
     missing absolute paths, recording the notice's text through AT-SPI and both buttons'
     states;
   - the full gates, including `TZ=UTC` and the Windows GNU clippy.

## Don't

- Don't change the notice texts. If one must change, change English and Japanese together and
  run `cargo xtask i18n`.
- Don't refuse a launch with missing paths. RFC-001 §9 keeps the tab; this handoff only makes
  it honest.

**Reply:** `.git-exclude/review-request/249-f281-two-paths-not-found.md`.

## Round 2 (2026-12-31, after reply 249 and review 436)

**F281 is accepted and pushed.** Next is F282, a pre-existing issue: the status bar's
"Save target: …" (and its "⚠ No backup") shows on tabs that can't save.
1. Show the segment only when `tab.can_save`. Write the tests first: both-missing and binary
   tabs lose it, a saveable tab keeps it. The read-only test must fail on the current code.
2. Check the layout probe and the evidence harnesses for status-bar reads that expect the
   segment on read-only tabs. Update any you find, and name them.
3. The gates as usual.

**Reply:** `.git-exclude/review-request/249b-f282-save-target-only-when-saveable.md`.

## Round 3 (2026-12-31, after reply 249b and review 437)

**`c01139cf` is held for one case the round-2 instruction missed:** a mergetool `$MERGED` that
is itself blocked (`Blocked(Target(_))`). Hiding the segment there hides the only on-screen
name of the file that's the reason (RFC-082 §D6).
1. Show the segment when `can_save` **or** when the block is `Target(_)`. Keep it hidden for
   `NothingToSave` and `NotMergeableText`. Show "⚠ No backup" only when `can_save`.
2. Add a test: a blocked-target tab shows the segment naming the file. It must fail on
   `c01139cf`.
3. Make a new `fix:` commit on top, and run the gates as usual.

**Reply:** `.git-exclude/review-request/249c-f282-blocked-target-still-named.md`.

**Round 3 accepted (review 438). F282 is fixed, and handoff 163 is complete.**
