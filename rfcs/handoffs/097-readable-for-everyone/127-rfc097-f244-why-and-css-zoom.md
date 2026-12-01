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
