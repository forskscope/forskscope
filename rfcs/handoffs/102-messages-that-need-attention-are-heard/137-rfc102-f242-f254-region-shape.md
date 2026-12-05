# Handoff 137 — F242 and F254: does the hidden region's shape decide what Windows hears?

**From:** architect. **Date:** 2026-12-05. **Release:** `0.205.0`; this
blocks its cut, with F252. **RFC:** `rfcs/done/102-messages-that-need-attention-are-heard.md`,
§3 (one permanent, visually hidden, cleared-then-set region).
**Read first:** review 283, reply 216, handoff 128, reply 204d.

## Why

- **F254 (`906c6246`) moved the passive notice region to `.sr-only`,**
  outside any dialog. The Explorer's region has that shape, and it was
  announced 0 of 3 on Windows; its text never even reached UI Automation
  (reply 216).
- **The guide says passive notices are spoken on Windows,** measured 3
  of 3 on the old markup: an unclipped span, `visually-hidden` being a
  class defined nowhere.
- **The ignore list's region is `.sr-only` too,** inside a dialog, and
  passes. So the shape may not matter. **Nobody knows yet.**

**Two questions, cheapest first.**

## 1. Linux, no push: does the Explorer's text change at all?

Handoff 128's step 1, still open. WebKitGTK sends no live-region event
(F226), but AT-SPI exposes the node's text.
- **Launch the way F251's driver did** (`handoff135-dialog-focus-check.py`):
  private bus, isolated XDG, fixed size, one instance. **Not** through
  `session.sh`'s `GTK_A11Y=none`.
- **Fixture:** handoff 128's two-file pair (`same.txt`, `changed.txt`).
- **Read the Explorer's `status` region's text** before the tier-1 scan
  ends and after both verdict icons show. 3 launches. **No keys.**
- **Falsify the reading:** the same read finds the passive region's text
  after a passive notice (layout-probe's `raise_passive_toast`).

**If the Explorer's text never changes:** stop, find why in
`explorer.rs`, and report. Don't fix it in this round; I decide the fix.

## 2. Windows, one push: the passive region before and after F254

207b's job, unchanged otherwise: the listener on the app's window, focus
inside the page and confirmed, the `FocusChanged` control, 3 launches per
build.
- **Build A:** `main` as it is (`.sr-only`).
- **Build B:** `main` with `906c6246` reverted, the shape the guide's
  claim was measured on. **The control:** if B isn't 3 of 3, the job is
  wrong, and nothing else counts.
- **For each run:** `LiveRegionChanged` yes or no, and whether the
  region's text is in the UIA tree (the raw-view walker from reply 216).
- **If step 1 found the Explorer's text changing,** add **build C** in the
  same push: the Explorer's region as an ordinary span, without
  `.sr-only`, as the passive region had before F254. Its text must still
  be invisible on screen; say how, and show a screenshot.

**Go-ahead:** at most **two** scratch pushes in total (the second only if
the first's job fails for a reason unrelated to the app). One branch,
deleted after.

## Then (my decision, not this round's)

| A (`.sr-only`) | Meaning |
|---|---|
| 3 of 3 | F254 stands; the guide stays true. The Explorer's failure isn't the class. |
| 0 of 3, B 3 of 3 | `.sr-only` outside a dialog hides the region from WebView2. F254 changes its technique before `0.205.0`, and the Explorer may follow (C says). |

## Show

One table per build: the run, the text in UIA (yes or no),
`LiveRegionChanged`, the control valid. Step 1: the Explorer's text before
and after, for each launch, and the falsification line.

**After any real-UI run:** the listing of `~/.config ~/.cache
~/.local/share ~/.local/state` (names and times only).

## Gates

The standard set, for anything committed. **Nothing lands on `main` this
round.** **The register is mine.**

Reply in `.git-exclude/review-request/225-region-shape.md`.

## Closed (2026-12-05, review 285)

**F254 stands:** `.sr-only` and the old markup are 3 of 3 each on Windows,
with the text in UI Automation. **F242's cause is found:** the measured
scene announced nothing, since automatic file results never call
`announce_tier_result`. **Continues in handoff 138;** automatic results
are F256.
