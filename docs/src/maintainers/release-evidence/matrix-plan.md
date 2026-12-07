# Platform Runtime Matrix Plan

**Governing RFC:** RFC-078 (Platform Runtime Acceptance and Release
Evidence), P08 as amended by F37 (2026-08-11), execution model and macOS row
count as amended by F49/M4-C2 (2026-08-11), evidence layout restructured and
plan frozen by F56/M4-C4 (2026-08-13), **restarted for v1 by the "Restarting
B4 for v1" amendment (owner-accepted 2026-12-02) and stage A of that restart
(handoff 144).**

**Status: FROZEN again as of 2026-12-07,** agreed by the owner ("Yes. Agreed.") and the
architect after stage A (handoff 144; reviews 297, 298). Changing a row, a case or an
executor now needs both of them, and the affected evidence is gathered again.

**History:** unfrozen for stage A (RFC-078 amendment, 2026-12-02). The
2026-08-13 freeze stood through the matrix's last run (against `0.167.x`);
B4 resumes for v1.0.0, against a v1 candidate, not that evidence — RFC-078's
own Preconditions: "evidence from an older artifact approves nothing." This
plan is open for stage A's rewrite (R1's claims inventory, R2's rows, R3's
new cases). **It freezes again only when the owner and architect agree the
unfrozen plan** (R4, stage A's own exit condition) — the same unfreezing
control as before (review 061 §3.3: owner-and-architect agreement, evidence
re-gathered rather than reinterpreted) continues to govern it from that
point on. This is a **standing document**: it lives at
`release-evidence/matrix-plan.md`, not inside a per-cut directory, because
the plan itself (hosts, cases, executors) does not change per release the
way results do — see F56 and RFC-078's "Durable evidence layout" for the
reasoning. Per-cut results (`artifacts.md`, platform records) live under
`release-evidence/<tag>/`, created at the actual cut.

**The claims inventory behind this rewrite** (RFC-078's R1: every
platform-dependent claim in `docs/src/users`/`docs/src/intermediate`, each
with its case or a proposal) is a sibling file, not inlined here:
[`claims-inventory.md`](./claims-inventory.md).

**This plan does not execute any case.** Running the matrix — including the
CI-automated rows, once the release workflow actually produces a tagged
candidate — is stage B/C's work (formerly "M5").

---

## 1. Rows

**Six rows now** (R2), per the "Restarting B4 for v1" amendment: the five
rows below, changed as the amendment states, plus `linux-flatpak`, new.

| Row | Target | Exact OS version | Architecture | Verification method | Executor (owner/role) | Host-access status |
|---|---|---|---|---|---|---|
| `linux-wayland` | Linux x86_64, Wayland, WebKitGTK 4.1 | Unqualified — no per-distribution floor (owner, 2026-08-13; §1a below) | x86_64 | **Manual** — CI's Xvfb is X11-family, not real Wayland | **Dev team** (R2), in the isolated GUI session — **a nested niri compositor** (review 297 §5; not GNOME, not KDE — named here because several guide claims below are scoped to a specific desktop and this is the only one this plan has), AT-SPI on a private bus, under the project's GUI rules — **the owner only where a person must judge** (for example hearing speech) | Available — dev-team-executed, owner for judgment calls |
| `linux-x11` | Linux x86_64, X11, WebKitGTK 4.1 | Unqualified — no per-distribution floor (owner, 2026-08-13; §1a below) | x86_64 | **CI** — `ubuntu-latest` + `xvfb-run`/`dbus-run-session` (F34's mechanism) stands in for this row reasonably | GitHub Actions (CI) | CI — available now (unchanged, R2) |
| `linux-flatpak` | The Flathub build, Linux x86_64, in its own sandbox | Unqualified, same as the other two Linux rows — the sandbox, not the host distribution, is what's new here | x86_64 | **New (R2).** Manual, dev team, same niri-hosted session as `linux-wayland` with the Flatpak sandbox layered on top: launch, home-folder access, where settings live, behavior with no network permission (the update check), a screen reader (RFC-095 stage 1's method) | Dev team; owner for judgment calls, same as `linux-wayland` | **New — not yet executed.** Installed so the owner's own Flatpak installation is never touched (R2) |
| `windows-11` | Windows 11 with WebView2 | Windows 11, any build GitHub's `windows-latest` currently backs | x86_64 | **CI only (R2) — no manual step for the owner any more.** Both halves of the old manual-only gap are now covered without one: the VC++ runtime is gone (F45(a), the hybrid CRT, `0.193.0`, checked every release by `check-imports.ps1`), and the missing-WebView2 case becomes a CI case (the check forced to fail for one run; see "Why Windows 11 needs no manual pass any more" below). **What CI still can't claim:** `windows-latest` is Windows Server, not retail Windows 11, sharing only a build line — every record names the exact image/build, and the guide and Gate D verdict say "Windows 11 behavior as observed on Windows Server (GitHub CI)," nothing more | GitHub Actions (CI) | CI — available now; no manual pass needed |
| `windows-10` | **WITHDRAWN — unchanged (R2)** | Windows 10 reached end of support 2025-10-14; the owner declined to spend time testing it. `installation.md` no longer claims it. **`MinVersion` still stays `10.0.17763.0`** (F49b, confirmed) — an installability floor, not a support claim: the app installs there, untested. | x86_64 | **None.** No evidence is required for a platform the project does not claim. | — | n/a — row retired |
| `macos-aarch64` | macOS 13.0+ | **13.0** — settled (owner, 2026-08-13: already enforced by `Info.plist` and `MACOSX_DEPLOYMENT_TARGET`) | aarch64 | **CI only, unchanged (R2).** **F46 becomes "verified as documented" (R2's own phrase), not "unverifiable":** CI quarantines the downloaded app, confirms Gatekeeper refuses it (`spctl`), and confirms the guide's `xattr -d` step lets it launch. **Signing/notarization itself stays the owner's decision** — this method verifies the *documented workaround*, not that the app is signed | GitHub Actions (CI) | CI — available now; F46 now has a method (previously had none) |

**Why Windows 11 needs no manual pass any more (R2, carried from the
amendment, stated once here since it governs the row above).** The old
"Two cases are structurally invisible to CI" reasoning made F45 manual-only
because CI's image already has the VC++ runtime and WebView2 preinstalled.
Both halves are now covered without a manual pass:
- **VC++ runtime:** the program no longer needs it. Every release's
  `packaging/windows/check-imports.ps1` (run by `release.yml`,
  `windows-check.yml`, and `store-build.ps1`) asserts the binary imports no
  `VCRUNTIME*`/`MSVCP*` DLL.
- **WebView2:** part of Windows 11 itself. The missing-runtime case becomes
  a CI case: the check is made to fail for one run (for example,
  `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` pointed at an empty folder — already
  proven to simulate this, F109/review 111), and the case observes the
  documented behavior: the message, the stderr line, exit code 3. Stage B
  measures the exact method; `--break` proves it's a real assertion.
- **F70 is re-measured in stage B** (R2), not assumed still true. The
  Explorer listed no rows on Windows CI in August — an environment
  limitation the owner's manual run settled at the time, not a defect. If
  it still holds against the v1 candidate, the Windows functional cases
  can't run in CI, and the architect brings that to the owner before stage
  C. It isn't waived silently either way. See §3 below.

- **P01 runs on every shipped artifact (R2):** the `tar.gz`, the AUR source
  build and the Flatpak (`linux-wayland`/`linux-x11`/`linux-flatpak`); the
  zip and the MSIX (`windows-11`); the DMG (`macos-aarch64`). It includes
  the license files (F250). **The guide does not yet document the Flatpak
  or the MSIX by name at all** — see `claims-inventory.md`'s flagged gap;
  P01 will run against artifacts the guide doesn't describe until that's
  fixed.
- **The full functional cases** run on one artifact per platform: the
  `tar.gz`, the zip and the DMG. The `linux-flatpak` row runs the cases its
  sandbox can change (R2's own list above), not the full matrix.
- **§1a below** follows the guide on the `tar.gz` specifically — unchanged
  by this restart, since the guide's own Arch-based-start note (§1a) still
  describes that artifact.
- **Each record states the runner's resolved image version**, as already
  required (unchanged).

**§1a — supported platforms versus test hosts (owner, 2026-08-13;
**amended 2026-09-02**).**

> **Amendment (owner, 2026-09-02) — the claim is now per-artifact, not
> per-platform.** Linux support is unchanged and remains unqualified *as a
> platform*: every distribution is supported, via source build and via the
> AUR source `PKGBUILD`, both of which compile against the host's own
> `libxdo` and work everywhere. What is narrowed is the **prebuilt tarball**,
> which is built on Ubuntu, records `libxdo.so.3`, and is therefore a
> **Debian/Ubuntu-family artifact**. It is documented as such in `README.md`
> and `installation.md`, and the release notes carry the same qualification.
>
> **Consequence for F44, stated explicitly because it changes a Gate D
> verdict:** F44 was un-waivable under the pre-amendment reading — *"we only
> tested Ubuntu" does not satisfy a claim of Linux support*. That reasoning
> was correct and is not being reinterpreted; the **claim itself changed**.
> A libxdo-4 distribution is still a supported platform, and it is served by
> a working install path. What no longer exists is a claim that *the prebuilt
> tarball* runs there. See F44 in `ROADMAP.md`.

ForskScope supports **Windows, macOS, and Linux** — there is
no per-distribution Linux floor, and this plan does not imply one by naming
a test distribution. Support breadth and test hosts are different things:
the *test* hosts remain `ubuntu-latest` (CI), `windows-latest` (CI),
`macos-latest` (CI), plus the manual dev-team passes (**Linux Wayland,
Linux Flatpak** — R2 removed Windows 11's manual sub-case entirely; see §1
above) above. A CI pass on `ubuntu-latest` is evidence about ForskScope on
Linux generally to the extent `ubuntu-latest` is representative — it is not
a claim that Ubuntu specifically is the supported baseline, nor a claim
that every distribution is separately verified. See §3 for the direct
consequence of this for F44.

**Rolling-label caveat (review 057 §4.3).** `macos-latest`, `windows-latest`,
and `ubuntu-latest` are rolling labels — GitHub advances what they resolve
to on its own schedule, so a row's actual runtime can change without any
commit in this repository. Evidence recorded under "macos-latest" alone is
not reproducible from this plan, which is precisely what RFC-078 §118's
"concrete versions, not 'current'" requirement exists to prevent. **Matters
most for `macos-aarch64` and, since R2, `windows-11` too: both now have no
manual pass behind them at all**, so the CI run *is* the entire evidence
for each platform, with no independent check to catch a silent runner-image
drift. **Each evidence file must record the resolved image version the run
actually used at execution time** (e.g. the `ImageVersion`/`ImageOS` values
GitHub Actions exposes in the runner environment, or the platform version a
diagnostic step prints), not just the rolling label — so a row states which
macOS, Windows, or Ubuntu build actually ran, even though this plan can
only name the moving label in advance. For `windows-11` specifically, this
is also the row's only defense against the Server-vs-retail gap above:
without the resolved build recorded, a future reader has no way to tell
*which* Windows Server build backed a given run's "Windows 11 behavior as
observed on Windows Server" claim.

`ROADMAP.md` previously recorded "RFC-078 host access for Linux, Windows,
and macOS is confirmed available" — now superseded by the more precise
statement above: CI access is confirmed and already usable *today* for
`linux-x11`, `windows-11` (R2: no exception remains — F45 resolved), and
`macos-aarch64` (F46 now has a method, not an exception, per §1 above); the
*manual* passes — `linux-wayland` and, new, `linux-flatpak` — are executed
by the dev team, with the owner for judgment calls — see §4 Q2.

---

## 2. Case-to-row mapping

Three levels, used instead of a bare yes/no so the *depth* of coverage per
row is explicit:

- **Required** — the case's full procedure runs on this row, and a Fail
  blocks the row.
- **Spot-check** — a narrower pass suffices, justified below per case
  (usually: this row shares a rendering/persistence engine with a row that
  already gets the full case, or the row's own RFC-078-stated "Required
  level" doesn't name this case).
- **N/A** — not applicable, justified below. No case is marked N/A without a
  reason, per the handoff's explicit instruction that an unjustified N/A is
  how coverage silently shrinks.

**Six rows now** (R2's `linux-flatpak` added) and **three new cases**
(P13–P15, R3) — their columns are added below, not reasoned from scratch:
R1's inventory (`claims-inventory.md`) fixes each one's concrete steps, and
R3's own text already states most of their row-level reasoning directly
("the Flatpak row runs the cases its sandbox can change"; "on Windows it
includes F251").

| Case | linux-wayland | linux-x11 | linux-flatpak | windows-11 | windows-10 | macos-aarch64 |
|---|---|---|---|---|---|---|
| P01 — Install and cold launch | Required | Required | **Required (new)** | Required | N/A — withdrawn row | Required |
| P02 — CLI file compare | Required | Required | Spot-check | Required | N/A | Required |
| P03 — Compare layout and scrolling | Required (full — "mandatory on WebKitGTK" per RFC-078) | Spot-check | Spot-check | Spot-check (basic, per RFC-078) | N/A | Spot-check (basic, per RFC-078) |
| P04 — Merge, undo/redo, safe save | Required | Required | Spot-check | Required | N/A | Required |
| P05 — External modification | Required | Required | Spot-check | Required | N/A | Required |
| P06 — Async identity regressions | Required | Spot-check | N/A — no distinct async runtime from `linux-wayland`'s | Required | N/A | Required |
| P07 — Explorer and directory report | Required | Required | Spot-check | Required | N/A | Required |
| P08 — Persistence migration (F37: Exit/Continue/Reset) | Required | Required | **Required** — R2 names "where settings live" for this row explicitly | Required | N/A | Required |
| P09 — Mergetool | Required | Required | **Required (round 2 — was Spot-check)** — file forwarding, the Flatpak's own save-semantics risk | Required | N/A | Required |
| P10 — Binary/XLSX fail-closed policy | Required | Spot-check | N/A — no distinct binary/XLSX handling in the sandbox | Required | N/A | Spot-check |
| P11 — Keyboard and modal safety | Required | Required | Spot-check | Required | N/A | Required |
| P12 — Session/settings restart | Required | Spot-check | N/A — folds into P08 above, which is already Required on this row | Required | N/A | Required |
| **P13 — One program (compare/mcp from a terminal)** | Required | Required | **Required (round 2 — was N/A)** — `flatpak run io.github.forskscope.forskscope compare …`/`… mcp --root …` are documented forms (held text, `670fbdc7^`) | **Required — the row's own named risk** (R3: "the Windows console is the platform-specific risk") | N/A | Required |
| **P14 — Where data lives** | Required | Spot-check | **Required** (review 298): `--data-dir` and `--private` apply in the sandbox as on any Linux build (no Flatpak branch in the code); a folder beside the program can't exist there. Steps in `claims-inventory.md` | Required | N/A | Required — the macOS half is "both modes refused, as documented" (R3), a shorter, N/A-adjacent procedure, not skipped |
| **P15 — Accessibility** | Required | Spot-check | Required — "a screen reader (RFC-095 stage 1's method)" is R2's own named Flatpak step | **Required, and includes F251** (R3: Tab/Shift+Tab stay inside an open dialog) | N/A | Required |

`windows-10`'s row is entirely N/A, consistently — it is a withdrawn
platform (§1); no case runs there, for the same reason P01 is N/A there:
no evidence is required for a platform the project does not claim.

### Justifications

**P03 (Spot-check on linux-x11, windows-11/10, macos-aarch64).** RFC-078's
own case text: *"mandatory on WebKitGTK; repeat a basic layout observation
on Windows WebView2 and macOS WebKit."* linux-x11 uses the same WebKitGTK
engine as linux-wayland — the display protocol (X11 vs Wayland) differs at
the GDK windowing/compositing layer, not inside WebKitGTK's own layout
engine, and F32 (the defect this program's whole rendering-check effort
responds to) was a WebKitGTK table-layout bug, not a Wayland/X11-specific
one. A full duplicate P03 pass on X11 would mostly re-verify the same
rendering engine; a spot-check (open the compare view, confirm no
misalignment by eye) catches an X11-specific windowing regression without
duplicating the Wayland row's full pass.

**P06 (Spot-check on linux-x11, windows-10) — with an open axis question
(review 056 N1).** RFC-078's own case text: *"Deterministic automated tests
remain the primary proof; this case confirms runtime integration."*
RFC-075's deterministic test suite already exhaustively covers the
async-identity state machine itself (close-before-reindex, overlapping
reloads, obsolete completions — see `state/compare/tests.rs`). What P06 adds
beyond that is confirmation the state machine integrates correctly with each
platform's own async runtime/event loop. linux-wayland and windows-11 (the
two "Full functional" rows) each cover one such engine family
(WebKitGTK+GTK's glib main loop, WebView2's own message loop); linux-x11
shares linux-wayland's engine family and windows-10 shares windows-11's, so
a full second confirmation on the narrower row of the *same* engine family
has low marginal value. macos-aarch64 is Required regardless, since
WKWebView/Cocoa's run loop is a third distinct family with no other row to
inherit coverage from.

**The engine-family axis may not be the right one for this specific case.**
Async identity is fundamentally about *timing* — a background compare
completing against live tab state — and the completion path runs through
the windowing event loop, which for Linux is `tao`'s Wayland-versus-X11
backend, not WebKitGTK itself. Wayland and X11 share WebKitGTK's rendering
engine but not their own event-loop integration, so `linux-x11` is not as
obviously covered by `linux-wayland` for *this* case as it is for P03 (a
genuinely rendering-engine-scoped case). This is a judgment call, not
settled fact — recorded here rather than silently assumed, per review 056.
**Backstop rule, adopted regardless of how the axis question resolves: if
any P06 defect appears on any row, every P06 spot-check on that platform is
upgraded to Required before the matrix closes.** A cheap assumption that
fails loudly on first contrary evidence is safe to make; one that stays
cheap after evidence contradicts it is not.

**P08 (Required everywhere — F37).** Explicit per the amendment: narrower row
scope does not exempt P08. Exit's process-termination path is the specific
concern; it is exactly the kind of behavior a narrower row would otherwise
never exercise.

**P09 (Required everywhere, `linux-flatpak` included — round 2, review 297
§2).** RFC-077 (`rfcs/done/077-mergetool-save-target-model.md`
§"Core commit semantics") states its own dependency explicitly: *"RFC-078
exercises this on every primary platform"* — referring to
`persist_noclobber`'s atomic no-clobber commit, whose only implementation is
`tempfile::NamedTempFile::persist_noclobber`, a platform-dependent guarantee
by RFC-077's own admission ("If that API cannot provide the required
semantic on a supported platform, normal save fails rather than falling back
to replacement"). This is not optional confirmation; it is where RFC-077's
own open question about Windows replacement semantics gets answered.
**`linux-flatpak` is Required here, not Spot-check as round 1 had it:**
the held Flatpak text (`git-integration.md` at `670fbdc7^`) documents file
forwarding (`flatpak run --file-forwarding … @@ "$LOCAL" @@ …`) as the
only way a `git difftool`/`git mergetool` invocation reaches a file
without the `--filesystem=home` grant — and states a real, documented
difference from every other row's save path: **no backup is made for a
file opened this way** (`⚠ No backup`, the status bar says so), though the
save itself still reaches the real file. That is exactly the shape of risk
P09's own procedure exists to probe on every other row ("existing merged
target saves without false conflict and creates backup") — a narrower
pass would miss the one thing this row's save path actually does
differently.

**P10 (Spot-check on linux-x11, macos-aarch64; N/A on linux-flatpak;
windows-10 N/A as a withdrawn row).** Low platform-variance risk. **The case
is RFC-078's P10 as amended for RFC-085, unchanged:**
- with binary comparison off, a binary pair shows the localized guidance;
- with it on, a read-only hex preview, with no merge or save;
- an `.xlsx` pair compares structurally (sheet and cell changes in the
  ordinary diff view), with no merge or save.

*(Corrected 2026-12-07, review 300: this paragraph still described the
`0.167.x` behavior, "binary/XLSX content is not parsed", from before
`.xlsx` comparison was restored. The case's definition in RFC-078 was
already current, so no row, case or executor changes.)* None of it is a
filesystem or process-lifecycle behavior that could plausibly differ per
platform. Full depth is reserved for
`linux-wayland` and `windows-11` (the two "Full functional" rows); the
narrower rows get a lighter confirmation (one `.xlsx` pair compares) rather
than the full procedure, because RFC-078's acceptance criteria does not
name P10 as a cross-platform-sensitive case the way P04/P09 (save
semantics) or P08 (process termination) are. `macos-aarch64` is treated
the same as the other narrower rows here rather than promoted to Required,
since nothing about binary/XLSX handling is WKWebView-specific.
`linux-flatpak` is N/A, not merely spot-checked: the sandbox changes
filesystem/network access and settings location, nothing about binary/XLSX
parsing, so there is no sandbox-specific risk for even a light pass to
catch.

**P12 (Spot-check on linux-x11; N/A on linux-flatpak, folded into P08;
windows-10 N/A as a withdrawn row).** Significant overlap with P08, which
is Required on every row per F37: both exercise the same persistence
layer, just from a different trigger (fresh launch against a fixture vs. a
live restart after changing settings). The narrower rows inherit
meaningful coverage of the underlying persistence code from their own
Required P08 pass; P12 specifically adds "does a live in-process restart
round-trip theme/language/font," which is lower-risk of platform-specific
failure than P08's fixture-based migration paths. `linux-flatpak` is N/A
here specifically because its own P08 pass is already Required (R2 names
"where settings live" for this row directly) — P12 would add nothing P08
doesn't already cover there.

**P13 — One program (new, R3), `linux-flatpak` Required, not N/A (round 2
— review 297 §2 corrected round 1's assumption).** Required on both CI
Linux rows, `windows-11` (R3's own text: "the Windows console is the
platform-specific risk" — this is the row the case exists for), and
`macos-aarch64`. `linux-wayland` and `macos-aarch64` get the full
procedure too — nothing about `compare`/`mcp`'s terminal behavior is
specific to a manual-vs-CI executor, so there's no reason to narrow it
there the way a GUI-specific case might be. **`linux-flatpak`: Required.**
Round 1 reasoned the Flatpak has no bare terminal entry point for
`compare`/`mcp` — true of the ordinary binary's own argv parsing, but
wrong about what the guide actually documents: the held
`scripts-and-agents.md` text (`670fbdc7^`) names `flatpak run
io.github.forskscope.forskscope compare …` and `… mcp --root <dir> …`
directly, including the MCP client config's `"command": "flatpak"` form —
these *are* the documented terminal invocations for this row, just
prefixed by `flatpak run` instead of the bare binary name. P13 confirms
them the same as it confirms the other rows' own forms.

**P14 — Where data lives (new, R3).** Required everywhere except the
`windows-10` split stated directly in R3's own text: "Linux: a home-write
capture; Windows: an equivalent observation; macOS: both modes refused, as
documented." **`linux-flatpak` is Required (decided in review 298).** The code
has no Flatpak branch in choosing where data lives, so `--data-dir` and
`--private` apply inside the sandbox as on any Linux build. A
`forskscope-data` folder beside the program can't exist there, because
`/app` is read-only. The held `installation.md` text says so when it
publishes. The steps are in `claims-inventory.md`. `macos-aarch64`'s Required procedure is shorter than the other
rows' (the
claim itself is "refused," not "writes correctly"), not absent.

**P15 — Accessibility (new, R3).** Required everywhere a screen reader or
forced-colors interface exists to measure against — every row except the
withdrawn `windows-10`. `linux-x11` is Spot-check: it shares
`linux-wayland`'s AT-SPI/WebKitGTK accessibility stack, the same
engine-family reasoning P03 already uses, so a full duplicate pass has low
marginal value there. `linux-flatpak` is Required, not Spot-check, because
R2 names "a screen reader (RFC-095 stage 1's method)" as this row's own
step directly — the sandbox can plausibly change whether an accessibility
bus is reachable at all, which is exactly the kind of platform-specific
risk Spot-check reasoning elsewhere in this table exists to rule out
before downgrading. `windows-11` carries F251 specifically (R3: already
decided, not this stage A's call to make).

### Platform-specific addenda (not separate case IDs)

RFC-078's "Platform-specific cases" section adds bullets under Windows/
macOS/Linux headings rather than new case IDs. Folded into the row that
already covers the relevant numbered case, not tracked separately:

- **Windows** (`windows-11`, `windows-10`): overwrite-on-existing-destination
  and `.bak`/temp-replacement-on-NTFS verification folds into P04/P09 (both
  Required); long-path behavior and the no-WebView2 prerequisite check fold
  into P01 (Required, see F45 below); zip root/layout inspection folds into
  P01.
- **macOS** (`macos-aarch64`): the macOS-12-vs-`LSMinimumSystemVersion`-13.0
  documentation conflict, DMG/bundle/Gatekeeper verification, and
  signing/notarization disposition all fold into P01 (Required, see F46
  below).
- **Linux** (`linux-wayland`, `linux-x11`): the maintained GTK checklist
  (`docs/src/maintainers/gtk-smoke-test.md`) and WebKitGTK/GTK version
  recording fold into P01/P03; testing the packaged binary outside the
  source tree folds into P01 (Required, see F44 below).

---

## 3. Known facts folded in (not rediscovered at stage B/C)

**F44 — RESOLVED, by a different route than the paragraphs below describe
(F179, `0.186.0`, 2026-10-07; restated in the "Restarting B4 for v1"
amendment's own "why now": "F44, by the vendored `muda`").** The binary
schedule dependency on an upstream `dioxus-desktop` release never
resolved — instead, the Linux binary stopped linking `libxdo` at all. The
released Ubuntu-built artifact was run on Arch and starts; a 0.168.0 AUR
source build was independently confirmed to link and run via
`libxdo.so.4` (`release-evidence/0.168.0/linux-aur-source.md`). **This
whole entry is kept for its history** (the reasoning the project went
through — a dioxus fork considered and withdrawn, two non-fork routes
measured, the claim narrowed before the dependency was finally removed —
remains instructive), **not because the dependency still exists.** P01 on
`linux-wayland`/`linux-x11`/`linux-flatpak` runs with no F44-related
caveat needed; stage B's rehearsal is the first chance to confirm this
holds against the actual v1 candidate rather than the `0.167.x`/`0.186.0`
artifacts this history was gathered against.

**F44 (original text, 2026-08-13 freeze) — the published Linux artifact
does not start on libxdo-4 distributions, and this is now a Go/No-Go
input, not a footnote (F56/M4-C4, 2026-08-13).** Fixed upstream
(`DioxusLabs/dioxus#5749`, merged 2026-08-10),
not yet released as of this freeze. Because §1a establishes Linux support as
**unqualified** — no per-distribution floor — a libxdo-4 distribution
(Arch/CachyOS-family) is a supported platform like any other, not an
out-of-scope one. "We only tested Ubuntu" does not satisfy a claim of Linux
support, and P01 cannot pass on a libxdo-4 host while F44 is open.

> **Superseded 2026-09-02 by §1a's amendment.** The paragraph above remains
> correct about the *platform*; it is the *artifact* claim that narrowed. P01
> for the prebuilt tarball is now scoped to the Debian/Ubuntu family it is
> built for, and a libxdo-4 host is covered by the source paths — the AUR
> `PKGBUILD` (a source package, so it links the host's `libxdo.so.4`) and
> `cargo build`. **F44 is no longer a Gate D blocker**, and the 0.167.0 and
> 0.167.1 input lists carry appended notes recording that their verdicts
> stand for the claim as it was written then.

**How this plan represents it (the one judgment call this freeze makes,
per the handoff's explicit instruction to decide rather than default):**

- **If the `dioxus-desktop` release carrying the fix has landed by the time
  M5 runs P01 on `linux-wayland`/`linux-x11`:** the constraint is gone. P01
  is Required in full, tested against the fixed artifact, no caveat needed.
- **If it has not landed:** P01 on a libxdo-4 host **must still be run and
  recorded as Fail** — not silently skipped, not waived, not tested only
  against a Debian/Ubuntu-family host to avoid the failure. RFC-078's own
  Waiver policy already forbids waiving "inability to launch on a claimed
  supported platform," and F44's failure is exactly that. The evidence
  record states plainly: known cause, upstream fix merged, release not yet
  cut, tracked as F44 — an **expected** failure in the sense that it is not
  a new discovery, but not a **waived** one in the sense that matters for
  release decisions.
- **What this plan does not do:** decide, in advance, that this failure
  blocks the release. That is Gate D's call — this plan's job is to make
  sure the failure is *visible and correctly attributed* when Gate D
  happens, not to pre-resolve it into a No-Go before the evidence exists.
  Hiding it (by testing only a compatible host) would be the opposite
  failure — a green matrix that doesn't mean what it appears to.
- **Correction (review 061 §3.1): "Gate D's call" above is not discretion —
  it is already decided.** RFC-078's Waiver policy states no waiver may
  turn "inability to launch on a claimed supported platform" into a
  release pass, and an un-fixed F44 failure on a libxdo-4 host is exactly
  that. So this is not a risk Gate D weighs against other factors; it is a
  **binary schedule dependency**: if the upstream `dioxus-desktop` release
  has landed before M5 runs P01, the candidate can pass on Linux; if it has
  not, Linux P01 fails un-waivably and **the candidate cannot pass Gate D
  until it does**. There is nothing to lean on, so this plan states the
  binary outcome directly rather than leaving a future reader to discover
  the Waiver policy's implication themselves. Practically: the upstream
  release is now on this project's critical path for M5, not merely
  something to watch.

**Tie to F55/review 060's residual:** the `dioxus-desktop` bump that fixes
F44 is, by definition, a `Cargo.lock` change — the natural first real
exercise of `audit.yml`'s path-filtered `push`/`pull_request` trigger
(F55 N1), which has so far only been exercised via `workflow_dispatch`
(review 060). That slice's review request should record whether the audit
workflow fired, closing that residual as a side effect of unrelated,
already-scheduled work rather than needing a dedicated demonstration.

**F45 — RESOLVED (both halves), by R2 (the "Restarting B4 for v1"
amendment).** (a) The VC++ runtime dependency: closed by the hybrid CRT,
`0.193.0` — the program no longer links `VCRUNTIME*`/`MSVCP*` at all, and
every release's `check-imports.ps1` asserts this. (b) The structurally-
invisible-to-CI WebView2 case: no longer manual-only — R2 turns it into a
CI case by making the WebView2 check fail for one run (method: stage B
measures it; `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` pointed at an empty
folder is already proven, under F109/review 111, to simulate a missing
runtime). **`windows-11`'s P01 manual sub-case is withdrawn — there is no
manual Windows row left at all** (§1). The paragraph below is kept for
history (why this was once thought to need a human), not as a current
status.

**F45 (original text, 2026-08-13 freeze) — the Windows artifact's
undeclared `VCRUNTIME140.dll`/WebView2 dependencies — structurally
invisible to CI (RFC-078 "Execution model" amendment).** `windows-latest`
runners ship with the VC++ redistributable and WebView2 already
preinstalled, so a CI pass on `windows-11`/`windows-10`
proves the binary runs on a machine that already has both — it cannot
observe the actual failure mode. **P01's prerequisite sub-case is marked
manual-only** on both Windows rows; it depends entirely on the owner's
stated occasional Windows 11 manual pass (there is no manual Windows 10 pass
in the stated model, so `windows-10`'s prerequisite sub-case has the same
gap as `macos-aarch64`'s F46 below — recorded, not yet resolved by this
plan). This is inspection-level (artifact import-table analysis) until that
manual pass runs.

**F46 — has a method now (R2), though signing/notarization itself is
still the owner's own open decision, not resolved by this amendment.**
R2's own phrase: "F46 becomes 'verified as documented.'" CI quarantines
the downloaded app (applying the extended attribute `actions/checkout`
never would), confirms Gatekeeper refuses it (`spctl`), and confirms the
guide's own `xattr -d` workaround lets it launch — closing exactly the gap
the paragraph below identifies (no way to apply the quarantine bit in CI).
**What this does not resolve:** whether to sign and notarize at all stays
the owner's decision (R4: "Signing and notarization stay the owner's
decision"); this method verifies the documented *workaround* behaves as
written, not that the Gatekeeper warning itself should exist. Still an
explicit Gate D input, now with real CI evidence behind it instead of none.

**F46 (original text, 2026-08-13 freeze) — the macOS artifact is unsigned
and unnotarized — unverifiable under current resourcing (RFC-078
"Execution model" amendment).** Gatekeeper only
refuses a file carrying the quarantine extended attribute, which a real
browser/`curl` download applies and `actions/checkout` does not — a
`macos-latest` CI job launching a locally-built, unquarantined bundle cannot
distinguish "properly signed" from "unsigned but Gatekeeper never saw the
quarantine bit." **With no manual macOS host anywhere in the owner's stated
execution model, F46 cannot be verified at all**, not just "not yet." This
is not the same status as F45 (which *can* be resolved by the stated
Windows 11 manual pass) — F46 has no path to resolution under current
resourcing, full stop. Record this as an **explicit open Gate D input**
with release impact in `macos-aarch64.md`'s evidence — not a passing row,
and not something Gate D can treat as silently resolved by a green CI
run — because it is Gate D, not this plan, that weighs an unverifiable
Gatekeeper posture against everything else at release-decision time. Per
RFC-078's Waiver policy, this is adjacent to "inability to launch on a claimed
supported platform," which is never waivable. The macOS-12-vs-
`LSMinimumSystemVersion`-13.0 conflict itself is resolved by F49 (§1) —
what remains open here is Gatekeeper specifically, not the version conflict.

**All three now have a clear disposition (2026-08-13 freeze; superseded by
R2, see each entry above).** F44 has direct execution
evidence (the owner ran the artifact and observed the launch failure) and,
as of this freeze, a defined resolution path with a real Go/No-Go
consequence if the upstream fix hasn't landed by M5 — see above. F45 has a
resolution path (the manual Windows 11 pass) that this plan records but has
not yet executed. F46 has no resolution path under current resourcing at
all — the matrix's job for F46 is to make that gap an explicit Gate D
input, not to close it. **As of this restart: F44 is resolved by a
different route, F45 is resolved, and F46 has a method** — none of the
three blocks stage B/C the way this paragraph originally anticipated.

**F70 — re-measured in stage B, not assumed still true (R2).** The
Explorer listed no rows on Windows CI in August; the owner's manual run at
the time settled it as a limitation of the CI host environment, not a
product defect. R2 names this explicitly: "F70 is measured again in stage
B... If it still holds, the Windows functional cases can't run in CI, and
the architect brings that to the owner before stage C. It isn't waived
silently." This plan records the dependency, not the outcome — stage B's
rehearsal is where it gets re-measured, against the v1 candidate rather
than a 37-releases-old one (RFC-078's own Preconditions: old evidence
approves nothing).

**F251 — `Tab`/`Shift+Tab` stay inside an open dialog, on Windows (added
2026-12-05, review 276; already in R3).** `keyboard.md`'s own Tab-trap
claim (`claims-inventory.md` §1) names no platform, so it is Required
everywhere under P11 as ordinary keyboard-safety coverage — but R3 names
Windows specifically as P15's own addition, since this is where the defect
was actually found and fixed. P15 on `windows-11` carries this as a named
sub-step, not folded silently into the general P11 pass the way
platform-unnamed claims usually are.

**F256/F259 — the automatic-digest batch announcement and the
failed-row-says-why rule (RFC-080's amendment, owner-accepted
2026-12-07).** Plan these **as fixed**, per the handoff's own instruction
— the owner has accepted the amendment. **Status as of this stage A pass:
Parts 1–2 (the `IoErrorKind`/`ErrorSide` classification and the pure
catalog-id functions) are committed on local `main` (`d4d0a2d8`, review
request 234); Part 3 (wiring either rule into the live Explorer) is still
blocked on handoff 141's stage 2 being pushed.** P15 cannot exercise
either rule — on any row — until Part 3 lands; this plan records that as
a dependency rather than guessing a date. When Part 3 ships, P15's
"names, focus and spoken notices" step (§2) already covers both: the
batch announcement's counts, and each of the five failed-row kinds'
`{ $side }` wording.

**Guide findings from building the claims inventory — round 2 corrections
(review 297).** Full detail in `claims-inventory.md` §1:
- The Visual C++ redistributable/`VCRUNTIME140.dll` text was stale since
  the hybrid CRT (`0.193.0`, F45(a)). **Fixed: F260, `f77849a1`** — the
  architect corrected `installation.md` directly rather than wait for a
  stage-C pass. That commit is on `origin/main` but **not yet an ancestor
  of this branch** (local `main`'s own four round-1/round-2 commits sit on
  top of `19809922`, the same point `f77849a1` branched from) — recorded
  here as fixed upstream, not claimed as present in this branch's own
  history; reconciling the two is the architect's/owner's own next step,
  not this stage's.
- **Round 1 wrongly read the Flatpak's absence from `installation.md` as
  a doc gap, and the missing word "MSIX" as a second one. Neither holds
  (review 297 §2, §3).** The Flatpak text was deliberately held back
  (`670fbdc7`, across four files) pending the real Flathub listing, and
  restores with it — see `claims-inventory.md`'s new "Held claims"
  section. The MSIX is a maintainer-side CI artifact users never download
  directly; the guide's existing Store section already is the user-facing
  claim P01 checks. No guide edit from either finding.
- Building from source on non-x86_64 hardware, or an older-glibc
  distribution, is the guide's own documented path and is not separately
  verified by any row in this matrix (every row is x86_64) — **accepted,
  and `installation.md` now says so directly** (review 297 §6.3; the
  sentence added this round, see `claims-inventory.md`).
- `installation.md:127`'s "Tested on Windows 11" needs a stage-C
  narrowing to R2's own wording once a real Gate D verdict exists —
  recorded as a to-do, not edited yet (review 297 §7).

**How the Linux passive-notices limitation is recorded (the handoff's own
"known now" item).** `known-limitations.md`'s own text — WebKitGTK doesn't
fire the live-region accessibility event a passive (non-focus-taking)
notice needs, so Orca stays silent for those specifically — is a
**stated limitation, not a claim to prove.** It gets no Pass/Fail case.
P15's `linux-wayland`/`linux-x11` runs record this point as "limitation
reproduced, matches the guide," a third disposition distinct from Pass or
Fail, re-confirmed each cut by comparing shipped behavior against
`known-limitations.md` rather than by treating a reproduction of the
documented gap as a row failure. See `claims-inventory.md` §2 for the full
reasoning.

---

## 4. Owner questions — all resolved (2026-08-13)

Every question this plan raised before freezing, with the answer applied
above. Kept as a record rather than deleted, so a future reader can see
what was asked and why, not just the resulting numbers.

1. ~~Exact OS versions per row.~~ **Resolved.**
   `macos-aarch64`: **13.0**, matching `Info.plist`'s
   `LSMinimumSystemVersion`, already enforced on every DMG-installed copy —
   confirmed, no widening. `windows-11`: **1809** stays as an installability
   floor (`windows-10` was withdrawn as a claimed platform on 2026-09-02),
   matching `AppxManifest.xml`'s current `MinVersion`; `MaxVersionTested`
   stays unchanged too, pending real M5 evidence rather than a
   speculative bump (F49b — the architect's own earlier recommendation to
   raise it was reviewed and withdrawn, since the field records what was
   *validated*, not what merely installs). `linux-wayland`/`linux-x11`:
   **unqualified — no per-distribution floor** (§1a) — this was the
   question with the largest consequence, since it's what makes F44 a
   Go/No-Go input rather than a footnote (§3).

2. ~~Executor owner/role for the manual passes.~~ **Resolved.** CI rows are
   executed by GitHub Actions (no named human). The two manual
   rows/sub-cases — `linux-wayland` in full, `windows-11`'s F45
   prerequisite sub-case — are executed by the owner.

3. ~~Host-access status for the manual passes.~~ **Resolved as a
   consequence of Q2**, not asked separately: the owner is the named
   executor for both manual passes, so access is the owner's own by
   taking on the role.

4. ~~macOS: one row or two?~~ **Resolved earlier (M4-C2).** One row — there
   is no manual macOS host in the stated execution model, so a second row
   requiring one was never executable. See RFC-078's "Execution model"
   amendment and §1 above.

5. ~~Version/RC identifier for the evidence directory.~~ **Resolved by
   F56/M4-C4 — the question no longer applies.** There is no RC
   identifier: this plan is a standing document at
   `release-evidence/matrix-plan.md`, and results live under
   `release-evidence/<tag>/`, named for the tag actually cut, created at
   the cut. See RFC-078's amended "Durable evidence layout."

---

## 5. What this plan is not

This plan does not gather any platform evidence, does not run any case,
and does not create `release-evidence/<tag>/`'s contents
(`README.md`, `artifacts.md`, `linux-wayland.md`, `linux-x11.md`,
**`linux-flatpak.md` (new)**, `windows-11.md`, `windows-10.md`,
`macos-aarch64.md`) — those are stage B's (rehearsal) and stage C's (the v1
candidate) outputs, created at the actual cut, each following the evidence
record schema in RFC-078 §"Evidence record schema," populated only once a
real release candidate exists to test. **Stage A (this handoff) also does
not build or change any harness** — §6 below lists what stage B needs to
change, as a list, not as work done here.

---

## 6. What stage B needs (R1's required work item 3 — a list, not built)

**For each existing harness, what is hard-wired to `0.167.1` or its
0.167.x-era interface, and what changes.** Found by reading
`packaging/evidence/*.py` and `.github/workflows/m5-evidence-*.yml`
directly — not assumed from the amendment's own summary of the problem.

- **`.github/workflows/m5-evidence-{linux,macos,windows}.yml`** — each
  one's `workflow_dispatch` only takes `case` (a `p01`–`p12` choice list —
  **P13–P15 are missing from the choices entirely**) and `break_case`. The
  release **tag itself is hard-wired** in the body of each workflow:
  - `m5-evidence-linux.yml:43,47–48,53,57` — `gh release download 0.167.1`,
    the literal asset filename `forskscope-v0.167.1-linux-x86_64.tar.gz`,
    and a **hard-coded SHA-256 digest** checked with `sha256sum -c -`.
  - `m5-evidence-windows.yml:74,77,84,93,104` and
    `m5-evidence-macos.yml:49,53–54,59,68` — the same three things, for
    their own platform's asset name and hash.
  - **What changes:** add a `tag` (or `version`) `workflow_dispatch` input;
    derive the asset filename from it; and, since a hard-coded hash is
    tag-specific by definition, verify against the release's own
    `SHA256SUMS` asset instead (download it, `grep` the one line, same
    method `installation.md`'s own "Verifying your download" section
    already documents for a person to do by hand) rather than a literal
    hash that would need editing on every run. Add `p13`/`p14`/`p15` to
    each workflow's `case` choice list once stage B writes them.
- **`packaging/evidence/windows_harness.py:3172`** and
  **`macos_harness.py:2119`** — a seeded persistence fixture's envelope
  carries a literal `"app_version": "0.167.0"`. Read in context: this is a
  fixture value inside a simulated *old* settings/session file for a
  migration test, not an assertion against the running binary's actual
  version — so it may be harmless as an arbitrary "this is an old file"
  marker. **Flagged for stage B to confirm, not asserted broken**: if any
  assertion anywhere compares output against this literal (for example a
  generated backup filename or an "upgraded from `0.167.0`" message), it
  needs to parameterize; if nothing does, it can stay as a realistic
  fixture constant.
- **Comment/case-list drift, found in passing:** `m5-evidence-linux.yml`'s
  own header comment says "runs P01/P02/P09/P10," but `linux_harness.py`
  implements all of P01–P12 (`CASES = {"p01": p01, ..., "p12": p12}`,
  confirmed by reading the dispatch table directly) — the comment
  undercounts what the harness can actually do today. Minor, but stage B
  should fix the comment while touching this file anyway rather than leave
  a second stale claim behind.

**What is not a de-hardwiring job, because nothing exists yet to
de-hardwire — new builds, not interface updates:**
- **`linux-flatpak` row:** no harness of any kind. R2's own case list
  (launch, home-folder access, where settings live, no-network-permission
  behavior, a screen reader) has to be built from nothing, inside the
  Flathub sandbox, installed so the owner's own Flatpak installation is
  never touched (R2's own constraint).
- **P13 (one program):** grepped all three harnesses for `--data-dir`,
  `--private`, `forskscope compare`, `forskscope mcp`, and `flatpak` —
  zero matches in any of them. `claims-inventory.md`'s proposed P13 steps
  (§1 above) are not adaptations of existing code.
- **P14 (where data lives):** same zero-match result for `--data-dir`/
  `--private`. The project's own home-write-capture method exists
  elsewhere (used for other evidence) and is the natural technique to
  reuse, but nothing in these three harnesses calls it today.
- **P15 (accessibility) is the one partial exception:** `linux_harness.py`
  and `windows_harness.py` already drive AT-SPI/UI Automation respectively
  (used for the existing F242 announcement measurements) — stage B
  extends this infrastructure for the new claims (text size, theme-follow,
  title-bar-follows-theme, reduced motion, F251, F256/F259 once Part 3
  lands) rather than starting from nothing, unlike P13/P14/the Flatpak row.

**Not attempted here:** a full line-by-line audit of all three harness
files (2,473–4,009 lines each) for every 0.167.x-era UI-structure
assumption. Stage A's own framing is "a list, not built" — the items above
are the hard-wired *interface* points (tag, filename, hash, case
choices) a careful read surfaced; stage B's own first pass against a real
v1 candidate will surface any UI-structure assumption (a changed dialog
title, a renamed control) this read did not, the same way `--break`
exists to prove each case is a real assertion rather than a vacuous one.
