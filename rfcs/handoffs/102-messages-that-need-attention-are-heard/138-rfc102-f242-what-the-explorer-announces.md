# Handoff 138 — F242: measure what the Explorer does announce, and say so

**From:** architect. **Date:** 2026-12-05. **Release:** `0.205.0`.
**RFC:** `rfcs/done/102-messages-that-need-attention-are-heard.md` §3, and
`rfcs/done/080-explorer-tiered-directory-comparison.md` §6.
**Read first:** review 285, reply 225.

## Why

Reply 225 found that **every earlier Windows run measured a scene with
nothing to announce.** The fixture's files are resolved by the automatic
digest comparison, which announces nothing. `announce_tier_result` runs
only for:
- **a folder pair the user rests on** (tier 1, after `TIER1_DEBOUNCE`);
- **Verify** (tier 2: a folder, and a file).

**This round measures those two paths,** then corrects the guide.
Automatic file results stay unannounced: that's **F256**, a design
question that's mine, not this round's.

## 1. Linux, no push: the text changes on both paths

The launch and the reader from reply 225 (`handoff137-explorer-text-check.py`),
with its passive-region falsification kept.
- **Fixture:** a folder pair whose subfolders differ, so a rest starts a
  real walk. Build it, with a known result; say what it is.
- **Tier 1:** select the subfolder row **through AT-SPI** (the recorded
  recipe: Explorer rows are AT-SPI table rows), and rest. **No keys.**
  Read the Explorer's region before and after: `"<name>: <result>"`.
- **Tier 2:** activate *Verify* through AT-SPI (`do_action`). Read the
  region again.
- **3 launches.** If the text doesn't change on either path, stop and
  report the cause; don't fix it.

## 2. Windows, one push: is it heard?

Reply 225's job (the listener on the app's window, page focus placed and
confirmed, the `FocusChanged` control, the raw-view text reading).
- **The same two paths, 3 launches each.** Select the row with UI
  Automation's `SelectionItem.Select()` if WebView2 supports it on these
  rows; otherwise a pointer click. **Say which.**
- **Control:** a passive notice in the same job (`raise_passive_toast`),
  which must be 3 of 3 as in reply 225, or nothing else counts.

**Go-ahead:** at most **two** scratch pushes (the second only for a
failure unrelated to the app). One branch, deleted after.

## 3. The guide: one commit on `main`, after my review

`docs/src/users/accessibility.md` and `known-limitations.md` today say the
Explorer's status "was not announced on Windows … the reason isn't known
yet". **Replace that with what's measured:**
- **what the Explorer announces:** a folder's result when you rest on it,
  and *Verify*'s result. On Windows, as measured; on Linux, not spoken
  (F226), like the other passive notices;
- **what it doesn't:** a file's result found automatically as the list
  loads, on any platform. **Read it from the row's icon,** whose name a
  screen reader speaks.

**Show the wording in the reply,** in plain words, before committing. The
Japanese guide pages, if any carry the sentence, change with it.

## Show

- **Step 1:** a table per path: launch, text before, text after.
- **Step 2:** a table per path: run, text in UIA, `LiveRegionChanged`,
  control valid; then the control's row.
- **The home-folder listing** after the real-UI runs.

## Gates

The standard set for the guide commit, with `mdbook build`,
`pages-link-check` and `cargo xtask i18n` (the American spelling scan
covers the guide). **The register is mine.** `git log origin/main..main`
before every push.

Reply in `.git-exclude/review-request/226-what-the-explorer-announces.md`.

## Round 2 (2026-12-05, review 286)

**Read review 286 first.** Linux (§1) is accepted. The Windows control
failed because the probe attached its listener after the notice was
raised; polling isn't the cause.

1. **Fix the probe:**
   - the control's notice comes **at least 3 s after** the listener and
     page focus are in place (reply 225 used 5000 ms);
   - **the listener's liveness is measured** (`focus_changed_count`, as
     in reply 216), never a literal;
   - **the control runs first;** if it isn't 3 of 3, the job stops there.
2. **Tier 2:** check that the Windows fixture holds the 64 MiB pair at
   `MetadataMatch`, and that the wait covers its digest. Poll with a
   timeout, and report the time it took.
3. **One push, go-ahead renewed:** at most **two** (the second only for a
   failure unrelated to the app). One branch, deleted after.
4. **Keep the scripts:** the probe and the workflow file go in
   `.git-exclude/gui/drivers/windows/`.
5. **One AT-SPI dump** of one Explorer row on Linux: its role and name,
   and each child's role and name. Report only; no fix.
6. **The guide commit** follows the measurement, with review 286 §3's
   second paragraph. Show the final wording in the reply; **commit after
   my review.**

Reply in `.git-exclude/review-request/226b-what-the-explorer-announces.md`.

## Round 3 (2026-12-05, review 287)

**Read review 287 first.** The probe never pumps COM messages; handoff
121's probe, which measured 3 of 3, pumps throughout.

1. **Take handoff 121's event handling as it is:** the handler, the
   registration, and `comtypes.client.PumpEvents` for every wait while
   listening. Keep round 2's margin, liveness and control-first rules.
2. **The control must be 3 of 3;** otherwise stop and report.
3. **Then tier 1 and tier 2,** 3 launches each, as round 1 asked.
4. **One extra reading:** the UI Automation name of the `sub` row (F257).
   Report only.
5. **Move handoff 121's and 128's probes** into
   `.git-exclude/gui/drivers/windows/`.
6. **Go-ahead renewed:** at most **two** pushes (the second only for a
   failure unrelated to the app). One branch, deleted after.
7. **The guide:** review 286 §3's second paragraph, and the Windows clause
   from this measurement: "measured, three runs out of three", or "not
   announced" for a path that fails with a valid control, or "not yet
   measured" if the control fails again. Show the wording; **commit after
   my review.**

Reply in `.git-exclude/review-request/226c-what-the-explorer-announces.md`.

## Round 4 (2026-12-05, review 288)

**Read review 288 first.** No third theory. One push that separates the
probe, the app and the runner.

1. **The guide, now:** the Explorer's paragraph with "On Windows, not yet
   measured.", and review 286 §3's second paragraph, in
   `accessibility.md` and `known-limitations.md`. Gates as before.
   **Commit on local `main`; I push it.** Show the changed lines.
2. **One push:** handoff 121's probe
   (`.git-exclude/gui/drivers/windows/windows_regions_probe.py`),
   **unchanged**, in `search` and `ignore-list` modes, 3 launches each,
   against **two builds: `main` and the `0.204.0` tag.** Log the WebView2
   runtime version in every run.
3. **Go-ahead:** at most **two** pushes (the second only for a failure
   unrelated to the app). One branch, deleted after. Keep the workflow
   file with the drivers.
4. **No fixes.** Report the table; I decide.

Reply in `.git-exclude/review-request/226d-what-the-explorer-announces.md`.

## Round 5 (2026-12-05, review 289)

**Read review 289 first.** Handoff 121's probe, unchanged, was 3 of 3 on
`main` and on `0.204.0`. The app and the runner are fine; the new probe
was at fault.

1. **The guide:** amend `5292b3df` with review 289 §2's wording, in both
   pages. Same gates. **I push it after checking.**
2. **Measure the Explorer with the working probe:** a copy of handoff
   121's probe, **only its scene changed** (round 1's fixture; rest on
   `sub`; *Verify* on `bigfile.bin`). Show the diff against the original.
   - **Control in the same job:** `search` mode, 3 of 3.
   - **Criterion:** handoff 121's (at least one `LiveRegionChanged` after
     the action, only the Explorer's region changing), plus the text in
     UI Automation, re-queried.
   - **The UI Automation name of the `sub` row** (F257). Report only.
   - **3 launches per path.** At most **two** pushes; one branch, deleted
     after; scripts kept.
3. **No fixes.** If a path is heard 3 of 3, the guide's sentence becomes
   "On Windows they're spoken (measured …)" in a follow-up commit; if
   not, I decide.

Reply in `.git-exclude/review-request/226e-what-the-explorer-announces.md`.

## Round 6 (2026-12-05, review 290)

**Read review 290 first.** Both paths came back 3 of 3; the guide
(`771d1b10`) is pushed. One gap: the probe counts events from the
listener's attachment, not from the action.

1. **Record `events_before_action`,** and report the action's events as
   the difference.
2. **A null scene, `explorer-idle`:** the same fixture, launch and waits,
   with no action. It must record no events, 3 of 3.
3. **Same push:** `explorer-tier1`, `explorer-tier2` and the `search`
   control, 3 launches each. **Show the diff** of the probe changes.
4. **At most two pushes;** one branch, deleted after; scripts kept.
5. **If tier 1 and tier 2 have at least one event after the action, 3 of
   3, and the null scene none:** commit review 290 §2's sentence in both
   pages, on local `main`, gates as before. **I push it.** Otherwise stop
   and report.

Reply in `.git-exclude/review-request/226f-what-the-explorer-announces.md`.

## Closed (2026-12-05, review 291)

**F242 is done.** On Windows, resting on a folder and *Verify* are each
announced 3 of 3 after the action, with a silent null scene and the
search control holding (run `47527527655`). The guide says so
(`771d1b10`, `1a62f39b`). **Left open, not scheduled:** F256 (a file's
automatic result isn't announced) and F257 (a row has no accessible name).
The instrument is kept in `.git-exclude/gui/drivers/windows/`.
