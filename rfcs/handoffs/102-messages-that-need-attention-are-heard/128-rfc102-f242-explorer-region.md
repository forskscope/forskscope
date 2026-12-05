# Handoff 128 — F242's last part: the Explorer's status on Windows

**From:** architect. **Date:** 2026-11-30. **Release:** `0.205.0` (moved from `0.204.0` by the owner on 2026-12-01;
scoped 2026-11-30). **RFC:** `rfcs/done/102-messages-that-need-attention-are-heard.md`, §3
(the permanent, cleared-then-set region). **A finding, one bounded check.** Read: handoff 121 (all three
rounds), replies 209b and 209c, review 253 §3.

**Where it stands:**
- the search count and the ignore lists are announced on Windows, 3 of 3;
- **the Explorer's status: 0 of 3,** even cleared then set, with timing
  ruled out;
- **one hypothesis untested:** the Explorer's region sits in no dialog or
  landmark; the ignore list's sits inside a modal dialog.

## Do, in this order

1. **First, prove the text changes.** On each run, read the region's text
   before and after the trigger: from the DOM in the Windows job, and by
   AT-SPI on Linux if you want a second reading. **An unchanged text
   explains 0 of 3 by itself.** If it doesn't change, fix that and measure
   again before step 2.
2. **Then test the hypothesis: change one thing.** Put the Explorer's
   region inside a landmark, for example the Explorer's own `main` or a
   `role="region"` with a name. **Nothing else changes.** Measure with
   207b's job, as before: the listener on the app's window, focus inside the
   page and confirmed, the `FocusChanged` control, three launches.

**At most two scratch pushes in total, go-ahead given.** One branch,
deleted after.

## Then

- **3 of 3:** the change lands on `main`. The guide's Explorer line on
  Windows matches the others' (`accessibility.md`,
  `known-limitations.md`). **A landmark is visible to screen-reader
  navigation:** name it in the catalog, in both languages, and show the
  wording in the reply. I'll take it to the owner.
- **Still 0 of 3: stop.** Nothing lands. The guide already says the
  Explorer's status isn't announced on Windows, and F242 closes with that
  as a known limitation.

**Linux is unchanged,** and isn't re-measured (F226).

## Show

A table: the run, the text before and after, `LiveRegionChanged` out of 3,
the control valid or not.

## Gates

The standard set. **The register is mine.** `git log origin/main..main`
before every push.

Reply in `.git-exclude/review-request/216-f242-explorer-region.md`.

## Result (2026-12-05, review 283)

Reply 216: the landmark changed nothing (0 of 3, control valid), and
nothing landed. **Step 1 is still open:** UI Automation never sees the
text, but the DOM wasn't read. **Continues in handoff 137,** with F254's
region shape.
