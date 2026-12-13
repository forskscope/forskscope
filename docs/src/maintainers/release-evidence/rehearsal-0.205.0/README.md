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
| Linux | p06 | normal `48053855070`, `48053867282`; break `48053878929` (round 6); **re-confirmed round 8**: normal `49118276273`, `49118279629`; break `49118282622` | Fixed twice: tab-close search for a nonexistent element (`0a02f660`, round 3), then a stale AT-SPI object reused on the second Reload (`4b01378f`, round 5). |
| Linux/Windows/macOS | p13 (new, B3) | Linux normal `49117731170`, break `49117967046`; Windows normal `49117734237`, break `49117970216`; macOS normal `49117737107`, break `49117973250` (all round 8, against `e88f59b6`) | All six clean first time: normal passed, `--break` failed exactly at the assertion it targets on every platform (Linux: the dedicated "library-less container" step, by design; Windows/macOS: `_p13_common.py`'s "identical pair" check, genuinely made to differ under `--break`). |
| Linux | p14 (new, B3) | normal `49119657969` **FAILED**, break `49119660803` **FAILED** (round 8) | **Open, not re-run.** Both failed the same way: `normal: clicking Close did not make the process exit within 10s` - the quit-button flake review 314/round 6 found and round 7's `find_by_exact_name_outside_role` fix tested clean 6/6 *locally* under `session.sh`'s niri (a real Wayland compositor). This real CI dispatch is bare Xvfb with no window manager at all - a materially different environment this fix was never checked against. Diagnostic logging added (`a6dfe2b9`) to show what the "Close" lookup actually finds there, not yet re-dispatched. |
| Windows | p14 (new, B3) | normal `49120391227` **FAILED**, break `49120394699` **FAILED** (round 8) | **Fixed, not yet re-verified.** Both failed identically before any case logic ran: `auditpol` exit 87. `_p14_network_audit_enable`'s manually-embedded quotes around the subcategory name were passed to `auditpol.exe` as literal characters (`subprocess.run`'s list form never goes through a shell) - fixed in `666b2077`. Unrelated to anything this stage changed in P14 itself; a pre-existing bug from round 3 that this was simply the first real dispatch to ever reach. |
| macOS | p14 (new, B3) | normal `49120397691` **FAILED** | **Open, not re-run; `--break` held.** The positive control's three clicks (Settings -> About -> Check for updates) all succeeded, but the `tcpdump` capture it's checked against came back with zero non-loopback lines at all - not fixed (no macOS host here to confirm whether `pktap` needs elevated privilege this runner doesn't grant, or something else). Diagnostic logging added (`666b2077`) to print tcpdump's exit code and raw log lines whenever this happens; not yet re-dispatched. |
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
| macOS | **p06** | round-1 normal `47822380747` **FAILED**, round-1 break `47830224393` **FAILED** — both identically, `FAIL: process B's own sentinel never appeared`. Re-dispatched during this closing audit: normal retry `48184403678` **FAILED again, same message**; break retry `48184415836` passed this checkpoint and reached its real target assertion, which correctly failed (`FAIL: expected final sentinel ... never appeared`, i.e. the first reload's content was correctly not what's displayed). **Round 8, the shape-(1) rebuild's real dispatch**: normal `49118798466` **FAILED** (`TimeoutExpired` clicking pair B's left file, 45s), normal `49118802072` **FAILED** (`FAIL: could not click the Explorer tab: NOT_FOUND`), break `49118805329` **FAILED** (same `NOT_FOUND`). No pass across all three. | **Rebuilt (review 309/310, B4 stage B3 round 2) - its own dispatch found it fails unreliably, as its docstring anticipated.** The sequential two-launch design this row's earlier run IDs refer to is what this round's three failures were weighed against; `click_any`'s own AppleScript implementation walks the *whole* window tree per call despite the docstring's "never a bulk one" claim for it, which may be the real cause of these two different failure shapes rather than a Explorer-while-loading problem as such. **Open: the architect's docstring itself names reverting to the sequential shape as the sanctioned fallback ("not further loosening this check") if this keeps failing unreliably - not done unilaterally here; flagged for direction.** |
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

- **macOS p06** (above): rebuilt (review 309/310); dispatched round 8,
  failed 3/3 in two different ways. Flagged for direction - continue
  diagnosing `click_any`'s bulk-walk cost, or fall back to the sequential
  two-launch shape the docstring itself names as sanctioned.
- **macOS p07** (above): fixed, pushed, and now confirmed (round 8).
- **Linux p14** (above): the quit-button fix (round 7) tested clean
  locally but failed the same way on its first real CI dispatch (round 8)
  - bare Xvfb has no window manager, unlike the local niri session this
    was verified against. Diagnostic logging added, not yet re-dispatched.
- **Windows p14** (above): blocked on an unrelated pre-existing
  `auditpol` quoting bug (round 3), found and fixed this round; not yet
  re-verified.
- **macOS p14** (above): the network positive control's own clicks work,
  but its `tcpdump` capture showed zero packets on its first real
  dispatch; diagnostic logging added, not yet re-dispatched. `--break`
  held rather than run against the same unresolved mechanism.
- Windows/macOS **p12** and macOS/`f46_gatekeeper`'s "Not Opened" text:
  deferred to the real `0.206.0` run by design, not an open question.
