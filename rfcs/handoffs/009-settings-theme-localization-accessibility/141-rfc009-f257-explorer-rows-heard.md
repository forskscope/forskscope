# Handoff 141: F257, every Explorer row is heard

**RFC:** 009 (§8 and its screen-reader requirements: every control has a name), the same
promise handoff 135 (F251) kept.
**Added 2026-12-07.** **Scoped by:** the architect. **Finding:** F257 (`ROADMAP.md`).
**Release:** `0.206.0`, "every Explorer row is heard" (owner-accepted 2026-12-07). This is
its core unit, and it goes first.

## Why

The guide promises: "Every control has a name a screen reader can read"
(`docs/src/users/accessibility.md:69`). The Explorer breaks that promise.

**What we know** (reply 226b, reply 226e):
- An Explorer row is AT-SPI `table row` with name `''` on Linux, and its UI Automation name is
  empty on Windows.
- Its only exposed children are the caret button and the status image.

**What I found while scoping, not yet measured:**
- **Keyboard focus sits on the tree container,** `explorer/tree.rs:61`: `tabindex="0"`, with
  no role.
- **The arrow keys move the selection** (`handle_key` → `on_selected`) without exposing it:
  - no `aria-activedescendant`;
  - no `aria-selected`;
  - no focus move.
- **So a screen-reader user moving through the list likely hears nothing at all,** not just
  an unnamed row.
- **The two panes share that one focus target;** `FocusedPane` decides which side the keys
  act on.

**A fix that only names the rows would leave this unfixed.** So: measure first, then I
choose the shape, then you implement it.

## Stage 1: measure (no product change committed)

Use the isolated GUI session (AT-SPI on a private bus) for Linux and a Windows CI run with UI
Automation, as handoff 137 did. **Ask me before the Windows run.** It's a new CI surface.

**The GUI rules apply in full:**
- an evidence plan before the first run;
- isolated XDG directories and a demo folder pair, never real files;
- `wtype` keys only here, where the keyboard is what's tested, with a focus check before each
  key;
- assert, then abort; a repeat limit;
- afterwards, list `~/.config`, `~/.cache`, `~/.local/share` and `~/.local/state` (names and
  times only) to show nothing was written there.

**1. Today, on `main`.** With a demo folder pair loaded and focus in the Explorer, press
`Down` three times. For each press, record:
- **which element has focus** (AT-SPI focus, and UIA `FocusedElement`): role and name;
- **whether any event names the newly selected row:**
  - Linux: `focus`, `active-descendant-changed`, `selection-changed`;
  - Windows: `FocusChanged`, `SelectionItem`.
- **the selected row's accessible name, role, states and children.**

**2. Two candidate shapes,** each in a scratch branch, never committed to `main`.

**Shape A: active descendant.**
- The focus target stays the container.
- **The container** gets `role="tree"` (one per pane, or one with the focused pane's rows:
  report which is possible), `aria-label` naming the side, and `aria-activedescendant` set to
  the selected row's `id`.
- **The rows become `role="treeitem"`,** with:
  - an accessible name: the file name, then its status label;
  - `aria-selected`;
  - `aria-level`;
  - `aria-expanded` on folders.

**Shape B: roving focus.**
- The selected row itself takes DOM focus (`tabindex="0"` on it, `-1` on the others), with
  `role="treeitem"` and the same name and states.
- The keyboard handling stays where it is: the keys still reach the container by bubbling.

**For each shape, the same three `Down` presses, on both platforms.** Report:
- whether each press is announced, through the event a screen reader would follow;
- **what the selected row's name reads,** exactly. One row should say its name once and its
  status once: "report.txt, Different", not "Different report.txt Different";
- whether a folder's expanded or collapsed state is exposed;
- **whether F235's bidirectional isolation survives in the name.** A name with a RLO
  character must show the marker, not reorder;
- **any visible change** (focus ring, scrolling, row heights): compare screenshots of the
  same folder with `magick compare -metric AE`, as F212's caret did;
- the left/right pane switch (`F6`): what is announced.

**3. Your recommendation,** with what each shape costs in code. **I decide.**

**Stage 1 reply:** `.git-exclude/review-request/230-f257-stage-1.md`, evidence in
`230-evidence/`. No commit.

## Stage 2: implement the chosen shape (after my review)

These are known now, whatever the shape:
- **The status label is part of the row's name.** The status image keeps its own name,
  or is hidden from the accessibility tree if that doubles the speech. Stage 1 says which.
- **The row name is built by one function in `ui-logic`,** unit-tested in both languages,
  including a bidi name.
- **Deep Compare's grid** (`deep_compare.rs:459`, `role="grid"`) is out of scope unless
  stage 1 shows its rows are empty the same way. If they are, report it, don't fix it.
- **The guide:** `accessibility.md` and `keyboard.md`, if they describe the Explorer for a
  screen reader. Quote each hit, changed or not.
- **Proof:** stage 1's three presses repeated on the final build on both platforms, 3 of 3,
  plus a falsification (remove the name, and the test fails).

## Non-change scope

- **No change to the keys or what they do.**
- **No new announcement** (that's F256, a separate handoff after the owner accepts its text).
- **Don't flip F257's status;** that's mine.

## Checks (stage 2)

**The full gate list from handoff 139:**
- root fmt, clippy (also `--target x86_64-pc-windows-gnu`) and test;
- xtask's own fmt and tests;
- `i18n`, `keyboard-docs`, `css --check`, `third-party-licenses --check`, `audit-deps`;
- `mdbook build` and `pages-link-check`.

**Also:**
- `cargo xtask layout-check` for any visible change;
- compare test names with `-- --list`, not totals;
- **every log ends with its exit status.**

## Stage 1 review and the stage 2 decision (2026-12-22, review 379)

**The measurement was good.** The baseline confirms the scoping: the container takes focus with
no role, the rows are unnamed `table row`, and no event fires. `tree`/`treeitem` collapse to
`section` on WebKitGTK (dumped, not assumed). Shape B's focus event carries the row's whole
name. Two things worth keeping: the pointer confound in screenshot diffs, and the `use_effect`
that doesn't fire on a prop.

**Shape B, roving focus, is chosen,** with these settled now:

1. **Rows keep `role="row"`.** It already maps to `table row`, and `treeitem` collapses on this
   bridge. Folder rows get `aria-expanded`. Measure whether AT-SPI shows `EXPANDABLE`/
   `EXPANDED`, and report it either way.
2. **One Tab stop per pane, never two:**
   - **A pane with a selected row:** that row has `tabindex="0"`. Every other row and the
     container have `-1`.
   - **A pane with nothing selected:** the container is the stop, `tabindex="0"`, with an
     `aria-label` naming the side. Reuse the column header's catalog id, so no new text.
   - The keys still reach the container by bubbling; no key handling moves.
3. **F272, new, fixed here:** `Down`/`Up` do nothing until a row is selected
   (`handle_key`'s `active_idx?`, `dioxus-swdir-tree-core` 0.7.2, unchanged upstream on its
   default branch).
   - In our `onkeydown`, before `handle_key`: with nothing selected in the focused pane,
     `Down` selects the first visible row and `Up` the last, just as `Home`/`End` already do.
     Focus then moves to that row (rule 2).
   - This is the one key change allowed in this handoff. It's F272's, not F257's. Unit-test
     it, and show it in the proof: three `Down` presses from a cold pane, each announced.
4. **The status image is hidden from the accessibility tree** (`aria-hidden="true"`) inside
   a row, because the row's name already says the status. Its tooltip stays.
5. **The row name** is built by one `ui-logic` function, "file name, status", through
   `split_bidi_marks`. Unit tests cover both languages and a bidi name. **Live, on Linux:** a
   fixture file whose name holds RLO shows the marker in the AT-SPI name.
6. **Stage 1's "`changed.txt`" with no status:** find out why, and every name in the proof
   must have both parts. A row still being compared says so ("Not compared yet" or whatever
   the label is today); it's never empty.
7. **Deep Compare's grid rows:** say whether they're named. Report only.

**Windows:** approved for stage 2's proof, as a new case in `m5-evidence-windows.yml` on
`build_ref` (handoff 137's UIA shape). I push the case before you dispatch it. Stage 1 needs
no Windows run, because the choice doesn't depend on it.

**Proof (stage 2), each 3 of 3:**
- Linux AT-SPI: a cold pane, three `Down` presses, each a focus event carrying "name, status".
  `F6`, then `Down`, gives the same on the other pane.
- One Tab stop per pane.
- Windows UIA: `FocusChanged` carrying the same name.
- Falsify: remove the name, and the test fails.

`layout-check` is required if anything is visible (the focus ring on a row). Everything else
is as listed above under "Stage 2" and "Checks". Then handoff 145 Part 3 can start.

**Reply:** `.git-exclude/review-request/230a-f257-stage-2.md`.
