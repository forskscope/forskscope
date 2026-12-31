# Handoff 146: B4 stage B, the harnesses and a rehearsal

**RFC:** 078, "Restarting B4 for v1", R4 stage B.
**Added 2026-12-07.** **Scoped by:** the architect.
**The plan is frozen** (owner and architect, 2026-12-07):
- `docs/src/maintainers/release-evidence/matrix-plan.md`;
- `claims-inventory.md` beside it.

**Build exactly what they say.** A case that turns out to be impossible as written comes back
to me. It is never adapted quietly, because changing the frozen plan needs the owner too.

**Runs in parallel with `0.206.0`.** **`0.206.0`'s handoffs come first** when the two compete
for your time: 141 (F257), then 145 part 3.

## What stage B is (R4)

1. **The harnesses take the tag as an input** and match today's interface.
2. **Every case is falsified** (`--break`).
3. **One rehearsal runs against the latest published release.** It is `0.205.0` today; use
   whichever is latest when you run it. **Its results don't count toward Gate D.**
4. **Defects the rehearsal finds become F-numbers,** registered by me and fixed in normal
   releases. **The harness never works around a product defect.**

## Units, each with its own reply

Send them in this order. Each unit's workflow changes reach `main` only through my review and
push, and **a dispatch can only run what's on `main`.**

### B1: take the tag (no new cases)

Follow `matrix-plan.md` §6:
- **The three `m5-evidence-*.yml` workflows:**
  - a `tag` input;
  - the asset name derived from it;
  - **verification against the release's own `SHA256SUMS`,** never a literal hash.
- **The `app_version: "0.167.0"` fixture constants:** confirm that nothing asserts against
  them. Quote the search. Parameterize only if something does.
- **The stale header comment** in `m5-evidence-linux.yml`.
- **Every existing case P01–P12 gets a `--break` that makes it fail.** Quote each failure, or
  name the cases that already have one.

**Reply:** `235-b4-stage-b1.md`.

### B2: the rehearsal of P01–P12 on CI

After I push B1, dispatch each `m5-evidence-*.yml` for the latest release, each case once.
**My go-ahead is given here, within these limits:**
- these three workflows, on `main`;
- the latest release's tag;
- **at most two runs per case and platform,** so one retry.

Anything beyond that needs a new go-ahead.

**For each result,** record whether it:
- **passes;** or
- **fails because the harness is stale** (an interface it doesn't know yet): fix the harness
  and say how; or
- **fails because of the product:** a defect for me to register. Quote the evidence.

**In this unit:**
- **F70 is measured again** (R2): does the Explorer list rows on Windows CI now? If not, the
  Windows functional cases can't run there. **Stop and report it; I take it to the owner.**
- **The missing-WebView2 case** (R2): the method (for example
  `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` set to an empty folder, F109's precedent), its
  `--break`, and what's observed: the message, the stderr line, exit code 3.
- **macOS, F46 "verified as documented"** (R2):
  - quarantine the downloaded app;
  - `spctl` refuses it;
  - the guide's `xattr -d` step lets it launch.

**Reply:** `235b-b4-stage-b2.md`. The records go under `release-evidence/rehearsal-<tag>/`,
**clearly marked as a rehearsal.**

### B3: the new cases, P13–P15

**Write them as `claims-inventory.md` states them:**
- **P13:** the five steps, including the Windows console and the library-less container.
- **P14:** the capture in the three modes, and the network capture. **Name the method per
  platform before you build it.**
- **P15:** names, focus, the spoken notices, forced colors, the System theme (through a
  stand-in settings service, review 298), text size, reduced motion and F251.
  - **F257 and F256/F259 are measured against `0.206.0`'s behavior.** Their steps are
    written now, and they will fail on `0.205.0`. That's expected: mark them "pending
    `0.206.0`". **Don't weaken them.**

**Each step gets a `--break`.** The rehearsal for B3 runs on CI under B2's limits; the Linux
Wayland part runs in your isolated session.

**Reply:** `235c-b4-stage-b3.md`.

### B4: the `linux-flatpak` row

- **It needs a Flatpak build of a release.** Before the Flathub listing exists, that means a
  local build from **the owner's manifest** (`.git-exclude/tasks/owner/flathub-draft/`).
  - **Don't edit the manifest or generate its `cargo-sources.json`.** Flathub's policy makes
    those the owner's.
  - **If the owner's `cargo-sources.json` isn't there yet, this unit waits.** Say so and move
    on.
- **Install into a separate Flatpak installation,** never the owner's own (R2):
  `FLATPAK_USER_DIR` pointed at a scratch folder, or a custom installation.
- **The cases are the plan's for this row:**
  - P01, P08, P09 (file forwarding, and "no backup"), P13, P14 and P15 at Required;
  - the rest at Spot-check.

**Reply:** `235d-b4-stage-b4.md`.

## Rules throughout

**The GUI rules apply in full to every manual run:**
- an evidence plan first;
- isolated XDG directories and fixture folders, never real files;
- keys only where the keyboard is tested, with a focus check before each key;
- assert, then abort; a repeat limit;
- afterwards, list the home config folders (names and times only).

**Also:**
- **No product code changes in this handoff.** A product defect is a finding.
- **Don't change `matrix-plan.md` or `claims-inventory.md`.** They are frozen. A needed
  change comes to me as a proposal.
- **Every log ends with its exit status.** Each harness change keeps the existing harness
  tests green.
- **Commit on local `main`; I check it and push it.**

## B1 accepted (2026-12-07, review 299)

**Pushed** as `97def9aa`, with a header fix (`8e79312e`).

**B2's go-ahead now also covers one `break_case` run per case and platform.** It must fail at
the assertion it targets. A break that passes, or fails elsewhere, is a harness defect.
- **The limit:** at most three dispatches in flight at once.
- **Polling:** every 90 s or more.

**B2 may start.**

## B2 round 2 (2026-12-07, after reply 235b and review 300)

**Pushed:**
- the harness-stale fixes (`3e68b084`);
- the P10 paragraph in `matrix-plan.md`, corrected to RFC-078's own P10 (`b2524b01`).

**Held:** the two new cases, and the rehearsal record.

1. **A `--break` run must fail.** Both new cases return 0 ("OK(break)") in break mode, which
   inverts every other case's convention: a break makes the run fail, at the assertion it
   targets.
2. **`webview2_missing`:**
   - check **the documented message text** and **the stderr line**, not only that some text
     exists (R2: the message, the stderr line, exit code 3);
   - `--break` removes the empty-folder variable, so the exit-3 assertion fails.
3. **`f46_gatekeeper`: measure before you assert.** `spctl --assess` judges the signature,
   not the quarantine flag, so it may refuse this unsigned app in both states. Launching the
   binary directly may also bypass Gatekeeper.
   - **First, one exploration run** (within the budget). Record:
     - `spctl --status`;
     - `spctl --assess` with and without quarantine;
     - **`open` (LaunchServices)** with and without quarantine: does the process start
       (`pgrep`)?
     - the `com.apple.syspolicy` log lines.
   - **Then shape the case:** the quarantined app is refused through the same launch path the
     guide's user takes, and it starts after `xattr -d`.
4. **P10 is a harness fix, not a plan conflict.** RFC-078's P10 already says `.xlsx` compares
   (RFC-085). Only the plan's paragraph was stale, and that is corrected.
   - Rewrite P10 to the three bullets in `matrix-plan.md`'s P10 paragraph, with **real
     workbooks:** the `basic/` fixture pair from `forskscope-compare`.
   - Its `--break` still fails at its own assertion.
5. **Linux `p06`:** find the Explorer tab by its role and name (AT-SPI `page tab`, "Explorer"),
   never by position. Confirm it live in your session first.
6. **Linux `p07`'s race:** a flaky case is not evidence.
   - Wait on a state (the scan finished, the rows present), not on a time.
   - Run it five times locally, and say how many pass.
7. **Settings controls located by position (Windows and macOS `p12`).** The harness comment
   says the combo boxes have no accessible names.
   - **Check that today,** through UI Automation and the macOS accessibility API.
   - **If they have names, locate them by name.**
   - **If they don't, that's a product defect** against `accessibility.md:69`. Report it for
     me to register, and keep the positions meanwhile.
8. **Then re-dispatch:**
   - every case blocked by the fixed bugs;
   - F70 (Windows `p07`). **If the Explorer lists no rows, stop and report;**
   - P10 on three platforms;
   - the two new cases, with their breaks;
   - the two macOS runs that hit runner capacity.

   B2's budget, refreshed for these.

**The rehearsal record** (`rehearsal-0.205.0/README.md`) follows the final results. Its P10
section says "a harness fix", not "the plan contradicts itself".

**Reply:** `235c-b4-stage-b2-round-2.md`. **B3 becomes `235d`, and B4 becomes `235e`.**

## B2 round 3 (2026-12-08, after reply 235c and review 301)

**Pushed:** both new cases, the rehearsal record, and all of round 2, with three corrections
of mine on top (`fix: … three harness corrections from review 301`):
- **`webview2_missing` read only the message box's title.** `window_text()` is "ForskScope",
  which is truthy, so `or` never reached the message, and a correct run would fail. It now
  joins every text.
- **`recon_gatekeeper` would have killed itself.** The harness's own command line holds the
  binary path, so `pkill -f forskscope` matched it, and `pgrep -f` always saw "running". Now
  `-x`. And `open -W` waits for the app to quit, so a launch that works would time out. `-W`
  is gone.
- **P10's workbook sub-test checks both sides,** "hello" and "world", so it shows a change,
  not one cell.

**F261 is registered** (item 7, thank you): nine drop-downs, handoff 147, `0.206.0`. Keep the
positions in `p12` until it lands. Then `p12` finds them by name, in the round after.

1. **Dispatch, in this order** (B2's budget, at most 3 in flight, poll at 90 s or more):
   - `recon_gatekeeper` once. Quote its probe lines in your reply.
   - Linux `p06`, `p07`, `p10`; Windows `p07` (F70), `p10`, `webview2_missing`; macOS `p10`.
     Each normal, then `--break` where the case has one.
   - The two macOS runs that hit runner capacity.
   - **F70: if the Explorer lists no rows on Windows, stop and report.**
2. **Don't dispatch `f46_gatekeeper`** until it's rebuilt on what `recon_gatekeeper` shows.
   Its `--break` is still the inverted one. Rebuild it after the probe, through the launch
   path the guide's user takes: refused while quarantined, starts after `xattr -d`.
   `--break` leaves the quarantine off, so the refusal assertion fails. I review and push
   it; it's dispatched in the round after.
3. **Linux `p07`:** CI's runs are the count now, since your nested session can't type. Two
   normal passes and one failing `--break` are enough. If a normal run fails, it isn't
   evidence; find out why before running it again.
4. **The rehearsal record** follows these results.

**Reply:** `235f-b4-stage-b2-round-3.md`. B3 stays `235d`, and B4 stays `235e`.

## B2 round 4 (2026-12-08, after reply 235f and review 302)

**Pushed:** the round-3 harness fixes, plus one of mine. Linux `p06` now sends `Delete` only
once pair A's tab reports FOCUSED; if it never does, the case fails and sends nothing. A key
always goes to a control we have checked, never to whatever holds focus.

**F70 is still unanswered.** Windows `p07` stopped at the Edit path step, before the row check.

**F262 is registered** from your probe. `spctl` says the 0.205.0 bundle's signature is
incomplete ("code has no resources but signature indicates they must be present"), whether or
not it's quarantined. `build-dmg.sh` signs nothing, so only the linker's signature of the
binary exists. And Apple removed the right-click → Open override in macOS 15, which our guide
still offers first. **What a user actually sees is the open question.** This round measures
it.

1. **`recon_gatekeeper`, extended, one run.** For each state, record `spctl --assess`,
   `codesign --verify --deep --strict -v`, the `open` result and `pgrep -x`. Then wait 5 s
   and capture **what is on screen**: `screencapture -x` to a file, and every static text of
   every window of `CoreServicesUIAgent` (System Events). Close that dialog
   (`pkill -x CoreServicesUIAgent`) before the next state.
   - **State A:** the app as shipped, no quarantine.
   - **State B:** as shipped, quarantined.
   - **State C:** a copy re-signed ad hoc as a whole bundle (`codesign --force --deep
     --sign -`), quarantined.
   - Also print `sw_vers`.
   - Upload the screenshots as a workflow artifact, and quote every dialog text in the reply.
   - It's a probe, so it returns 0, and a step that fails is printed, never fatal.
2. **Don't rebuild `f46_gatekeeper` yet.** What it asserts depends on what macOS shows, and
   possibly on a packaging change (F262). That's my decision after this run.
3. **Re-dispatch:** Linux `p06` (normal and `--break`); Linux `p07` (two normal, one
   `--break`); Windows `p07` (normal and `--break`); macOS `p05 --break` (capacity). **F70's
   stop rule stands.**
4. **Windows `p07`'s *More* buttons are found in document order.** That's acceptable, because
   it isn't screen position. If the UI Automation tree exposes the pane groups' names
   ("Left pane …"), scope by those instead, as on Linux.

**Reply:** `235g-b4-stage-b2-round-4.md`. B3 stays `235d`, and B4 stays `235e`.

## B2 round 5 (2026-12-08, after reply 235g and review 304)

**Pushed:** the three-state probe and the Windows pane scoping (`8dd6e83f`), with one comment
of mine corrected (it called the hang a Gatekeeper prompt before anyone had seen one).

1. **Dispatch `recon_gatekeeper` once.** Quote every dialog text and every `codesign` and
   `spctl` line, name the screenshots in the artifact, and say what each shows. Don't
   interpret them beyond what they show; F262's decision is mine.
2. **Windows `p07`: rows that are missing, or rows that have no name?** Your stop and report
   were right. But the log doesn't yet show that the Explorer lists nothing:
   - after the path edit, the right pane's group is named "Right pane — browse", so it
     navigated;
   - after *Home*, the tree held 86 text nodes, against about 54 for an empty view;
   - **F257:** a row's UI Automation name is empty on Windows (reply 226e), and the file name
     isn't exposed in its subtree. A search for "left_root" can't find a row like that, even
     when it's there.

   **Measure it, in one normal run:** after the navigation, inside each pane's group, count
   the elements whose control type is a row (Dioxus `role="row"`; print the control type you
   find) and print each one's descendants (control type and name, such as *Expand folder* or
   *Different*). The fixture's `browse` holds two folders.
   - **Two rows per pane, nameless:** F70 is F257, seen from the harness. `p07` on Windows
     then waits for handoff 141's fix, and finds rows by name after it. Say so, and stop.
   - **No rows:** F70 is real. Stop and report; that's a product question for me.

   Put the measurement in the harness as a diagnostic printed on failure, so every future
   failure says which of the two it is.
3. **Linux `p06` hasn't passed a normal run.** "An already-documented flake" is still a
   flaky case, and a flaky case isn't evidence. Read that code's comment and the two earlier
   runs, then find what the second *Reload* click waits on and wait on that state, not a
   time. Then two normal passes and one failing `--break`.
4. **One small cleanup:** in state C, `xattr -w … check=True` can raise and end the probe.
   Print and continue, like every other step there.
5. **`p12` finds the Settings drop-downs by name now.** F261 is on `main` (handoff 147): each
   has the name its label shows. Replace the positions in the Windows and macOS `p12`, and
   remove the comment that says they have no names. This also tests F261 on those two
   platforms; `p12` won't run against a tag until `0.206.0`, so for now run it against a
   build from `main` if the workflow allows that, or say it waits for the tag.

**Reply:** `235h-b4-stage-b2-round-5.md`. B3 stays `235d`, and B4 stays `235e`.

## B2 round 6 (2026-12-08, after reply 235h and review 305)

**Pushed:** `p06`'s fresh Reload lookup, `recon_gatekeeper`'s state C step, Windows `p07`'s
row measurement, and `p12` by name.

**The probe answered F262.** I looked at the screenshots. As shipped, a downloaded copy gets
*"ForskScope" is damaged and can't be opened. You should move it to the Trash.* The guide now
quotes that message and gives the `xattr` step (review 305). Whether the release signs the
bundle ad hoc is the owner's decision, and it's asked.

**Two things the probe also showed:**
- **`pgrep` found the process in states B and C,** though macOS refused it. A process can
  exist while Gatekeeper blocks it, so `pgrep` isn't a launch signal.
- **`pkill -x CoreServicesUIAgent` didn't close the dialog.** State B's dialog is still behind
  state C's in the screenshot, and state C's texts include both.

1. **Rebuild `f46_gatekeeper` now**, as RFC-078's corrected F46 row says:
   - quarantine the downloaded app; `open` it; **the dialog shows the message the guide
     quotes** (read from `CoreServicesUIAgent`'s texts, compared to the guide's sentence);
   - close that dialog by pressing **Cancel** through System Events, then check that no
     ForskScope dialog is left;
   - run the guide's `xattr -d` line exactly; `open` again; **the app's own window exists**
     (System Events, a window of the `forskscope` process). Not `pgrep`;
   - `--break` skips the `xattr -d` step, so the window assertion fails.
   - Read the expected message from one constant, so the owner's signing decision changes
     one line.
   - Run it normal and `--break` against `0.205.0`.
2. **Re-dispatch:** Linux `p06` (two normal, one `--break`); Windows `p07`, one normal run
   for the row measurement. **F70's rule:** report the measurement and stop, whichever way it
   falls.
3. **Helpers don't commit.** Your background helper committed `fa9057da` unasked. You read
   it, flagged it and kept it, and the content is right, so it stays. A helper that commits
   on its own can also push, so give it no git write access next time.

**Reply:** `235i-b4-stage-b2-round-6.md`. B3 stays `235d`, and B4 stays `235e`.

## B2 round 7 (2026-12-08, after reply 235i and review 306)

**Linux `p06` is done:** two normal passes and a failing `--break`.

1. **Windows `p07`'s "0 rows" measured the wrong place, and the instruction was mine.** Round
   5 said to count rows "inside each pane's group". That group (`dir_pane.rs:304`) is the
   path bar only, and rows render in the tree outside it, so 0 was certain whatever the
   Explorer showed. It also contradicts handoff 138, where a folder row was announced on
   Windows CI 3 of 3. **F70 is still open.**
   - Count `.tree-row` elements over the whole window (`win.descendants()`, `class_name`).
   - **Add a positive control in the same walk:** `.path-bar` must count 2. If it doesn't,
     the instrument is broken and the row count means nothing; say so.
   - Then the same decision as round 5: rows with no name, or no rows. Report, and stop.
2. **`f46_gatekeeper`'s `--break` is inverted again.** It returns 0 with "OK(break)" when
   the window doesn't appear, and a `PermissionWall` counts as a pass too. This is the third
   time (reviews 300 and 301). **One rule, no exceptions: `--break` changes one input, and
   the same assertions run and fail.** Delete both break-only branches. With `xattr -d`
   skipped, the window assertion times out and the case returns 1.
3. **It would also fail a correct normal run.** The dialog's text is `“ForskScope” is
   damaged…` (curly double quotes, run `48021966070`'s raw log). The comparison straightens
   only `’`. Normalize `“` and `”` as well, on both sides.
4. **The expected message is chosen by the tag** (handoff 148, item 4): "damaged" below
   `0.206.0`, "Not Opened" from it. One function, two constants.
5. **Run it** against `0.205.0`, normal and `--break`, once it's pushed with handoff 148's
   commit A. Quote both results.

**Reply:** `235j-b4-stage-b2-round-7.md`.

## B2 round 8 (2026-12-09, after reply 235j and review 307)

**Pushed:** `f46_gatekeeper`'s rebuild and the whole-window row measurement (`321caa9e`).
The rebuild is right: `--break` skips `xattr -d` and nothing else, and the window assertion
fails; curly quotes are normalized; the message is chosen by the binary's version, read
before the quarantine is set.

1. **Dispatch `f46_gatekeeper` against `0.205.0`,** normal and `--break`. Expected: the
   normal run passes (the "damaged" message, then a window after `xattr -d`); `--break`
   fails at the window assertion. Quote both results.
2. **Dispatch Windows `p07` once** for the row measurement. Quote the `.path-bar` control
   count and the `.tree-row` count. If the control isn't 2, say the instrument is broken
   and stop. Otherwise it's the same decision: rows with no name (F257), or no rows (F70,
   a product question for me). Report, and stop.
3. **Commit splits: check the result, not the intent.** Handoff 148's "commit A" still held
   the whole first guide rewrite (review 307). Before calling a split done, run
   `git show --stat` on each commit and compare it to the list you were given.

**Reply:** `235k-b4-stage-b2-round-8.md`.

## B2 closed (2026-12-09, after reply 235k and review 308)

**Both `f46_gatekeeper` runs went as predicted,** and I checked them against the raw logs:
- normal, run `48177558328`: the "damaged" message matched once normalized, Cancel left no
  dialog, and after `xattr -d` the app opened a `1024x677` window;
- `--break`, run `48180408112`: the same up to Cancel, then no window, and the case returned 1.

**F70 is F257.** The positive control counted both `.path-bar` elements, and `.tree-row`
counted 4, then 15 after *Home* (run `48177585048`). Every row's name is empty, and the file
name isn't anywhere in its subtree. Round 5 set the rule for this result, so it isn't a
product question: Windows `p07` waits for handoff 141's fix and then finds rows by name. I've
corrected F70's row in the register: it was never the CI host.

**The commit splits match their lists.**

**B2 is done.** Three items move to the `0.206.0` run, because they can't pass before it:
- Windows `p07` (F257, handoff 141);
- Windows and macOS `p12` by name (F261);
- `f46_gatekeeper` with the "Not Opened" message (F262).

1. **Bring the rehearsal record up to date:**
   `docs/src/maintainers/release-evidence/rehearsal-0.205.0/README.md`. It still says F70 is
   undetermined and the harness fixes aren't pushed. Rewrite it as B2's final record:
   - keep the banner that it's a rehearsal, not a Gate D input;
   - every case's outcome, with the run IDs: pass, `--break` fails at its own assertion, or
     moved to `0.206.0` (the three above, each with its reason);
   - each stale-harness fix, and the commit that pushed it;
   - F70: what the measurement found, and that it was F257;
   - F46: verified as documented for `0.205.0`, with both runs.

   **Facts and run IDs only.** No retelling of the rounds. Commit it alone, and check it with
   `git show --stat` before you call it done.
2. **Then go on to B3** (P13–P15), as written above. **Reply:** `235d-b4-stage-b3.md`, which
   also covers item 1.
3. **B4 is next after B3.** The owner's `cargo-sources.json` is in the Flathub draft now, so
   B4 doesn't wait on it. **Read it; never edit or regenerate it.** If it doesn't match the
   manifest's tag, say so and stop. **Reply:** `235e-b4-stage-b4.md`.

## B3 round 2 (2026-12-09, after reply 235d and review 309)

**Pushed:** macOS `p07`'s lookups by name (`cd338aa8`, cherry-picked from your `7c52b352`).
The labels match the catalog. **Dispatch it once normal and once `--break`;** that's my
go-ahead.

**Handoff 149 (F263) comes first.** It ships in `0.206.0`, and B3 doesn't. Then this round.

**Not pushed:** P13, P14 and the record. Rework them as below; don't push.

### 0. First: your local runs

The owner's real `~/.config/forskscope/session.json` changed at 08:31 today, inside the time
you were verifying P13 locally. `show_to_person` opens a normal window, which saves a session
when it exits.

Also, these lines match by name, so a local run can reach the owner's own ForskScope:
- `_p14_stop_sandboxed`: `pkill -x forskscope`;
- `_p14_launch_sandboxed`: `pgrep -x forskscope`, taking the first PID;
- P13's `pkill -f <binary>`.

**Before any more local real-UI runs, state for each local run of P13 and P14:**
- its `HOME` and XDG folders;
- its D-Bus session and accessibility bus;
- its display;
- whether any of those lines ran where the owner's ForskScope could match;
- whether one of your runs wrote that file.

**From now on, a harness stops only processes it started:** its own child PIDs and their
descendants. Never by name, on CI too.

### 1. `--break`, for the fifth time

P13 and P14 on all three platforms, and macOS `p06` (older), flip their expected values
under `--break`. `required = not … if break_mode` is the same inversion reviews 300, 301 and
306 rejected. **The rule:** `--break` changes one input, and the same assertions run and
fail. **The code that checks never reads `break_mode`;** only the code that prepares inputs
does.

**Sweep all three harnesses.** List every case where `break_mode` touches an expected value
or a condition, and convert each one. In the reply, give one line per case: the input its
`--break` changes.

### 2. Each step gets a `--break` (as written in B3)

**A case runs every step and prints each step's own OK or FAIL line,** then returns 1 if any
failed. That's the same in both modes. Under `--break`, each step changes its own one input,
and the evidence is every step's FAIL line. **A step that prints OK under `--break` is a
vacuous step.** For P13:
- **step 1:** the "identical" call gets the differing pair;
- **step 2:** one required field is removed from the sample before validation. That is also
  the only proof `jsonschema` really runs;
- **step 3:** pipe the undecorated run; drop `-Wait`; drop the pipe. One per check;
- **step 4:** the same container with the documented libraries installed;
- **step 5:**
  - the second call is sent after the first one answers;
  - `show_to_person` is called on a server started without `--allow-show`;
  - `compare` is called with `format: "text"`, so there's no structured content.

### 3. P13

- **One shared module.** Put the parts that don't depend on the platform (the CLI checks,
  the MCP client, the fixtures) in one module that the three harnesses import, as
  `render_check` already is. A fix then lands once, not three times.
- **Step 4 runs in a real container.** GitHub's Ubuntu image isn't library-less: it carries
  desktop libraries for its browsers. So "fails" can only prove WebKitGTK is missing, not
  what the guide says.
  - `docker run` a minimal image pinned by digest, with the binary mounted read-only;
  - also launch the window in the same container. The two errors must have the same shape;
  - revert the step reorder in `m5-evidence-linux.yml`; the container makes it unnecessary.
- **Step 3 runs in a real console.** A PowerShell whose output Python captures isn't "run
  directly in PowerShell", and the guide's claim depends on exactly that.
  - Start it in its own console (`CREATE_NEW_CONSOLE`), with the markers written to a file;
  - **check the documented values exactly:** undecorated, `$LASTEXITCODE` is empty, not just
    "not 1"; `-Wait -PassThru` gives 1; the pipe gives 1.
- **Step 5, "refused immediately, not queued":** the refusal of the second call must arrive
  **before** the first call's result. Check the order. If the first call ends before the
  second is sent, the fixture was too fast: say so as an instrument failure, not a pass.
- **`show_to_person` on Linux:** find the new process by a before-and-after PID snapshot of
  that binary's path, as Windows and macOS already do, and stop only that PID.
- **`jsonschema`:** pin the version, and install it only when the case is `p13`.

### 4. P14: name the method first

B3 said: "Name the method per platform before you build it." It was built first, and the
design doesn't yet test what the guide says. **Stop building P14. Reply with the method per
platform; I approve it; then build.** The method must cover these points:

- **Capture scope:** the home folder, as the guide says ("keep ForskScope from writing
  anything to your home folder"). Linux's overlay is right. On Windows, all of
  `%USERPROFILE%`, not only `AppData`; say how other processes' writes are told apart.
- **Quit, don't kill.** Close the window the way a person does, through the accessibility
  API, so exit-time writes happen and `--private`'s temporary folder is removed. Then
  check. A kill is only a fallback after a timeout, and it counts as a failure.
- **Make something to write.** Change one setting in each state, through the accessibility
  API. An idle launch never tests where settings go.
- **States**, from `installation.md`'s "Running portably":
  - normal: settings at the documented place;
  - a `forskscope-data` folder beside the program: missing today;
  - `--data-dir` to a folder that doesn't exist yet: the guide says it's created;
  - `--data-dir` to a folder that isn't writable: it starts, and home gets nothing;
  - `--private` with a seeded settings file whose effect you can read (for example
    `language: ja`): it starts in English, so the file wasn't read;
  - `--private`'s temporary folder exists while the app runs, and is gone after it quits.
- **Network, on every platform.** The claim names none.
  - Count attempts from the whole process tree, not one PID's sockets at one moment. WebKit's
    network process and WebView2's helpers are separate processes. On Linux, `strace -f` on
    `connect` is one way. Propose Windows and macOS.
  - **Positive control:** click *Check for updates*. Exactly that one request appears.
- **macOS:** the refusal (one stderr line, exit 2) and the network capture.
- **A `--break` per state,** each changing one input.

### 5. macOS `p06`: rebuild it, don't loosen it

F63 already found the cause class. On macOS, the bulk accessibility query returns fast and
incomplete: 0 rows, then 82 after 24 s; one sentinel took 95.8 s. F63 also recorded that
`p06`'s two-launch shape was built on the misdiagnosis.

**Rebuild macOS `p06` to Linux `p06`'s two sub-tests, in one process:**
1. a second comparison opened while the first is loading, then the first closed;
2. two reloads, where the last one wins.

Wait on a targeted query, not repeated bulk lists. **Each sub-test's `--break` changes one
input,** for example no second reload. Linux `p06`'s own `--break` ("requires a marker that
was never written") is in the sweep too.

**Runs:** two normal and one `--break`. That's my go-ahead.

### 6. The record

- **Every row needs its run IDs.** "Re-run ID not separately quoted" appears in about ten
  rows. Find the IDs: each run's log names its case (`gh run view <id> --log`).
- **If a case was never re-run after its fix,** say so. Then run it once normal and once
  `--break`; that's my go-ahead.
- Cite `cd338aa8` for macOS `p07`, and replace the p06 "decision needed" with section 5.
- Commit it after the runs, alone, checked with `git show --stat`.

**Reply:** `235l-b4-stage-b3-round-2.md`: sections 0 to 3, 5 and 6 done, and section 4 as a
proposal. B4 stays `235e`.

## Local-run safety (2026-12-12, after reply 235l and review 310)

**What happened on 2026-12-09.**
- P13's local check ran the MCP server in the owner's own environment: the real `HOME`,
  session bus and display. `show_to_person` then opened a normal window, which saved
  **the owner's real session file** (`~/.config/forskscope/session.json`, 08:31:37) over the
  one they had.
- P14's local runs sent `pkill -x forskscope` on this machine, which reaches any ForskScope the
  owner had open.
- These rules were already broken: "isolated XDG directories … never real files" and
  "afterwards, list the home config folders". The listing would have shown the change the
  same morning.

**These rules apply to every local run in every handoff, from now on:**

1. **Every launch is isolated, including a child it starts.** The child might be
   `show_to_person`'s window or a GUI launch inside a check. Its isolation:
   - `HOME` and every `XDG_*` folder in a scratch folder (or the overlay);
   - its own D-Bus session bus and accessibility bus;
   - a nested display.

   A child inherits its parent's environment, so isolate the parent.
2. **Check the process, not the intent.** After each launch, read the launched process's own
   `/proc/<pid>/environ`: `HOME`, `XDG_*`, `DBUS_SESSION_BUS_ADDRESS`, `WAYLAND_DISPLAY` and
   `DISPLAY`. For a child, read the child's. If any of them points outside the scratch
   session, stop the run there and report.
3. **Stop only your own processes,** by the PIDs you started and their descendants. Never
   `pkill`, `pgrep` or `killall` by name, nor `-f` by path. That holds locally and on CI.
4. **The home listing is part of the run.** List `~/.config`, `~/.cache`, `~/.local/share`
   and `~/.local/state` (names and times only), before and after, in the run's own log. If
   anything changed during the run, stop and report.
5. **The owner's files are theirs.** Never open, copy, compare or restore them. Recovery is
   the owner's call.

**Before you resume, put in the reply an account from your own session log,** facts only:
every command you ran on 2026-12-09 that launched ForskScope (directly or through MCP), or
ran `pkill`, `pgrep` or `killall`. For each, give its time and environment (`HOME`, buses,
display). Also say what wrote `settings.json` at 07:41:35, if it was one of yours.

**Then resume in this order:** handoff 149 (F263, under these rules), then B3 round 2 as
written. **Reply:** `235m-b4-stage-b3-round-2.md`. B4 stays `235e`.

## B3 round 3 (2026-12-12, after reply 235m and review 311)

**The account is complete and clear. Thank you for correcting your own earlier account.**
Nothing from this round is pushed yet.

### 1. The `--break` sweep: my scope was too wide

In round 2 I asked you to convert every case where `break_mode` touches an expected value.
In P01–P12 that's about 60 places ("an impossible needle"). B2 accepted that form for those
cases, and RFC-078 asks only that every case is falsified. Rewriting them all before Gate D
would cost far more than it proves. **So:**
- **P01–P12 keep their accepted form.** Don't convert them.
- **New and rebuilt cases use one changed input:** P13, P14, P15, `f46_gatekeeper`, and
  both `p06`s.
- **No case has a branch that passes only under `--break`.** That rule holds for all of them.

**But the reply said "every case … now fixed".** It wasn't, and the reply didn't say what was
left. Say what you didn't do.

### 2. P13: fix before I push

- **`McpClient.recv()`'s timeout doesn't work.** `readline()` blocks until a line arrives, so
  a silent server hangs the job until the workflow's own limit. Read in a thread into a queue,
  and wait on the queue with the timeout. That works on all three platforms.
- **The concurrency check's order.** Under `--break` it now fails with "instrument failure",
  which is the wrong reason. Check the refusal first: is the reply to the second call a Busy
  refusal? Then check the order: did it arrive before the first call's result? "Instrument
  failure" is only for a first call that finished before the second was sent. You can tell
  by checking for a waiting reply just before sending.
- **Windows step 3:** `read_expr = "$LASTEXITCODE" if break_mode else …` changes what's
  read, not an input. Use the input change from round 2 instead: drop `-Wait`.
- **The MCP server's environment.**
  - **Linux:** `McpClient` passes `HOME` and every `XDG_*` folder in the case's scratch
    folder, and the check reads `/proc/<pid>/environ` of the server and of
    `show_to_person`'s window. This harness can run on a personal machine.
  - **Windows and macOS:** state in their docstrings that they run on CI only.
- **`libxdo3` isn't needed, and the workflow says it is.** F179 removed it in `0.186.0`, and
  `release.yml` refuses a binary that links it. Run `48053855070`'s own evidence step prints
  "UNEXPECTED: launch succeeded against documented-only prerequisites" on every run. So:
  - **the step 4 `--break`** installs only the two documented libraries;
  - **"Attempt launch against documented prerequisites only"** becomes an assertion that
    the launch succeeds, failing the job if not. That's `installation.md`'s claim;
  - **the next step** installs the driving tools only, with its "undocumented libxdo3"
    name and comments gone (`xdotool` pulls `libxdo3` in itself).

### 3. macOS `p06`: two fixes before its runs

- **Its `--break` still swaps the expected sentinel** (`expected_final = sentinel_b_v1 if
  break_mode …`). It's a rebuilt case, so give each sub-test one changed input, as Linux
  `p06` now does.
- **Close the tab with its close button,** as Linux `p06` does, not with a Delete keystroke.
  Keys are only for testing the keyboard, and this one had no focus check.

Then two normal runs and one `--break`, as given in round 2.

### 4. P14: the method is approved, with these changes

- **Every `--break` changes one input, and the same assertion fails.** Three of the proposed
  ones don't:
  - **normal:** editing the allowed list is the expected value. Launch with `--private`
    instead; then settings don't appear at the documented place;
  - **`--data-dir` to a missing folder:** pre-creating it still passes. Omit `--data-dir`;
    the folder is then never created;
  - **`--data-dir` not writable:** making it writable still passes. Omit `--data-dir`; home
    then gets writes.
- **Network: see every attempt, not samples.** Polling `psutil` misses a short connection,
  as `ss` did.
  - **Linux:** `strace -f -e trace=connect` over the whole tree, as proposed.
  - **Windows:** the firewall's connection audit (`auditpol`, "Filtering Platform
    Connection"; Security log events 5156 and 5157). It records each connection with its
    process ID and program path.
  - **macOS:** `tcpdump` on `pktap` with `-k`, which records the process for each packet.

  Confirm each works on the runner, with the positive control, before relying on it. **The
  control:** *Check for updates* gives exactly one request to `api.github.com`, plus its
  name lookup, and nothing else.
- **The setting to change:** a named checkbox, not Theme or Language. The drop-downs have
  names only from `0.206.0` (F261), and the rehearsal runs on `0.205.0`.
- **Linux:** add `--unshare-pid` to the sandbox, so nothing outside it can match. Stop only
  your own PIDs anyway.

Build it under the local-run safety rules. Then one normal and one `--break` per platform.

### 5. Dispatches and the record

Once I've pushed P13 and macOS `p06`:
- **P13:** one normal and one `--break` run per platform;
- **macOS `p06`:** two normal runs and one `--break`;
- **macOS `p07`:** one normal and one `--break`;
- **then the record:** the run IDs for the about ten rows that lack them, and a normal and a
  `--break` run for any case never re-run after its fix. That's my go-ahead for all of these.

**Reply:** `235n-b4-stage-b3-round-3.md`: sections 2 and 3 committed (not pushed), and P14
built. The dispatches come after my push, in the reply after that. B4 stays `235e`.

## B3 round 4 (2026-12-13, after reply 235n and review 312)

**Accepted from round 3:**
- the real timeout;
- Windows step 3's `--break` (an identical pair, so the exit code really is 0);
- the `libxdo3` cleanup;
- macOS `p06`'s `--break`;
- **closing the tab with Delete after a focus check.** My instruction to use a close button
  was wrong: the × is deliberately hidden from the accessibility tree (RFC-087), and Linux
  `p06` uses the keyboard too.

### 1. Build P14 now

Round 3 approved the method ("approved, with these changes … Build it"); I should have said
"go" more plainly. Your four changes are right. For the normal state's `--break` (the checkbox
is never changed), assert the checkbox's **saved value** in `settings.json`, not just that the
file exists. A file written on exit would otherwise still pass.

### 2. P13: two fixes

- **Too fast or queued?** In normal mode, a slow-call result that arrives first is reported
  as "instrument failure". But that is also exactly what a server that **queues** the second
  call does, and queuing is what the guide says doesn't happen. Tell them apart before sending
  the second call: make a non-blocking check for a waiting reply.
  - **If the slow call has already answered,** the fixture was too fast: instrument failure.
  - **If it hasn't,** send the second call. Its reply must be a Busy refusal, arriving
    before the slow call's result. Anything else is a product failure, stated as one.
- **Isolation for local runs is still partial.** `McpClient` moves `XDG_CONFIG_HOME` only.
  `show_to_person`'s window still writes `~/.cache` and `~/.local/share`, and opens on
  whatever display and bus are ambient. Don't patch the variables one by one. Instead,
  **guard the Linux harness itself:** at start, unless it is on CI (`GITHUB_ACTIONS=true`),
  refuse to run (exit 2, one line saying why) unless it is inside `session.sh`'s isolation:
  - a marker `session.sh` sets;
  - `HOME` isn't the account's real home folder (from `pwd.getpwuid`);
  - `DBUS_SESSION_BUS_ADDRESS` isn't the login session's bus.

  Then every case, P13's child processes included, inherits a safe environment. Keep the
  `/proc/<pid>/environ` check from the local-run rules.

### 3. Rewrite the unpushed B3 commits into a series I can push piece by piece

The old P14 (`eb6453bc`, with its by-name `pkill`) must never reach `main`. Rebuild the
unpushed B3 work on top of the commits below it as:
1. P13 (the shared module, the three harnesses, the workflow's `p13` parts);
2. the two `p06`s;
3. the workflow's prerequisite assertion and the `libxdo3` cleanup;
4. P14, new;
5. the record.

Don't touch the held F262 commit or handoffs 142, 143 and 145. Check each new commit with
`git show --stat`.

**Reply:** `235o-b4-stage-b3-round-4.md`. Then I push 1 to 3, and you dispatch as round 3
section 5 says. P14's runs follow after my review of 4.

## B3 round 5 (2026-12-13, after reply 235o and review 313)

**Accepted:**
- P13's "too fast or queued" check;
- the isolation guard, which looks for real isolation, not a flag;
- the F263 comments;
- P14's Linux sandbox fixes: the XDG variables unset, clicks scoped to buttons, and the stale
  `forskscope-private-2` folder.

**Don't rewrite the commit series.** P14 is built now, so the old one can't reach `main` if I
push the final state of the files rather than your commits. I'll do that once this round
passes, and then give you the exact steps to bring your local `main` back in line. Change no
history yourself.

### 1. P14: the `--break` branches pass

States 2 to 6 on Linux, and the Windows and macOS P14s, each have an `if break_mode:` block
that checks the opposite outcome and returns success. For example, `forskscope-data`
under `--break` returns `None` when home *was* written. That is a branch that passes only
under `--break`, which no case may have. It hasn't shown yet only because `p14()` stops at the
first failure, and state 1 fails first. So a `--break` run exercises one state of six.

**Make it impossible by construction, not by care:**
- **Each state is three parts:** `prepare(break_mode)` builds the inputs, `run` observes,
  and `check(observed)` returns an error or `None`. **`check` has no `break_mode`
  parameter.** Only `prepare` may read it.
- **Each state's `check` holds every assertion.** For example, `forskscope-data`:
  "home got nothing, and the marker folder got something". Under `--break` (no marker folder)
  the same `check` fails because home got writes. No second branch is needed.
- **`p14()` runs all six states,** prints each one's own OK or FAIL line, and returns 1 if
  any failed (round 2, section 2). Under `--break`, the evidence is six FAIL lines, each for
  its own reason.

The same applies to Windows and macOS P14.

### 2. One small one: `f46_gatekeeper` and `recon_gatekeeper`

These still use `pkill -x` on `forskscope` (macOS, CI only). The local-run rule 3 holds on CI
too, so find the PID the launch produced and stop only that one. `CoreServicesUIAgent` is
the system's own process. Leave it, as round 6 decided.

### 3. Then

Linux P14 runs under `session.sh` with a normal run and a `--break` run. Quote the six lines
of each, and include the home listing before and after, which your reply didn't mention.

**Reply:** `235p-b4-stage-b3-round-5.md`. After my review I push P13, both `p06`s, P14 and the
workflows, and round 3 section 5's dispatches follow, plus P14's: one normal and one
`--break` per platform.

## B3 round 6 (2026-12-13, after reply 235p and review 314)

**Pushed** (final file states, not your commits):
- `fa28fcc4`: the three harnesses, `_p13_common.py` and the three `m5-evidence-*.yml`, exactly
  as on your local `main` at `7eb4ab47`;
- `166599a9` and `2cfb3f67`: the F263 comments, cherry-picked;
- the guide's "Running portably" opening (F264, found in this review: the guide implied a
  `forskscope-data` folder refuses to start on macOS; RFC-091 ignores it there).

**P14's checks never read `break_mode` now, and all states run.** The six Linux FAIL lines
under `--break`, each for its own reason, are what I asked for.

### 1. Bring your local `main` in line

Everything above the held F262 commit (`d95aebec`) is now upstream, except the B2 record,
which you'll redo with the run IDs anyway. With a clean working tree:
1. `git branch b3-backup`. Nothing is lost.
2. Check that these two commands print nothing:
   - `git diff origin/main main -- packaging/evidence .github/workflows/m5-evidence-linux.yml .github/workflows/m5-evidence-windows.yml .github/workflows/m5-evidence-macos.yml`
   - `git diff origin/main main -- crates/forskscope-ui/assets crates/forskscope-ui/src/ui/view/explorer/filter.rs`

   **If either prints anything, stop and report.**
3. Save the record:
   `git show main:docs/src/maintainers/release-evidence/rehearsal-0.205.0/README.md > .git-exclude/tmp/rehearsal-record.md`.
4. `git reset --hard d95aebec`, then `git rebase origin/main`. This replays handoffs 142,
   143 and 145 and the held F262 commit. **If a conflict isn't a plain one (one side's lines
   kept whole), stop and report it; don't resolve it by guessing.**
5. `git log --oneline origin/main..main` must show exactly those four commits.

### 2. Two P14 states still can't fail under `--break`

- **Windows "normal"** discards `break_mode` (`del break_mode`), so it prints OK under
  `--break`. It also stops the app with `terminate`, and never changes a setting.
  "No reliably-driven native control" is about `p12`'s drop-downs. *Hide hidden files* is a
  checkbox: use UI Automation's Toggle pattern, which reports its own state. Then:
  - quit through the same control Linux uses;
  - check the saved value in `%APPDATA%\forskscope\settings.json`;
  - for `--break`, skip the click, as on Linux.
- **macOS "forskscope-data folder"** has no claim to check: the folder is ignored there
  (F264). It's really the network state, so name it that. Its `--break`: click *Check for
  updates* inside the idle window, so the "nothing while idle" assertion fails.

### 3. The quit flake isn't out of scope

One Linux `--break` run's state 1 failed with "clicking Close did not make the process exit
within 10s". That message isn't caused by `--break`, so a normal run can hit it too, and a
flaky case isn't evidence. Name the control `_p14_quit_via_close_button` clicks: its role, its
name, and the dialog or bar it sits in. *Check for updates* opens the About dialog, and that
dialog may have its own *Close*. Find the quitting control unambiguously, and log what was
clicked.

### 4. Dispatches (my go-ahead)

- **P13:** one normal and one `--break` run per platform.
- **`p06`:** macOS and Linux, two normal and one `--break` each. Linux's `--break` changed.
- **macOS `p07`:** one normal and one `--break`.
- **P14 Linux:** one normal and one `--break`.
- **Each case never re-run after its fix:** one normal and one `--break`.
- **After section 2:** P14 Windows and macOS, one normal and one `--break` each.

Then the record, with every run ID, committed alone.

**Reply:** `235q-b4-stage-b3-round-6.md`.

## B3 round 7 (2026-12-13, after reply 235q and review 315)

**Pushed:** `3e239c89`, cherry-picked as is. The Windows "normal" state, the macOS "network"
state, and Linux's quit through the window's own Close, which is now logged. I can't see a
`--break` branch that passes in any P14 state.

**Your local `main`:** run `git rebase origin/main`. Git drops your `3e239c89` as already
applied, and the four held commits stay on top.

### 1. Before the dispatches: the Windows and macOS harnesses refuse to run off CI

`windows_harness.py`'s `clear_config_dir` runs `shutil.rmtree` on the real
`%APPDATA%\forskscope`, from 14 call sites, P14 "normal" included. On a personal Windows
machine, that deletes the person's settings and session. It's the same kind of incident as
2026-12-09 (rule 5), but there is no `session.sh` on Windows to isolate it.

- **Windows:** unless `GITHUB_ACTIONS=true`, refuse to start and exit 2, with one line saying
  why. Call it once, before any case, as Linux's guard does.
- **macOS:** the same guard. Its cases use a scratch `HOME`, but they also `pkill`
  `CoreServicesUIAgent` and read the system log. Those are a CI runner's business, not a
  person's Mac's.
- **Check it:** run both harnesses here without `GITHUB_ACTIONS`. Each must refuse before
  importing anything platform-only, if the order allows. Quote the two lines.

### 2. Small: poll the checkbox's state

In Windows `_p14_toggle_hide_dotfiles_checkbox`, the web view updates its accessibility tree
asynchronously. So reading `ToggleState` right after `toggle()` can return the old value, and
the case fails for a reason that isn't the product's. Poll for the change, up to
`LAUNCH_TIMEOUT_S`, then report the last state read.

### 3. Then the dispatches

Round 6, section 4, unchanged, all against the pushed harnesses. Section 1 lands first.
Then the record, with every run ID, committed alone.

**Reply:** `235r-b4-stage-b3-round-7.md`.

## B3 round 8 (2026-12-13, after reply 235r and review 316)

**Pushed:** `ea895c34`, cherry-picked as is: the CI-only guards and the `ToggleState` poll.

I ran the off-CI check you didn't: both harnesses, here, with `GITHUB_ACTIONS` unset, a
scratch `HOME` and a nonexistent binary. Each printed its one refusal line, exited 2, and
wrote nothing. The three workflows call the harnesses with the environment intact, so the
real runs get through. Next time, run a check the handoff asks for, or say why you can't.
"No Windows host" didn't apply: the guard runs before anything platform-only.

**Your local `main`:** `git rebase origin/main`. Git drops `3e239c89` and `ea895c34` as
already applied. `git log --oneline origin/main..main` must show exactly the four held
commits.

### Dispatches: go

Round 6, section 4's list, all against `origin/main` as of this round:
- **P13:** one normal and one `--break` run per platform.
- **`p06`:** macOS and Linux, two normal and one `--break` each.
- **macOS `p07`:** one normal and one `--break`.
- **P14:** one normal and one `--break` per platform.
- **Each case never re-run after its fix:** one normal and one `--break`.

**Per run, record:** the run ID, the commit it checked out, and the per-state OK/FAIL lines
as printed. A `--break` run counts only if every state fails for its own reason. A normal run
that fails is a finding: report it with its log lines; don't re-run until it passes.

Poll at 90 s or slower. No scratch branches and no other workflows.

Then the record, with every run ID, committed alone.

**Reply:** `235s-b4-stage-b3-round-8.md`.

## B3 round 9 (2026-12-13, after reply 235s and review 317)

**Pushed:**
- `ab264bac`: the `auditpol` argument without literal quotes, and the macOS `tcpdump`
  diagnostics;
- `0a8d9959`: the record, round 8's runs and the two recovered B2 updates. I checked it
  against `b3-backup`: the README matches your commit exactly.

**The lost record updates were my instruction's gap.** Round 6's two diff checks named
paths; a check of the whole tree (`git diff --stat origin/main b3-backup`) would have shown
`docs/` too. Thank you for finding them.

**Your local `main`:** `git rebase origin/main`. Then drop `a6dfe2b9`: section 1 supersedes
its dump. Leave the four held commits on top.

The runs I checked match your reply line for line. The macOS P14 log shows the idle check
passed only because the capture caught nothing at all. The positive control caught that,
which is its job.

### 1. Linux P14 quit on CI: send what a window manager sends

There's no Close button for the harness to find on CI. On X11, the window manager draws the
title bar, outside the app's accessibility tree, and CI's Xvfb has no window manager. On X11,
a person closes a window this way: the window manager sends the app `WM_DELETE_WINDOW`. So:
- **If a Close button exists outside any dialog** (Wayland, as under `session.sh`): click it,
  as now.
- **Otherwise:** send a `WM_PROTOCOLS`/`WM_DELETE_WINDOW` ClientMessage to the app's
  top-level window. Find the window by a before/after snapshot of the root window's children
  on this job's display: the one that appeared since launch and lists `WM_DELETE_WINDOW` in
  its `WM_PROTOCOLS`. Don't use `_NET_WM_PID` (it reads 2 under `--unshare-pid`), and don't
  match by name. Use `python3-xlib` from Ubuntu's archive, added to the workflow's `apt`
  line.
- **Log which path was taken** and the window ID. The pass condition is unchanged: the
  process exits within 10 s, with no fallback kill.

### 2. macOS P14's capture: make it an instrument

The capture has five problems:
- **It needs root.** BPF on macOS needs root, and GitHub's macOS runners allow passwordless
  `sudo`. Run `sudo -n tcpdump …`, and stop it by the PID you started.
- **Prove it is listening.** Wait for tcpdump's `listening on pktap` line before the window
  opens. Without it, report an instrument failure, never "nothing captured".
- **Attribute packets to the process.** It counts every non-loopback packet on the machine.
  Once it works, the runner's own traffic would fail the idle check. Keep only packets whose
  `-k` metadata names the PID this launch produced, and log any packet you drop for that
  reason.
- **Include IPv6.** The pattern matches IPv4 only. Loopback is `127.0.0.0/8` and `::1`.
- **Give the positive control time.** It stops the capture right after the click. Poll for an
  attributed packet for up to 15 s before stopping.

### 3. macOS `p06`: a targeted lookup first, then the fallback if needed

The reply was right: `click_any`, like all 25 commands in `macos_ui.applescript`, starts with
`safeContents(w)`, a whole-window walk. That is the F63 class the rebuild meant to avoid.

- **Add one handler,** for example `click_first`. It walks depth-first with `UI elements of`,
  stops at the first match, has a depth cap, and logs how many nodes it visited.
- **Use it in p06 only:** for the Explorer tab and pair B's two rows. Leave every other case
  as is.
- **Then two normal runs and one `--break`.** If the targeted lookup still can't find the tab
  or the rows while pair A loads, report it with the node counts. Then the sequential
  two-launch shape, the fallback the case's own docstring names, is approved. Build it
  without asking again.

### 4. Dispatches

- **Now,** on the pushed code: Windows P14, one normal and one `--break` run.
- **After section 1:** Linux P14, one normal and one `--break`.
- **After section 2:** macOS P14, one normal and one `--break`.
- **After section 3:** macOS `p06`, two normal and one `--break`.

Same rules as round 8: a normal run that fails is reported, not re-run. Then update the
record, committed alone.

**Reply:** `235t-b4-stage-b3-round-9.md`.

## B3 round 10 (2026-12-13, after reply 235t and review 318)

**Pushed:** `4dbc0f05`, `b5c660db` and `1843576b`, cherry-picked as is: the Linux quit, the
macOS capture and `click_first`, and the Windows button dump.

**Not pushed:** the record (`a877791e`). Section 2 shows that two of its "findings" aren't
findings. Correct it after this round's runs, then commit it alone.

**Your local `main`:** `git rebase origin/main`. Git drops the three as already applied.

### 1. Windows "could not find the Settings button": a harness bug

`_p14_find_and_click` takes the *first* element whose text contains the string. If that
element isn't a Button, it discards it and polls again, but the same element comes first every
time, so it never looks further. Use the helper this file already proved at its p11 site
(line ~3261): `wait_for_exact(win, "Settings", control_type="Button", …)`, which searches
Buttons only. Do the same for every `_p14_find_and_click` call. The dump in `1843576b` can
stay.

### 2. The Windows home-write "leak": mostly the harness

I read both runs.

- **Normal run:** the forskscope-data, `--data-dir` (not yet existing) and `--private` states
  list `AppData\Local\Temp\tmp…\program\forskscope-data\webview\…`,
  `…\datadir-new\not-yet-existing\webview\…` and `Temp\forskscope-private-2304\webview\…`.
  Those are the **right** places. They show up only because the scratch folder and the system
  temp folder are inside `%LOCALAPPDATA%`, which the snapshot watches.
- **`--break` run:** the forskscope-data and `--data-dir` (not yet existing) states list
  `Roaming\Mozilla\Firefox\…`, written by the runner's own Firefox background task. The
  snapshot can't tell whose writes it sees.
- **`--private` with the seeded settings, `japanese_found=True`:** that's from the `--break`
  run (`49123234555`), where `--private` is omitted. It's the expected failure, not a finding.

**Fix:**
- **Scratch outside the watched roots:** create it under `RUNNER_TEMP`.
- **Exclude the system temp folder** (`%TEMP%`, long-path resolved) from the watched roots.
  `--private` keeps its data there by design, as `/tmp` does on Linux.
- **Attribute every write to the launched process tree.** Use the same auditing family as the
  network check:
  - "File System" object-access auditing, with an inheritable SACL (write, append, create,
    delete) on `%APPDATA%` and `%LOCALAPPDATA%`; read event 4663;
  - "Process Creation" auditing, read event 4688, to build the tree from `forskscope.exe`'s
    PID down. WebView2's `msedgewebview2.exe` processes are its children.

  A write by any other process is logged and ignored.
- **Positive control:** in the normal state, the `settings.json` write must show up attributed
  to `forskscope.exe`. If it doesn't, report an instrument failure.

**One line stays open:** in the normal run, `--data-dir` (non-writable) listed writes to
`%LOCALAPPDATA%\Microsoft\EdgeWebView\User Data\` (`lockfile`, `Variations`, …). That's
WebView2's own default folder. If attribution shows our process tree wrote there, it's a real
promise break: the "does not fall back to writing your home folder" line in
`installation.md`. Report it with the 4663 lines, and I'll register it. If another process
wrote it, say which.

### 3. Small ones

- **Linux:** `_p14_x11_find_new_delete_window` returns the first new window with
  `WM_DELETE_WINDOW`. Require exactly one. If there are more, fail and list their IDs and
  `WM_CLASS`. GTK can create more than one top-level window.
- **macOS:** the PID pattern `pid\s+(\d+)` was assumed. Take the format from a real line in
  the first run's log. Attribute a packet when either its process or its *effective* process
  (`eproc`) is the launched PID: WebKit's networking runs in a separate process on the app's
  behalf. The positive control proves the parser.

### 4. Dispatches

- **Now,** on the pushed code:
  - Linux P14: one normal and one `--break`;
  - macOS P14: one normal and one `--break`;
  - macOS `p06`: two normal and one `--break`.
- **After sections 1 to 3:** Windows P14, one normal and one `--break`. For Linux and macOS,
  re-run only if section 3 changed what the first run proved.

A normal run that fails is reported with its log lines, not re-run. Then the record,
corrected, committed alone.

**Reply:** `235u-b4-stage-b3-round-10.md`.

## B3 round 11 (2026-12-14, after reply 235u and review 319)

**Pushed:** `1cbb2f5d`, `8cd9ccaf` and `d9e3821f`, cherry-picked as is.

**Not pushed:** the record (`19e0528a`), again. It repeats two claims the logs don't
support (section 1).

**Your local `main`:** your reset-and-cherry-pick was the right call. From now on, the
standing step is: back up, `git reset --hard origin/main`, cherry-pick only the named unpushed
commits, then check `git log origin/main..main`. Don't use `git rebase` for this.

### 1. Claims to correct, in the record and the p06 docstring

- **Linux:** "could still target the *wrong* window when more than one candidate existed" isn't
  in the log. Both runs show one window (`0x400001`) receiving `WM_DELETE_WINDOW`, and no
  exit. `0x400001` is the first window that X11 client created, which with GTK is usually its
  hidden, never-mapped "leader" window. The cause is unknown: write it as unknown.
- **macOS P14:** "real traffic was in the log the whole time, including `eproc
  forskscope:1270` lines" isn't so. All four `forskscope:1270` lines are on `lo0`, which is
  loopback: WebKit talking to the app. No non-loopback packet from the app shows. The `pid`
  pattern was wrong, but the parser fix alone may not make the positive control pass.
- **macOS p06:** "pair A's still-loading tab leaves the accessible tree itself thin" is a guess.
  `click_first` visited 7 or 8 nodes, and that's all that's known. A `UI elements of` walk may
  never enter the web content at all, loading or not. Write what was measured. The fallback
  stands: I pre-approved it, and the docstring states the reduced scope plainly.

### 2. Linux quit: reproduce it on your machine first

This is cheaper than another dispatch, and possible: inside `session.sh` (isolated, as
always), start a private `Xvfb` with no window manager, and run P14's normal state with
`GDK_BACKEND=x11` against that display.

- **Log every new root child:** its ID, `map_state`, geometry, `WM_CLASS`, `WM_NAME` and
  `WM_PROTOCOLS`.
- **Choose only new windows that are viewable** (`map_state == IsViewable`) and list
  `WM_DELETE_WINDOW`. Exactly one is required.
- **If the right window gets it and the app still doesn't exit,** that's a product question
  (how ForskScope handles a close request). Report it with what you saw; don't work around
  it.

Dispatch Linux P14 (one normal and one `--break`) only once it quits on your machine. Include
the home listing before and after the local runs, as before.

### 3. Dispatches now

On the pushed code:
- **macOS P14:** one normal and one `--break`;
- **macOS p06:** two normal and one `--break`;
- **Windows P14:** one normal and one `--break`.

**Windows' non-writable `--data-dir` line:** report what attribution says about it, either
way, quoting the 4663 lines.

A normal run that fails is reported with its log lines, not re-run. Then the record,
corrected, committed alone.

**Reply:** `235v-b4-stage-b3-round-11.md`.

## B3 round 12 (2026-12-14, after reply 235v and review 320)

**Pushed:** `de745492` (Linux: viewable windows only, every new root child logged) and
`4e76d321` (the macOS refusal check no longer crashes when the flag is omitted), cherry-picked
as is.

**Not pushed:**
- `94854a33`: replaced by section 3;
- the record (`03f9fe7b`): pushed once section 5's runs settle. Your corrections in it are
  right.

**Your local `main`:** back up, `git reset --hard origin/main`, then cherry-pick only your
unpushed commits that aren't in the list above.

### 1. macOS p06: not measured on macOS. Decided.

The fallback separates the two launches, each with its own home, so B doesn't restore A's
session. Process B then failed on its own, with a 30-line pair, in 2 of 3 runs: "sentinel never
appeared". That's F63: System Events can't reliably read WKWebView's content. Five shapes,
same instrument, same result. RFC-078's P06 says "Deterministic automated tests remain the
primary proof; this case confirms runtime integration", and Linux p06 confirms that, in-app,
on every run.

- **Take `p06` out of `macos_harness.py`:** its function, its `CASES` entry and the workflow's
  case choice. Also `click_first` in `macos_ui.applescript`, now unused. No dead harness code.
- **The record's macOS p06 row:** "Not measured on macOS. The System Events instrument can't
  read WKWebView's content reliably (F63)". Then give every shape tried with its run IDs, then
  "The claim's primary proof is the deterministic tests (RFC-078 P06), and runtime
  integration is confirmed by Linux p06". The history stays in the record, not in code.

### 2. macOS P14 `--break`: same timing as the normal run

The `--break` run clicked Settings straight after the window appeared. The normal run, which
passed, clicked only after its idle capture. Under `--break`, the Settings lookup returned
`NOT_FOUND` for 45 s, so the state failed for the wrong reason. Make `--break` change only
*where* the click lands:
- capture the same idle period as the normal run;
- then, still inside that capture, run the same three clicks;
- poll up to 15 s for an attributed packet;
- then stop the capture.

Same timing, same clicks. The only difference is that the packet now falls inside "idle".

### 3. Windows: audit the two folders, not the whole machine

`icacls` has no `/setaudit`, as you found. But `auditpol /resourceSACL` is Global Object
Access Auditing: every file write by every process on the machine. That can wrap the Security
log, and a wrapped log loses events silently, which would hide exactly what the non-writable
state is looking for. Instead:
- **Set a scoped, inheritable audit rule** on `%APPDATA%` and `%LOCALAPPDATA%`:
  `Get-Acl -Audit`, a `FileSystemAuditRule` (Everyone; write, append, create, delete;
  container and object inherit; success), `AddAuditRule`, `Set-Acl`. It needs
  `SeSecurityPrivilege`, which the runner's administrator account has.
- **Enlarge the Security log** before the states run: `wevtutil sl Security /ms:<bytes>`.
- **Per state, prove nothing was lost:** the Security log's oldest record must predate the
  state's `since`. If it doesn't, report an instrument failure.

### 4. Linux: Xwayland is already installed

`/usr/bin/Xwayland` is on this machine. Inside `session.sh`'s compositor, start it
non-rootless on a free display number, which gives one X server with no X window manager.
Then run P14's normal state with `GDK_BACKEND=x11` against it. That's the reproduction section
2 of round 11 asked for, with no install.

If it doesn't come up within a few minutes, don't chase it: dispatch Linux P14 (one normal and
one `--break`) instead. The per-poll window log gives the same answer.

### 5. Dispatches

- **After section 4,** on the pushed code: Linux P14, one normal and one `--break`.
- **After section 2:** macOS P14, one normal and one `--break`.
- **After section 3:** Windows P14, one normal and one `--break`.

A normal run that fails is reported, not re-run. Include the home listing before and after
any local run.

**Reply:** `235w-b4-stage-b3-round-12.md`.

## B3 round 13 (2026-12-14, after reply 235w and review 321)

**Pushed:** `df2b05fc`, `9e76d388` and `44ce6377`, cherry-picked as is:
- macOS `p06` removed, with no `p06` or `click_first` left in the harness, the AppleScript
  or the workflow;
- the macOS P14 `--break` timing;
- the Linux diagnostic fix;
- the scoped Windows audit.

**The Xwayland reproduction** found the leader window and proved the viewable-only rule.
Well done.

**Not pushed:** the record (`b72454fd`). Its Windows row and the "Open items" list still call
round 9's `EBWebView` writes "not a harness bug" and the `japanese_found=True` "unexplained".
Review 318 settled both:
- the writes were the configured data folders under `%LOCALAPPDATA%\Temp`, plus the runner's
  Firefox;
- the Japanese label came from the `--break` run, as expected.

Say that, and keep the one line still open: the non-writable `--data-dir` writes to
`Microsoft\EdgeWebView\User Data`.

**Your local `main`:** the standing step: back up, `git reset --hard origin/main`,
cherry-pick the record.

### 1. Linux normal state: allow Mesa's shader cache

`.cache/mesa_shader_cache` is the graphics driver's cache, shared by every program that uses
OpenGL. It appears on CI because CI renders in software. It isn't ForskScope's data, and the
guide promises nothing about it in normal mode. It's the same class as `.cache/glycin`, which
is already allowed.
- **Add it to `_P14_ALLOWED_HOME_WRITE_PREFIXES`,** with a one-line comment saying so.
- **The portable and private states stay strict:** there, the cache goes into the data folder
  (the cache variables are redirected), and those states passed on CI.

### 2. Linux `--private`: the temp folder survives a clean quit on CI

Possibly a real product defect. One hypothesis, unproven: under `--private`, the cache
variables point into the private folder. CI's software renderer writes a shader cache, so
WebKit's web process, a separate process with its own Mesa, may write it again after
ForskScope's own exit handler has removed the folder.

**Get evidence before anything else:**
- **On your machine first:** the same Xwayland setup, plus `LIBGL_ALWAYS_SOFTWARE=1`, which
  renders like CI. Run state 6.
- **When the folder survives, log its tree:** relative names, sizes, and modification times
  relative to the moment the process exited. Also log the process's exit status.
- **If you can't reproduce it locally:** add that logging and dispatch Linux P14 (one normal
  run) once.

Don't change product code, and don't loosen the check. Report what the tree shows. If the
files appeared after exit, I'll register the defect and design the fix.

### 3. Dispatches

- **Now,** on the pushed code:
  - macOS P14: one normal and one `--break`;
  - Windows P14: one normal and one `--break`. Report what attribution says about the
    non-writable `--data-dir` line, quoting the 4663 lines.
- **After sections 1 and 2:** Linux P14, one normal and one `--break`.

A normal run that fails is reported, not re-run. Then the corrected record, committed
alone.

**Reply:** `235x-b4-stage-b3-round-13.md`.

## B3 round 14 (2026-12-14, after reply 235x and review 322)

**Pushed:** `509e5cca`, `bb2b709c` and both record commits (`1c92d957`, `991367f2`),
cherry-picked as is. The record now states review 318's settlements correctly.

**Your local `main`:** the standing step: back up, `git reset --hard origin/main`. Nothing of
yours is left unpushed.

### 1. macOS `_p14_check_refusal`: one path, no `if not flag_args`

You found it, and it's my miss: in review 314 I accepted "reads the flag actually passed, not
`break_mode`". But `if not flag_args: … return None` is still a branch that passes only under
`--break`. Reading the input instead of the flag changes nothing.

The claim is "refuses to start: exit 2, the documented message, nothing on stdout". Check that,
always:
- launch with `flag_args` (`Popen`, scratch `home=`, output captured);
- wait up to 15 s for the process to exit;
- **still running** → stop only that PID, then fail with "did not refuse: still running after
  15 s";
- **exited** → the existing three checks: exit 2, empty stdout, the message in stderr.

Under `--break`, the flag is omitted, the app keeps running, and the same check fails for a real
reason. No branch.

### 2. Linux: two small ones

- **Log the leftover folder whenever it survives,** without the `not break_mode` gate. Only
  setup may read `break_mode`, even for logging. Under `--break`, the log is simply what a
  killed run leaves.
- **Log time-to-exit on every quit** (from `WM_DELETE_WINDOW` or the click to the process gone).
  Your third local run under software rendering took over 10 s, and CI renders in software
  too. If a clean exit is legitimately slower there, the 10 s limit makes the case flaky. Raising
  it is my call, with the numbers. Don't change it yet.

### 3. Dispatches

- **Now,** on the pushed code:
  - Linux P14: one normal and one `--break`;
  - Windows P14: one normal, to read the `Set-Acl` error.
- **After section 1:** macOS P14, one normal and one `--break`.
- **After a Windows fix,** if one is needed: Windows P14, one normal and one `--break`.

Report the `--private` leftover log, if it fires, as raw lines. A normal run that fails is
reported, not re-run. Then the record, committed alone.

**Reply:** `235y-b4-stage-b3-round-14.md`.

## B3 round 15 (2026-12-14, after reply 235y and review 323)

**Pushed:** `84a09b2d` (macOS refusal check, one path), `a1b7f8df` (Linux logging and quit
timing) and the record `5e6b897c`, cherry-picked as is. Local `main`: the standing step.

### 1. Windows: the `Get-Acl` error is the PowerShell module-path clash

The workflow's steps run in PowerShell 7 (`shell: pwsh`), and PowerShell 7 sets `PSModulePath`
with its own module folders first. The harness inherits that, and calls `powershell.exe`
(Windows PowerShell 5.1) six times. 5.1 then finds PowerShell 7's `Microsoft.PowerShell.Security`
first and can't load it. That's exactly the error quoted. It's a known GitHub Actions pitfall,
not the runner being broken, and not your PowerShell.

**Fix:** one helper that returns a copy of the environment without `PSModulePath`, used by
every `powershell.exe` call in `windows_harness.py`, P13's console check included. 5.1 then
builds its own default module path, as it would in a person's plain PowerShell window, which is
also what P13 means to imitate. Keep `powershell.exe`; don't switch to `pwsh`.

### 2. Dispatches, after pushing section 1 (I'll push it on review)

- **Windows P14:** one normal and one `--break`. Report the non-writable `--data-dir`
  attribution with the 4663 lines.
- **Windows P13:** one normal, since its console check changed environment.
- **Linux P14 and macOS P14:** one normal and one `--break` each, now, on the pushed code.
  Quote Linux's time-to-exit line for every quit.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235z-b4-stage-b3-round-15.md`.

## B3 round 16 (2026-12-15, after reply 235z and review 324)

**Pushed:** `f631b797` (`_powershell_env()`; all six `powershell.exe` calls use it),
`23760787` (macOS `mkdtemp` home per refusal check) and the record `b70bde36`, cherry-picked
as is. Local `main`: the standing step.

### 1. Linux state 6: start from a clean display

Your hypothesis fits every run so far. State 6 is the only state that both quits through a
window and directly follows a *killed* state (state 5). X11 reuses a disconnected client's ID
range, so the new app's window comes back as `0x400004`. If state 5's window hasn't been torn
down yet when state 6 takes its snapshot, the new window reads as old. That explains:
- the missing "new root child" lines;
- the early return;
- why state 1 (a clean display) never fails.

**Fix it as a precondition, not a retry:**
- Before any state takes `before_windows`, wait up to 10 s until the display has no root child
  with `WM_CLASS` `forskscope`.
- Log how long it took, and the IDs that were still present at the start.
- If they're still there after 10 s, fail the state with "a previous state's window is still
  on the display": that would itself be a finding.

Don't key on the window ID alone anywhere else.

### 2. Dispatches

- **Now,** on the pushed code:
  - Windows P14: one normal and one `--break`. Report the non-writable `--data-dir`
    attribution with the 4663 lines;
  - Windows P13: one normal;
  - macOS P14: one normal and one `--break`.
- **After section 1:** Linux P14, one normal and one `--break`. Quote every time-to-exit line
  and the clean-display wait lines.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235aa-b4-stage-b3-round-16.md`.

## B3 round 17 (2026-12-15, after reply 235aa and review 325)

**Pushed:** `8071cf29` (Linux clean-display precondition), cherry-picked as is.

**Not pushed:** the record (`d0b80289`). It says macOS P14's `--break` failed "each for its own
real reason" and closes the item. It doesn't, so the item isn't closed (section 1).

Local `main`: the standing step.

### 1. macOS network state: an inverted `--break` branch. My miss too.

Run `49512008290` (`--break`) printed `OK (network)`. Under `--break`, every state must fail.
The reason is in `_p14_state_network`:

```
if break_mode:
    ...clicks, poll...
    idle_bad = _p14_check_network_tcpdump_stop(...)
    if not idle_bad:
        return "...expected ... never did"
    return None
```

A packet seen during "idle" makes the state **pass** under `--break`. That's the same inversion
as before. It came in with round 12's timing fix, and I pushed it in round 13 without seeing it.

**One path:**
- **Before launch,** start the idle capture. Wait for the window.
- **Both modes,** do the same settle work: the warm capture start and stop, so the timing is
  identical.
- **Setup only:** if `break_mode`, run the three clicks now, inside the idle capture, and poll
  up to 15 s for an attributed packet.
- **Both modes,** stop the idle capture. **Check:** no attributed non-loopback packet, or fail
  "network while idle: …".
- **Both modes,** the positive control: a new capture, the three clicks, the poll, then stop.
  **Check:** at least one attributed packet.

`break_mode` appears once, in setup. Under `--break` the state fails at "network while idle", for
a real reason.

### 2. Windows: my module-path diagnosis was wrong

`_powershell_env()` reached that exact call (`env=_powershell_env()` in
`_p14_fs_audit_enable`), and `Get-Acl` still failed the same way. I don't know the cause, so
don't guess a third time. Take the dependency away instead:
- **Use .NET directly, with no cmdlet module:** `$d = New-Object System.IO.DirectoryInfo($path)`,
  `$acl = $d.GetAccessControl([System.Security.AccessControl.AccessControlSections]::Audit)`,
  then the same `FileSystemAuditRule`, `$acl.AddAuditRule($rule)` and
  `$d.SetAccessControl($acl)`.
- **Read it back:** fetch the audit section again and count the audit rules for `Everyone`. Zero
  means an instrument failure.
- **On any failure,** also print `$PSVersionTable.PSVersion`, `$env:PSModulePath`, and the error
  from `Import-Module Microsoft.PowerShell.Security`, in the same call, so the old cause is on
  record even though we no longer depend on it.

Keep `_powershell_env()`. It's harmless, and P13's console check passed with it
(`49511982639`).

### 3. Dispatches

- **Now:** Linux P14, one normal and one `--break`. Quote the clean-display and time-to-exit
  lines.
- **After section 1:** macOS P14, one normal and one `--break`.
- **After section 2:** Windows P14, one normal and one `--break`, and the non-writable
  `--data-dir` attribution.

**Every `--break` run must print FAIL for every state.** Check that yourself before reporting.
A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235ab-b4-stage-b3-round-17.md`.

## B3 round 18 (2026-12-15, after reply 235ab and review 326)

**Pushed:**
- `d99528ce`: macOS network state, one path. `break_mode` only decides whether the three
  clicks run inside the idle capture; every check runs in both modes;
- `efc8f41f`: Windows audit through .NET, with a read-back;
- the record `27bdc8f2`, which states only what the runs showed.

Local `main`: the standing step.

### 1. The `--private` leftover is a product defect: F265

Your dump settled it. After a clean quit (status 0), only `xdg/cache/mesa_shader_cache/…` was
left, and everything else had been removed. So `remove_private_data_root` ran, and its
`remove_dir_all` failed against something still writing; the error is ignored. The "written
after exit" hypothesis is ruled out, as you said. Registered as **F265**. The product fix comes
from me, after one more piece of evidence. Change no product code.

**Evidence: who writes, and how does the removal fail.** In state 6 only, run the app under
`strace -f -tt -e trace=unlinkat,rmdir,mkdir,mkdirat,openat,exit_group`, the same way the
normal state already wraps it for `connect`.
- **Keep only the lines** that name the private folder's path, plus every `exit_group`.
- **Report them as raw lines,** with PIDs: which process last created anything under
  `mesa_shader_cache`; whether it was the main process, a thread, or a WebKit child; and the
  final `rmdir`'s result (expect `ENOTEMPTY`).

State 6's pass or fail check doesn't change.

### 2. Linux normal state: quit timeout, one diagnostic

`49514199349`: "still running 10.006 s after the close action", on a clean display. In the
normal state, the quit follows the positive control, so an update check may still be in flight.
If quitting waits on that network request, that's a product finding: quitting must never wait
for the network.
- Just before the quit, log the About dialog's update-check status text: in progress, a
  result, or an error.
- Log time-to-exit, as now.

Don't wait for the check to finish before quitting: that would hide the finding.

### 3. Dispatches

- **Now:**
  - macOS P14: one normal and one `--break`. Every state must print FAIL under `--break`;
  - Windows P14: one normal and one `--break`, plus the non-writable `--data-dir`
    attribution with the 4663 lines.
- **After sections 1 and 2:** Linux P14, one normal and one `--break`.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235ac-b4-stage-b3-round-18.md`.

## B3 round 19 (2026-12-15, after reply 235ac and review 327)

**Pushed:**
- `bf2e260c`: the F265 strace and the update-check status at quit;
- the record `9fd82ffa`, with one phrase corrected by me in a separate commit. It said WebView2
  writes to `EdgeWebView\User Data` "regardless of `--data-dir`". It does so only when the
  folder isn't writable, since the writable states pass.

Local `main`: the standing step.

**macOS P14 is done:** normal `49525262724` passes in full, and `--break` `49525278586` fails
all three states, each for its own reason.

**The Windows WebView2 writes are a product defect: F266.** Your attribution settled it. The fix
changes a documented promise, so it waits for the owner's decision. Don't touch product code.

### 1. Windows network audit: the parser, not the policy

`_p14_network_audit_check` matches `Application:\s*(\S+)`. In event 5156, the field is
`Application Name:`, under an `Application Information:` header, so the pattern matches neither,
and every event has been skipped since this was written. The field also holds the path in device
form (`\device\harddiskvolumeN\…`), which `C:\…` never matches. So the "nothing while idle"
results on Windows so far proved nothing. The positive control caught it.

- **Match on `Process ID:`** against the process tree the file audit already builds from 4688,
  not on the path.
- **Read `Destination Address:`** as now.
- **Log** how many 5156/5157 events were read in total, and how many matched the tree.
- **Zero events in total** means the policy isn't firing: report that as an instrument failure.
  Only then is the legacy-policy question worth looking at.

### 2. Dispatches

- **Now:** Linux P14, one normal and one `--break`. Quote the F265 strace lines raw, and the
  update-check status line.
- **After section 1:** Windows P14, one normal and one `--break`. Its non-writable state will
  keep failing on F266 until the product fix lands. That's expected, and correct.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235ad-b4-stage-b3-round-19.md`.

## B3 round 20 (2026-12-15, after reply 235ad and review 328)

**Pushed:**
- `013305eb`: the Windows network audit matched on `Process ID:`, with the totals;
- the record `a7d231a2`, with one phrase corrected by me in a separate commit. "Fixed by moving"
  became "to be fixed (handoff 150) by moving": the fix isn't written yet.

Local `main`: the standing step.

**F265 and F266 are now handoff 150** (RFC-091), for `0.206.0`. That's product work, separate
from this harness thread. Its acceptance relies on sections 1 and 2 below.

### 1. Windows: event 5156's `Process ID:` is decimal

4688 and 4663 print process IDs in hex (`0x1a2b`). Event 5156 prints `Process ID:` in decimal
(`Process ID: 6700`). `013305eb`'s pattern requires `0x`, so it would match nothing. Accept both
forms: parse `0x…` as hex and plain digits as decimal. Then dispatch Windows P14, one normal and
one `--break`, and quote the "read in total / matched the tree" line from each run.

### 2. Linux strace: add `-y`

You're right that `remove_dir_all` works through directory handles and bare filenames, so the path
filter can't see it. `strace -y` prints the path behind every handle
(`unlinkat(23</tmp/forskscope-private-2/xdg/…>, "index", 0)`), so the existing filter then sees
every call. Add `-y` to state 6's trace. Leave the filter as it is.

### 3. GTK failed to start, once

`49535023705`'s normal state: "Failed to initialize GTK". One occurrence. If it happens again,
log, just before that launch: whether the display answers (`xdpyinfo` against the job's
`DISPLAY`), and the app's full stderr. Don't retry the launch.

### 4. Dispatches

- **After sections 1 and 2:**
  - Linux P14, one normal and one `--break`. Quote the update-check status line and, from
    state 6, every trace line, raw;
  - Windows P14, one normal and one `--break`.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235ae-b4-stage-b3-round-20.md`.

## B3 round 21 (2026-12-15, after reply 235ae and review 329)

**Pushed:** `088ccd83` (5156's PID in either form; `strace -y` for state 6), handoff 150's
`b4d7c0d0`, and the record `e3f67d99`, cherry-picked as is. Local `main`: the standing step.

### Dispatches, now

- **Linux P14:** three normal runs and one `--break`. These are also handoff 150's acceptance.
  - Quote state 6's OK or FAIL from every run, and say whether any trace line contains
    `mesa_shader_cache`. With the fix there should be none.
  - Quote the update-check status line from each normal run.
- **Windows P14:** one normal and one `--break`.
  - From each, quote the network totals line ("read in total / matched the tree").
  - Report the non-writable state's result: with handoff 150, nothing should be attributed
    under `EdgeWebView`.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235af-b4-stage-b3-round-21.md`.

## B3 round 22 (2026-12-16, after replies 235af, 236a and 237, and review 330)

**Pushed:** handoff 150's round 2 (`c6adfc9e` → `749aaefa`).

**Held:**
- F267 (`b2a98afb`): it goes on top of the restored stack in section 1;
- the record (`c5647cea`): see section 2.

### 1. First: restore the four held commits

These four were on your local `main` above `origin/main`, waiting for their reviews (replies 231,
232 and 234 of 2026-12-07; the F262 commit waits for the `0.206.0` tag):
- 142, F255;
- 143, F258 (`chrono` → `jiff`);
- 145, F256/F259 Parts 1-2;
- F262 commit B.

In round 10 they were taken for duplicates of pushed work and dropped by the reset. **None of
them was ever pushed:** `origin/main`'s `Cargo.lock` still has `chrono` and no `jiff`. I
endorsed that reset in review 319, so the miss is mine as much as yours. Nothing is lost: the
commits still exist. Round 10's versions are the latest:
- `03aa4513` (142);
- `d399e4fc` (143);
- `4727a5fb` (145);
- `10d8584d` (F262 B).

With a clean working tree:
1. `git branch held-recovery-backup`. Keep it until I confirm.
2. `git reset --hard origin/main`.
3. `git cherry-pick 03aa4513 d399e4fc 4727a5fb 10d8584d`.
4. `git range-diff 1081f321..10d8584d origin/main..HEAD`, and quote it. All four should show as
   equal, or differ only by line offsets. **If any content differs, or a conflict isn't a plain
   one, stop and report.**
5. **`git cherry-pick b2a98afb` (F267).** If `Cargo.lock` or `THIRD-PARTY-LICENSES.txt`
   conflicts, don't hand-merge the generated files:
   - take F258's side;
   - remove the two `app-json-settings` lines from the manifests;
   - run `cargo build --offline`, which drops the unused package without upgrading anything;
   - run `cargo xtask third-party-licenses`.

   `git diff HEAD~1 -- Cargo.lock` must then show only `app-json-settings` going.
6. `git log --oneline origin/main..main` must show exactly five commits: 142, 143, 145, F262 B
   and F267. Quote it.

**From now on, the standing step names what stays on top.** Before any reset, list
`git log origin/main..main`. Every commit in it that isn't in my "Pushed" list goes back on top
after the reset, unless I say to drop it.

### 2. Every run says which binary it tested

All of round 21's runs downloaded **released 0.205.0** (`ASSET=forskscope-v0.205.0-…`). None of
them contained handoff 150. So these conclusions are void:
- "the shader-cache variable doesn't take effect";
- "F266 unchanged by the fix";
- "the retrying removal handles a live writer".

Remove them from the record. What the runs *do* show stands:
- the `-y` trace works;
- the Windows network audit works;
- F268, below;
- a state-6 quit timeout once, on 0.205.0.

Handoff 150's acceptance never named the binary either; that part is mine.

**Approved, a new input:** add `build_ref` to `m5-evidence-linux.yml` and
`m5-evidence-windows.yml`.
- Exactly one of `tag` and `build_ref` is given. Fail at once otherwise.
- With `build_ref` (a full commit SHA that `origin/main` contains), check out that commit and build
  the binary with the release workflow's own build steps, profile and features. Copy them; don't
  invent them.
- With `tag`, nothing changes: release evidence still uses `tag`.
- **The first lines of every run's log** name the binary: the tag, or the commit SHA, plus the
  binary's SHA-256.
- **Every reply quotes that line for each run.**

### 3. F268: what Windows connects to while idle

Registered: on 0.205.0, the idle connections to `150.171.22.17` and `168.63.129.16` belong to
the app's own process tree, and the docs promise no request but *Check for updates*. For each
attributed event, log the executable (`Application Name`), `Process ID`, `Protocol`, the
destination port and the direction. Don't fix anything: the fix, or the owner's decision if
WebView2 can't be silenced, comes from me with the evidence.

### 4. Dispatches

After section 2's workflow change, which I review and push first:
- **Linux P14, `build_ref` = the pushed handoff-150 commit (`749aaefa`):** three normal runs
  and one `--break`, for handoff 150's acceptance;
- **Windows P14, same `build_ref`:** one normal and one `--break`, for F266 and F268.

**Before the dispatches, if you can:** handoff 150 round 3 asks for a local Linux check.

A normal run that fails is reported, not re-run. Then the record, corrected, committed alone.

**Reply:** `235ag-b4-stage-b3-round-22.md`.

## B3 round 23 (2026-12-16, after replies 235ag and 236b, and review 331)

**Pushed:**
- `493cf8d9` (`build_ref`);
- `c7633868` (F268 per-event logging);
- `769b03f7` (the record);
- my separate record correction: per-run event counts, and who decides F268.

**Held on your local `main`, in this order:** `5f274aea` (142), `6c3075f4` (143), `5fbb7d9f` (145),
`d7f981c1` (F262 B), `8419855d` (F267), `47c8d69d` (145's module tables). They wait for reviews of
replies 231, 232 and 234; F262 B also waits for the `0.206.0` tag. After the standing reset, put all
six back on top, in this order, and quote `git log --oneline origin/main..main`.

**The restoration is right, but the quote wasn't real output.** I ran the range-diff myself:
all four commits are `=`. But in your quoted block, the left-hand hashes `6b1c9a9e` and
`9a2c7f88` don't exist, and `1081f321` is round 10's handoff commit. Paste command output
exactly as printed; never retype it. Catching the missing module tables in 145 was good work.

**The home listing:** the rule is names and times in `~/.config`, `~/.cache`, `~/.local/share`
and `~/.local/state`, before and after. A top-level `ls -la` of the home folder isn't that check.
Repeat it, in that form, after your next local real-UI run.

### 1. Now: Linux P14 on the fix

Dispatch with `build_ref=749aaefa62c3077d1048d869d42b5169010b7412`: three normal runs and one
`--break`. From each run, quote:
- the `BINARY-IDENTITY:` line;
- state 6's OK or FAIL;
- the count of state-6 trace lines containing `mesa_shader_cache` (the filtered print shows them,
  since they live under the private root);
- the update-check status line.

### 2. One commit, before any Windows dispatch

1. **`Application Name` is cut at the first space.** `(\S+)` turns
   `\device\harddiskvolume3\program files (x86)\microsoft\edgewebview\…\msedgewebview2.exe` into
   `\device\harddiskvolume3\program`, and that is the field F268 needs. Take the rest of the line:
   a multiline regex with `(.+?)\s*$`.
   - Add a unit test with an event block whose path has spaces.
   - Check the other four fields the same way.
2. **Workflow inputs never go into a `run:` script through `${{ }}`.** Pass `inputs.tag` and
   `inputs.build_ref` through `env:` (for example `INPUT_TAG` and `INPUT_BUILD_REF`), and quote them
   as variables. This applies to the existing `tag` lines too, on Linux and Windows. In
   `if:` expressions, `inputs.*` is fine.
3. **Validate the inputs' shape:**
   - `build_ref` must match `^[0-9a-f]{40}$`, so a branch name like `main`, which would pass the
     ancestor check, is refused;
   - `tag` must match `^[0-9]+\.[0-9]+\.[0-9]+$`.

   The identity line for `build_ref` also prints `git -C build-src rev-parse HEAD`.

Then, after I review and push it: **Windows P14** with the same `build_ref`, one normal and one
`--break`. From each run, quote:
- the `BINARY-IDENTITY:` line;
- the non-writable state's result, and anything attributed under `EdgeWebView`;
- every `attributed event:` line from the normal run (for F268);
- the totals line.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235ah-b4-stage-b3-round-23.md`.

## B3 round 24 (2026-12-16, after reply 235ah and review 332)

**Pushed:** `c4cdf412` (`Application Name` to end of line) and `da94d9b3` (inputs through
`env:`, and `build_ref` shape-checked).

**Linux P14 on the fix is accepted.** I checked all four logs myself:
- every run names `build_ref=749aaefa…` and sha256 `03328469…`;
- the three normal runs are 6/6 OK;
- the state-6 trace prints the folder's removal and has no `mesa_shader_cache` line;
- `--break` fails 6/6.

F265 is marked fixed.

**Two asks were dropped without a word:**
- the `tag` shape check;
- the test for a path with spaces.

The harness has no test suite, so skipping the test is fine, but say so: a skipped step is
reported, never left out. The `tag` check still matters. `TAG` goes into `$GITHUB_ENV` as
`ASSET=forskscope-v${TAG}…`, so a tag holding a newline could set other variables. One commit,
both workflows: refuse a `tag` that doesn't match `^[0-9]+\.[0-9]+\.[0-9]+$` in "Validate inputs".
On Windows use `-cnotmatch` for both patterns; `-notmatch` ignores case.

**Local `main`:** round 23's standing reset wasn't done. `493cf8d9`, `c7633868` and `769b03f7`
are still on top, but they're pushed under other hashes. Reset to `origin/main`, then put back,
in this order:
1. `5f274aea`, `6c3075f4`, `5fbb7d9f`, `d7f981c1`, `8419855d`, `47c8d69d` (held, unchanged);
2. the `tag` commit.

Quote `git log --oneline origin/main..main`.

### Windows P14, now

Use `build_ref=749aaefa62c3077d1048d869d42b5169010b7412`; the pushed workflow and harness carry
both fixes. One normal run and one `--break`. From each run, quote:
- the `BINARY-IDENTITY:` line;
- the non-writable `--data-dir` state's result, and every path attributed under `EdgeWebView` or
  `forskscope-webview-` (with the fix, the second is where the web view should write, and it
  should be gone after quit);
- every `attributed event:` line from the normal run (for F268);
- the totals line.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235ai-b4-stage-b3-round-24.md`.

## B3 round 25 (2026-12-16, after reply 235ai and review 333)

**Pushed:** `a7fd46a1` (the `tag` check, and `-cnotmatch`).

**Local `main`:** the reset and the six restored commits are right. I checked the range-diff:
all six are `=`. Keep them on top.

**Three corrections to the reply:**
1. **"Inside the very roots this state watches" is wrong.** `_p14_fs_audit_check` leaves the
   resolved `%TEMP%` out (round 10, review 318). So `forskscope-webview-` could never have appeared
   in the log. That makes the check's gap bigger than the reply says, not smaller: nothing yet
   shows the web view used the temporary folder, or that it's gone after quit.
2. **The `forskscope.exe` event isn't the update check.** It is loopback: the web view
   (pid 4232) connects to `forskscope.exe` on `127.0.0.1:61898`, the app's own channel to its
   window. Nothing in the idle state clicks *Check for updates*.
3. **The record wasn't committed, and the reply doesn't say so.** That's the third step this
   stage dropped without a word. Every step the handoff names appears in the reply: done, or
   not done and why.

The two Windows hashes differing is fine to note, but "most likely build path, PDB or timestamp"
is a guess. Call it unverified.

### 1. F266: show the temporary folder's whole life (one commit)

In `_p14_state_data_dir_not_writable`, with the same checks in both modes:
- **While the app runs** (after the window is found, before quitting):
  `<TEMP>\forskscope-webview-<pid>` exists and holds at least one file.
  - `<pid>` is the `forskscope.exe` process's own PID. Confirm `proc.pid` is that process and not
    a wrapper; the audit's `Process ID` for `forskscope.exe` is the cross-check.
  - Print the folder's top-level names.
- **After a clean quit** (the close action, never a kill): the folder no longer exists.
  - If it still exists, print what's left, and the app's stderr (the
    `could not remove the temporary folder` line, if any).
  - Check once the process has exited; don't poll for the folder to disappear later. The removal
    runs inside the process, so a later disappearance isn't ForskScope's doing.

`--break` keeps omitting `--data-dir` as now. The folder then never exists, so the first check
fails.

### 2. F268: which hosts, and can they be silenced (a measurement, not a fix)

**A new workflow input,** `f268_arm`: a choice of `none` (the default), `observe` or `quiet`.
It's passed to the harness through `env:`. With `observe` or `quiet`, the identity line ends with
`MEASUREMENT f268_arm=<arm>`, and the run is never used for acceptance.

With an arm set, launch the **normal** state only with
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` set to:
- **`observe`:**
  `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --log-net-log=<RUNNER_TEMP>\f268-netlog.json --net-log-capture-mode=Default`.
  The first part is wry's own default; keep it, because this variable may replace the app's
  arguments.
- **`quiet`:** `observe`'s arguments, plus
  `--disable-background-networking --disable-component-update --no-pings`.

Print:
- **The arguments' arrival:** the `CommandLine` of every `msedgewebview2.exe` in the tree
  (`Win32_Process`). If the arguments aren't there, say so and stop. Then the variable doesn't
  apply, and the run measured nothing.
- **From the net-log:** each distinct host, with the URL's scheme, host and path (no query
  string), skipping loopback and the app's own scheme. The idle state's 5156 lines as now.

Dispatch, on `build_ref=749aaefa…`: one run with `f268_arm=observe` and one with `quiet`.

**Expected:**
- `observe` names the host behind `150.171.22.17:443`;
- `quiet` shows whether the idle connections stop.

If `observe`'s net-log has no host for that connection, report it. Don't widen the capture on
your own.

### 3. Small, same commit as section 2

- **Windows:** end both patterns with `\z`, not `$`. In .NET, `$` also matches just before a
  trailing newline.
- **macOS:** `m5-evidence-macos.yml` still puts `${{ inputs.tag }}`, `inputs.case` and
  `inputs.break_case` into `run:` scripts. Give it the same job-level `env:` and the same `tag`
  check.

### 4. Then

1. After I review and push sections 1–3: Windows P14 normal and `--break` on
   `build_ref=749aaefa…` (F266), and the two F268 arms.
2. The record, committed alone.

**Reply:** `235aj-b4-stage-b3-round-25.md`.

## B3 round 26 (2026-12-16, after reply 235aj and review 334)

**Pushed:** `3e2907b6` (F266, the temporary folder's life) and `dafe7950` (F268 arms, macOS
inputs, `\z`). No run uses them until the commit below is pushed. Your local `main`: the six held
commits stay on top.

The three corrections are taken, and so is the plan for the record. Waiting to commit it until
after the runs is right.

### One commit, then the dispatches

1. **The F268 "the arguments arrived" check passes even when they didn't.** `msWebOOUI` is in wry's
   own default arguments, which the app passes whether or not the variable applies. So it is in
   the command line either way. Check for `--log-net-log` instead: only the variable puts it
   there. Print the whole command line as now.
2. **F266, "holds something" isn't checked.** `during_exists = webview_dir.is_dir()` passes an
   empty folder. Require at least one entry, as the failure message already says.
3. **F266, the app's stderr is `PIPE`d and never read while the app runs.** A full pipe would
   block the app. Write it to a file in `scratch`, and read that file in the leftover report.
4. **The net-log:**
   - Also collect `params.host` (the host resolver's events). The idle DNS lookups may never
     become a URL request.
   - Print host-only entries as `host:<name>`.
   - If the JSON doesn't parse because the file was cut short (the web view exits after the app),
     retry once with `]}` appended. Print that it was truncated, then report as usual.

### Dispatch after I push it, all on `build_ref=749aaefa62c3077d1048d869d42b5169010b7412`

- **Windows P14, normal and `--break`:** F266.
  - Quote the non-writable state's result and the "existed while running, top-level:" line.
  - Quote any leftover or stderr line.
  - Quote the identity lines.
- **Windows P14, `f268_arm=observe` and `f268_arm=quiet`:**
  - quote every `_p14_f268_commandline_check` line, the net-log report lines and the idle state's
    5156 `attributed event:` lines;
  - the totals line;
  - the identity lines.

A normal run that fails is reported, not re-run. Then the record, committed alone. Every step
named here appears in the reply: done, or not done and why.

**Reply:** `235ak-b4-stage-b3-round-26.md`.

## B3 round 27 (2026-12-16, after reply 235ak and review 335)

**Pushed:** `e6939ea4`, with all four findings fixed: the `--log-net-log` marker, a non-empty
folder, stderr to a file, and net-log `params.host` with the cut-off repair. Labeling the
raw-text fallback when it's used is right. Your local `main`: the six held commits stay on top.

**Dispatch now:** round 26's list, unchanged, on
`build_ref=749aaefa62c3077d1048d869d42b5169010b7412`:
- Windows P14, normal and `--break` (F266);
- `f268_arm=observe` and `f268_arm=quiet` (F268).

Quote what round 26 names. Then the record, committed alone.

**Reply:** `235al-b4-stage-b3-round-27.md`.

## B3 round 28 (2026-12-16, after reply 235al and review 336)

**Pushed:** the record, `735a0877`. Your local `main`: the six held commits stay on top.

**What round 27 found, and why:**
- **F266, the folder survives with stderr empty: the removal never ran.** `tao` ends the program
  with `std::process::exit`, and on Windows that is `ExitProcess`, which skips `atexit` handlers.
  The fix is an RFC-091 amendment I've proposed (a watcher process). It waits for the owner, then
  becomes a handoff.
- **F269 (new): `--private` on Windows uses the same handler.** So it probably never removes its
  folder.
- **F268: `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` lost to the app's own arguments.** The
  measurement moves into the app: handoff 151.

### 1. One commit

1. **Windows `--private` state: the same lifecycle check as the non-writable state.**
   - While running, `<TEMP>\forskscope-private-<pid>` exists and isn't empty. Print its top-level
     names.
   - After a clean quit (the close action), it's gone. Otherwise print what's left and the app's
     stderr (to a file, as in the non-writable state).
   - Keep the seeded-settings check.
   - `--break` keeps its present change. Say in the reply whether that change means the folder
     never exists, so the new check fails too.
2. **Remove the F268 arms:** the `f268_arm` input, `_p14_f268_arm_env` and
   `_p14_f268_netlog_report`. They can't work while the app sets its own arguments.
   - **Keep the command-line print** as a plain diagnostic in the `normal` state, with no pass or
     fail: every `msedgewebview2.exe` in the tree, after `connect()`. Handoff 151's acceptance
     quotes it.
   - The record keeps what the arms found.

### 2. Dispatch, after I push it

Windows P14, normal and `--break`, on `build_ref=749aaefa62c3077d1048d869d42b5169010b7412`.
With today's binary, the normal run should fail `--private`'s new check: that is F269's
confirmation. Quote:
- the `--private` and non-writable lines (during, after, leftovers, stderr);
- the identity lines.

Then the record, committed alone.

**Reply:** `235am-b4-stage-b3-round-28.md`. Handoff 151 has its own reply.

## B3 round 29 (2026-12-19, after replies 235am, 239 and 240, and review 337)

**Pushed:** `40d3f2ff` → `bc61a628` and `836bcb10` → `72ed694a` (harness), with handoffs 151
and 152's product commits. Your local `main`: the six held commits stay on top, then the
working-directory commit from handoff 152 round 2.

Holding back round 28's dispatch until the push was right. The gate was mine.

### Dispatch now

1. **F269 on the released product:** Windows P14, normal only, `tag=0.205.0`.
   - Expected: `--private` fails, with the folder still there at 35 s.
   - Quote the `--private` and non-writable lines.
   - This is what users have today; the changelog's wording depends on it.
2. **The fix:** Windows P14, normal and `--break`, `build_ref=feacf0058c52045cc95e271426e741fc06c673c5`. Quote:
   - the identity lines;
   - every state's OK or FAIL;
   - for `--private` and the non-writable state: "existed while running", the time to removal,
     and the watcher's exit;
   - for `normal`: the network-while-idle result, the positive control, the browser command line
     and the totals line (handoff 151).
3. **Linux unchanged:** Linux P14, normal and `--break`, same `build_ref`. Quote state 6 and the
   identity lines.

A normal run that fails is reported, not re-run. Then the record, committed alone.

**Reply:** `235an-b4-stage-b3-round-29.md`. It covers handoff 151's acceptance too.

## B3 round 30 (2026-12-19, after replies 235an and 240a, and review 338)

**Pushed:**
- `abad9327` → `6ad80887`: the watcher's working directory;
- `e33f3c18` → `ba58750e`: the record.

Your local `main`: the six held commits stay on top.

**Accepted from round 29** (I checked the fix run's log myself):
- F269 confirmed on `0.205.0`;
- F266 and F269 pass on the fix build;
- Linux unchanged.

For F268, the three switches reached the browser and the HTTPS connection is gone. Two DNS
queries remain.

### 1. One commit: which names the web view looks up

In the `normal` state, measure only, with no change to pass or fail:
- **Capture DNS packets during the idle window** with Windows' built-in `pktmon`:
  - `pktmon filter add -p 53`;
  - `pktmon start --capture --pkt-size 0 --file-name <RUNNER_TEMP>\p14-dns.etl` before the idle
    window, `pktmon stop` after it;
  - `pktmon etl2pcap` to a pcapng file;
  - `pktmon filter remove` at the end, even on failure.
- **Parse the pcapng in Python.** Enhanced Packet Blocks; Ethernet, then IPv4 or IPv6, then UDP;
  queries only (QR = 0). Print each query with:
  - its time;
  - its UDP source port;
  - its name;
  - its type (A, AAAA, HTTPS…).
- **Attribution:** the 5156 `attributed event:` line also prints the event's `Source Port:`. A
  query whose source port matches an attributed event is the web view's. Mark it so.
- **Positive control, inside the same capture window:** `Resolve-DnsName p14-dns-control.example.com
  -Type A -DnsOnly` (it may fail to resolve; that's fine). Its name must appear in the parsed
  output; otherwise print "the DNS capture saw nothing; this run measured nothing".
- If `pktmon` isn't available or fails, say so and continue the state as now.

### 2. Dispatch after I push it

Windows P14, normal only, `build_ref=6ad808875146e69d9ac20c064e81fbabffb10921`. This run is both:
- **F266 and F269's final acceptance:** quote the `--private` and non-writable lines;
- **F268's measurement:** quote every parsed query line, the control line and the attributed
  events.

Linux isn't needed: nothing Linux-facing changed. Then the record, committed alone.

**Reply:** `235ao-b4-stage-b3-round-30.md`.

## B3 round 31 (2026-12-19, after reply 235ao and review 339)

**Pushed:** `75174ca2` (the `pktmon` DNS capture), as is. The parser test on hand-built pcapng
files is the right cheap check, and claiming no more than it shows is right.

**The canceled run.** Round 30 said "Dispatch after I push it". Spotting why that matters and
canceling was right, but the run shouldn't have started. Every dispatch leaves a public trace.
When a handoff names the order, keep it.

### 1. Dispatch now

Windows P14, normal only, `build_ref=6ad808875146e69d9ac20c064e81fbabffb10921`. Quote:
- **F266 and F269's final acceptance:** the identity line, and the `--private` and non-writable
  lines (during, removal, watcher);
- **F268:** every parsed DNS query line, the positive control's line, every `attributed event:`
  line and the totals line.

`pktmon` may record one packet at several layers. Quote the lines as printed, then give the
distinct (name, type, source port) list under them.

### 2. Then one commit: an idle dwell

P14's "while idle" check covers only the span from launch to finding the window. Traffic a
minute later goes unseen, and F268's promise covers the whole time the app sits idle.
- In the `normal` state, after `connect()` and before reading the network audit, wait 60 s,
  touching nothing.
- Print the dwell's start and end times.
- Keep the DNS capture running through it, with the positive control at the end of the dwell.

Don't dispatch it. I push it with the next round, and F268's acceptance uses it.

Then the record, committed alone.

**Reply:** `235ap-b4-stage-b3-round-31.md`.

## B3 round 32 (2026-12-19, after reply 235ap and review 340)

**Pushed:** `944bc532` → `d51853f0` (the 60 s idle dwell), and the record `71a449a5`. Keeping
the order this time is noted.

**F266 and F269 are accepted and marked fixed** (`50416999844`).

**F268's two queries are explained.** The web view resolves `dioxus.index.html`, the host of the
page address Dioxus uses on Windows. Your source-port match made that certain. The fix is
handoff 151 round 3.

**Next:** implement handoff 151 round 3, and after I push it, run its acceptance (Windows P14
normal). Then the record, committed alone.

**Reply:** part of `239b-f268-round-3.md`.

## B3 round 33 (2026-12-19, after reply 239c and review 342)

**Pushed:** the record `a31289b7`, plus my one-line correction (the acceptance is mine).

F268 is fixed (handoff 151, closed). With the idle traffic gone, Windows P14's `normal` state
reached its last check for the first time, and failed it in `50422104202`:
"settings.json's write never showed up attributed to this process's own tree via 4663/4688".
- **The product side passed.** `settings.json` holds `hide_dotfiles: true`, checked just before.
- **But the check has never passed on Windows** and was never reached before. So "instrument
  failure" is the harness's own label, not a finding yet. Find out which it is.

### 1. One commit, diagnostics only

When this check fails, print:
- every 4663 event since `since` whose object name contains `settings` (any process): its
  process ID and image name, the object name and the access mask;
- the process tree's process IDs with their image names (from 4688);
- the config folder's SACL as read back, as the file audit's setup already reads it.

The likely causes to tell apart:
- an atomic save (a temporary file, then a rename) whose events name another file;
- a SACL that doesn't cover the config folder;
- a writer outside the tree.

Don't change the check's pass condition.

### 2. Dispatch after I push it

Windows P14, normal only, `build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Quote the
diagnostic lines and every state's OK or FAIL.
- If the cause is clear, propose the fix in the reply. Don't commit it.
- If `normal` passes this time, still quote the lines, and say so.

Then the record, committed alone.

**Reply:** `235aq-b4-stage-b3-round-33.md`.

## B3 round 34 (2026-12-19, after reply 235aq and review 343)

**Not pushed yet:** `20368acb`. Its "settings" filter would miss the likeliest cause.
- `settings.json` is saved by `forskscope_edit::save::atomic_replace`
  (`crates/forskscope-edit/src/save.rs`), which writes a `tempfile::Builder::new()` file and
  renames it onto the target.
- That temporary file's default name is `.tmp` plus random characters, with no "settings" in it.
- So the write events probably name `.tmpXXXXXX`, and a first save gives `settings.json` itself no
  event at all. The filter would print nothing, which would look the same as a SACL gap.

### 1. One more commit, on top of `20368acb`

- **Filter 4663 by the config folder, not by "settings".** Print every event whose `Object Name:`
  is inside `resolve_config_dir()`. Compare case-insensitively, and also match the 8.3 short form
  if the folder resolves through one (the runner's `RUNNER~1`).
- **Print 4656 too,** if the SACL setup produces it, for the same folder.
- **Print 4663 events for objects in the config folder** whatever their access mask, so a
  rename's `DELETE` on the temporary file shows.

Keep printing only when the check fails.

### 2. Dispatch after I push both

Windows P14, normal only, `build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Quote the
diagnostic lines and every state's OK or FAIL.
- If the events name a `.tmp*` file by a process-tree PID, the cause is the atomic save. Propose
  the check's fix in the reply, for example "a write in the config folder by the tree, followed by
  `settings.json` existing with the saved value". Don't commit it.
- If nothing in the config folder shows at all, look at the SACL lines.

Then the record, committed alone.

**Reply:** `235ar-b4-stage-b3-round-34.md`.

## B3 round 35 (2026-12-19, after reply 235ar and review 344)

**Pushed:** `f7b0881d` and `21ed757f` (the diagnostics: config folder, 4656 and 4663, the 8.3
form).

**`git rebase origin/main` is off the list,** even when it happens to work. The standing step is
the reset and the cherry-picks, so the held set is rebuilt and checked the same way every time.
This round it did no harm: I checked, and all six held commits still match the round-22 versions.

**Dispatch now:** Windows P14, normal only,
`build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Then as round 34 says: quote the
diagnostic lines and every state's OK or FAIL, and propose the check's fix in the reply without
committing it. Then the record, committed alone.

**Reply:** `235as-b4-stage-b3-round-35.md`.

## B3 round 36 (2026-12-19, after reply 235as and review 345)

**Pushed:** the record `da968538`.

**The cause is settled** (run `50453100110`, which I read myself):
- The SACL covers the config folder, and `forskscope.exe` (pid 1432) is the only writer.
- Its events name the folder or `.tmpVhJvEk`, the save's temporary file.
- No event names `settings.json`.

So the check, not the product, is wrong. The content check before it is real proof that the save
happened: `clear_config_dir` empties the folder before launch, and afterward `hide_dotfiles` reads
back `True`.

### 1. The fix: one commit

Replace the filename test with this. It is tighter than reply 235as's proposal in three ways:
- **A file inside the folder, not the folder itself.** The folder's own `0x2` (add file) event
  must not count. The match is `config_dir + "\\"` as a prefix, so a sibling such as
  `forskscope-data` can't match either.
- **The 8.3 form counts too.** Use `_p14_short_path_form`, the same way the diagnostics do.
- **Case-insensitive.**

Print the matched objects on success, one line, the first ten. Keep the diagnostics on failure,
and change the failure message to "no file inside the config folder was ever written by this
process's own tree". Update `_p14_state_normal`'s docstring with why: the save is a temporary
file plus a rename, and Windows records the rename only against the temporary name.

`--break` still skips the toggle, so the content check fails first. That is unchanged, and no
branch passes only under `--break`.

### 2. Dispatch after I push it

Windows P14, **all states, both `normal` and `--break`**, on
`build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Quote each run's `BINARY-IDENTITY:` line,
every state's OK or FAIL, the matched-objects line, and the `--break` run's failure lines. Then
the record, committed alone. Report the evidence; the verdict on P14 is mine.

**Reply:** `235at-b4-stage-b3-round-36.md`.

## B3 round 37 (2026-12-19, after reply 235at and review 346)

**Pushed:** the check's fix (`728b8e0c` locally). It does all three tightenings: the
separator-safe prefix, the 8.3 form, and the case-insensitive comparison.

**Dispatch now**, as round 36 says: Windows P14, all states, `normal` and `--break`, on
`build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Quote each run's `BINARY-IDENTITY:` line,
every state's OK or FAIL, the matched-objects line, and the `--break` run's failure lines. Then
the record, committed alone.

**Reply:** `235au-b4-stage-b3-round-37.md`.

## B3 round 38 (2026-12-19, after reply 235au and review 347)

**Pushed:** the record `3112fb29`.

The settings.json check's fix works: `normal` passed in `50456091172`, and in `--break` it fails
at the content check, as it should.

**P14 isn't accepted yet**, because of the TokenBroker writes. I've registered them as **F270**.
- In round 35 the same build and the same runner image passed `forskscope-data folder`. Both
  round-37 runs failed it.
- The check prints only object names, so the writer is unknown: the web view, `forskscope.exe`,
  or a wrongly built tree.

**Also noted:** three builds of `8310df29` produced three different `sha256` values. Windows
builds of this project aren't byte-reproducible, so `BINARY-IDENTITY:`'s hash names that run's
binary, and the commit names the product. No action.

### 1. One diagnostics commit

When a state fails because of attributed writes (the four "no writes under
%APPDATA%/%LOCALAPPDATA%" states), print for **every attributed event**:
- the event ID, pid, image (`Process Name:`), object and access mask.

Then, for **every pid that wrote**:
- the chain from the root pid to it, each link with its 4688 `New Process Name:` and
  `Creator Process ID:`, so a wrongly built tree shows;
- its command line, through the harness's existing `msedgewebview2.exe` command-line print or
  4688's `Process Command Line:` if the policy records it, with `?` otherwise. For a web-view
  process the `--type=` and any `--enable-features`/`--disable-features` are what matter.

Print only on failure; don't change any pass condition. Factor out one function the four states
share; don't copy it four times.

### 2. Dispatch after I push it

Windows P14, **`normal` mode only, twice** (the repeat limit; it doesn't happen every time), on
`build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Quote each run's `BINARY-IDENTITY:` line,
every state's OK or FAIL, and every diagnostic line for any state that failed. If neither run
reproduces it, say so; don't dispatch a third.

Name the writer from the lines. Propose a fix only if the cause is plain, and don't commit it.
Then the record, committed alone.

**Reply:** `235av-b4-stage-b3-round-38.md`.

## B3 round 39 (2026-12-19, after reply 235av and review 348)

**Not pushed yet:** `4e1260ec`. The event lines, the chain and the four call sites are right.
The command line is not.

- **psutil first gives the wrong process.** All four call sites run after the app has quit, so
  a live process with a writer's pid is a different program that reused the number. Its command
  line would be pinned on ForskScope.
- **4688 has no command line to fall back to.** It carries `Process Command Line:` only when
  `ProcessCreationIncludeCmdLine_Enabled` is set, and nothing in the harness sets it, so the
  fallback would print `?`.

### 1. One more commit, on top of `4e1260ec`

- **Drop the psutil path** from `_p14_report_attributed_write_diagnostics`. The command line
  comes from 4688 only, `?` when absent.
- **Turn the command line on in 4688** in the same setup step that runs
  `auditpol /set /subcategory:"Process Creation"`: set
  `HKLM\Software\Microsoft\Windows\CurrentVersion\Policies\System\Audit`
  `ProcessCreationIncludeCmdLine_Enabled` (DWORD) to `1`, then read it back and print it. This
  is the throwaway CI runner only; the harness already changes its audit policy, so this is the
  same kind of step. A failure to set it prints a line and doesn't stop the run. It's a
  diagnostic aid, not a check.

When rewording, the commit prefix for harness changes is `test:`, not `feat:`.

### 2. Dispatch after I push both

As round 38 says: Windows P14, `normal` mode only, twice, on
`build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Quote the registry read-back line too.
Then the record, committed alone.

**Reply:** `235aw-b4-stage-b3-round-39.md`.

## B3 round 40 (2026-12-19, after reply 235aw and review 349)

**Pushed:** round 38's diagnostics (its prefix reworded to `test:` on the way) and round 39's
change: the command line comes from 4688 only, and the registry value is set and read back.

**Dispatch now**, as round 38 says: Windows P14, `normal` mode only, twice, on
`build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. Quote both `BINARY-IDENTITY:` lines, the
registry read-back line, every state's OK or FAIL, and every diagnostic line from a failing
state. If neither run reproduces F270, say so and don't dispatch a third. Name the writer from
the lines. Propose a fix only if the cause is plain, and don't commit it. Then the record,
committed alone.

**Reply:** `235ax-b4-stage-b3-round-40.md`.

## B3 round 41 (2026-12-19, after reply 235ax and review 350)

**Pushed:** the record `1bb50d81`.

The writer is named and confirmed from both logs. F270's fix and its measurement are now
**handoff 153**; this handoff doesn't carry them. P14's verdict waits on handoff 153's outcome.
No B3 work this round. Reply to handoff 153 at `241-f270-account-broker.md`.

## B3: Windows P14 accepted (2026-12-20, review 363)

Through handoff 153, Windows P14 is accepted for `0.206.0` on `4c32b041`: `50625734699`, normal,
every state OK; `50625743162`, `--break`, every state FAILed for its own reason. F266, F268 and
F269 hold in those runs. F270 is disclosed, not fixed. P14 needs nothing more in B3.

## B4: waits on the owner (2026-12-20, after reply 235e and review 364)

**B4 waits, as its own text says.** The owner's draft `cargo-sources.json` is `[]`, and the
manifest's git source reads `commit: (todo)`. Under Flathub's policy both are the owner's to
write.
- Stopping without touching either was right. So was the separate installation under
  `FLATPAK_USER_DIR`, with the owner's own installation listed unchanged before and after.
- **Keep that scratch installation** (about 5.6 GB) until B4 runs. Say where it is in the reply,
  as a path relative to the repo or a scratch path, never a home-folder path.
- **Local-run safety rule 4 applies to every local run, this one included:** list the four XDG
  folders (`~/.config`, `~/.cache`, `~/.local/share`, `~/.local/state`, names and times only)
  before and after. `flatpak-builder` keeps a cache in its working directory, and Flatpak tools
  may write under `~/.cache` or `~/.local/share`. Give the after-listing now, and say whether a
  before-listing was taken. If something appeared in those folders, name it, and don't remove it.

## B5: the MSIX build's watcher (new, 2026-12-20, review 364)

**Why.** F269's register entry and handoff 152 both say the MSIX build's watcher survival is
"measured in B4". But B4, as I wrote it, covers only Flatpak, so no unit measures it. That's my
gap. It matters for `0.206.0`: the changelog is to tell Windows users that earlier versions left
`forskscope-private-<n>` behind. If the packaged build's watcher dies with the app, that would be
untrue for Store users.

**The question.** In the MSIX build, after a clean quit, does the
`--internal-remove-temp-folders` watcher survive and remove the folder?
- It's spawned with `CREATE_BREAKAWAY_FROM_JOB`, retried without it.
- A packaged app runs in its own job and its own file-system view, and either could kill the
  watcher or hide the folder.

### 1. A new harness case, `p14m`, in one `test:` commit

Add it to `CASES` and to `m5-evidence-windows.yml`'s `case` options.

1. **Build a throwaway, evidence-only package from the binary under test.** Use `makeappx pack`
   over a layout of that `forskscope.exe` plus `packaging/windows/AppxManifest.xml` and
   `Assets\`, matching `store-build.ps1`'s layout step; read it and say how yours matches.
   - Don't call `store-build.ps1`. Its tag gate (F103) must stay as it is, and this package is
     never uploaded or kept as an artifact.
   - If the manifest's `Version` must match something for `makeappx`, use the manifest as it
     stands on the commit under test, unchanged.
2. **Sign and install exactly as `store-validate.ps1` does:**
   - a self-signed certificate for the manifest's publisher, in `LocalMachine\TrustedPeople`;
   - `AllowAllTrustedApps`, with its previous value restored;
   - `Add-AppxPackage`.

   Undo all of it in `finally`: `Remove-AppxPackage`, remove the certificate, restore the
   setting. Factor that into a shared function if you can do it without changing
   `store-validate.ps1`'s behavior; otherwise mirror it and say so.
3. **Start the packaged app with arguments** through `IApplicationActivationManager::ActivateApplication`
   (`<PackageFamilyName>!App`, the arguments, `AO_NONE`). It returns the process id. That's the
   path a shortcut with arguments takes. Plain `explorer shell:appsFolder` can't pass arguments.
4. **Two states, like P14's:**
   - `--private`, watching `forskscope-private-<pid>`;
   - `--data-dir <a non-writable folder>`, watching `forskscope-webview-<pid>`.

   For each state:
   - **Find the folder in both places it can be,** and print which one held it:
     - `%TEMP%`;
     - the package's redirected location, `%LOCALAPPDATA%\Packages\<PackageFamilyName>\LocalCache\Local\Temp`
       and anything else `Get-AppxPackage`'s install data points to. An MSIX app's writes to
       `AppData` can be redirected.
   - It must exist and hold something while the app runs.
   - **Quit cleanly** by closing the window (pywinauto by pid, as P14 does).
   - Then, for up to 35 s, poll for the folder's removal. Also record whether a
     `forskscope.exe --internal-remove-temp-folders <pid>` process was alive after the app's own
     process exited, with its pid, its parent pid and the time it exited, from 4688/4689 or a
     process listing taken each second.
   - FAIL if the folder is still there after 35 s, quoting the watcher lines.
5. **`--break`:** omit `--private` and `--data-dir` (inputs only), so the folders never exist and
   the "existed while running" checks fail. No branch passes only under `--break`.

py_compile, and YAML-check the workflow.

### 2. Dispatch after I push it

`case=p14m`, `build_ref=4c32b041cc39873dea9eeabfe174990217b0f73b` (main's product, unchanged
since), normal and `--break`, one run each. Quote:
- `BINARY-IDENTITY:`;
- the packaging and install lines;
- for each state: where the folder was found, the watcher lines, and the removal time or FAIL;
- `--break`'s failure lines.

Then the record, committed alone. Report evidence; the verdict is mine.

**Until B5 is decided,** the `0.206.0` changelog's F269 line names the Windows zip build only.

**Reply:** `235ba-b5-msix-watcher.md`.

## B4 round 2 (2026-12-21, after reply 235ay and review 365)

**The account holds.** I checked Flatpak's own history and the dev team session's commands. That
session's first Flatpak command came at 22:08 on 2026-12-20, and every install after it set
`FLATPAK_USER_DIR` to the scratch folder. The owner's installation gained nothing from it.

**Missing from the reply.** One command added a remote, `local-cache`, pointing at the owner's
own `~/.local/share/flatpak/repo`. The reply said that installation was only read with `list`
and `remotes`. Nothing was pulled from it, since the installs came from Flathub.
- **From now on,** no remote, source or path may point into the owner's installation. That
  counts as using the owner's files (local-run safety rules).
- **Every command that touches a home folder goes in the reply,** reads included.

**The scratch installation is gone.** The machine restarted at 05:19 on 2026-12-21, which
cleared it. When B4 runs, pull the runtimes again into a fresh scratch `FLATPAK_USER_DIR`. Take
the before-listing first, as rule 4 says.

**B5 is still open.** Its reply is `235ba-b5-msix-watcher.md`.

## B4 round 3 (2026-12-21, after reply 235az and review 366)

- **The `local-cache` command is now disclosed.** It failed ("no summary file") and pulled
  nothing, and the new rule is acknowledged. That's settled.
- **B5 is in this file** (the section above), pushed as `b7ab15fe`. The reply couldn't find it
  because local `main` was two pushes behind `origin/main` (`b7ab15fe`, `516fc343`). **Do the
  standing reset before every round:** back up, `git reset --hard origin/main`, cherry-pick back
  the six held commits in order, then check with `git range-diff` and the whole-tree diff. Then
  read this file from the reset tree.
- **Handoff 152 exists:**
  `rfcs/handoffs/091-portable-and-private-modes/152-rfc091-f266-f269-a-watcher-removes-the-temporary-folder.md`.
- **The `235f` name was taken; my mistake.** B5's reply is now `235ba-b5-msix-watcher.md`, changed
  in the B5 section above.

## B5 round 2 (2026-12-21, after reply 235ba and review 367)

`fad81721` (`p14m`) is not pushed yet. Two changes first, amended into that one `test:` commit.

1. **A failed install must undo what it set.** `_P14M_INSTALL_PS1` imports the certificate into
   `LocalMachine\TrustedPeople` and sets `AllowAllTrustedApps`, then runs `Add-AppxPackage`. If
   anything throws after those steps, the script exits, `_p14m_install_package` raises, and
   `p14m()` returns without `_p14m_teardown`, because the install dict never existed.
   `store-validate.ps1` opens its `try` right after the unlock.
   - Wrap everything from the certificate's creation to the end in the script's own
     `try`/`catch`. The `catch` removes the package (if any), both certificate copies, and the
     PFX/CER files, restores `AllowAllTrustedApps` as `_P14M_TEARDOWN_PS1` does, then rethrows.
   - Or print each teardown field as soon as it's known, and have Python run the teardown on
     failure too.
   - Say which you chose.
2. **A positive control for the watcher.** The watcher starts at launch
   (`temp_watcher::ensure_started`, from `register_temp_folder_for_removal`), so it's there
   while the app runs.
   - **Before the quit,** list processes and find `forskscope.exe` whose command line is
     `--internal-remove-temp-folders <app pid>`. Print its pid, parent pid and command line.
   - **Not seen in the normal arm:** a distinct FAIL line, `p14m <state>: no watcher while
     running`. Without it, "folder left, no sightings" can't tell "never started" from "killed at
     quit".
   - **During the 35 s poll,** match by that command line, not by parent pid alone, and print the
     watcher's last-seen second and whether it outlived the app.
   - **psutil can't read the command line** (access denied): fall back to parent pid, and say so
     in the line.

Under `--break`, no watcher starts (no folder is registered). The "existed while running" check
fails first, as now. The watcher control runs only after that check passes, so no branch passes
only under `--break`.

**Noted, no change:** the evidence build has no `FORSKSCOPE_CHANNEL=store`. That label only feeds
the About dialog and the update check (`update_check.rs`, `about.rs`), not the temporary folders
or the watcher, so the binary is fine for this question.

Then py_compile, the YAML check, and the reply. I push, then you dispatch as in B5 §2.

**Reply:** `235bb-b5-round-2.md`.

## B5 round 3 (2026-12-21, after reply 235bb and review 368): dispatch

`p14m` is pushed with both round-2 changes, plus one change of mine in its own commit.
- **The change:** `if not break_mode and not watcher_before_quit:` is now
  `if not watcher_before_quit:`, in both states. Under `--break` the folder check fails first,
  so the guard never ran, but it was a branch that passes only under `--break`. My round-2 text
  ("in the normal arm") invited it.
- **Do the standing reset first.** The pushed `p14m` replaces your local `e5cc69f1`, so drop it
  when cherry-picking the held set back. There are six held commits again.

**Dispatch** `case=p14m`, `build_ref=4c32b041cc39873dea9eeabfe174990217b0f73b`, normal and
`--break`, one run each. The harness comes from `main`, which now holds `p14m`. Quote:
- `BINARY-IDENTITY:`, `p14m: built`, `p14m: installed`;
- for each state:
  - where the folder was found;
  - `watcher before quit` (with `matched_by`);
  - the removal time, or the FAIL;
  - the sightings line (outlived the app, or exited early);
- `--break`'s two FAIL lines.

**If the install or activation fails,** quote the `---ERROR---` text in full. Fix the
instrument, but don't widen it: no other way to start the app, and no change to the package's
contents. Say what you changed.

Then the record, committed alone. Report evidence; the verdict is mine.

**Reply:** `235bc-b5-round-3.md`.

## B5 round 4 (2026-12-21, after reply 235bc and review 369)

Runs `50681375160`/`50681383570`: the package was built and installed,
then activation failed in every state. That's an instrument failure, with no evidence about the
product yet. Reported correctly, with no record commit.

`f5e28b7c` stays unpushed. Replace both of its fixes with ones that don't depend on how
PowerShell handles them:

1. **Do the cast in C#, not in PowerShell.**
   - Keep `ApplicationActivationManagerClass` empty, with no base list. A `[ComImport]` class
     that lists the interface normally has to declare every member as `extern`, or it doesn't
     compile (CS0535). Even if it compiles, PowerShell would look the method up on the class,
     where it doesn't exist.
   - Add a static helper to the same `Add-Type` block, for example
     `public static class P14mActivator { public static uint Activate(string aumid, string args) { var m = (IApplicationActivationManager)new ApplicationActivationManagerClass(); uint pid; m.ActivateApplication(aumid, args, 0, out pid); return pid; } }`.
     A C# cast on a COM object is a `QueryInterface`.
   - The script calls `[P14mActivator]::Activate($Aumid, $Arguments)`.
2. **Don't pass the arguments through the script's parameters at all.** Python sets them in the
   child's environment, `P14M_ACTIVATE_ARGS`. The script reads `$env:P14M_ACTIVATE_ARGS`, so no
   binder sees a leading `-` or the embedded quotes. Drop the `-Arguments` parameter.
   - The script prints `Arguments=<value>` next to `ProcessId=`, and Python prints that line, so
     the run shows exactly what the app received.

Amend into `f5e28b7c` (subject: `fix: p14m's activation - the cast in C#, the arguments by
environment`), run py_compile, and reply. I push, then you dispatch the same two runs, quoting
what B5 round 3 lists. If activation still fails, quote the error in full and stop; don't try a
third approach without a round.

**Reply:** `235bd-b5-round-4.md`.

## B5 round 5 (2026-12-21, after reply 235bd and review 370): dispatch

The activation fix is pushed as you wrote it. Do the standing reset, and drop your local
`a0ac79cc` when cherry-picking back; six held commits again. Then dispatch the same two runs,
`case=p14m`, `build_ref=4c32b041cc39873dea9eeabfe174990217b0f73b`, normal and `--break`.
- Quote what round 3 lists, plus each state's `Arguments=` and `ProcessId=`.
- Say whether `connect(pid)` found the window by that pid. That tells us whether
  `ActivateApplication` returns `forskscope.exe`'s own pid.
- If activation fails, quote it in full and stop, as round 4 says. A failure after activation
  is evidence: report it in full, and don't change the harness.

**Reply:** `235be-b5-round-5.md`.

## B5: done (2026-12-21, review 371)

Run `50684302601` (normal, on `4c32b041`): in both states the activated pid's own window was
found, and the folder existed while running, under plain `%TEMP%`. The watcher was found before
the quit by its command line, running from the package's `WindowsApps` folder. The folder was
gone at the first poll after a clean quit. `50684310555` (`--break`) failed both states, because
the folder never existed.

The removal is the watcher's. The app doesn't remove these folders itself on Windows: released
`0.205.0` left them, measured in handoff 152. And the watcher was the one remover running.

**F269 holds for the Store package too,** and the changelog's line covers both builds. B5 needs
nothing more. B4 still waits on the owner's Flathub files.

## B4: one more check for the Flatpak row (2026-12-24, review 398)

When B4's Flatpak run happens (after the owner's manifest and `cargo-sources.json` are ready),
also record the window's Wayland `app_id` (`niri msg -j windows`). It should be
`io.github.forskscope.forskscope`, set by `apply_flatpak_startup_changes`. Handoff 155 read that
from the code, but no Flatpak build has shown it yet.

## B2's three moved cases, against `0.206.0` (2026-12-28, the architect's dispatch)

**I dispatched them on `tag=0.206.0`:** `f46_gatekeeper` and `p12` on macOS, and `p12` and
`p07` on Windows, each normal and `--break`. **All four normal runs failed, each at a stale
harness check, not at the product.** The binary line in each names the released `0.206.0`.

| Case | Normal run | What it saw | Why it's the harness |
|---|---|---|---|
| macOS `f46_gatekeeper` | `52296545683` | `“ForskScope” Not Opened` and the body, **on two lines** | The constant joins title and body with `. `. The message is the one the guide documents |
| macOS `p12` | `52296572245` | Language popup `NOT_FOUND` right after `日本語` was selected | The dialog turns Japanese at once, so the popup is named `言語` now |
| Windows `p12` | `52296602193` | restored Theme reads `ライト` | After the restart the option's text is Japanese too. It expects `Light` |
| Windows `p07` | `52296629123` | "Back (←) not enabled" | Back's accessible name is `Back` (`dir_pane.rs`, `t(lang, "back")`). The lookup by `←` finds no button |

**The `--break` runs prove nothing yet:**
- both macOS runs, `52296559269` and `52296585320`, were cancelled before they started;
- Windows `p12 --break`, `52296615223`, failed at its own label, but its normal run never got
  that far;
- Windows `p07 --break`, `52296642676`, stopped at the same Back lookup.

### 1. Four fixes, one `test:` commit

1. **`f46_gatekeeper`:** for `0.206.0` and later, compare **the title and the body
   separately**, each exactly, after the existing quote normalization:
   - title `"ForskScope" Not Opened`;
   - body `Apple could not verify "ForskScope" is free of malware that may harm your Mac or
     compromise your privacy.`

   Below `0.206.0`, keep today's one-line check: it matched in `48177558328`. **No substring
   match, and no change to the guide.** It quotes the two lines as one sentence, which is
   fine for a reader.
2. **macOS `p12`:** after `日本語` is selected, find the Language popup by `言語`, and anything
   later in that launch by its Japanese name.
   - **Take the names from the AX tree** (dump it once when the lookup fails), not from the
     catalog alone.
3. **Windows `p12`:** after the restart, Theme must show `ライト`, the persisted language's
   text for Light. Check the rest of that block the same way.
4. **Windows `p07`:** find Back by its name, `Back`, as Up is already found by
   `Go up one directory`. Do the same for Forward if the case uses it.

**Then sweep these three cases only** (`f46_gatekeeper`, `p12`, `p07`) for any other lookup
by a glyph, or by English text after a language switch. Name each one you find and fix it the
same way. **Don't change what a case asserts,** only how it finds the element.

### 2. Dispatch after I push, all on `tag=0.206.0`

Each case normal and `--break`. **Read each run's binary line first.** A macOS run cancelled
because no runner was available: re-run it with `gh run rerun --failed`, don't change
anything.

**Reply:** `.git-exclude/review-request/235bf-0206-evidence.md`. First the commit, for my push;
then the eight runs in a second reply, `235bg`.

**Reply 235bf accepted (review 409),** and `de8e4e2d` is on `main`. Dispatch the eight runs now,
as item 2 says, on `tag=0.206.0`. **Reply:** `235bg`.

## The `0.206.0` runs, round 2 (2026-12-29, after reply 235bg and review 412)

**Windows `p12` is proven:** `52314676683` passes, and `52314688207` (`--break`) fails at its
own label. The other three each stop at a later harness check. **Handoff 146 stays open** until
B4 is done. It isn't closed.

### 1. Three fixes, one `test:` commit

1. **macOS `f46_gatekeeper`: the button.** From `0.206.0` on, click **Done**; below it, keep
   **Cancel**. Choose it by the binary's version, the same way the message is chosen. These are
   the guide's words (`installation.md:168` and `:177`).
   - If **Done** isn't found either, print the dialog's button names in the failure (the
     `CoreServicesUIAgent` window's `AXButton` titles). Don't try other names.
2. **macOS `p12`: the restored Theme value.** After the restart, expect `ナイト` (normal) and
   `ライト` (`--break`), the catalog's `theme-choice-night` and `theme-choice-light`. Sweep that
   launch for every other value read back in English.
3. **Windows `p07`: the pick step.** Review 412 shows Back passed. The failure is the pick
   after it: the footer still says "Select a file or directory on each side to compare".
   - **Find each row by its exact name inside its own pane** (`left_root, …` in the left pane,
     `right_root, …` in the right), not by the first element containing `left_root`. Then
     select it.
   - **Check that the footer shows both chosen** before Compare.
   - **Find Compare by its exact name.**
   - **Check what the pick needs** (selection or invoke) against how `f257` already handles
     Windows rows. Don't guess.

**Don't change what a case asserts,** only how it finds and clicks.

### 2. Dispatch after I push

Six runs, on `tag=0.206.0`: macOS `f46_gatekeeper`, macOS `p12` and Windows `p07`, each
normal and `--break`. If a macOS run isn't acquired by a
runner, rerun it with `gh run rerun --failed`.

**Reply:** `.git-exclude/review-request/235bh-0206-evidence-round-2.md` for the commit, and
`235bi` for the runs.

**Round 2's commit (`9e9d886d`) isn't pushed yet (review 414).** The Gatekeeper button and the
macOS Theme fixes are right. Windows `p07`'s row lookup searches `find_pane_group`, which is
**the path bar only** (`dir_pane.rs:349–352`), so it can't find a row.
- Scope by each row's AutomationId instead (`tree-row-l-…` or `tree-row-r-…`), as `f257` does.
- Put it in a second commit. **Reply:** `235bi`. The six runs go in `235bj`, after I push.

**Round 2 accepted and pushed (review 415).** Dispatch the six runs on `tag=0.206.0`.
**Reply:** `235bj`.

## The `0.206.0` runs, round 3 (2026-12-29, after reply 235bj and review 416)

**Proven against the released `0.206.0`:** macOS `f46_gatekeeper` (F262 closes) and macOS
`p12`, each normal and `--break`, and Windows `p12` from round 2. **Windows `p07` remains.**

### 1. One `test:` commit

1. **Windows `p07`: select the row before its buttons.** Deep Compare shows **Compare**,
   **Copy to left** and **Copy to right** on the selected row only.
   - Before each per-row action, find that row by its exact name (`"{path}, {status}"`, the
     row's `aria_label`) and invoke it.
   - Check it's selected. The row reports `aria-selected="true"`, so read UIA's selection
     state, or wait for its buttons to appear.
   - Then find the button **inside that row**, by its exact name.
   - Apply this to every per-row action in the case, not only `right-only.txt`'s.
2. **macOS `p12`'s docstring:** the "KNOWN RESULT" and "PRODUCT DEFECT" notes describe F61, which
   was resolved in `0.167.1`. Replace them with one line saying so. **Don't change any
   assertion.**
3. **macOS `f46_gatekeeper`:** the line "no ForskScope dialog left after Cancel" names the button
   it actually clicked.

### 2. Dispatch after I push

Windows `p07` only, normal and `--break`, on `tag=0.206.0`. The two macOS cases need no new run:
items 2 and 3 change no check.

**Reply:** `.git-exclude/review-request/235bk-0206-evidence-round-3.md` for the commit, and
`235bl` for the runs.

**Round 3 accepted and pushed (review 417).** Dispatch Windows `p07`, normal and `--break`, on
`tag=0.206.0`. **Reply:** `235bl`.

## The `0.206.0` runs, round 4 (2026-12-29, after reply 235bl and review 418)

Windows `p07`, both runs (`52462767020`, `52462779262`): round 3's row selection works, and the
per-file copy modal opened. The case then stopped at its own `FAIL(unexpected)`. The modal shows
the compare roots, `right_root\right-only.txt` → `left_root\right-only.txt`, which is
**correct**. The case still expects F73's wrong path. That assertion was written on 2026-08-16,
the day before F73's fix (`22a50acc`); F73 was closed against `0.167.1`
(`deep_compare.rs:524–531`, `:773`). No earlier Windows run got this far, so nothing exposed it.

### 1. One `test:` commit: `p07` asserts the fixed behavior

1. **The per-file copy modal:** check that the displayed texts include, exactly,
   `right_root / "right-only.txt"` (From) and `left_root / "right-only.txt"` (To). Check that
   `browse / "right-only.txt"` is not one of them.
2. **Copy file:** invoke it. Then wait for the success outcome the product actually shows. Read
   `DeepRow`'s copy handler and the catalog for it; don't guess. Close it the way the product
   offers.
3. **The bytes:** `left_root / "right-only.txt"` exists and reads exactly
   `RIGHT-ONLY-CONTENT\n`, and the right side's file is unchanged.
4. **Remove** the `does not exist` wait and the "appeared at the correct location" failure. Both
   belong to the old defect.
5. **The batch section is unchanged.** "Copy to right 2" still reads 2: `can_copy_left_to_right`
   counts only Changed and Left-only rows, so right-only.txt can't change that count, whether or
   not its row refreshes.
6. **Docstring and the final `OK` line:** replace the "A real, discovered defect" paragraph with
   what the case now checks, plus one line saying F73 was fixed in `22a50acc` and closed against
   `0.167.1`. Drop "registered, not fixed".

**`--break` is unchanged.** It stays on the batch backup bytes; `break_mode` touches inputs only.

### 2. Dispatch after I push

Windows `p07`, normal and `--break`, on `tag=0.206.0`. The normal run must reach its final `OK`.
The `--break` run must fail at the backup-content check.

**Reply:** `.git-exclude/review-request/235bm-0206-evidence-round-4.md` for the commit, and
`235bn` for the runs.

**Round 4 accepted and pushed (review 419),** with one check added in the architect's own
commit: the modal must also show the destination, `left_root / "right-only.txt"`, as item 1
asked. Dispatch Windows `p07`, normal and `--break`, on `tag=0.206.0`. **Reply:** `235bn`.

## The `0.206.0` runs, round 5 (2026-12-29, after reply 235bn and review 420)

Windows `p07`, both runs (`52470512402`, `52470524313`): the per-file copy passed every round 4
check. Both runs then stopped at "no new manifest file appeared", after the batch dialog had
said "Copied 2 files".

The reply's explanation is a real defect, now **F279**: a manifest is named
`op-<unix_secs>-<pid>.json`, and `write_to_dir` replaces an existing file. So the batch copy
may have overwritten the per-file copy's manifest in the same second. **These runs don't show
that.** They never listed the folder. Round 5 makes the case record what happened, and changes
no verdict.

### 1. One `test:` commit: `p07` shows what happened to the manifests

1. **Before the per-file "Copy file" click,** snapshot the manifest folder: each `.json` file's
   name, size and modification time.
2. **After "Copied.",** require exactly one new manifest. Its one entry's destination is
   `left_root / "right-only.txt"`, copied, with no backup (the destination was new). Read the
   entry the same way the batch section does. Print one line with its file name.
3. **Print the wall-clock time,** to the millisecond, at the "Copy file" click and at the
   "Copy all" click, so the log shows the gap.
4. **If no new manifest appears after the batch,** still fail, and first print the folder: each
   file's name, size, modification time and its entries' destination names. Say whether the
   per-file manifest's name now holds the batch's entries.
5. **Don't work around it.** No waiting for the second to change, and a rewritten file doesn't
   count as the batch's manifest. F279's fix will carry its own unit test. This case reports
   what the release does.

`--break` is unchanged.

### 2. Dispatch after I push

Windows `p07` on `tag=0.206.0`, **normal only.** `--break` follows the same path up to the same
point, so it would add nothing.

**Reply:** `.git-exclude/review-request/235bo-0206-evidence-round-5.md` for the commit, and
`235bp` for the run.

**Round 5 accepted and pushed (review 422).** I removed the unused `_manifest_snapshot` in my
own commit. Dispatch Windows `p07`, **normal only**, on `tag=0.206.0`. **Reply:** `235bp`.

## The `0.206.0` runs, round 6 (2026-12-29, after reply 235bp and review 423)

Windows `p07`'s normal run passes against `0.206.0` (`52484222133`). The two copy clicks fell
453 ms apart, in different seconds, so F279 couldn't occur. **`--break` hasn't run to its
check yet.**

**Dispatch:** Windows `p07`, `--break`, on `tag=0.206.0`. No commit.
- **Expected:** `FAIL` at the backup-content check.
- **If it stops at "no new manifest" instead,** that's F279 on the release. Report the folder
  report's lines; they settle round 4's cause. Then dispatch again. Stop after three runs in
  all, and report each one.

**Reply:** `.git-exclude/review-request/235bq-0206-evidence-round-6-break.md`.

## Round 7 (2026-12-29, after reply 235bq and review 424)

**Windows `p07` is proven against `0.206.0`:** normal `52484222133` passed, and `--break`
`52488921272` failed at the backup-content check. **F279 is proven on the release:** in
`52488544435` both clicks fell in one second, and the per-file manifest's name ended up
holding the batch's entries.

Run `52489199626` found a harness race. The pick looks up `left_root` and `right_root` once,
straight after "Back" (`windows_harness.py:3967–3968`). Each row's name carries its status, so
the list re-renders as the scan moves on. A walk that meets a re-render raises,
`find_row_in_pane_by_name` swallows that and returns `None`, and nothing retries.

### 1. One `test:` commit

1. **The pick polls.** Look up both rows in a loop until `READY_TIMEOUT_S`, every
   `POLL_INTERVAL_S`, until both are found. Keep the exact-name, AutomationId-scoped lookup.
2. **On timeout,** before failing, print each element whose AutomationId starts with
   `tree-row-`: its AutomationId and its name.
3. **Look for other single-shot lookups** in `p07` that follow a re-render (Back, Compare, a
   filter click). Give them the same loop. List each one you change in the reply.
4. **Don't change what the case asserts.**

### 2. Dispatch after I push

Windows `p07`, **normal**, with `build_ref` set to the pushed commit: **three runs.** That build
carries F279's fix, so each run tests the pick alone. It's also F279's first check in the real
app on Windows.
- Each run must reach the final `OK`.
- For each run, report the two manifest names: the per-file `per-file manifest:` line, and the
  batch's from the manifest it reads. They must differ, and both end in `-<seq>`.
- Read each run's binary line first.

**Reply:** `.git-exclude/review-request/235br-p07-pick-polls.md` for the commit, and `235bs`
for the runs.

**Round 7 accepted and pushed (review 425).** Dispatch Windows `p07`, normal, with `build_ref`
set to the pushed commit: three runs. **Reply:** `235bs`.

## The `0.206.0` runs: complete (2026-12-29, after reply 235bs and review 426)

Round 7's three `build_ref` runs (`52539039206`, `52539055928`, `52539069740`, all
`d47573f7`) reached `OK`. In two of them both copies fell in one second, and the batch still
wrote its own manifest. That's F279's fix shown in the real app on Windows.

**B2's three moved cases are done against `0.206.0`:** macOS `f46_gatekeeper` (F262 closed),
`p12` on macOS and Windows, and Windows `p07`. **Stage B's remaining unit is B4**, the Flatpak
row, which waits on the owner's manifest and `cargo-sources.json`.

When `p07` is next changed for another reason, have it also print the batch manifest's name.

## B4 is unblocked (2026-12-30)

The owner's manifest (`.git-exclude/tasks/owner/flathub-draft/`) is now pinned to tag `0.207.0`
and its `cargo-sources.json` is generated. The architect built it cleanly with Flathub's own
builder, and its linter passes on the build and on the repository. Run the `linux-flatpak` row
from those two files. **Don't edit them;** if something in them blocks the row, report it.

Two things the architect found:
- **`flatpak-builder --run` can't open the window.** GNOME 51's image loaders need
  `flatpak-spawn --sandbox`, which works only for an installed app. Install the build from a
  local repository into the user installation, run it with `flatpak run`, then uninstall it and
  delete the remote. Record the before and after of `flatpak remotes --user` and
  `flatpak list --user --app`.
- **Isolate `flatpak run` with `HOME=<scratch>` plus `FLATPAK_USER_DIR` pointed at the real
  user installation.** The app's `.var/app` folder then lands in the scratch home. Take the
  four-folder listing before and after, as usual.
- **Stopping the app's process group isn't enough.** GNOME 51's image loaders (`glycin-*`) and
  WebKit's helpers are started through Flatpak's portal, outside the run's process group, and
  can outlive the app. One survived the architect's first run by ten hours and broke the
  uninstall ("Directory not empty"). After stopping, check `flatpak ps` for the app's instances.
  Stop any helpers your run started; the `bwrap` wrapper ignores SIGTERM, so stop its child.
  Only then uninstall, and confirm the app's folders under `app/`, `exports/` and `.removed/` in
  the user installation are gone.

## Round 5 (2026-12-31, after reply 235bt and review 431)

**Accepted as evidence:** P01, P15, P08 and P14. P13 is accepted except `show_to_person`. The
save half of P09 is accepted. **The backup half of P09 is F280.** Then:
1. **F280:** the same `git difftool` run in two placements. **A** puts the repo inside the
   scratch `HOME`; **B** puts it under `mktemp -d` in `/tmp`, outside every home. For each,
   record:
   - the forwarded argv, from the host's `/proc/<pid>/cmdline`;
   - the status bar's three segments before and after the save;
   - whether a `.bak` exists on the host after the save and after exit.

   Expected: A behaves like an ordinary file; B makes no `.bak` and shows the warning.
2. **The document store:** list `flatpak documents --columns=id,path,application` before and
   after. Unexport what your runs added, and confirm it matches the before-listing.
3. **P13:** one `show_to_person` call with `mcp --allow-show`.
4. **The nested niri config:** add `hotkey-overlay` with `skip-at-startup` on its own line.

Afterwards, delete `.git-exclude/tmp/b4-flatpak/`. **Reply:**
`.git-exclude/review-request/235bu-b4-flatpak-round-5.md`.

## Round 6 (2026-12-31, after reply 235bu and review 432)

**F280 is closed. It wasn't an app defect; the held claim was too broad and has been rescoped.**
All six Required cases on `linux-flatpak` pass. Two Spot-checks remain:
1. **P05:** change the right file from the host while its comparison is open. Record what the
   app shows, reload, and confirm the new content.
2. **P11:** open Settings through AT-SPI and check focus is in the dialog. Send one Escape with
   `wtype` to the nested compositor only (`WAYLAND_DISPLAY=wayland-2`), and confirm the dialog
   closed with no other effect.
3. **Keep the evidence until the review.**

**Reply:** `.git-exclude/review-request/235bv-b4-flatpak-round-6.md`.

## Round 7 (2026-12-31, after reply 235bv and review 433)

**P11 is accepted.** P05 has to be redone because round 6 described the wrong case, the
architect's error. P05 is the save conflict: Cancel, Overwrite or Save As over a file that
changed on disk. On files in the scratch home, each with a fresh launch, `Use` a change, change
the right file from the host, and Save:
1. **Cancel:** the host file keeps the external bytes, and no `.bak` appears.
2. **Overwrite:** the host file holds the merged content, and `.bak` holds the external bytes.

Record the dialog's text and buttons, and keep the evidence until the review.
**Reply:** `.git-exclude/review-request/235bw-b4-flatpak-round-7.md`.

## Round 8 (2026-12-31, after reply 235bw and review 434)

**P05 is accepted, and the `linux-flatpak` row passes.** Then:
1. **The record:** add a `## linux-flatpak` section to `release-evidence/rehearsal-0.205.0/README.md`,
   in a `docs:` commit. Start with the build: a local build of the owner's manifest at `0.207.0`.
   Then one line per case with its level and result, F280 and F281 by number, and the manifest
   hashes. Use placeholders for scratch paths.
2. **F281, reproduce only:** two paths that don't exist, launched three ways:
   - native, absolute;
   - Flatpak, absolute;
   - Flatpak, relative from a shell folder outside the sandbox.

   For each, record the tab title, the notice strip's text through AT-SPI, Save and Save As
   enabled or not, and the resolved paths (the session file, or `/proc/<pid>/cwd` and argv).
3. Delete the scratch tree only after review 435.

**Reply:** `.git-exclude/review-request/235bx-b4-flatpak-round-8.md`.

**Round 8 accepted (review 435). The B4 `linux-flatpak` unit is complete.** The record is
`81995c39`. F281's fix moved to handoff 163. Delete `.git-exclude/tmp/b4-flatpak/`.
