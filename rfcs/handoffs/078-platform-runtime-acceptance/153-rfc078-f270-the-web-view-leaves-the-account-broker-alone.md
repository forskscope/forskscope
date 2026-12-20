# Handoff 153: F270, the web view leaves Windows' account broker alone

**RFC:** RFC-078 (P14 found it). The promises at stake:
- `installation.md`'s three ways "to keep ForskScope from writing to your home folder"
  (RFC-091). It "keeps everything inside it";
- README's "No accounts … The only network request is the one you make by clicking *Check for
  updates*".

**From:** the architect, 2026-12-19 (review 350). **For:** `0.206.0`, if the measurement below
accepts the fix.
**Reply:** `.git-exclude/review-request/241-f270-account-broker.md`.

## The finding

**What we saw.** Windows P14 on `build_ref=8310df29…`, WebView2 `158.0.4370.61`:
- Our web view's browser process (`msedgewebview2.exe` with no `--type=`, a direct child of
  `forskscope.exe`, with our own `--user-data-dir` and all six F268 switches) writes
  `%LOCALAPPDATA%\Microsoft\TokenBroker\Cache\*.tbres`. That is Windows' account-token cache, in
  the user's home folder. The masks are `0x6` and `0x10000`.
- It happens about once per run, in whichever state is running at the time
  (`50456091172`, `50456093966`, `50463007354`, `50463023417`).
- In two of four normal-state dwells, `login.live.com` was looked up, about 25 s after the dwell
  started (`50453100110`, `50463007354`). Windows' DNS Client service sends those lookups, so
  our capture can't tie them to a process.

**The likely cause, not yet proven.** WebView2Feedback issue #5760 (open, no Microsoft reply)
describes the browser process loading Microsoft's OneAuth/WAM sign-in component in the
background, with SSO off. It reaches Microsoft endpoints through the operating system, outside
Chromium's network stack, so `--host-resolver-rules` doesn't stop it. Reported there:
- On runtime 157, disabling the four features
  `msOneAuthWAM,msLazyLoadOneAuthInWebView,msLoadOneAuthInBackground,msForceOneAuthWAM`
  together stopped it, and any subset did not.
- On 158 the report is unclear.

These names are undocumented. Chromium ignores a feature name it doesn't know, so naming them
can't break anything.

**F268's acceptance was about connections from the web-view process itself, and it still
holds.** This is the indirect path through Windows, which it never covered.

## 1. The product change: one commit

- `windows_browser_args()`: append the four names to the existing `--disable-features=` list,
  in one switch. Chromium honors only one `--disable-features`, so don't add a second.
- The doc comment names F270, issue #5760, the runtime the names were reported on, and that
  they're undocumented and ignored if unknown.
- Update the test: the first token becomes
  `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msOneAuthWAM,msLazyLoadOneAuthInWebView,msLoadOneAuthInBackground,msForceOneAuthWAM`,
  and the other five stay exactly as they are.
- Nothing else: no guide text, nothing on Linux or macOS.

Gates: test, clippy native and `--target x86_64-pc-windows-gnu`, fmt.

## 2. The harness change: one separate `test:` commit

- **A TokenBroker check in all five P14 states, `normal` included.** FAIL when any write under
  `%LOCALAPPDATA%\Microsoft\TokenBroker\` is attributed to the tree. Name F270 in the message.
  Run it before each state's other checks, so a state's own failure can't hide it, and print the
  count of such writes either way. In the four "no writes" states this narrows an existing
  failure, so keep their existing check too.
- **The DNS capture prints seconds since launch** for each name, and marks these as `identity`:
  `login.live.com`, `login.microsoftonline.com`, `graph.microsoft.com`, `substrate.office.com`,
  `odc.officeapps.live.com`, and any name ending in `.svc.cloud.microsoft`. This is evidence
  only, not a check, because the lookups can't be attributed.
- `--break` touches inputs only, as before. No branch passes only under `--break`.

## 3. The measurement (a pilot; dispatch after I push both)

Windows P14, `normal` mode, with the new harness from `main`:
- **Arm A, baseline:** `build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`, three runs.
- **Arm B, the fix:** `build_ref=<the pushed product commit, full SHA>`, three runs.

For each run, quote:
- the `BINARY-IDENTITY:` line;
- every state's OK or FAIL;
- each state's TokenBroker count;
- every `identity`-marked DNS line.

**Reading it** (the verdict is mine):
- If A shows TokenBroker writes in at least two of three runs (the positive control) and B
  shows none in any state of any run, the fix is accepted for 0.206.0.
- If it's ambiguous, run three more of each, at most.
- If B still writes, stop and report. The owner then decides between telling users and the
  macOS precedent, where these modes refuse to run.

Then the record, committed alone.

## Round 2 (2026-12-19, after reply 241 and review 351)

**Pushed:** the product change (`6ddf06d6ad77ce8e59ca4bebfe2324b399c72918`) and the harness change. Tests, both clippy runs and fmt are
clean on my side.

**Dispatch now**, as §3 says:
- Arm A: `build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`, three runs;
- Arm B: `build_ref=6ddf06d6ad77ce8e59ca4bebfe2324b399c72918`, three runs.

**One reading rule to add.** In `normal`, the idle-network, toggle, positive-control and quit
checks can return before the TokenBroker check. They must, because a write can come at any time.
So a run whose `normal` fails early has no TokenBroker count for `normal`. Report that state as
"not measured", never as zero. If that happens in arm B, say so; don't dispatch extra runs for it
beyond §3's limit.

**Reply:** `241a-f270-round-2.md`.

## Round 3 (2026-12-19, after reply 241a, review 352 and the owner's decision)

**Where it stands** (review 352):
- The four names reached every web-view process, and TokenBroker writes continued in three of
  three runs in each arm.
- The owner chose to **investigate further** rather than decide the promise now.

So F270 stays open, and `6ddf06d6` stays for now as the baseline.

**One instrument defect comes first.** In arm A the dedicated check read 0 while the broader
check, a moment later in the same state, found the files. The code differs only in `roots`, so
the difference is query time: the events weren't delivered yet. A zero from that query isn't
evidence.

### 1. The harness: one `test:` commit

1. **A log barrier before every state's audit query.** After the app quits:
   - the harness creates and writes one marker file, named with a fresh UUID, in a folder under
     the audited `%LOCALAPPDATA%`;
   - it polls 4663 every second, up to 30 s, until that marker's own event is visible. If it
     never shows, FAIL with "instrument: the Security log never showed the barrier write";
   - it removes the marker afterward, and excludes it by name from the `foreign` list, so it
     doesn't add noise.
2. **One query per state, after the barrier.** The broad attributed list and the TokenBroker
   subset both come from the same result, so the two can't disagree again.
   `_p14_tokenbroker_check` becomes a filter over that result. Its message and its count line
   stay the same.
3. **Timing for each TokenBroker event.** Print each event's `TimeCreated` as seconds since the
   app's launch, and whether that was before or after the quit. This tells apart a startup
   prefetch, a timer, and a shutdown flush.

`--break` touches inputs only, as before.

### 2. The product experiment: one commit, separate from the harness

`windows_browser_args()`'s single `--disable-features=` becomes today's seven names plus #5760's
remaining 22, in one switch, deduplicated:
`msImplicitSignin, msImplicitSignInNetworkRetry, msFetchOfficeEndpoints,
msEnterpriseProviderTokenPrefetch, msEnableProfileAADAccountSSO, msEdgeOSAccountInfoSubstrate,
msEdgeOSAccountInfoManagerCache, msPrimaryOSAccountInfoCache, msM365LinksImplicitSignin,
msM365LinksWindowsAccountTelemetry, msM365LinkInsights, msM365BrowsingSignals,
msEdgeM365PopupDecider, msSeamlessWebToBrowserSignIn, msEnableWebToBrowserSignIn,
msEnableAADWebToBrowserSignIn, msEmxFetchPoliciesOnProfileSignin, msAllowMSAPrtSSOForNonMSAProfile,
msAutoToggleMSAPrtSSOForNonMSAProfile, msAutoToggleAADPrtSSOForNonAADProfile,
msShowUXForAADPrtSSOForNonAADProfile, msSendSSODiagnostics`.

`msOneAuthWAM` and `msLoadOneAuthInBackground` are already in the list. The doc comment says
this is an experiment under measurement, cites #5760's 157 list, and says it will be reverted if
it doesn't work. Update the test's first token to match. The other five tokens stay as they are.
Gates: test, both clippy runs, fmt.

### 3. The measurement (dispatch after I push both)

Windows P14, `normal` mode, new harness from `main`:
- **Arm A, baseline:** `build_ref=6ddf06d6ad77ce8e59ca4bebfe2324b399c72918` (the four names),
  three runs;
- **Arm D:** `build_ref=<the pushed experiment commit>`, three runs.

For each run, quote:
- `BINARY-IDENTITY:`;
- each state's barrier line, TokenBroker count and OK or FAIL;
- each TokenBroker event's timing line;
- the `identity` DNS lines;
- the browser process's `--disable-features` from the command-line print.

**Reading it** (the verdict is mine):
- Arm A must show writes in at least two of three runs; that's the positive control, and now
  with trustworthy zeros.
- D accepts if it shows none in any state of any run, every state's barrier passed, and every
  `normal` reached its check.
- If D still writes, report. I then design the InPrivate experiment. wry 0.53.5 supports it
  through `SetIsInPrivateModeEnabled`, but Dioxus 0.7.9 doesn't pass it through, so it needs a
  Dioxus patch. ForskScope uses no web storage, so InPrivate loses nothing.

Then the record, committed alone.

**Reply:** `241b-f270-round-3.md`.

## Round 4 (2026-12-19, after reply 241b and review 353)

**Not pushed yet:** `87043517` (the harness) and `f36d36b5` (the experiment). The experiment is
right: 29 distinct names, exactly today's seven plus #5760's 22. The barrier is right too. One
ordering defect remains.

**The process tree is built before the barrier.** In all five states, `_p14_process_tree` runs
before `_p14_security_log_barrier`. The tree comes from 4688 events in the same Security log. If
those lag the way 4663 did, a web-view child is missing from the tree. Its TokenBroker write
then counts as `foreign`, and the state reads a false zero, which is the very thing the barrier
exists to prevent.

### 1. One more `test:` commit, on top of `87043517`

In each of the five states, move `process_tree = _p14_process_tree(proc.pid, since)` to just
after the barrier succeeds, right before the one `_p14_fs_audit_check`. In `normal`, the idle and
control trees built during the run stay where they are; they serve the network checks. Add one
docstring line saying the tree comes after the barrier for the same reason as the query.

### 2. Dispatch after I push all three

As round 3 §3 says: arm A on `6ddf06d6…` and arm D on the pushed experiment commit, three runs
each, quoting everything §3 lists. Then the record, committed alone.

**Reply:** `241c-f270-round-4.md`.

## Round 5 (2026-12-19, after reply 241c and review 354)

**Pushed:**
- the barrier;
- the experiment, arm D: `a2f11101cbcf239674bacf58725dbe75f2d21d5b`;
- the process tree built after the barrier, in all five states. I checked the order myself:
  barrier, then tree, then the one query, with only `normal`'s idle and control trees earlier.

My gates are clean.

**Dispatch now**, as round 3 §3 says:
- arm A: `build_ref=6ddf06d6ad77ce8e59ca4bebfe2324b399c72918`, three runs;
- arm D: `build_ref=a2f11101cbcf239674bacf58725dbe75f2d21d5b`, three runs.

Quote everything §3 lists, then the record, committed alone.

**Reply:** `241d-f270-round-5.md`.

## Round 6 (2026-12-19, after reply 241d and review 355)

**Arm D's zeros are void.** In all three D runs, the web view wasn't in the process tree:
- `normal` lists 401, 406 and 401 writes as "not attributed". They include the web view's own
  `%LOCALAPPDATA%\forskscope\EBWebView\Local State`, `ShaderCache` and `DIPS-wal`, written by pids
  3708, 5592 and 7820.
- `_p14_f268_commandline_check` printed no `msedgewebview2.exe` line in any D run, while arm A,
  on the same harness, printed six per run.
- So any TokenBroker write by D's web view would also have been counted `foreign`. "0" was
  certain whatever the web view did.

Arm A attributes its web view normally, on the same harness. So the 29-name build changes how
the web-view processes start or are parented. My round-3 rule lacked a positive control inside
arm D; that's my miss, and this round adds it.

**Don't push or rewrite `42aec097`.** Drop it at the next reset, and write a new record after
this round's runs. It must say that round 5's arm D was void, and why.

### 1. One `test:` commit

1. **Find our web view by its command line, not only by the tree.** After the barrier, read
   4688 events since `since` whose `New Process Name:` ends in `msedgewebview2.exe` and whose
   `Process Command Line:` contains `--webview-exe-name=forskscope.exe`. Add these and their
   descendants to the tree.
2. **Print a completeness line** for every state: how many web-view processes the command line
   found, and how many the tree already had. For each one the tree didn't have, print its pid,
   creator pid, the creator's image (from 4688, or `?`), the first 300 characters of its command
   line, and the chain of creators up to the first pid that is either in the tree or has no
   4688 event.
3. **The in-arm positive control. FAIL as an instrument failure** if a state finds no web-view
   process at all, or, in `normal`, if any write under `%LOCALAPPDATA%\forskscope\EBWebView`
   still isn't attributed after step 1.

Both checks then read the completed tree. Nothing else changes.

### 2. Dispatch after I push it

Windows P14, `normal` mode:
- arm A on `6ddf06d6…`, two runs;
- arm D on `a2f11101cbcf239674bacf58725dbe75f2d21d5b`, three runs.

Quote each run's `BINARY-IDENTITY:`, the completeness lines and the chains, each state's
TokenBroker count and OK or FAIL, and the timing lines. Then the new record, committed alone.

**Reading it** (the verdict is mine): D's zeros count only in states whose completeness line
shows the web view, and only if `normal`'s EBWebView writes are all attributed.

**Reply:** `241e-f270-round-6.md`.

## Round 7 (2026-12-20, after reply 241e and review 356)

**Pushed:** the command-line web-view finder and the in-arm positive control (`ea2aac84`
locally). I checked the wiring in all five states: barrier, tree, extension, one query. In
`normal`, the EBWebView control comes before the TokenBroker filter.

One minor gap, no change needed now: the creator-chain walk has no cycle guard. A reused pid
could loop until the job's timeout. If you touch that function again, cap it at 64 steps.

**Dispatch now**, as round 6 §2 says:
- arm A: `6ddf06d6…`, two runs;
- arm D: `a2f11101cbcf239674bacf58725dbe75f2d21d5b`, three runs.

Quote everything round 6 lists, then the new record, committed alone, stating round 5's void.
Before reporting any zero, check that its own state's completeness line found the web view.

**Reply:** `241f-f270-round-7.md`.

## Round 8 (2026-12-20, after reply 241f and review 357)

**Pushed:** the record `07a48ebb`.

**The feature-name route is closed.** I read all five runs myself.
- **Arm A** (`6ddf06d6`): the web view was in the tree, 5 of 5. `normal` wrote 3 events in both
  runs.
- **Arm D** (`a2f11101`): the web view was found, 5 of 5, but 0 of 5 were in the tree. `normal`
  wrote 3, 2 and 2 events, now attributed.
- No instrument failure anywhere.

**The 29 names also do harm.** The processes carrying `--webview-exe-name=forskscope.exe` were
started by another `msedgewebview2.exe` (pids 1960, 4888, 1260), whose own creator is older than
the run. The web view was moved out of ForskScope's process tree. Both experiments come out.

### 1. Commit R, `fix:`: revert to F268's switches

`windows_browser_args()` goes back to `8310df29`'s string: wry's three names,
`--autoplay-policy=no-user-gesture-required`, and F268's four switches. Its test goes back too.
The doc comment keeps two sentences of history:
- the OneAuth/WAM names (#5760) were measured in handoff 153 and didn't stop the TokenBroker
  writes, with the run IDs;
- the 29-name set also moved the web view outside ForskScope's process tree.

Gates: test, both clippy runs, fmt.

### 2. Commit E, an experiment, separate: WebView2 InPrivate through a patched `dioxus-desktop`

Neither Dioxus 0.7.12 nor `main` exposes wry's `with_incognito`.

- **Vendor `dioxus-desktop` 0.7.9 exactly as Cargo uses it today** at `vendor/dioxus-desktop/`.
  - Copy only what the build needs: `Cargo.toml`, `build.rs`, `src/`, and any file `src/` pulls
    in with `include_str!`/`include_bytes!`.
  - Verify the source: the `.crate`'s sha256 must equal `Cargo.lock`'s checksum for it. Say so in
    the reply.
  - Add `LICENSE-MIT` and `LICENSE-APACHE` from DioxusLabs/dioxus at tag `v0.7.9`; the crate
    tarball has none, and MIT requires the notice.
- **The change inside it, and nothing else:**
  - a `Config` field and a `with_incognito(bool)` method, mirroring wry's;
  - one `.with_incognito(...)` call on the `WebViewBuilder` chain in `webview.rs`.

  Write `vendor/dioxus-desktop/VENDORED.md` with the source, version and checksum, the exact
  diff, why (F270, this handoff), and when to remove it (upstream exposes incognito).
- **Wire it in:**
  - `[patch.crates-io] dioxus-desktop = { path = "vendor/dioxus-desktop" }`;
  - the workspace `exclude`s it;
  - `Cargo.lock` updated so `--locked` builds;
  - ForskScope calls `.with_incognito(true)` on Windows only, `cfg(windows)`, with a comment
    naming F270.
- **Why it's safe:** wry 0.53.5 on Windows still passes the data folder to the WebView2
  environment, and incognito only sets `SetIsInPrivateModeEnabled` on the controller
  (`webview2/mod.rs` 282–345, 403). So portable, `--data-dir` and `--private` keep their
  folders. ForskScope uses no web storage, so nothing is lost.
- **Gates:** test, both clippy runs, and `cargo fmt --all -- --check`. `--all` reaches path
  dependencies; if the vendored crate fails it, say so, and don't reformat it beyond the change.
  Also `cargo xtask` gates, if any of them walk `vendor/`.

### 3. The measurement (dispatch after I push R and E)

Windows P14, `normal` mode:
- **Arm R:** the pushed R, two runs. This is the baseline and the shipping candidate if E fails.
- **Arm E:** the pushed E, three runs.

Quote what round 6 listed, and say whether InPrivate shows in the browser process's command line
(WebView2 may add a switch for it). E's zeros count only with the web view found *and* in the
tree, in that same state.

**Reading it** (the verdict is mine):
- If R writes in at least one of two runs and E writes in none, InPrivate goes forward. Then a
  full P14, normal and `--break`, decides it.
- If E still writes, both come out, and the owner's promise decision returns.

Then the record, committed alone.

**Reply:** `241g-f270-round-8.md`.

## Round 9 (2026-12-20, after reply 241g and review 358)

**Pushed:**
- **R** (the revert): `2dc028579d01ec84306e1cdfaae5a4e842e9ef13`. Identical to `8310df29`'s function and test tokens.
- **E** (InPrivate): `6a705b8064e000e9220170a95e3ee00aa3f57286`. The vendored tree equals the registry crate byte-for-byte except the
  stated diff (one field, one default, one method, one builder call), and `build.rs` and
  `Cargo.toml` are identical.

**One change from your commit.** E was built on top of the held commits, so on `origin/main`
`THIRD-PARTY-LICENSES.txt` conflicted. I resolved it by regenerating with
`cargo xtask third-party-licenses` on that base. `Cargo.lock` and `Cargo.toml` applied cleanly.
My gates on the pushed pair are clean:
- 529 passed and 2 ignored;
- `--workspace --all-targets` clippy, native and `x86_64-pc-windows-gnu`, with `-D warnings`:
  exit 0;
- fmt clean;
- `third-party-licenses --check`, `audit-deps` and `crate-boundaries` all pass.

**At your next reset:** the held F258 (`jiff`) and F267 (`app-json-settings`) commits touch
`Cargo.lock` and `THIRD-PARTY-LICENSES.txt` too. Resolve any conflict by taking `origin/main`'s
side, then regenerating: `cargo update -p <their crate> --precise <their version>` as each
commit did, and `cargo xtask third-party-licenses`. `range-diff` will then show those two as `!`,
not `=`. Quote what changed in each, and nothing else may change.

**Dispatch now**, as round 8 §3 says:
- arm R: `build_ref=2dc028579d01ec84306e1cdfaae5a4e842e9ef13`, two runs;
- arm E: `build_ref=6a705b8064e000e9220170a95e3ee00aa3f57286`, three runs.

Quote everything listed there, then the record, committed alone.

**Reply:** `241h-f270-round-9.md`.

## Round 10 (2026-12-20, after reply 241h and review 359)

**Pushed:** the record `3ab9e804`.

**InPrivate doesn't stop it.** Arm E (`6a705b80`) wrote in 3 of 3 runs, with the web view in the
tree, 5 of 5, everywhere. It comes out.

**But the timings point at the trigger.** I read all five runs myself.
- In arms R and E, the only writes came in `forskscope-data folder`, 0.13–0.29 s after the
  harness **killed** the app with `terminate()`, at about 6.2 s after launch.
- That state and `--data-dir (not-yet-existing)` are the only two that end the app with
  `terminate()`. Every state that closes the window cleanly wrote nothing in all five runs.
  That includes `normal`, which runs for over a minute.
- The earlier `8310df29` runs fit too. Their writes were in `forskscope-data folder` and
  `--data-dir (not-yet-existing)`, about once per run, at the first kill.

**Hypothesis:** on the shipping baseline, the TokenBroker write happens when ForskScope is
killed and its web view loses its host, not while it runs or closes normally. One causal test
decides it, before the owner's decision returns.

### 1. Commit X, `fix:`: remove the InPrivate experiment

Remove all of it:
- `vendor/dioxus-desktop/` and its `vendor/README.md` entry;
- the `[patch.crates-io]` line and the workspace `exclude` entry;
- the `main.rs` call and comment.

Restore `Cargo.lock` to the registry `dioxus-desktop` with its checksum, and regenerate
`THIRD-PARTY-LICENSES.txt`. Build this on `origin/main` **without** the held commits, so it
cherry-picks cleanly. Afterward `windows_browser_args()` stays at R. Gates: test, workspace
clippy native and Windows GNU, fmt, `third-party-licenses --check`, `audit-deps`.

### 2. Commit H, `test:`: a kill-or-close test

1. **`forskscope-data folder` and `--data-dir (not-yet-existing)` close cleanly**, through
   `_p14_quit_app`, after the same 6 s. That's the user's path. If the close doesn't make the
   process exit, FAIL with the same "not falling back to terminate() silently" message the other
   states use.
2. **A sixth state, last: `F270 kill probe`.**
   - A fresh `forskscope-data` layout. Launch, wait 6 s, `terminate()`.
   - Then the barrier, the tree, the command-line completeness, the one query.
   - Print the TokenBroker count and timing, and the result as `PROBE (F270 kill probe): <n>
     write(s)`. Never print OK or FAIL for it, and leave the run's exit status alone. It's the
     in-run positive control for the hypothesis, not a promise check.
   - It must run last, so a kill can't trigger a write before the clean states run.
3. The docstrings say why: F270, this round.

### 3. The measurement (dispatch after I push X and H)

Windows P14, `normal` mode, `build_ref=<the pushed X>`, **three runs**. For each run, quote:
- `BINARY-IDENTITY:`;
- every state's completeness line, TokenBroker count and OK or FAIL;
- the probe's line and its timing lines.

**Reading it** (the verdict is mine):
- **The hypothesis holds** if every clean-closing state shows 0, with the web view found and in
  the tree, in all three runs, **and** the probe writes in at least two of three.
- **It's false** if any clean-closing state writes.
- **Not decided** if the probe never writes: the trigger may be "once per machine" rather than
  the kill. Then report, and don't add runs.

Then the record, committed alone.

**Reply:** `241i-f270-round-10.md`.

## Round 11 (2026-12-20, after reply 241i and review 360)

**Pushed:**
- **X** (InPrivate out): `4c32b041cc39873dea9eeabfe174990217b0f73b`. Its product files are byte-identical to R (`2dc02857`):
  `Cargo.lock`, `Cargo.toml`, `THIRD-PARTY-LICENSES.txt`, `crates/`, `vendor/`, `xtask/`. So
  R's gates stand.
- **H** (the kill-or-close test).

X was built on the held commits again, against round 10 §1's instruction, so its license file
conflicted on `origin/main`. I took R's file, which is the correct content with the patch gone.

**One reading rule for the probe.** It prints "0 write(s)" even when its completeness line found
no web view. That can't fake "the hypothesis holds", which needs probe writes. But a probe zero
counts only if the probe's own completeness line found the web view. Quote that line. If you
touch the probe again, print "not measured" in that case instead.

**Dispatch now:** Windows P14, `normal` mode, `build_ref=4c32b041cc39873dea9eeabfe174990217b0f73b`, three runs, as round 10 §3 says.
Then the record, committed alone.

**Reply:** `241j-f270-round-11.md`.

## Round 12 (2026-12-20, after review 361 and the owner's decision)

**Pushed:** the record `5ed6cb09`. **The owner chose to tell users** (2026-12-20). The promise
change is RFC-091's amendment of 2026-12-20, which I wrote; read it first. This round puts it
into the guides and the harness, then P14 gets its verdict.

### 1. A `docs:` commit: the guides, exact text

- **`docs/src/users/installation.md`**, in the paragraph introducing the three ways. After the
  macOS sentences, ending "…a `forskscope-data` folder is not looked for.", add:

  > On Windows, one thing outside ForskScope's control still touches your home folder:
  > Microsoft's web view component (WebView2) may update a few small files in Windows' own
  > account-token cache, `%LOCALAPPDATA%\Microsoft\TokenBroker`. Everything of ForskScope's own
  > (settings, session, and the web view's data) stays in the folder you chose. ForskScope
  > doesn't read those cache files and can't prevent the write.

- **`docs/src/intermediate/cli.md`**, under `--data-dir`: change "— nothing is written to your
  home folder." to "— nothing of ForskScope's own is written to your home folder (on Windows,
  see [Running portably](../users/installation.md#running-portably) for the one exception
  outside its control)." Check the anchor still resolves.

Nothing else: README and the site say "keeps everything of its own", which stays true. Run the
docs gates (`cargo xtask` checks that walk `docs/`, and mdbook if CI builds it).

### 2. A `test:` commit: P14 counts the disclosed write instead of failing on it

1. `_p14_fs_audit_check` also returns each attributed event's pid and `Process Name:` image.
   Update every caller; their pass conditions don't change.
2. **Excuse exactly F270's write:** an attributed write whose object is under
   `%LOCALAPPDATA%\Microsoft\TokenBroker\Cache\` and ends in `.tbres`, **and** whose image ends
   in `msedgewebview2.exe`. Print `<state>: F270 (disclosed, RFC-091 amendment 2026-12-20): <n>
   write(s)` with the timing lines, and leave it out of the state's other checks.
3. **Anything else under `TokenBroker\`, or any such write by another image** (`forskscope.exe`
   above all), still FAILs, with the F270 message.
4. **Remove the kill probe.** Its question is answered. Keep the two clean closes; they're the
   user's path.
5. `--break` touches inputs only. Check that no branch passes only under `--break`.

### 3. P14's acceptance runs (dispatch after I push both)

Windows P14, `normal` **and** `--break`, on `build_ref=4c32b041cc39873dea9eeabfe174990217b0f73b`
(main's product is unchanged since then). For each run, quote:
- `BINARY-IDENTITY:`;
- every state's completeness line, the F270 disclosed count and OK or FAIL;
- `--break`'s failure lines.

The verdict on P14, and on handoff 146's B3 P14 item, is mine. Then the record, committed
alone.

**Reply:** `241k-f270-round-12.md`.

## Round 13 (2026-12-20, after reply 241k and review 362)

**Pushed:** the guides (word for word as specified; the anchor resolves) and the harness:
- `_p14_fs_audit_check` returns the pid and image;
- the excuse is exactly `.tbres` under `TokenBroker\Cache\` by `msedgewebview2.exe`, and
  anything else under `TokenBroker\` still FAILs;
- all five callers use the filtered list;
- the kill probe is gone.

You were right that a dispatch runs `main`'s harness, which is why §3 said to dispatch after I
push.

One case to watch, no change now: a 4663 event on the `Cache` folder itself, not a `.tbres` file
in it, would FAIL as undisclosed. None of the write lists so far has had one. If it shows up,
quote it, and I'll decide.

**Dispatch now:** Windows P14, `normal` and `--break`, on
`build_ref=4c32b041cc39873dea9eeabfe174990217b0f73b`. Quote what §3 lists, then the record,
committed alone.

**Reply:** `241l-f270-round-13.md`.

## Closed (2026-12-20, review 363)

Runs `50625734699` (normal) and `50625743162` (`--break`) on `4c32b041`, read by me:
- **normal:** every state OK. The web view was found and in the tree, 5 of 5, everywhere.
  `forskscope-data folder` showed 4 disclosed writes. No undisclosed TokenBroker write, and no
  `instrument:` line.
- **`--break`:** every state FAILed for its own known reason, and the disclosed filter hid none.
  `forskscope-data folder`'s failure lists the EBWebView home writes.

**P14 is accepted for `0.206.0`. F270 is disclosed** (RFC-091 amendment 2026-12-20). This
handoff is closed. The record's verdict sentence was changed to cite this review: a reply and a
record report evidence, and the verdict is the architect's.
