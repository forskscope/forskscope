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
