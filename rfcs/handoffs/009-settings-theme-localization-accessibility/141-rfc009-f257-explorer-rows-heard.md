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

## Stage 2, round 2 (2026-12-22, after reply 230a and review 380)

`80bdd02e` is **not pushed.** Decisions 1, 3, 4, 5, 6 and 7 are accepted as built. Three
changes, then the proof.

### 1. Tab must not take the Verify button away

`dispatch_tab_between_panes` intercepts every Tab inside the tree. On `main`, the Verify button
(`tree-verify-btn`) is a plain `<button>` with no `tabindex`, so Tab reaches it, and Enter and
Space activate it natively. The reply says it "had no other keyboard path", and that's wrong:
this change would take away a working keyboard path. Rule:
- **A pane's Tab group is its stop, plus the focusable controls inside that stop's row**
  (today, only Verify).
- **Tab:** from the stop, with a control in its row → native, to the control. From the group's
  last element → the other pane's stop, or native out of the tree if this is the last pane in
  that direction.
- **Shift+Tab:** from a control → native, back to its row. From a stop → the other pane's
  group, at its **last** element, or native out.
- Unit-test each case, including a row with Verify and one without. Live: Tab reaches Verify on
  a `MetadataMatch` row, and Enter on it starts the verify.

### 2. The guide sentence

In `accessibility.md`:
- **No "(handoff 141, F257)":** user guides don't cite internal records.
- **No "real focus":** that's jargon.
- **Don't let the new claim sit under "Measured with WebKitGTK 2.54.3 and Orca".** You measured
  AT-SPI events, not Orca's speech. Put the measurement sentence back on the claim it was made
  for, and state the new one plainly. For example: "Moving to a row with ↓ or ↑ reads its name
  and its status together, for example "report.txt, Different"."
- Quote the final paragraph in the reply.

### 3. Keystroke delivery: the proof needs it reliable

About half of the `wtype` keys had no effect, so nothing was proven 3 of 3. That has to be
settled before calling the proof done. A dropped key is either the harness or the product, and
the next step decides which:
- **Before each key** (the GUI rules already require this): check that the compositor's focused
  window is the app (`niri msg -j focused-window`, its pid against yours), and that AT-SPI's
  focused element is the one you expect. Log both.
- **If the window isn't focused,** it's the harness. Try the X11 backend
  (`session.sh --backend x11`) with `xdotool key --window <id>`, which targets the window
  directly. Prove it first with a positive control: one `Down` from a selected row moves the
  selection, 10 of 10.
- **If the window is focused and a key still has no effect,** it's a product timing question.
  Stop and report it with the logs.
- **At most three attempts at the delivery itself,** and say which one held.

### 4. Windows UIA

Write the case: `f257` in `windows_harness.py`, plus its option in `m5-evidence-windows.yml`.
- An Explorer pair from a fixture, with UIA's `SendKeys` or pywinauto keyboard input.
- **Cold-start:** Tab into the left pane, three `Down` presses, and `FocusChanged` each time
  with the name "file, status".
- **Panes:** Tab to the right pane's stop. Then `F6` and `Down`.
- **Verify:** reach it by Tab (from round 2's fixture, if a `MetadataMatch` row is
  practical on CI; otherwise say so).
- **`--break`** omits the cold-start `Down` presses (inputs only).

Commit it on its own, as `test: ...`. I push it, and you dispatch it on the `build_ref` of the
pushed F257 commit.

### Order

Amend 1 and 2 into `80bdd02e`. Then step 3 live on Linux, and commit 4. Reply with all of it. I
push the product and the case together, and you dispatch.

**Reply:** `.git-exclude/review-request/230b-f257-stage-2-round-2.md`.

## Stage 2, round 3 (2026-12-22, after reply 230b and review 381)

Neither commit is pushed. Findings 1 (Verify's Tab order) and 2 (the guide) are right.

### The "dropped keys" are not dropped: focus fails to follow the selection

Your own logs show it. After every miss, the next press lands **two rows on**:
- `05-full-x11-n5-fixedpid.log` and `14-full-x11-final.log`: binary.bin, then a miss (`now=null`),
  then **left-only.txt**. changed.txt is skipped.
- `03-full-wayland-n5.log`: bigmatch.bin, then a miss, then **changed.txt**. binary.bin is
  skipped.

So the key arrived and the selection moved. What failed was the focus move to the new row,
and focus went somewhere outside the rows. That's an F257 defect, not the harness: a
screen-reader user hears nothing for that press, which is exactly what this handoff fixes.
The cold-start "seed Down" (still on the "Left pane" stop afterwards) needs the same
explanation.

**To do:**
1. **At a miss, log what has focus:** AT-SPI's focused object for the whole app, not just among
   the candidates, and `document.activeElement` (id, class) through a debug-only probe. Find the
   cause in the focus-follow code (the render-body `RefCell` and the `focus()` eval's timing
   against the re-render), and fix it in the F257 commit.
2. **Unit-test the cause** if it has a pure part. Otherwise, explain why a live check is the
   only proof.
3. **Proof:**
   - 10 single `Down` presses from a selected row, each a focus event on **the next** row,
     10 of 10, on one backend (say which);
   - the cold start: Tab to the pane's stop, then three `Down` presses, each announced
     "name, status", 3 of 3;
   - Verify's Tab order and `F6`, as in this round.
4. Keep logging the compositor focus check; it's what settled this.

### Windows case

Accepted as written. A `MetadataMatch` row stays out, as you explained. It's pushed with the
product.

### Related, not yours yet

The owner asked about the row's right-end icons. Handoff 154 (F273: the `bin` badge's position,
and the Verify row's height and icon shift) goes in `.git-exclude/tasks/dev-team/`. Start it
after F257 is pushed.

**Reply:** `.git-exclude/review-request/230c-f257-stage-2-round-3.md`.

## Stage 2, round 4 (2026-12-22, after reply 230c and review 382)

**The product is pushed** as `c9fe5d54`, unchanged from `778df857`.
- **The cause was found** (a cold `Home` selected the tree's hidden root), and
  `skip_root_selection` fixes it, with tests.
- **Linux:** 10/10, cold start 3/3, Verify's Tab order and `F6` pass.
- **The row ids are hashed,** so no file name can reach the focus script.
- **One correction to the record:** `focus_row_script`'s guard and retry was added in *this*
  round (it isn't in `29fedf22`), not "already fixed and proven last round". It's what fixed
  review 381's focus-not-following misses. Say so in the next reply, so the record is right.

**The Windows case (`5edb3b03`) is not pushed.** I accepted it in round 3 without reading
closely enough; my miss. Two changes:
1. **Each `Down` is one press,** not `_f257_press_until_candidate_focused(..., max_presses=5)`.
   Retrying until something has focus hides exactly the miss this round fixed. Press once,
   wait for the focus change (bounded), and fail if it doesn't come.
2. **Check every press, not just the last:**
   - each focused element is a left-pane row;
   - it's a different row from the one before, in order;
   - its name has the "file name, status" shape.

   Under `--break`, the presses are still omitted, so the cold stop's own name fails the check.

Keep the press-until loop only where the number of stops is unknown (Tab into the Explorer
from the window's start). Amend `5edb3b03`, run the case's own syntax and lint checks, and
reply. I push it, and you dispatch normal and `--break` on `build_ref` =
the full SHA of `c9fe5d54`. Quote each run's `BINARY-IDENTITY:` line.

**Reply:** `.git-exclude/review-request/230d-f257-windows-case.md`.

**Next:** handoff 154 (F273) can start now; F257's row code is on `main`. Handoff 145 Part 3
too, but take them one at a time: F273 first, because it's small.

## Stage 2, round 5 (2026-12-22, after reply 230d and review 383)

**The Windows case is pushed** (`1df693f6`), with one change of mine on top (`68280565`).
- `_f257_press_once_and_wait` returned as soon as *any* candidate had focus. If the move
  landed after the first 0.3 s poll, it returned the row that still held focus from before the
  press, and the case would report a false "same candidate" FAIL.
- It now takes `prev_aid` and waits for focus to leave it. It's still one press; a miss still
  returns the unchanged candidate, and every call site rejects it.

**Dispatch now:** `m5-evidence-windows.yml`, case `f257`, normal and `--break`, with
`build_ref=5ef9a096d831aff9887361988cad21f6b96df3e9` (F257 and F273 both included).
- Quote each run's `BINARY-IDENTITY:` line and its result line.
- Normal must pass, and `--break` must fail at the "file name, status" check.
- A failure on the normal run is a finding: report it with the log. No re-dispatch without my
  word.

**Reply:** `.git-exclude/review-request/230e-f257-windows-runs.md`.

## Stage 2, round 6 (2026-12-23, after reply 230e and review 384)

**The normal run's failure is a product defect, and the case caught it correctly.**
- `dispatch_tab_between_panes` already sets `focused_pane` to Right when Tab reaches the right
  pane's stop.
- The case's `F6` then flips it back to **Left**, while DOM focus stays on the right pane's
  stop.
- `Down` then acts on the left pane. Its selection is on `left-only.txt`, the left pane's last
  row in this fixture, so nothing moves. The case reads focus still on
  `explorer-tree-fallback-right`.

With focus that a screen reader follows, **`F6` that changes the active pane without moving
focus leaves them disagreeing.** The user hears "Right pane", and the arrow keys act on the
left. In stage 1 that was harmless, because nothing was announced. Now it isn't.

**Decision: `F6` moves focus to the other pane's stop,** the same target Tab's jump uses (that
pane's selected row, or its named stop while nothing is selected), and sets `focused_pane`
with it. One function serves both Tab's jump and `F6`. The keyboard guide's `F6` line: quote
it, and change it only if it says focus stays put.

**Also:**
- Whenever a row is focused (a click included), `focused_pane` names that row's pane, so focus
  and the active pane can't disagree. Say which code path already guarantees it, or add it.
- **Unit tests:** `F6` from each pane, cold and selected. Falsify: remove the focus move from
  `F6`, and a test fails.
- **Linux live, 3 of 3, one press per key:**
  - Tab to the right stop, then `F6`: focus lands on the left pane's selected row, and its
    name is announced.
  - `F6` again: focus returns to the right stop.
  - `Down`: the right pane's first row, "name, status".
  - Keep the compositor check before each key, and the XDG listing.
- **Windows case:**
  - Replace "F6 alone moves no focus" with the sequence above: `F6` lands on the left
    pane's selected row (by `aid`), then `F6` returns to the right stop, then `Down` lands on a
    right row.
  - `--break` unchanged.
  - Commit the case separately. I push both, and you dispatch normal and `--break` on the new
    `build_ref`.

Different `BINARY-IDENTITY` hashes for the same `build_ref` on two runners are expected:
Windows builds here aren't reproducible byte for byte. Each run's line identifies its own
binary, which is all it's for.

**Reply:** `.git-exclude/review-request/230f-f257-f6-moves-focus.md`.

## Stage 2, round 7 (2026-12-23, after reply 230f and review 385)

**Pushed:** the `F6` fix and the updated case, unchanged.
- `F6` and Tab's jump share `jump_focus_to_pane`, and a click sets its row's pane.
- The tests assert the target id, and the falsification failed on exactly that.
- **Linux:** 3 of 3 fresh launches, 6 of 6 steps each, checked by node identity; the XDG folders
  unchanged.

**Dispatch:** case `f257`, normal and `--break`, with `build_ref=312baff0545de3523570ad7bfccb3b12d38b0adc`.
- Quote each run's `BINARY-IDENTITY:` line and result line.
- Normal must pass; `--break` must fail at the "file name, status" check.
- A failure is a finding: report it with the log, and don't re-dispatch.

**Reply:** `.git-exclude/review-request/230g-f257-windows-runs-2.md`.

## Closed (2026-12-23, review 386)

**Windows:** run 51201738684 passed every step. `F6` landed on the same `aid` as `Down` #3, the
second `F6` returned to the same right stop, and `Down` reached a right row. The `--break` run,
51201742692, failed at the name check, as required. F257 and F272 are fixed on `main`.

**Next:** handoff 145 Part 3 (F256/F259, the failure reasons and the batch announcement wired
into the Explorer) is unblocked. Start it from the Part 3 section of that handoff.
