# Rehearsal — 0.205.0

**This is a REHEARSAL, not a Gate D input.** RFC-078 B4 stage B (handoff
146, unit B2): "One rehearsal runs against the latest published release...
Its results don't count toward Gate D." `0.205.0` was the latest published
tag when this ran (2026-12-07); it was never built for this purpose, only
downloaded and digest-verified like any other M5-A run.

**Dispatched:** `m5-evidence-linux.yml`/`m5-evidence-windows.yml`/
`m5-evidence-macos.yml`, `tag=0.205.0`, every P01-P12 case (or platform
equivalent) once normal + once `--break`, plus a small number of retries
for suspected infrastructure flakiness. 80 dispatches total. Raw per-run
log excerpts and the full run-by-run table live at
`.git-exclude/review-request/235b-evidence/` (untracked, local to this
rehearsal) — this file is the durable record.

## Headline: F70 could not be re-measured this rehearsal

Windows `p07` (both modes) never reached the Explorer-row check at all —
it crashed first in a harness helper on a stale fixture path (see below).
**F70's status is UNDETERMINED by this rehearsal**, not reproduced and not
refuted. The harness bug is fixed now (locally; not yet on `origin/main`,
so not yet re-dispatched to confirm). A follow-up dispatch of Windows
`p07`/`p08` once the fix lands is what actually answers the F70 question
against `0.205.0`-or-later.

## Harness-stale findings — fixed (unverified against CI; not yet pushed)

Confirmed against current Rust source and git history, not inferred from
the failure alone. Fixed in commit `f82c8d81`, on top of B2's own
`webview2_missing`/`f46_gatekeeper` additions (`d7458736`). Neither commit
is on `origin/main` yet, so none of these fixes have been re-run against a
real dispatch — that re-run is the natural first thing to do once they're
pushed.

1. **Wrong crate name in a fixture path.** `crates/forskscope-core/src/tests/fixtures/persistence/`
   should be `crates/forskscope-desktop/src/tests/fixtures/persistence/` —
   the fixtures moved, the harnesses' own path constants didn't. 9
   occurrences across all three harnesses. Blocked: Linux `p08`(normal)/
   `p12`(normal+break), Windows `p07`(both modes)/`p08`(normal), macOS
   `p08_fs`(normal+break).
2. **RFC-097 stage 3 moved *Redo* out of the "Advanced"/"More ▼"
   disclosure** (`toolbar.rs`) — it's always visible beside Undo now. All
   three harnesses still opened "Advanced" first and looked for Redo
   there. Blocked: Linux/Windows/macOS `p04` (both modes).
3. **RFC-097 stage 1 inserted a "Text size" field at the front of the
   Settings dialog** (`settings/modal.rs`), shifting every later control's
   ordinal position by one (Theme: 0→1, Language: 3→4 on Windows;
   Theme-popup: #1→#2, Language-popup: #4→#5 on macOS — both harnesses
   locate these controls ordinally, by design, since none carries an
   accessible name). Blocked: Windows `p12` (both modes), macOS `p12`
   (both modes).
4. **Windows `p05 --break` crashed inside pywinauto itself** —
   `collect_texts()`'s `win.descendants()` call raised `KeyError: None` in
   pywinauto's own `control_type_to_cls` lookup for some element in the
   file-conflict modal's tree whose `control_type` pywinauto doesn't
   recognize. Not the targeted assertion failing — the harness crashing
   before it could. `collect_texts()` now guards that call the same way it
   already guarded each per-node `window_text()` read.

## Reported, not fixed — the frozen plan's own words, not a harness bug

**P10, all three platforms.** `matrix-plan.md`'s own P10 description says
"this case verifies... that binary/XLSX content is not parsed." But
`matrix-plan.md`'s own §"Listed briefly, by page" elsewhere (and
`claims-inventory.md`) says XLSX structural comparison is real, restored
(RFC-085, already shipped — confirmed in `ROADMAP.md`), and covered by
`forskscope-compare`'s own unit tests. The two frozen documents disagree
with each other about current behavior. P10's normal-mode check (waiting
for the old "Spreadsheet comparison is temporarily disabled for security."
message) fails identically and for the same reason on Linux, Windows and
macOS — the message no longer appears, because the product no longer
disables the comparison. **This is a case that is impossible to satisfy as
written, not a harness bug** — the harness is doing exactly what
`matrix-plan.md` says, correctly, against behavior `matrix-plan.md` itself
says elsewhere no longer exists. Left unchanged, per "a needed change
comes to me as a proposal": this needs the architect/owner to correct
which claim P10 actually tests, not a quiet harness rewrite. (P10's
`--break` mode is a different, unaffected assertion and passed cleanly on
all three platforms — only the normal-mode claim is stale.)

## Flagged, not confirmed, not fixed

- **Linux `p06`** (both modes): "clicking the Explorer tab did not return
  to the Explorer view." `navigate_pane_to`'s `root.get_child_at_index(2)`
  is a plausible casualty of RFC-104's tab-bar layout change (`3a2c52a3`),
  but the actual current AT-SPI child order was not verified empirically
  against a live run — this is a suspicion, not a confirmed root cause,
  and was not fixed on that basis.
- **Linux `p07`** (both modes, once past the fixture-path fix): the
  pre-existing, already-documented `explorer_ready` race
  (`linux_harness.py`, citing CI run `31936719013`) — the Explorer-ready
  placeholder appears before the "Edit path" buttons are reliably
  queryable. Recurred this rehearsal. Not new, not caused by anything in
  this slice; the existing partial mitigation is insufficient, not
  rewritten here.

## Unresolved — GitHub-side infrastructure only

**macOS `p04`(normal) and `p05`(break)** each failed twice (original +
one retry) on GitHub's own "job was not acquired... capacity constraints"
annotation for macOS arm64 runners — confirmed via `gh run view`'s own
annotation text, not a harness or product failure. Every other
infra-stalled run this rehearsal (macOS `p02`-break, `p08_reset`-break,
`p10`-break, and the first `p04`-normal attempt) cleared on one retry.
These two are simply pending a runner being available; not spent further
retry budget against them here.

## Everything else: clean

All other dispatched **normal** runs passed. All other dispatched
**`--break`** runs failed exactly at the assertion they target — genuine,
non-vacuous falsifiability demonstrations, confirming none of P01-P12's
existing checks (bar the ones listed above) are vacuously green against
`0.205.0`.

Full run IDs, conclusions and evidence-line excerpts:
`.git-exclude/review-request/235b-evidence/SUMMARY.md`.
