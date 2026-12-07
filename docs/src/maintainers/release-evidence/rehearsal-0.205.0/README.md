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

## Corrected, then fixed — a harness rewrite, not a plan contradiction

**P10, all three platforms.** The round-1 record above (superseded by this
section) read this as `matrix-plan.md` disagreeing with itself about
current behavior. Review 300 corrected the diagnosis: `matrix-plan.md`'s
P10 *paragraph* was simply stale prose, left over from before RFC-085
restored real `.xlsx` comparison — not a genuine conflict with RFC-078's
own P10 *definition*, which was already current. The architect fixed the
paragraph directly (`b2524b01`): "no row, case or executor changes," so the
freeze held throughout. That correction is what the harness rewrite below
answers, not a proposal this needed from the architect/owner first.

P10 is now rewritten on all three platforms against `matrix-plan.md`'s
three current bullets: a binary pair (`.bin`, not `.xlsx` — classification
is extension-based, so a garbage-content `.xlsx` file never reaches
`FileKind::Binary` at all) with binary comparison off (the fail-closed
guidance message) and on (read-only hex preview, seeded into
`settings.json` rather than driven through Settings' own Advanced checkbox
— the same native-widget limitation P12's own docstring documents), and a
real `.xlsx` pair (`forskscope-compare`'s own `basic/` fixture, `old.xlsx`
A1 "hello" → `new.xlsx` A1 "world") for the structural compare itself.
Confirmed working, both normal and `--break`, in a local AT-SPI session on
Linux; the Windows and macOS versions are written the same way but
untested on this machine (no pywinauto/AppleScript here) — pending a CI
dispatch once pushed.

## Confirmed, then fixed (round 2)

- **Linux `p06`**: the suspicion above — `navigate_pane_to`'s
  `root.get_child_at_index(2)` broken by RFC-104's tab-bar layout change —
  is confirmed live now, not just plausible: a dedicated local AT-SPI
  session (`.git-exclude/gui/drivers/b2r2-p06-explorer-tab-probe.sh`)
  showed `do_action(0)` on the role `"page tab"`/name `"Explorer"` element
  does switch the view correctly. Rewritten to find the tab by role+name
  instead of position; the now-dead `real_click_at`/`find_app_root` (built
  for the old role-less div) are removed.
- **Linux `p07`**: not the race it looked like. The "Edit path" (`✎`)
  button `navigate_pane_to` polled for doesn't exist any more at all — F185
  moved Home folder/Open folder/Edit path into the pane's "More" menu,
  which only renders its `role="menuitem"` children once opened. Rewritten
  to open each pane's own "More" menu (scoped by its "Left pane"/"Right
  pane" group label) and choose "Edit path" from there. Confirmed live up
  through that point; the final type-path-and-Enter step could not be
  confirmed on this machine (`xdotool mousemove --sync` hangs under a
  nested niri/XWayland session, unlike CI's plain Xvfb) — pending a CI
  dispatch, not a fabricated local pass count.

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
