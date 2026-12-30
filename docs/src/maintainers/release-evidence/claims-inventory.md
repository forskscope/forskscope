# Platform-dependent claims inventory (RFC-078, B4 stage A, R1)

**A sibling file, not a section of `matrix-plan.md` (the handoff's own choice
to make, with a reason).** `matrix-plan.md` is the standing document — hosts,
cases, executors — that does not change per release. Keeping this inventory
separate keeps `matrix-plan.md` itself readable — forty-odd granular rows
inline would bury the plan a reader actually needs at a cut under this
file's own working detail. Linked from `matrix-plan.md` §1.

**This file is maintained, not one-time stage-A material (review 297 §1).**
R1's own rule is that no platform-dependent claim stays unevidenced at v1,
and a Gate D verdict cites this file to show that — which means it has to
stay true of whatever the guide says *then*, not just of the guide as read
on 2026-12-07. The guide keeps changing its claims (F256 changes one in
this very release). **The rule, going forward: a guide change that adds,
removes, or changes a platform-dependent claim updates this inventory in
the same commit.** Nothing enforces this mechanically yet — review is what
enforces it for now, the same way `cargo xtask i18n`'s "no unused message"
check enforces a parallel discipline for catalog entries without a
dedicated CI gate of its own.

**Scope.** Every page of `docs/src/users/` (13 pages) and
`docs/src/intermediate/` (6 pages) — read in full, not sampled. For each,
every sentence that could be true on one platform and false on another is
listed below, with the case that covers it, or a proposal where none does.
Pages (or parts of pages) that are pure logic — true identically on every
platform — are listed separately, briefly, in §3, to show they were read
without repeating forty rows of UI description that no platform touches.

---

## 1. Platform-dependent claims

Case column: an existing P01–P12 id where the claim is already in scope: a
new P13/P14/P15 step proposed below (§2); or **none yet** with a proposal.
"All" in the Platforms column means the claim names no platform — most such
claims are already covered on every row by an existing Required case, not a
gap.

### Install, launch, and artifacts (P01)

| Page & line | Claim (short) | Platforms | Case |
|---|---|---|---|
| `installation.md:32–38` | WebKitGTK 4.1 + GTK 3 runtime libraries required | Linux | P01 ("confirm documented prerequisites are sufficient") |
| `installation.md:40–42`, R2 | Tarball built on Ubuntu; starts on Arch too; untested elsewhere | Linux | P01, `tar.gz` artifact — already the subject of R2's own §1a note |
| `installation.md:46–91` | AUR is a **source** package, links the host's own libraries; `PKGBUILD` is a template, not buildable directly | Linux | P01, **AUR source build** — newly named by R2 |
| `installation.md:112–119` | Store listing lags the newest release | Windows | Not case-bearing — a claim about GitHub/Store sync process, not the binary. No case; stays an operational note. |
| `installation.md:121–131` | Zip tested on Windows 11; installs but untested on Windows 10 1809+ | Windows | P01, Windows 11 row (Required); Windows 10 row stays Withdrawn, matching |
| `installation.md:133–136` | Missing WebView2 detected at startup, message box, exit code 3 | Windows | P01 — now a CI case per R2 (WebView2 check forced to fail) |
| `installation.md:137–142` | Needs the Visual C++ redistributable; VCRUNTIME140.dll failure if absent | Windows | **Fixed (F260, `f77849a1`).** Was stale since the hybrid CRT (`0.193.0`, F45(a)) removed the dependency; the architect corrected the guide directly in round 1's review rather than wait for a stage-C pass — the paragraph now says ForskScope carries its own C++ runtime, nothing else needed. No case needed beyond P01's existing WebView2-prerequisite step; P01 confirms the *corrected* claim, not this one. |
| `installation.md:148–176`, `known-limitations.md:181–192`, `troubleshooting.md:119–141` | DMG, ad hoc signed (from `0.206.0`, F262), Gatekeeper, `xattr -d` | macOS | P01, `f46_gatekeeper` — **F46 now has a method** (R2, corrected 2026-12-08 review 305/round 6: CI quarantines the download, confirms the dialog's own text matches the guide's quoted message — "Not Opened..." from `0.206.0`, "is damaged..." before it, not `spctl` (round 4/5's `recon_gatekeeper` found it refuses identically either way) — dismisses it, then confirms the guide's `xattr -d` step produces a real window via System Events, not `pgrep`) — no longer "unverifiable," as the frozen plan's §3 said; evidence against `0.206.0` once that tag exists |
| `known-limitations.md:137–147`, `faq.md:135–154`, `troubleshooting.md:30–63` | WebKitGTK 4.1 vs 4.0; missing-library error | Linux | P01 (same prerequisite claim, three pages) |
| `known-limitations.md:191–195`, `troubleshooting.md:159–173` | Windows long-path support, registry/Group Policy toggle | Windows | P01 — already an existing addendum ("verify long-path behavior") |
| `installation.md:93–106`, `quick-start.md:5–16` | Build from source: the only path on non-x86_64 hardware or older-glibc distributions | Linux, any architecture | **Accepted, guide edited this round (review 297 §6.3).** No row in this plan runs on non-x86_64 Linux at all (every row is x86_64), and building one is out of this stage's resourcing. `installation.md`'s "Build from source" section now says so directly: "This path is not separately verified by the release matrix beyond the ordinary x86_64 development build." |
| `installation.md:224–259` | `SHA256SUMS`, per-platform verification commands | All | Not case-bearing in the functional sense — this *is* stage B/C's own verification step (R2: "digest-verified… per RFC-078 §5"), already how every harness downloads its artifact. No separate case; it is exercised every time P01 runs against a real download. |
| `installation.md:127` | "**Tested on Windows 11.**" | Windows | **Stage-C narrowing, recorded now (review 297 §7), not a guide edit yet.** R2's own wording for what CI can claim — "Windows 11 behavior as observed on Windows Server (GitHub CI)," nothing more — belongs here once there's a real Gate D verdict to state it in. Changes when that verdict exists, not before; recorded in `matrix-plan.md` §3 as a to-do rather than edited today. |

### Held claims — the Flatpak text exists; it's held, not missing (review 297 §2)

**Round 1 wrongly read the Flatpak's absence from the guide as an
undocumented gap.** It isn't: `670fbdc7` held four files' Flatpak content
back on purpose, because the project's own site had claimed a Flathub
listing that didn't exist yet. The text is in git, at `670fbdc7^`, and
**publishes with the listing** — stage C's candidate runs against it once
it's back. **The MSIX, separately, is not a gap at all** (review 297 §3):
users never download it directly — it's a workflow artifact the
maintainer uploads to the Store, and `installation.md`'s existing Store
section is already the user-facing claim P01 checks against that artifact
(handoff 140; the owner's decision not to make the MSIX a release asset).
No guide edit needed for the MSIX; the Flatpak restores with the listing.

| Held source (at `670fbdc7^`) | Claim (short) | Case once restored |
|---|---|---|
| `installation.md` ("### Flatpak") | `flatpak install flathub io.github.forskscope.forskscope`; `flatpak run io.github.forskscope.forskscope`; needs Flatpak ≥1.15.11 (older: no screen reader, untested startup); needs `--filesystem=home` or the Explorer is replaced by one message | P01 (Required, new) |
| `installation.md` ("### Flatpak") | A comparison already open by path (including a `git difftool`/`git mergetool` launch) needs **no** home grant — file forwarding reaches it through the document portal instead | P09 (see below) |
| `scripts-and-agents.md` | `flatpak run io.github.forskscope.forskscope compare …` / `… mcp --root <dir> …`; the MCP client config's `command: "flatpak"`; `--root` must be inside the home folder (or a separately granted one) — MCP paths aren't portal-forwarded the way `git difftool`'s file arguments are | P13 (see below) |
| `git-integration.md` ("## Flatpak") | `flatpak run --file-forwarding … @@ "$LOCAL" @@ @@ "$REMOTE" @@` (and `@@ "$MERGED" @@` for mergetool); works with no `--filesystem=home` grant; **a file outside the home folder reaches the app through the document portal, and no backup is made for it** (`⚠ No backup` in the status bar) — the save itself still reaches the real file; a file inside the home folder is passed directly, under the app's home permission, and is backed up as usual (F280, review 432: the held sentence said "no backup" for every forwarded file); folder forwarding (`--dir-diff`) needs Flatpak ≥1.18 | P09 (see below) |
| `threat-model.md` ("### 11. The Flatpak sandbox") | No network permission requested at all; the home grant is the one access beyond sandbox-private storage, checked live each launch; the document-portal "no backup" behavior above, restated as a threat-model entry; the program ID becomes the Flatpak app ID so the accessibility bus has a name to own | P14/P15 (see below) |

**Three case-to-row cells change because of this** (§2 below, reasoned
there, not just asserted here):
- **P13 on `linux-flatpak`: Required, not N/A.** The held text names exact
  documented forms (`flatpak run … compare …`, `… mcp --root …`) — exactly
  what P13 exists to confirm, on this row like any other.
- **P09 on `linux-flatpak`: Required, not Spot-check.** File forwarding is
  the Flatpak-specific risk P09's own procedure already probes for on
  every other row (backup creation on an existing destination) — and the
  held text says a forwarded file gets **no** backup at all, a real,
  documented difference from every other row's save behavior, not a
  lighter version of the same one.
- **P14 on `linux-flatpak`: Required, decided by the architect (review 298).**
  - **The code has no Flatpak branch in choosing where data lives.** `main.rs:338` and
    `startup_resolve` parse and apply `--data-dir` and `--private` exactly as on any Linux
    build. So both flags apply inside the sandbox.
  - **A `forskscope-data` folder beside the program can't exist there:** `/app` is
    read-only. So in the Flatpak, portable use means `--data-dir`.
  - **The held `installation.md` text gains one sentence when it publishes:** "In the
    Flatpak, use `--data-dir`; a `forskscope-data` folder beside the program isn't
    possible."
  - **The P14 steps on this row:**
    - **installed:** writes land only in the sandbox's own data folder
      (`~/.var/app/io.github.forskscope.forskscope/`);
    - **`--data-dir <a folder in home>`:** writes land only there;
    - **`--private`:** nothing is written. The capture includes `~/.var/app/…`.

### Compare/mergetool, save, and directory report (P02/P04/P05/P07/P09, platform-independent engine logic folded in at §3)

| Page & line | Claim (short) | Platforms | Case |
|---|---|---|---|
| `merging.md:78–88` | Save is atomic via temp-file + rename, not `fsync`'d | All | P04/P09 (Required everywhere) — this is exactly RFC-077's own open question about Windows replace-on-existing semantics that P09 exists to answer |
| `git-integration.md:39–52` (quoting `git help difftool`) | `--no-symlinks` is git's own default on Windows | Windows | **Not a ForskScope claim** — quoted verbatim from git's documentation, describing git's behavior, not this program's. No case: nothing here for this matrix to verify. |
| `settings.md:207–208` | "Hide hidden files" also excludes the NTFS hidden attribute, name aside | Windows | **None yet.** Propose folding into P07 as an explicit step: with "Hide hidden files" on, an attribute-hidden (not dot-prefixed) fixture file is excluded on the Windows row. |
| `directory-compare.md:102`, `features.md:78–79`, `settings.md:275–278` | Batch-copy restore manifest path: `$XDG_DATA_HOME/forskscope/manifests/` (Linux) / `%APPDATA%\forskscope\manifests\` (Windows) | Linux, Windows (macOS path absent from these three pages, though present in `troubleshooting.md:206`) | P07 ("per-file and batch copy confirmation, backup, **manifest**…", Required everywhere) — the manifest-path observable already belongs to an existing step; this just names where to look, per row |
| `troubleshooting.md:173–188` | `0.207.0` onward, a doubled settings/session folder from `0.200.0`–`0.203.0` is no longer moved back automatically — move `settings.json`/`session.json` out of it by hand | All | **None yet.** The automatic-relocation claim this row used to cover is gone (F246's removal, F248, 0.207.0); this is a plain how-to with no behavior left for a case to observe, so no case is proposed. |
| `troubleshooting.md:192–200` | `0.207.0` onward, a settings/session file from `0.165.0` or earlier is not read; install `0.166.0`–`0.206.x` once first to convert it | All | P08 (the `Unversioned` dialog-and-preserved-bytes sub-case this matrix already requires on Linux, macOS, and Windows) |

### Scripts and agents — `forskscope compare`/`forskscope mcp` (P13, new)

| Page & line | Claim (short) | Platforms | Case |
|---|---|---|---|
| `scripts-and-agents.md:14–16` | On Linux, `compare`/`mcp` need the same desktop libraries the GUI does — don't run in a library-less container | Linux | **None yet** — propose as a P13 step (below) |
| `scripts-and-agents.md:18–36` | **The Windows console doesn't wait** for a windowed program; piping or `-Wait -PassThru` does | Windows | **This is P13's own named risk** ("the Windows console is the platform-specific risk") — propose as P13's central step |
| `scripts-and-agents.md:38–45` | Where the binary lives per artifact (tar.gz/zip/AUR/app-bundle path; macOS needs a symlink or full path on `PATH`) | Linux, Windows, macOS | P01 (artifact layout, already Required — this is the same "inspect zip root/layout"/"app bundle layout" addendum, just for the CLI entry point rather than the GUI) |

**Proposed P13 steps** (none existed before this handoff; concrete enough for stage B):
1. `forskscope compare <fixture-left> <fixture-right>` from a plain terminal — exit code and `stdout` match the documented `text` output, on every platform.
2. Same, `--format json` — output parses as `forskscope.comparison/1` and validates against `docs/schemas/forskscope.comparison.v1.json` (`cargo xtask json-schema`'s own check, run here against a real captured sample instead of only at build time).
3. **Windows only:** run inside a plain `powershell.exe` (not redirected) and confirm the documented behavior — prompt returns before output, `$LASTEXITCODE` unset — then the two documented workarounds (`-Wait -PassThru`, piping) both actually wait and do set it.
4. **Linux only:** run `forskscope compare` in a container with no desktop libraries installed at all (not even the ones P01 needs) — confirm it fails with a library-missing error, the same shape as a GUI launch failure, not a different, undocumented one.
5. `forskscope mcp --root <fixture-dir>`: a `compare` tool call over stdio returns the documented structured content; a second concurrent call is refused, not queued; `show_to_person` (with `--allow-show`) opens the window — each once per platform.

### Where data lives (P14, new)

| Page & line | Claim (short) | Platforms | Case |
|---|---|---|---|
| `cli.md:42–82`, `installation.md:164–220` | `--data-dir`, a `forskscope-data` folder, `--private` — Windows and Linux only; each keeps writes inside its own folder, or nothing at all | Windows, Linux | **This is P14 exactly, already named in R3.** |
| `cli.md:76–82`, `installation.md:166–171` | Both refused on macOS (the system web view's own home-folder cache can't be redirected) — one stderr line, exit code 2 | macOS | P14 — "macOS: both modes refused, as documented" (R3's own text) |
| `installation.md:7–12`, `features.md:179–185` | No network requests except the explicit update check; nothing else sent, nothing runs in the background | All | **None yet at this granularity.** Propose folding into P14 alongside the existing home-write capture: the same per-platform observation session also captures network traffic, confirming silence except the one named request when "Check for updates" is actually clicked. |

**Proposed P14 steps** (R3's own three bullets, made concrete): a filesystem-write capture (RFC-078's "home-write capture" method, already used elsewhere in this project) run once per platform in each of three states — installed/normal, `--data-dir`, `--private` — confirming writes land only where `installation.md`'s "Running portably" section says, plus the network capture above. macOS runs only the "both refused" half.

### Accessibility (P15, new)

| Page & line | Claim (short) | Platforms | Case |
|---|---|---|---|
| `accessibility.md:69–70` | Every control has a screen-reader-readable name | All | **F257 — plan as fixed.** Handoff 141 lands in `0.206.0`; P15 is where this gets confirmed going forward (Explorer rows specifically, the defect's own locus). |
| `accessibility.md:72–77`, `known-limitations.md:151–177` | Errors/warnings take focus and are spoken, every platform including Linux | All | P15 step — confirm via each platform's own AT API |
| `accessibility.md:79–96`, `known-limitations.md:157–177` | **Not yet on Linux:** passive (non-focus-taking) notices aren't announced — WebKitGTK doesn't send the live-region event Orca needs | Linux | **This is the handoff's own "known now" item.** A **stated limitation**, not a claim to prove — see §2's "how recorded" below, not a pass/fail case. |
| same | On Windows, passive notices, the search count, the ignore-list change, and both Explorer announcements are spoken (measured previously, UI Automation, three-of-three each) | Windows | P15 — **re-measurement needed against the real v1 candidate.** RFC-078's own Preconditions: "evidence from an older artifact approves nothing." The prior three-of-three runs (F242) prove the method works, not that the v1 build still behaves this way. |
| `accessibility.md:72–77`, F256/F259 | **One summary announcement when a batch of automatic comparisons settles, with counts; a failed row says why, in five kinds; on Linux, not spoken (the existing passive-notices limitation extends to this one too).** Corrected from round 1, which wrongly read this spot as "a file result is never announced, by design" — that was never the claim; F256 is an *accepted* change (RFC-080's amendment, owner, 2026-12-07) replacing what round 1 misread as settled design. | All (counts and the batch itself), Linux (not spoken, same limitation as the rest of §2) | **F256/F259 — plan as fixed.** Handoff 145 Parts 1–2 are committed (`d4d0a2d8`); Part 3 (the real wiring P15 would measure) is still blocked on handoff 141's stage 2. **P15 cannot exercise this until Part 3 lands** — recorded as a dependency, not silently assumed done. |
| RFC-080's amendment, points 3–4 | A batch is **not** announced at all when nothing ran, or when the epoch went stale before it settled (a cancelled/superseded batch) | All | **The useful half of round 1's negative check, kept.** `batch_announcement_parts`'s own tests (`forskscope-ui-logic`) already cover both in code; P15's job once Part 3 lands is confirming the *live* Explorer honors the same two conditions, not re-deriving them. |
| `keyboard.md:109–116` | `Tab`/`Shift+Tab` cycle a dialog's own controls only, never reach the view behind it | All (names no platform) | P11 (Required everywhere, general case) **and** — **F251, already in R3** — P15 on Windows specifically, the platform this defect was actually found on |
| `accessibility.md:13–20` | System text size (Windows; GNOME-on-Wayland specifically) already applies; other desktops "haven't been checked" | Windows, Linux (GNOME/Wayland only — not KDE, not X11) | **Accepted (review 297 §5/§6.3), host named.** `linux-wayland`'s dev-team session runs **a nested niri compositor** (§1), not GNOME — so the claim as literally written ("GNOME in a Wayland session") has no real host in this plan at all. **Proposed narrowing, not a fresh measurement: reuse reply 177's own method** (an isolated `GSETTINGS_BACKEND=keyfile` injection of GNOME's `text-scaling-factor` schema key, read back through `gtk-xft-dpi`, under niri) as the P15 step — this confirms ForskScope's *own* response to the GNOME-schema key is correct, not that a literal GNOME desktop was run. Worded that way in the evidence record, not reported as "confirmed on GNOME." |
| `accessibility.md:37–41`, `settings.md:60–66` | Windows forced-contrast themes: ForskScope's own colors replaced, changed-line bar kept in the theme's highlight color | Windows | P15 — "forced colours on Windows," R3's own text |
| `accessibility.md:45–49`, `settings.md:30–47` | *System* theme follows OS light/dark on Windows and on Linux desktops with the standard settings service (GNOME, KDE, **and the Flatpak**); not offered on macOS at all | Windows, Linux (GNOME/KDE/Flatpak), **not** macOS | **Accepted, host named per claim (review 297 §5).** Same niri host as above, no GNOME or KDE desktop in this plan. **GNOME half:** propose the same isolated-gsettings-injection technique reply 177 used (this time for the theme-preference schema key rather than text scaling) under niri — plausible, not yet run; a new measurement, not reply 177 itself. **KDE half: covered by testing the mechanism (review 298).** ForskScope's claim is that it follows the standard settings service. That GNOME and KDE provide that service is their own documented behavior, not ours. So stage B names, from the code, exactly what ForskScope reads, and feeds it a stand-in on the private session bus. That covers every desktop that provides the service, KDE included, without a KDE host. **Flatpak half:** testable on `linux-flatpak` directly (R2 names "where settings live" for that row), same niri-hosted sandbox. |
| `settings.md:51–58` | Title bar follows the theme choice too: Windows system dark title bar; macOS window chrome; Linux GTK client-side title bars (GNOME, Flatpak) follow; Linux server-side (KDE) does not, by design | Windows, macOS, Linux (both GTK title-bar modes) | **Accepted, host named per claim (review 297 §5).** The **client-side (GTK CSD) half is testable under niri directly** — CSD is drawn by the GTK app itself, not something the compositor opts into the way GNOME's own settings service does, so niri genuinely exercises the same code path a GNOME session would. Folded into the same P15 step group as the system-integration items above (text size, theme-follow). **The server-side (KDE) half — "does not follow, by design" — is a stated limitation, not a claim to prove (review 298).** It is recorded like Linux's passive notices (§2): the window manager draws that title bar, not ForskScope. No case runs it. |
| `accessibility.md:53–57` | Reduced motion (spinners stop turning, progress still in words) follows the system on Windows, macOS, and Linux | All, explicitly all three named | **Accepted (review 297 §6.3), under §5's host rule.** The guide's own wording names no desktop, but the Linux mechanism is plausibly the same GTK/gsettings route as the other system-integration claims above (`gtk-enable-animations` or equivalent) — propose the same isolated-gsettings-injection technique under niri, worded the same way: confirms ForskScope's own response to the setting, not a literal GNOME/KDE session. Windows and macOS have no such caveat — both run on their own CI/manual rows directly. |
| `comparing-files.md:28–30` | Tab-name collisions' disambiguating folder context, and a tab's full path, both reach a screen reader | All (names none) | P15 — folds into the general "names" step already proposed above |
| `comparing-files.md:108–114` | Bidirectional-control-character labels carry a real accessible name (e.g. "right-to-left override character") | All (names none) | The *text itself* is platform-independent, unit-tested (§3). Whether it *reaches* each platform's AT API is P15's job — folds into the general "names" step. |

---

## 2. How the Linux passive-notices limitation is recorded

Per the handoff: this is a **stated limitation**, not a claim to prove, so
it does not get a Pass/Fail case. **Proposed treatment in the refreshed
`matrix-plan.md` §3** (the same shape F44/F45/F46 already use there): a new
"Known fact" entry, naming the limitation, its cause (WebKitGTK doesn't
fire the live-region accessibility event Orca needs), and its disposition
— *documented, not a release blocker, re-confirmed each cut by reading
`known-limitations.md` against the shipped behavior rather than by a
pass/fail P15 run on `linux-wayland`/`linux-x11`*. P15's Linux rows record
"limitation reproduced, matches the guide" as their own result for this
specific point, distinct from an ordinary Pass or Fail.

---

## 3. Platform-independent claims (read, not platform-dependent)

Listed briefly, by page, to show each was read — not narrowed to a handful
of examples. None of these need a new case; each is exercised by the
project's own unit/integration tests, already run on every push regardless
of platform.

- **`diff-options.md`** (whole page) — algorithms, ignore-whitespace/case,
  context lines, inline-diff thresholds and cost curve, compare profiles.
  Pure comparison-engine logic. Covered by `forskscope-compare`'s own
  algorithm/diff-option unit tests.
- **`file-types.md`** (whole page) — classification order, encoding
  detection (`chardetng`/`encoding_rs`), XLSX structural comparison and its
  four alignment-note cases, large-file thresholds (`PerformanceLimits`).
  Covered by `forskscope-compare`/`forskscope-report`'s document and XLSX
  unit tests.
- **`patch-export.md`** (whole page) — HTML report/unified-diff patch
  content, SHA-256 per file, the 50-file/5-MiB report cap, refusal on a
  changed/unsaved source. Covered by `forskscope-report`'s export tests.
- **`scripts-and-agents.md`**, non-platform parts — `compare`'s JSON schema
  and exit codes, `mcp`'s protocol-revision negotiation and tool shapes,
  the read-only/no-network/stateless guarantee. The guarantee is enforced
  structurally, not just tested: `forskscope-commands/Cargo.toml` depends
  only on `forskscope-compare` and `forskscope-report` — no path to a save,
  settings, or session API exists for it to call. Schema conformance is
  `cargo xtask json-schema`.
- **`comparing-files.md`**, non-accessibility parts — tab naming/collision
  text, diff symbols, search, compare options, bidi-control-character
  *detection and labeling logic* (not whether it reaches a screen reader,
  which is §1's P15 item). Covered by `forskscope-ui`/`forskscope-compare`
  unit tests, including the bidi-label unit tests.
- **`diff-workflow.md`**, **`merging.md`** (non-atomic-save parts) — gutter
  marks, navigation, collapsing context, the merge/undo/redo model, dirty
  state. Covered by `forskscope-ui-logic`'s compare-state tests.
- **`explorer.md`**, **`directory-compare.md`**, **`features.md`**
  (non-platform parts) — status icon meanings, focused-pane model, filter
  bar, sync panes, the two layouts, async tab opening. Covered by
  `forskscope-ui-logic`'s explorer/status tests.
- **`faq.md`** — every answer not already a platform claim above (save
  eligibility, undo, algorithm choice, JJ config, bug-report steps, status
  icon glossary) restates behavior covered elsewhere in this list.
- **`settings.md`**, **`quick-start.md`**, non-platform parts — every
  other setting's own behavior (contrast values, color vision, font
  size/family, language, ignore patterns, compare profiles) and the
  quick-start walkthrough. Covered by `forskscope-ui`/`forskscope-ui-logic`
  settings tests.
- **`known-limitations.md`**, non-platform sections (diff view, Explorer,
  file types headings, and "Not limitations") — three-way merge
  workspace absence, inline-diff Replace-only scope, large-file behavior,
  GTK clipboard pipe warning (environment-dependent, not ForskScope
  behavior — see below), digest-restart-on-navigate, BOM-less UTF-16,
  binary merge absence, the non-goals list. Covered by the relevant crate's
  own unit tests; the non-goals list is policy, not behavior, by its own
  heading.
- **`troubleshooting.md`**, the advisory/workaround entries not already
  counted as a platform claim above — NVIDIA+Wayland/DMA-BUF, "wrong
  WebKitGTK version," the X11-fallback env var, the Wayland file-picker
  portal dependency, "app crashes after a macOS upgrade." **Deliberately
  not proposed as new cases:** these are conditional remedies for specific
  third-party environment problems (a GPU driver, a portal package, an OS
  upgrade's own side effects) outside ForskScope's own behavior, not a
  promise this matrix can verify without hardware/environment this project
  doesn't have access to — the same honest-gap treatment F46 got before R2
  gave it a method. If a cheap host for one of these appears later, it's a
  new case then, not a silent assumption now.
- **`cli.md`**, non-platform parts — the four startup-mode forms,
  mergetool's `$MERGED` semantics, `--version`/`--help`/`--diagnostics`'
  non-platform fields, exit codes 0/1/2 (the macOS-specific half of exit
  code 2, and exit code 3, are counted above under P14/P01). Covered by
  `forskscope-commands`/CLI argument-parsing unit tests.
- **`git-integration.md`**, non-platform parts — difftool/mergetool
  config, `--dir-diff`/`--no-symlinks` (ForskScope's own symlink-not-
  followed behavior, not git's quoted default), JJ integration. Covered by
  symlink-handling unit tests in `forskscope-compare`'s directory walk.
- **`keyboard.md`**, every shortcut not already counted under P15/F251 —
  the whole table *is* "the maintained keyboard checklist" P11 already runs
  (Required on every row); not re-listed shortcut by shortcut here since
  that would just restate P11's existing procedure.

**Page-by-page claim counts** (platform-dependent claims only, §1's rows;
zero is a real count, not a skip):

| Page | Platform-dependent claims (rows in §1) |
|---|---|
| `docs/src/users/installation.md` | 11 (round 2: the VC++ row is now "Fixed F260," not an open flag; added the `127` "Tested on Windows 11" stage-C-narrowing row; removed the wrongly-raised Flatpak/MSIX "gap" — see the Held-claims section instead, 4 more rows, cited separately since they're read from `670fbdc7^`, not the live page) |
| `docs/src/users/accessibility.md` | 10 |
| `docs/src/users/known-limitations.md` | 5 (3 overlap with `installation.md`/`accessibility.md` rows above, cited there) |
| `docs/src/users/settings.md` | 4 |
| `docs/src/users/troubleshooting.md` | 2 counted (webview/long-path, overlapping rows above); the rest are the deliberately-not-proposed advisory items in §3 |
| `docs/src/users/directory-compare.md` | 1 |
| `docs/src/users/features.md` | 1 (same manifest-path claim as `directory-compare.md`) |
| `docs/src/users/comparing-files.md` | 2 |
| `docs/src/users/faq.md` | 0 (restates claims counted on other pages) |
| `docs/src/users/explorer.md` | 0 |
| `docs/src/users/merging.md` | 1 |
| `docs/src/users/diff-workflow.md` | 0 |
| `docs/src/users/quick-start.md` | 0 (restates `installation.md`'s build-from-source and Linux prerequisite rows) |
| `docs/src/intermediate/cli.md` | 4 |
| `docs/src/intermediate/scripts-and-agents.md` | 3 |
| `docs/src/intermediate/keyboard.md` | 1 |
| `docs/src/intermediate/git-integration.md` | 0 (the one platform-naming sentence is git's own documentation, quoted, not a ForskScope claim) |
| `docs/src/intermediate/diff-options.md` | 0 |
| `docs/src/intermediate/file-types.md` | 0 |
| `docs/src/intermediate/patch-export.md` | 0 |

All 19 pages across both folders read in full.
