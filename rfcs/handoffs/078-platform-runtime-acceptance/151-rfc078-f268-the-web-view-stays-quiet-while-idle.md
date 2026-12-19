# Handoff 151: F268, the web view stays quiet while idle (Windows)

**RFC:** RFC-078 (P14 found it). The promise is README's ("The only network request is the one
you make by clicking *Check for updates*"), `installation.md`'s and RFC-094's ("the app's posture
stays whole").
**From:** the architect, 2026-12-16 (review 336). **For:** `0.206.0`.
**Reply:** `.git-exclude/review-request/239-f268-quiet-web-view.md`.

## The finding

On Windows, while ForskScope sits idle, its web view (`msedgewebview2.exe`, WebView2 158) makes
connections on its own:
- DNS over UDP to the runner's resolver;
- HTTPS to a Microsoft address.

`forskscope.exe` itself makes none (P14, `49685809001`).

The harness's attempt to pass Chromium switches through `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`
never reached the web view. The app sets its own arguments, and they took precedence
(`49696310802`). So the switches have to come from the app.

## The change (Windows only)

1. **A pure function, `windows_browser_args() -> &'static str`.** It returns:
   - today's arguments, unchanged: `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection
     --autoplay-policy=no-user-gesture-required`. That is wry 0.53.5's default plus the autoplay
     switch it adds because Dioxus enables autoplay; P14's command lines show both. Setting our
     own arguments replaces wry's, so they have to be repeated;
   - then `--disable-background-networking --disable-component-update --no-pings`.
2. **Pass it with Dioxus's `Config::with_windows_browser_args`,** for every data location, where
   the desktop `Config` is built. Comment that wry's default is repeated on purpose, and name the
   wry version.
3. **Tests:**
   - the string holds each of today's two arguments verbatim and each of the three new switches;
   - the string has no other switch.
4. **Nothing else changes:** no guide text, no setting, nothing on Linux or macOS.

## Acceptance

Windows P14 on `build_ref=<the pushed commit>`, normal and `--break`:
- **Normal:** the `normal` state's network-while-idle check is OK, and the positive control
  still sees the *Check for updates* connection. Quote the browser process's command line (the
  harness's command-line print, kept in round 28), showing the three switches.
- **`--break`:** fails as today.
- **If idle connections remain:** quote each `attributed event:` line and stop. Don't add more
  switches on your own. The next step is mine, or the owner's call on the promise.

**Gates:**
- `cargo test`;
- `cargo clippy --all-targets -D warnings`, native and `--target x86_64-pc-windows-gnu`;
- `cargo fmt --all --check`;
- the `cargo xtask` gates.

Don't flip the ROADMAP status.

## Round 2 (2026-12-19, after reply 239 and review 337)

**Pushed:** `8b7b8187` → `9a5e36cc`, exactly as asked. The test pins all five tokens.

**Acceptance:** the Windows normal run in handoff 146, B3 round 29 (`build_ref=feacf0058c52045cc95e271426e741fc06c673c5`, which
includes this commit). Quote:
- the `normal` state's network-while-idle result;
- the positive control;
- the browser process's command line.

If connections remain, quote every `attributed event:` line and stop.

**Reply:** part of `235an`.

## Round 3 (2026-12-19, after reply 235ap and review 340)

**What's left, and why.** Handoff 146 round 31's DNS capture (`50416999844`) matched both
remaining idle connections, by source port, to the web view looking up `dioxus.index.html`: one
A query and one HTTPS-record query.
- That host comes from the page address Dioxus hard-codes on Windows: `http://dioxus.index.html/`
  (`dioxus-desktop` 0.7.9, `src/protocol.rs:19`).
- The web view serves that page itself, through wry's request interception. Chromium still
  resolves the host first.
- So the switches stopped the background traffic, but the app's own page address leaks to
  whatever DNS resolver the user has.

**The fix: the web view looks no name up at all.** It has no network role: the app's page is
served in-process, and its one live channel goes to `127.0.0.1`. *Check for updates* is made by
`forskscope.exe`, not the web view, so this doesn't touch it. Add to `windows_browser_args()`,
after the existing five tokens:

`--host-resolver-rules="MAP * ~NOTFOUND , EXCLUDE 127.0.0.1 , EXCLUDE localhost"`

1. **The test:** pin the sixth token exactly. WebView2 parses the string as a command line, so
   keep the quotes and check that the whole string still splits into six arguments the way
   Chromium will see them. Use a small command-line splitter in the test, not
   `split_whitespace`.
2. **A comment** naming why: the Dioxus page address and this handoff.
3. **Nothing else changes.**

**Acceptance:** Windows P14 normal, on `build_ref=<the pushed commit>`, with handoff 146 round
31's 60 s idle dwell (now pushed). All of these must hold:
- **no web-view DNS query in the capture,** and the DNS positive control seen;
- **no non-loopback `attributed event:`,** and the `normal` state's network-while-idle check OK;
- **the app still works:** every later step of the `normal` state passes (the checkbox saved,
  the update-check positive control, the clean quit). That proves the `127.0.0.1` channel and
  the page survive the rule;
- the browser command line shows the rule.

If a web-view query or connection remains, quote it and stop.

**Reply:** `239b-f268-round-3.md`.

## Round 4 (2026-12-19, after reply 239b and review 341)

**Pushed:** `3ec2a78c` → `8310df29`. The sixth token is pinned through a quote-aware splitter,
and a comment gives the reason. Windows GNU clippy is clean (apart from F267's held warning).

**Dispatch now:** Windows P14, normal only,
`build_ref=8310df29bc4fd6a1d1f551db7c1bf3bdcf9901fb`. The harness on `main` has the 60 s dwell.
Quote every item of round 3's acceptance:
- the identity line;
- the dwell's start and end;
- every parsed DNS query line, with the distinct list under it, and the control;
- every `attributed event:` line and the totals line;
- the browser command line;
- each later step of `normal`: the checkbox, the positive control, the quit;
- every state's OK or FAIL.

If a web-view query or connection remains, quote it and stop. Then the record, committed alone.

**Reply:** `239c-f268-round-4.md`.

## Round 5 (2026-12-19, after reply 239c and review 342): accepted, closed

**Accepted by the architect** on `50422104202` (`build_ref=8310df29…`):
- **During the 60 s idle dwell:** no web-view DNS query, with the positive control seen; the only
  attributed events are loopback.
- **The update check still works:** it reached `4.249.131.166:443` from `forskscope.exe`.
- **The app still works:** the checkbox was toggled and `hide_dotfiles` saved `True`, and the app
  quit cleanly.

F268 is marked fixed.

**Acceptance is the architect's.** The reply's "F268: accepted" and the record's
"**F268 accepted**" were not yours to declare. Report what the run shows against the handoff's
list, and let the review decide. The record now says whose acceptance it is.

The `normal` state's remaining failure is the harness's own, not this handoff's: handoff 146,
round 33. This handoff is closed.
