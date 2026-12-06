# Handoff 127 — F244, step 1: why re-applying works in the probe, and CSS zoom

**From:** architect. **Date:** 2026-11-30. **Release:** `0.205.0` (moved from `0.204.0` by the owner on 2026-12-01;
scoped 2026-11-30). **RFC:** `rfcs/done/097-readable-for-everyone.md`, stage 1 (*Text size*).
**A finding, investigate first. No product change on `main`.**
Read: F244's row, review 253 §1, review 254, replies 213 and 213b.

**The defect:** on Linux, a *Text size* change occasionally doesn't take
effect. Settings shows the new size; the view stays at the old one. The
layout check now counts it: 0–2 per full run.

## 1. The contradiction

- **In the layout check,** re-applying the zoom (with the nudge) recovered
  **every** genuinely stuck case, in three full runs (reply 213b).
- **In the product,** your remedy in reply 213 (nudge, then set again)
  made no measurable difference: 4 in 120 with it, 5 in 120 without.

**Find which difference matters.** Candidates, not conclusions:
- **timing:** when the re-apply fires, and how long each waits;
- **what "applied" means:** the probe requires a width that holds (two
  equal reads); did reply 213's count use the same test? Reply 213 was
  measured before the hold existed;
- **the call path:** the probe and the product may reach
  `set_zoom_level` differently (thread, order with other updates);
- **the starting state:** a fresh launch at a seeded size, or a change in
  a running app.

**Measure with the narrowed harness from reply 212,** using the hold
from 213b as the definition of "applied". Report each candidate as ruled in
or out, with counts. **Stop once one difference is shown to matter,** with
the falsification (put it back, and the failures return).

**Work on a local branch** (`wip/f244-why`, or the existing
`wip/f244-remedy`). Nothing goes to `main`.

## 2. A CSS `zoom` prototype

On a local branch, apply *Text size* as CSS `zoom` on the root element
instead of `set_zoom_level`, and report:
- **the stuck rate,** with the same harness and the same hold;
- **the narrow layout:** today's zoom narrows the page in CSS pixels, so
  the `max-width: 719px` rules switch on at large sizes in a small window.
  **CSS `zoom` doesn't change what a media query sees.** Show what happens
  (for example at 125 % in an 800-pixel window), and what would replace the
  trigger if it's needed;
- **every other difference you find:** viewport units, measured sizes
  (`getBoundingClientRect`, `clientWidth`) and what the layout check reads,
  scrollbars, text rendering, the contrast gate;
- **Windows and macOS:** whether CSS `zoom` behaves the same in WebView2 and
  WKWebView (CI only, **at most two scratch pushes, go-ahead given**, one
  branch, deleted after). **One mechanism on every platform, or Linux
  only:** say what each would cost.
- **The full layout matrix** on the prototype, with its failure count.

## 3. Then, no code

**Report the options with their cost.** I decide which goes ahead:
- **a fix within today's mechanism** (from §1) is my call;
- **CSS `zoom`** changes RFC-097 stage 1, so I write the amendment for the
  owner first.

## Show

- §1: the table of candidates, counts, the falsification.
- §2: the table of differences, the stuck rate, the matrix's count, and the
  Windows and macOS results.
- **Test names unchanged on `main`** (nothing lands there).

## Gates

**`main`'s working tree stays clean.** `git log origin/main..main` before
any push. The GUI rules apply to every live run (`session.sh`, the private
bus, fixtures only). **After any real-UI run,** list the home folder's
config, cache, data and state folders (names and times only).

Reply in `.git-exclude/review-request/215-f244-why-and-css-zoom.md`.

## Round 2 (2026-12-03, review 265)

**Read review 265 first.** No remedy and no CSS `zoom`: **first measure
whether a user meets F244 at all.** Same branch, local only.

### 1. The counts §1 left out

For every batch already run with the probe's own nudge active, give:
- the build (product remedy on or off);
- the iterations, with `Verified`, `RecoveredByReapply` and `StillStuck`.

**Answer one question with them:** does the probe's re-apply recover every
stuck case? If not, say so. That settles §1.

### 2. Three arms, interleaved in one run

**Setup for every arm:**
- today's `main` mechanism (`set_zoom_level`, no product remedy);
- 800×560, Explorer, 100 % → 125 %;
- the probe passive: no nudge, and `GIVE_UP_AFTER_MS` 8 s;
- the hold as "applied".

**The three arms, 200 iterations each:**
- **A, a saved size at launch:** `settings.json` seeded at 125 %, a fresh
  launch, no change. Is the start-up zoom applied?
- **B, a change in a settled app:** a fresh launch at 100 %. Wait until the
  first stable layout plus 5 s, then change to 125 % **through the same
  call Settings makes.**
- **C, today's harness (the control):** the change right after launch, as
  in reply 212.

**Rotate A, B, C per iteration,** so machine load hits all three alike.

**For each stuck case, record** the time from the page's first layout to
the change. Report each arm's counts.

**If C shows no failures in the run, the run says nothing.** Run again
rather than report 0 against 0.

### 3. Then stop

**No remedy, and no new mechanism.** I decide from the counts:
- **A or B fails:** a real defect, and we know the path to fix;
- **A and B both 0 in 200, C not 0:** F244 is the probe's own early-change
  race, which its relaunch already handles.

### Also

- **Annotate `b2c01506`'s numbers on the branch** (a note in the commit
  message or a file): the nudge called `set_zoom_level`, so the 335, the
  stuck rate and the Windows result mix the two zooms.
- **Say whether the five Linux diagnostic launches** ran with the nudge
  disabled.

**GUI rules as before,** and the home folders listed after the run.

Reply in `.git-exclude/review-request/215c-f244-why-and-css-zoom.md`.

## Round 3 (2026-12-03, review 266)

**Read review 266 first.** Arm B stands. **Arm A's instrument was
satisfied without any zoom** (`0->100` "verified" 400 of 400). **Arm C was
cut off at 4 s,** not 8 s, so it mixes "late" with "never". Same branch,
local only.

### 1. One definition of "applied", for every arm

**Applied** means **the width equals the expected width,** held across two
reads 50 ms apart:
- the expected width is the window's inner width divided by the zoom,
  within one pixel (640 for 800 at 125 %);
- **not** "different from the width before".

**One reader per launch.** Replace `verify_passive`'s "changed" test and
`verify_zoom`'s for these runs. Never run both against the same launch.

### 2. Time until it lands

**For each launch, record:**
- the time from the zoom call to "applied";
- or **"not landed"** at **15 s**, with the last width read.

**Report each arm in buckets:** ≤ 1 s, ≤ 4 s, ≤ 8 s, ≤ 15 s, not landed.

### 3. Falsify the instrument first

**Before the run:** 10 launches of arm A with the start-up zoom call
removed. **All 10 must report "not landed"** at 15 s with width 800. If
any reports "applied", the instrument is still fooled; stop and report.

### 4. The run

**Every arm:** passive (no nudge), 800×560, Explorer.

**The arms, 200 each, rotated per iteration:**
- **A:** a saved 125 % at launch, no change;
- **B:** a fresh launch at 100 %, a fixed 5 s idle, then 125 %. Say the
  value used;
- **C:** today's scene: the change right after the 100 % measurement.

**Log the 1-minute load per launch,** as you did this round.

**Keep every launch's raw lines** (widths, times, the arm) in one file
until I've reviewed it.

### 5. Then stop

**No remedy.** I decide from the buckets:
- **"Not landed" in A or B:** F244 is a user-facing defect on that path;
- **A and B land, C is only late:** F244 narrows to a start-up lag the
  probe meets.

**GUI rules as before,** and the home folders listed after the run.

Reply in `.git-exclude/review-request/215d-f244-why-and-css-zoom.md`.

## Round 4 (2026-12-03, review 267)

**Read review 267 first.** The round-3 instrument stands (the expected
width, held, falsified). Arm C's raw logs show the change **always** landed
when the page was busy at that moment (0 of 82 lost), and was lost 17 of
118 times otherwise. **The question is now whether a user's path meets
it.** Same branch, local only.

**Small this time:** two arms, 30 launches each, interleaved, with stop
rules. **No 600-launch run.**

### A′: a real launch with a saved size

- `settings.json` seeded at 125 %, and **nothing else from the probe:** no
  window resize, no plan views, no measurements. The window opens at the
  size a real launch uses. Give it in the reply.
- **The only reader:** the round-3 check, with the expected width taken
  from the window's actual inner width.
- **Stop at the first "never"** (8 s): the defect is confirmed on the
  launch path. Otherwise, 0 in 30.

### B′: a change made the way a user makes it

- A fresh launch at 100 %, Settings open, then a fixed 5 s idle.
- **Then a real pointer click** on *Text size* → 125 %, on the session's
  own X11 display (`xdotool`, the private session only).
  - **Find the control's position once,** in a launch that isn't counted.
    The window size and layout are fixed, so it doesn't move. **No script
    call in the measured launch before the click.** That would make the
    page busy, which is the very thing being tested.
  - **Check after each click** that the setting changed (`settings.json`
    says 125). A missed click is reported as such, never as "never".
- **The reader starts after the click.**
- **Stop at the first "never":** confirmed on the user's path. Otherwise,
  0 in 30.

### Show

- **Each arm's count,** and each "never" launch's raw lines.
- **The falsification still holds:** one sabotaged launch, reported as
  "never".
- **The home folders** after the run (names and times). It was missing
  last round.

**No remedy.** I decide from the two counts.

Reply in `.git-exclude/review-request/215e-f244-why-and-css-zoom.md`.

## Round 5 (2026-12-04, review 268)

**Read review 268 first.** A′ ran at 1000 px, so the start-up resize and
the `719px` breakpoint are confounded. B′'s popup can't be clicked
reliably; **the keyboard path needs no popup.** Same instrument, same
branch, local only.

**Both arms at 800 px:** `session.sh --size 800x560`, and say the
settled `clientWidth`. No plan, no resize. 30 launches each, interleaved.
**Stop an arm at its first "never".**

### A″: a real launch with a saved size, at 800 px

A′ exactly, at 800 px: a seeded 125 %, expecting 640.

### B″: a change by keyboard

- A fresh launch at 100 %. Open Settings with the click that already
  works.
- **Focus *Text size*** (AT-SPI `grab_focus`, or a click on the closed
  control followed by `Escape`). **Check it has focus.**
- **Wait a fixed 5 s.** Nothing runs in the page meanwhile.
- **Check focus again,** then press the key that moves the value to the
  next option. Measure once, uncounted, which key that is (for example
  `Down`), and say which you used.
- **Check `settings.json` says 125.** A key that didn't change it is
  reported as a missed key, never as "never".
- **The reader starts after the key.**

**Keys are allowed here because the keyboard is the path under test** (the
GUI rules), on the session's own display only, with the focus check
before each key.

### Also

**`linux_harness.py`'s p12 note:** one line saying the popup's options
report the closed control's box under a real window manager too, not only
under Xvfb. In its own commit.

### Show

- Each arm's count, and the raw lines of any "never".
- The falsification still holds (one sabotaged launch).
- The home folders after the run.

**No remedy.** Reply in `.git-exclude/review-request/215f-f244-why-and-css-zoom.md`.

## Round 6 (2026-12-04, review 269)

**Read review 269 first.** A″ is accepted: a real launch with a saved size
landed 60 of 60. **One arm left:** B″, as round 5 wrote it. **Tabbing
from *Close* is out:** that's F251, a separate finding.

### B″, 30 launches, stop at the first "never"

- `session.sh --size 800x560`, no plan. A fresh launch at 100 %, Settings
  opened by the click that already works.
- **Focus *Text size*** in one of two ways. Measure each once, uncounted,
  and say which you used:
  - AT-SPI `grab_focus` on the select; or
  - a pointer click on the **closed** control, then `Escape` to close its
    popup. **Check that Settings is still open** afterwards.
- **The focus check:** search for the focused descendant
  (`find_descendant` with the focused state, F171's method), not the
  `scroll pane` at the top. Falsify it once: with focus on *Close*, the
  check must fail.
- **A fixed 5 s idle,** with nothing running in the page.
- **Check focus again,** then press the key that moves to the next option
  (`Down`, or whatever the uncounted launch showed).
- **`settings.json` must say 125.** If it doesn't, report a missed key,
  never "never".
- **The reader starts after the key.**

### Also

**`45881445`** (the p12 note) goes on `main` in its own commit, pushed
after `git log origin/main..main` shows only it.

### Show

- The count, and the raw lines of any "never".
- Which focus method was used, and its falsification.
- The home folders after the run.

Reply in `.git-exclude/review-request/215g-f244-why-and-css-zoom.md`.

## Round 6 accepted (2026-12-04, review 270)

**The investigation is complete.** A user's paths lost no zoom: 60 of 60
at launch with a saved size, and 30 of 30 for a change in Settings. Every
loss needs something only the probe does. **Closing F244 is the owner's
decision.** Until then, `wip/f244-why` stays local and nothing further is
needed here.

## Closed (2026-12-04, the owner)

**F244 is closed as not a defect users meet** (owner, 2026-12-04, review
270). A user's paths lost no zoom in 90 measured launches. The probe's own
losses are handled by its relaunch. **`wip/f244-why` and `wip/f244-remedy`
stay local until `0.205.0` ships, then are deleted.**

**Branches archived (2026-12-07, after `0.205.0` shipped):** `wip/f244-why` (`45881445`) and
`wip/f244-remedy` (`e4429780`) are deleted. Both are kept in the bundle
`.git-exclude/archive/f244-branches.bundle` (`git clone` or `git fetch` from it), for F212's
WebKitGTK 6 work.
