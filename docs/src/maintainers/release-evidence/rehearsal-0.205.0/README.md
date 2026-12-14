# Rehearsal — 0.205.0

**This is a REHEARSAL, not a Gate D input.** RFC-078 B4 stage B (handoff
146, unit B2): "One rehearsal runs against the latest published release...
Its results don't count toward Gate D." `0.205.0` was the latest published
tag when this ran (2026-12-07 onward); it was never built for this
purpose, only downloaded and digest-verified like any other M5-A run.
**B2 is closed** (review 308, `ROADMAP.md` updated in `2f51b6a4`). This
file is its final record — facts and run IDs, not a retelling of the
rounds.

Dispatched via `m5-evidence-linux.yml` / `m5-evidence-windows.yml` /
`m5-evidence-macos.yml`, `tag=0.205.0`. Full per-run log excerpts for the
first dispatch round live at `.git-exclude/review-request/235b-evidence/`
(untracked, local); later rounds' run IDs are quoted inline in
`.git-exclude/review-request/235{c,f,g,h,i,j,k}-*.md`.

## Final state, every P01-P12 case (or platform equivalent)

Unless noted, **normal passed and `--break` failed exactly at the
assertion it targets** — a genuine, non-vacuous falsifiability check.

| Platform | Case | Final run ID(s) | Notes |
|---|---|---|---|
| Linux | p01–p03, p05, p09, p11 | `47819163969`/`47819169622`/`47819174695`/`47819470688`/`47820058105`/`47820068015` (normal, round 1); corresponding round-1 break IDs in `235b-evidence/SUMMARY.md` | Clean from round 1, never touched again. |
| Linux | p04 | round-1 normal failed (`47819465023`, Redo moved beside Undo, RFC-097 stage 3); fixed in `3e68b084` | Re-run ID not separately quoted after the fix; the fix is shared code with Windows/macOS p04 below. |
| Linux/Windows/macOS | p13 (new, B3) | Linux normal `49117731170`, break `49117967046`; Windows normal `49117734237`, break `49117970216`; macOS normal `49117737107`, break `49117973250` (all round 8, against `e88f59b6`) | All six clean first time: normal passed, `--break` failed exactly at the assertion it targets on every platform (Linux: the dedicated "library-less container" step, by design; Windows/macOS: `_p13_common.py`'s "identical pair" check, genuinely made to differ under `--break`). |
| Linux | p14 (new, B3) | Round 8 normal `49119657969`/break `49119660803` **FAILED** (quit-button flake, bare Xvfb has no window manager). Round 9's `WM_DELETE_WINDOW`-direct fix (`4dbc0f05`) still failed the same way on round 10's dispatch - could still target the wrong window when more than one candidate existed. Round 11 added a `map_state == IsViewable` requirement (`de745492`->`6157b2fb`) - not dispatched that round (local `Xvfb` reproduction was blocked: not installed, and working around the blocked `sudo` install was correctly refused by this session's own sandboxing). **Round 12**: reproduced locally instead, via a rootful (non-rootless) `Xwayland` with no window manager layered under `session.sh --no-app` + `atspi-private-bus.sh` - confirmed the exact root cause: `0x...001` (GTK's hidden, unmapped leader window) genuinely advertises `WM_DELETE_WINDOW` and would still be picked without the viewability filter; with it, the real viewable window is chosen instead, and both normal and `--private` quit cleanly (6/6 local, both normal and `--break`). Also fixed a local-diagnostic-only bug, `_p14_describe_window` reading an internal `_BaseDisplay` instead of the real `Display` (`9e76d388`). **Real CI dispatch, round 12** (on already-pushed `6157b2fb`, before `9e76d388`): break `49181918781` - all six states correctly **FAILED** at their own targeted assertion, no quit-flake anywhere, confirming the fix. Normal `49181915681` - 4/6 **OK** (`forskscope-data folder`, both `--data-dir` states, `--private (seeded settings ignored)`), but **two new findings, previously masked by the quit-flake**: `FAIL (normal)`, writes outside the allowed prefixes under `.cache/mesa_shader_cache/...` (software-GL shader cache; not yet in the allowed-prefix list - may be a legitimate system cache or a real leak, not determined); `FAIL (--private (temp folder lifecycle))`, `/tmp/forskscope-private-2` still existed after quitting - cleanly, not under `--break` - "atexit cleanup did not run or did not remove it." Neither investigated further this round (outside this round's own scope; no F-number registered). |
| Windows | p14 (new, B3) | Round 8 normal `49120391227`/break `49120394699` **FAILED** (`auditpol` exit 87, literal embedded quotes never reaching a shell) - fixed `666b2077`. Round 9's re-dispatch (on the pushed fix) got past that for the first time and found two more: `could not find the Settings button` (diagnostic logging added, `1843576b`, not resolved), and new writes under the real `%LOCALAPPDATA%\forskscope\EBWebView\...` outside each state's configured data root (not a harness bug; not attempted - outside a harness fix's scope). `--private (seeded settings ignored)` also failed with `japanese_found=True`, unexplained. Round 10 fixed the Settings-button lookup and home-write attribution (`fb03135e`) but round 11's real dispatch (`49176781978`/`49176785503`) failed before any state ran: round 10's own SACL step, `icacls <root> /setaudit`, returned exit 87 - checked against Microsoft's documentation, `/setaudit` was never a real `icacls` switch at all. Replaced with `auditpol /resourceSACL` (`94854a33`) - **review 320 rejected this**: it is a *global* object-access policy that can wrap the Security log and silently lose events, exactly what the non-writable `--data-dir` state needs to see. **Round 12**: replaced with a scoped, inheritable `FileSystemAuditRule` on each root via `Get-Acl -Audit`/`AddAuditRule`/`Set-Acl`, plus enlarging the Security log and a new `_p14_security_log_covers(since)` proof wired into all five states (`44ce6377`). Compile-checked only - no Windows host available here; not yet pushed or dispatched. The Settings-button/`EBWebView`-leak/`japanese_found` findings from round 9 are all still open, unconfirmed against the current code. |
| macOS | p14 (new, B3) | Round 8 normal `49120397691` **FAILED** (positive control's clicks succeeded; `tcpdump` showed zero non-loopback lines) - diagnostic logging added (`666b2077`). Round 9 fixed the capture itself (`sudo -n`, "listening on" gate, per-packet PID attribution, IPv6, a 15s poll for the positive control) - `b5c660db`, not dispatched that round. Round 10's dispatch (on the pushed fix) found the attribution regex (`pid \d+`) never matched the real `tcpdump -k` format (`proc <name>:<pid>`/`eproc <name>:<pid>`) - fixed `8cd9ccaf`. **Round 11's dispatch**: normal `49176765137` **PASSED** - first full pass this case has ever had, including the positive control attributing a real packet. Break `49176768748` **FAILED** two ways: (1) "could not find the Settings button: NOT_FOUND" at the positive control's first click - root-caused **round 12**: the real UI genuinely needs the wall-clock settle time the normal run's own stop/restart-capture overhead happens to supply before its click, which `--break`'s immediate click never got - not a product finding; (2) the `--private`/`--data-dir` (`--break`, flag omitted) state crashed the whole run with an uncaught `subprocess.TimeoutExpired` (a self-sustaining GUI app, not a self-exiting one) - fixed `4e76d321`->`4d8433ee` (pushed, round 11). **Round 12** fixed (1) by giving `--break`'s click a throwaway warm-up capture that spends the same overhead, while the click's own packet still lands inside the real, continuously-open idle capture (`df2b05fc`). Not yet re-dispatched - pushed only through `4d8433ee`; `df2b05fc` is local. |
| Linux | p07 | normal `48019100228`, `48019112025`; break `48019122448` (round 4) | Fixed: stale Up-button glyph search, and Home moved into the pane's "More" menu (F185) but never ported to this case (`0a02f660`, round 3). |
| Linux | p08 | round-1 normal failed (stale fixture path); fixed in `3e68b084` | Re-run ID not separately quoted after the fix. |
| Linux | p10 | round-1 normal failed (stale "disabled for security" message); rewritten for real `.xlsx`/binary comparison, RFC-085 (`959053bb`, round 2) | Confirmed in a local AT-SPI session per round 2's reply; no separate CI run ID quoted. |
| Linux | p12 | round-1 normal failed (stale fixture path, same as p08); fixed in `3e68b084` | Re-run ID not separately quoted after the fix. |
| Windows | p01–p03, p06, p09, p11 | `47820357659`/`47820362211`/`47820648368`/`47820956179`/`47820962455`/`47821251620` (normal, round 1) | Clean from round 1, never touched again. |
| Windows | p04 | round-1 normal failed (same Redo move); fixed in `3e68b084` | Re-run ID not separately quoted. |
| Windows | p05 | `47820657760` (normal, round 1); break crashed in pywinauto's own `descendants()` (`KeyError: None`), fixed in `3e68b084` | Crash was in the harness, not the targeted assertion. |
| Windows | p07 | **MOVED TO 0.206.0 — F257.** Final measurement: `48177585048` (round 8). | Positive control confirmed sound (2 `.path-bar` elements found both times); 4 then 15 `.tree-row` elements found; every row `control_type='DataItem' name=''`, children carry real names. **F70 is this same finding** — rows render; they carry no own accessible name. Waits for handoff 141's fix, which lands in `0.206.0`. Harness fixes along the way: stale fixture path (`3e68b084`), Edit-path/Home-via-More-menu ported from Linux (`0a02f660`), pane-scoping for "More" buttons (`8dd6e83f`/`16710c04`), `measure_pane_rows` wrongly scoped to the `.path-bar` wrapper instead of the whole window (`298dc826`, round 5), corrected to a whole-window walk with the `.path-bar`-count positive control (`321caa9e`, round 7). |
| Windows | p08 | round-1 normal failed (stale fixture path), fixed in `3e68b084`; break `47826705431` (round 1, already correct) | |
| Windows | p10 | round-1 normal failed (stale message); rewritten (`398498c9`, round 2) | No separate CI run ID quoted after the rewrite. |
| Windows | p12 | **MOVED TO 0.206.0 — F261.** | Round-1 finding: RFC-097 stage 1 inserted a "Text size" field ahead of Theme, shifting every later control's ordinal index — fixed as an ordinal-offset correction in `3e68b084`, then superseded by a full name-based rewrite (`298dc826`, round 5, F261, handoff 147) once ordinal lookup was judged too fragile in general. Review 305: "accepted. It waits for `0.206.0`'s tag, because the workflows only take published assets." Not yet re-dispatched against `0.205.0` after the rewrite — it cannot usefully be, since the rewrite is itself the F261 fix being verified against `0.206.0`. |
| Windows | `webview2_missing` | normal/break both OK (round 3 reply text; no separate run ID quoted) | `--break` polarity inversion and a too-loose title-only check fixed in `61874119` (round 2). |
| macOS | p01–p03, p09, p11_modal_focus | `47821813311`/`47821820385`/`47821825877`/`47824059582`/`47824346947` (normal, round 1) | Clean from round 1, never touched again. |
| macOS | p04 | round-1 normal hit a GitHub capacity infra failure (`47822109304`); retry passed per round 3's table | Infra, not a real result; no product/harness issue. |
| macOS | p05 | `47822115433` (normal, round 1); break retried once for a capacity-queue delay, `48019155409` (round 4) | |
| macOS | **p06** | **Not measured on macOS. The System Events instrument can't read WKWebView's content reliably (F63).** | Five shapes tried, same instrument, same result. Round 1: normal `47822380747`/break `47830224393` **FAILED**, `FAIL: process B's own sentinel never appeared`; retries normal `48184403678` **FAILED again, same message**, break `48184415836` reached its real target assertion and correctly failed there. Round 2 rebuild (bulk `click_any` -> depth-first, non-overlapping launches, review 309/310): round 8's real dispatch, normal `49118798466` **FAILED** (`TimeoutExpired` clicking pair B's left file, 45s), normal `49118802072` **FAILED** (`could not click the Explorer tab: NOT_FOUND`), break `49118805329` **FAILED** (same `NOT_FOUND`) - no pass across all three. Round 9's targeted `click_first` (depth-first, one node at a time, `b5c660db`) - held, never dispatched; round 10's real dispatch found all three still failed at the Explorer tab itself, `NOT_FOUND (visited 7-8 node(s))` - the accessible tree stays thin the whole time pair A's tab is loading, not a slow search. Reverted to the architect's own pre-approved fallback, the sequential two-launch shape (`8cd9ccaf`). Round 11's real dispatch on that fallback: two normal (`49176772596`, `49176775805`) and one break (`49176778741`), **all three FAILED** - two reproducing the *exact* historical failure this shape was originally abandoned over. **Round 12 (review 320): decided - removed** (`df2b05fc`): `p06`'s function, its `CASES` entry, the workflow's case option, and `click_first`/`clickFirstWalk` (now unused). The claim's primary proof is the deterministic tests (RFC-078 P06), and runtime integration is confirmed by Linux `p06`. |
| macOS | **p07** | round-1 normal `47822922530` **FAILED**, round-1 break `47830525665` **FAILED** — both identically, `FAIL: could not click 'Go up one directory' on the left ('↑'): NOT_FOUND`. **Re-dispatched round 8, against the pushed fix**: normal `49119309983` **passed** (both F72/F73 fixes confirmed; the right pane's PathBar-via-click limitation remains, recorded as a harness/technique limitation, not a product defect); break `49119313235` **failed exactly at its own target** (`FAIL (expected, --break): Forward is enabled after Back`). | **Confirmed.** Same bug class as Linux/Windows p07 (`0a02f660`, round 3) was never ported to macOS: the Up/Back/Forward `PathBar` buttons carry real `aria_label`/`title` text now ("Go up one directory"/"Back"/"Forward"), not the bare glyphs ("↑"/"←"/"→") this case searched for. Fixed in `7c52b352`, cherry-picked and pushed as `cd338aa8`. |
| macOS | p08_exit/p08_continue/p08_reset | `47823200558`/`47823494791`/`47823775926` (normal, round 1) | |
| macOS | p08_fs | round-1 normal failed (stale fixture path, same as Linux/Windows); fixed in `3e68b084` | |
| macOS | p10 | round-1 normal failed (stale message); rewritten (`398498c9`, round 2) | Same rewrite as Windows p10. |
| macOS | p12 | **MOVED TO 0.206.0 — F261.** Same history and status as Windows p12 above. | |
| macOS | `recon_gatekeeper` (informational probe, not a scored case) | Final 3-state run: `48021966070` (round 5) | State A (no quarantine): no dialog. State B (quarantined, as shipped `0.205.0`): `"ForskScope" is damaged...`, Cancel/Move to Trash. State C (ad hoc signed copy, quarantined): `"ForskScope" Not Opened...`, Done/Move to Trash — the run that answered F262. Crash on `open`'s own hang fixed in `0a02f660` (round 3). |
| macOS | `f46_gatekeeper` | **Verified as documented for `0.205.0`'s "damaged" message.** Normal: `48177558328` (round 8) — dialog text matched, Cancel closed it, a real `1024x677` window opened after `xattr -d`. Break: `48180408112` (round 8) — correctly failed with no window appearing within the timeout. (One earlier break attempt, `48177572280`, was a GitHub capacity infra failure, not a result.) | **The "Not Opened" message moves to `0.206.0` — F262**, since ad hoc signing starts there. Rebuilt around the dialog's own text rather than `spctl` (review 303: `spctl` refuses identically regardless of quarantine) — `8dd6e83f`+`16710c04` (round 4), then `321caa9e` (round 7) removed two `--break`-mode-only success branches (an inversion bug), normalized curly double-quotes as well as the curly apostrophe, and made the expected message depend on the binary's own reported version rather than a static constant. |

## F70 and F257 are the same finding

Windows `p07`'s final, positive-control-verified measurement found rows
that render but carry no own accessible name, while their children do.
This is F257 (handoff 141, fixed in `0.206.0`), not a separate
CI-environment rendering defect — `ROADMAP.md` already reflects this
(`2f51b6a4`).

## Open items carried forward (not blocking B3/B4)

- **macOS p06** (above): **decided, removed (round 12, F63).** Not an
  open item any more.
- **macOS p07** (above): fixed, pushed, and confirmed (round 8).
- **Linux p14** (above): the quit-button fix is confirmed, both locally
  (round 12) and on real CI (round 12 dispatch, both normal and
  `--break`). Two **new** findings it unmasked are open: `normal`'s
  `.cache/mesa_shader_cache/...` writes outside the allowed prefixes, and
  `--private (temp folder lifecycle)`'s temp folder surviving a clean
  (non-`--break`) quit. Neither investigated past the first observation;
  no F-number registered.
- **Windows p14** (above): the `icacls /setaudit`/`auditpol
  /resourceSACL` audit mechanism is now a scoped `Set-Acl`/
  `FileSystemAuditRule` approach (round 12) - written and compile-checked
  only, not yet pushed, dispatched, or confirmed on a real Windows host.
  Three earlier open findings (Settings-button lookup, an `EBWebView`
  user-data-folder leak outside each state's configured root, and
  `--private`'s `japanese_found=True`) are all still open and unconfirmed
  against the current code.
- **macOS p14** (above): normal passed in full (round 11). `--break`'s
  "Settings button NOT_FOUND" is root-caused and fixed (round 12, a
  settle-timing issue, not a product finding) but not yet pushed or
  re-dispatched.
- Windows/macOS **p12** and macOS/`f46_gatekeeper`'s "Not Opened" text:
  deferred to the real `0.206.0` run by design, not an open question.
