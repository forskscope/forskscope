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
