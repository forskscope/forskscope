# Release Process

## Planning a cut

Before choosing a version number or a theme, run:

```
git log <last tag>..HEAD
```

**This is the first step of planning, not a retrospective check.** `0.172.1`
was planned as a security patch with scope frozen to three findings, while
the branch already carried two releases' worth of finished work by the time
it was cut (F146, from review 131) — a tag on `main` ships the tree, not the
plan, so that patch was never what the cut would actually have produced.
Name the release's theme from what this command shows is actually there,
rather than from whatever was most recently worked on.

**Only a change to the application gets a tag.** Work that changes no
application code, such as the website or a distribution channel, is delivered
without one, and its plan row is labelled by kind (`site`, `channel`) instead of
a version (owner, 2026-10-14). A tag publishes new binaries, and every AUR user
rebuilds for it. That is worth doing only when the app changed.

---

## Pre-release checklist

1. **Every CI gate passes locally.**
   - `testing.md`'s gate list mirrors `ci.yml` step for step; run it as
     written.
   - It covers the tests, the three `clippy` forms, both `fmt --check`s, and
     every `cargo xtask` gate (`css --check`, `i18n`, `colour-vision`,
     `contrast`, `keyboard-docs`, `xlsx-fixtures --check`, `audit-deps`,
     `version-sync`, `rfc-sync`, `ui-logic-connectivity`, `ui-logic-docs`),
     plus `cargo deny check licenses sources` for both workspaces (F249).
2. **The security audit passes** under the checked-in policy: `cargo audit`.
   - The release workflow runs it again and stops on any advisory published
     since. That is how the first `0.191.0` tag stopped: four `rustls`
     advisories appeared the day before.
   - Run it on the day of the cut, not only when `main` last changed.
3. **Every dependency's licence and source passes** under `deny.toml`/
   `xtask/deny.toml` (F249): `cargo deny check licenses sources`, for both
   workspaces. The release workflow runs it again at the same ref the tag
   points to, so a change that reached `main` after the local check but
   before the cut still blocks the tag — same reasoning as the audit step
   above, deterministic rather than a live database, so this runs on
   every push too (`ci.yml`), not only here.
4. **The release tag matches the workspace version:**
   `cargo xtask version-sync "${GITHUB_REF_NAME}"`.
5. **`CHANGELOG.md`:** the version's section is written and dated.
6. **The version is set in all five places** that `cargo xtask version-sync`
   checks:
   - the workspace `Cargo.toml` (`[workspace.package]`);
   - `xtask/Cargo.toml`;
   - `packaging/linux/PKGBUILD` (`pkgver`);
   - `packaging/windows/AppxManifest.xml` (`Version="X.Y.Z.0"`);
   - the `CHANGELOG.md` heading.

   Commit `Cargo.lock` and **`xtask/Cargo.lock`** with them (F64). Any `cargo`
   or `cargo xtask` invocation rewrites both; `cargo metadata` is enough.
   `xtask` has dependencies of its own (`rust_xlsxwriter`), so its lock pins
   real packages, and a bump changes only xtask's own version line in it.
   Leave the lock out of the bump commit and the working tree goes dirty at the
   next `cargo xtask`, which is how a generated file gets swept into an
   unrelated commit.

   **The lock cannot be gated.** A `version-sync` check was written and removed,
   because running `cargo xtask` rebuilds xtask and repairs the lock *before*
   the check reads it, so the gate could never fail.
7. **Completed RFCs move** from `rfcs/accepted/` to `rfcs/done/` once the
   release is published (RFC-000, 5-folder variant). Update the RFC's
   **Status**, `rfcs/README.md`, the *Amended by* pointers in the RFCs it
   amends, and ROADMAP's *Remaining proposed RFCs* (`cargo xtask rfc-sync`).
8. **`ROADMAP.md`**: the header line names the published version.
9. F109: dispatch `windows-check.yml` (`gh workflow run windows-check.yml`)
    for the release commit and confirm the run is green — proves the
    WebView2 detection check on a real `windows-latest` runner before the
    release build ships it.
10. **The hybrid-CRT import gate (RFC-091 §4, F45, F206) runs automatically —
   nothing to dispatch by hand.** `packaging/windows/check-imports.ps1` is the
   one script behind all three places it runs:
   - **`release.yml`'s Windows job**, on `target/release/forskscope.exe`,
     between *Build release binary* and *Package* — the release itself fails
     if the binary imports `VCRUNTIME*.dll`/`MSVCP*.dll` or anything off the
     allow-list, before it is ever zipped. (F206: this did not exist through
     0.193.0 — only `windows-check.yml`'s dispatchable copy did, and the
     release's own Windows job never called it.)
   - **`windows-check.yml`'s `crt-import-check` job**, dispatched on demand
     (step 9's same mechanism), for proving the gate ahead of a cut without
     needing a tag.
   - **`store-build.ps1`**, on the binary it packs — the Store package keeps
     the same promise.

---

## Source archive (F43: dropped)

ForskScope no longer builds its own source archive. It used to produce one
with the top-level parent directory stripped, so `PKGBUILD` could `cd
"$srcdir"` directly — but that stripped-prefix archive was otherwise
byte-for-byte identical to GitHub's own automatic per-tag source archive
(`https://github.com/forskscope/forskscope/archive/refs/tags/<tag>.tar.gz`),
and the custom build step's only stated justification (checksum stability)
never applied: `PKGBUILD`'s `sha256sums=('SKIP')` never checked one, and
`source=` was a bare local filename makepkg never fetched. `PKGBUILD` now
points at GitHub's tarball directly and `cd`s into its actual top-level
directory (`$pkgname-$pkgver`, GitHub's own naming), Arch's conventional
form. `packaging/build-release.sh` and `cargo xtask` no longer build or
verify a source archive at all.

---

## Release artifacts

| File | Contents |
|------|----------|
| `forskscope-vX.Y.Z-linux-x86_64.tar.gz` | Linux x86_64 release binary, plus a `forskscope-licenses/` folder (F250) |
| `forskscope-vX.Y.Z-macos-aarch64.dmg` | macOS aarch64 app bundle, with the licence files under `Contents/Resources/` (F250) |
| `forskscope-vX.Y.Z-windows-x64.zip` | Windows x64 release zip with README, license, notice, third-party licence credits, changelog, and executable |
| `SHA256SUMS` | SHA-256 of the three files above, in `sha256sum` format (F181). The release notes say how to check a download against it. |

**F250: the verification step "the tar holds `forskscope` only" becomes**
**"`forskscope` and `forskscope-licenses/` with exactly these three files":**
`LICENSE`, `NOTICE`, `THIRD-PARTY-LICENSES.txt`. The same three files, by
the same names, are what to check for in each of the other downloads too
- inside `Contents/Resources/` for the `.dmg`, beside the zip's existing
`README.md`/`LICENSE`/`NOTICE`/`CHANGELOG.md`, and at the MSIX's own
package root:

```sh
# Linux
tar -tzf forskscope-v*-linux-x86_64.tar.gz
# expect: forskscope, forskscope-licenses/, forskscope-licenses/LICENSE,
# forskscope-licenses/NOTICE, forskscope-licenses/THIRD-PARTY-LICENSES.txt

# Windows
unzip -l forskscope-v*-windows-x64.zip
# expect LICENSE, NOTICE, and THIRD-PARTY-LICENSES.txt among the entries

# macOS - after mounting the .dmg (volume name is "ForskScope X.Y.Z")
ls "/Volumes/ForskScope X.Y.Z/ForskScope.app/Contents/Resources/"
```

**MSIX:** `store-validate.ps1` checks for the same three files at the
package's own root automatically (`makeappx.exe unpack`, not a plain
`unzip` - Windows-only tooling, so there is no one-line equivalent to
run from here) - nothing extra to check by hand.

**Gates on the artifacts themselves**, in `release.yml`:

- **The Linux binary must link exactly the 16 shared libraries listed in the
  workflow** (F179/F180), checked with `readelf -d` on the built file.
  - A new native dependency fails the release until the list is updated, with
    the reason in the commit.
  - The list is the whole contract with a user's system. That is why `libxdo`,
    which Arch names differently, had to go.

**The build-channel label.** `FORSKSCOPE_CHANNEL` is read at compile time, and
it decides only what *Check for updates* tells the user to do about a newer
version:

| Value | Set by | The app says |
|---|---|---|
| unset | `release.yml` | *Open release page* |
| `aur` | `PKGBUILD` | update with the AUR helper |
| `store` | `store-build.ps1` | update through the Store |

**A new channel must set it,** or its users are told to download from GitHub.

A source archive is still attached to every GitHub Release automatically —
GitHub generates one for every tag regardless of what this project does.

---

## Version scheme

ForskScope uses semantic versioning (`MAJOR.MINOR.PATCH`). During the v0.x
pre-release phase:

- `PATCH` bumps for bug fixes and documentation updates within a stable feature set.
- `MINOR` bumps for new user-visible features or significant internal changes.
- `MAJOR` will be 1 when the first stable public release ships (RFC-041).

**Post-release bump default.** This document is the authoritative,
content-driven source for version level — not a mechanical roadmap rule. The
commit immediately after a release bumps the workspace version to the next
**patch** level by default. That satisfies the version invariant (the
workspace version must never equal an already-published tag) while claiming
nothing about the next release's content. At release time, once the
accumulated changes are visible, the owner confirms whether the level should
be promoted from patch to minor (or major). The level cannot be known before
the content is: an earlier roadmap rule that bumped to the next minor
mechanically, on every post-release commit, pre-committed a release to a
scope before that scope existed.

---

## Publication and immutability

> A version is **published** once its GitHub Release exists and is not a
> draft. `release.yml` creates it already published (F156), so that is the
> moment the release workflow finishes.
> Before that point the tag may be re-cut: delete the remote tag, re-tag the
> corrected commit, and record the re-cut in that version's CHANGELOG entry.
> After that point the version is immutable — supersede it with a new patch
> version. Never re-cut a tag whose release has left draft, even to fix a
> broken build.

**Tagged versus published is not the same line, on purpose.**
`cargo xtask version-sync`'s no-arg check keys on **tag existence** — the
workspace version must never equal an already-pushed tag. This policy defines
**published** as **out of draft**, a later and stricter line. That asymmetry
is intentional: a pushed tag is the practical, earliest point where a version
number can collide, so the automated check catches it there. Publication is
the point of no return for the release itself. Do not read the two as
contradictory or try to make `version-sync` key on draft state instead — the
tag check needs to run before any release exists to check.

**In a re-cut, delete the stopped tag first.** While it exists, `version-sync`
fails on every push to `main` (*"version X.Y.Z is already tagged; bump it"*),
including the fix itself. Before deleting it, confirm it has no release
(`gh release view <tag>` → *release not found*). Then push the fix, let CI pass,
and re-tag. That is the order `0.191.0` took.

**Caution:** `gh release delete --cleanup-tag` deletes the **remote tag** as
well as the release. The flag name reads as scoped to the release; it is not.
If cleaning up a mistakenly created release, delete the release only
(`gh release delete <tag>`) unless you specifically intend to also remove the
tag, and if the tag disappears unexpectedly, recover it from the local
annotated tag object (`git tag -l <tag>`) and re-push.

### A second run for a tag is refused once its release is complete (F175)

Since 0.182.0, a **new** run of `release.yml` for a tag whose release already
carries all three assets stops in its first job, `Release gates`, with
`release <tag> already has all three assets and this is run attempt 1`. It
does not rebuild the platforms. This is what stops a duplicate push from
overwriting a finished publish.

What that means for a maintainer:

- **Re-cutting a published version is still not an option**, and the guard now
  enforces it for new runs. Supersede the version with a new patch version, as
  above. Deleting the release to get past the guard is not a recovery the
  publication rule allows.
- **A tag whose release is not complete** (no release yet, or one with fewer than
  three assets) is not refused. The re-cut described above still works there:
  delete the remote tag, re-tag, re-push.
- **A re-run of a run that already ran** is attempt 2 or later, and the guard lets
  it through. The guard does not stop this, so the runbook does. Do not re-run a
  run whose release step has finished, because the release step updates the
  published release and re-uploads its assets. Use `gh run rerun <run-id> --failed`
  only for a run whose release step did not complete, as step 3 says.
- **A run in the list marked `cancelled`** is a duplicate that was replaced while
  queued behind another run for the same tag. It is not someone intervening.

---

## After local artifact checks

1. Update `pkgver` in `packaging/linux/PKGBUILD` to match the workspace version.
   A comment in the file notes this requirement; failing to do so causes stale
   Arch packages, and `cargo xtask version-sync` requires this to already match
   before the release gates pass. Leave `pkgrel=1` and `sha256sums=('SKIP')`
   exactly as they are.
   - The AUR publish (step 5) computes the real source hash and writes it into
     the copy it pushes.
   - It **checks** `pkgrel` (it must be `1` for a release) but never writes it.
   - Neither is edited by hand in this file.
2. Tag the commit: `git tag -a ${VER} -m "Release ${VER}"`. Tags are unprefixed
   (`X.Y.Z`, no `v`) — the release workflow trigger only matches that form.
3. Push the tag. The release workflow builds the source and platform artifacts,
   composes release notes from the tag's `CHANGELOG.md` section, computes
   `SHA256SUMS`, and creates the GitHub release **already published** (step 4).

   **If the tag is pushed and no release appears, do not re-cut the tag yet.** A
   pushed tag with no release means one of `release.yml`'s jobs failed. Check
   which job failed:
   ```sh
   gh run rerun <run-id> --failed
   ```
   re-runs only the failed jobs, keeping the platform builds that already
   succeeded — a full re-cut would rebuild everything and burn a second
   tag for a problem that was never in the code. **Re-cut the tag only if
   the fix requires a change to the tree.**
   - **A change is needed:** a new security advisory stopping `cargo audit`
     needs a lock-file update, so the tag is re-cut on the fixed commit, as
     *Publication and immutability* allows before publication. `0.191.0` was
     re-cut this way, and the re-cut is recorded in its CHANGELOG entry.
   - **No change is needed:** `F102` (0.170.0's cut: `release.yml`'s F34 step launched the app while `xvfb`'s X server was still starting,
   and the check reported "never registered" for a process that had
   already exited) established this exact shape as environmental rather
   than a regression, and `render_check.py` now retries a start-up crash
   itself (a small, bounded number of attempts, logging each one) — so a
   plain re-run is the first thing to try, not a last resort.
4. **The release publishes itself — there is no approval gate on *visibility*
   (F156).** `release.yml` creates the release already published, so the
   version becomes immutable the moment the workflow's last job succeeds.
   Inspect the artifacts and composed notes **after** the fact; if something is
   wrong, supersede it with a new patch version, because the published release
   cannot be re-cut.

   > **The owner authorised this on 2026-10-01.** The draft previously held
   > each release until the owner published it, which is the approval gate
   > RFC-079 and RFC-081 both rest on. It was removed because a draft is
   > invisible on the repository front page and `releases/latest` does not
   > resolve to one, so releases were being missed.
   >
   > **The gate moved rather than disappeared (F147/F158, handoff 061).**
   > `aur-publish.yml` and `store-submit.yml` no longer trigger on this release
   > existing — neither has a `release:` trigger at all, and F158 found that a
   > `GITHUB_TOKEN`-authored publish event never started them in the first
   > place, so there was nothing actually guarding this. Each now runs only on
   > an explicit `workflow_dispatch`: see steps 5 and 6 below. The gate is on
   > distribution, not visibility — exactly the trade this paragraph used to
   > say still needed making.
5. **Publish to the AUR by dispatching `.github/workflows/aur-publish.yml`
   yourself** (RFC-081) — publishing the release above does not start it
   (F147/F158, handoff 061):

   ```sh
   gh workflow run aur-publish.yml -f tag=${VER} -f dry_run=false
   ```

   **Rehearse first if in doubt**: the same command with `dry_run=true` (the
   default) runs every check below and stops before the push. The `validate`
   job checks out `packaging/linux/PKGBUILD` as it existed at the tag (not
   whatever `main` has moved to since — the post-release bump usually lands
   within minutes of the tag being pushed), computes the real source hash from
   the tag's own GitHub archive, and refuses to proceed if `pkgver` does not
   match the release or `pkgrel` is not `1`. Only then does it build the
   package (`makepkg --syncdeps`), install it (`pacman -U`), and run `namcap`
   on both the recipe and the built package — the same check that would have
   caught F81's missing `xdotool` `depends` entry, which three hand-published
   releases did not. A failure at any of these steps leaves the AUR untouched.
   Watch it run under the "AUR Publish" workflow in the Actions tab, or check
   the [`forskscope` AUR page](https://aur.archlinux.org/packages/forskscope)
   directly. A scheduled check (`audit.yml`) reports if the AUR ever falls
   behind the latest release — it would have caught the three-release drift
   between `0.170.1` and `0.173.0` on its first run.

   ### Pushing to the AUR by hand

   **Why this is here.** This is the fallback for when the workflow above
   fails for some other reason — a GitHub outage, a changed AUR host key, a
   new validation failure worth looking at by hand before retrying — not the
   expected path. (It was the *only* path through F147: `publish` read
   `secrets.AUR_SSH_KEY`, a name defined in no scope, and the artifact it
   downloaded never contained `.SRCINFO`, because `actions/upload-artifact`
   defaults to `include-hidden-files: false` and the file begins with a dot.
   Both are fixed.) **The validation is not wasted** — `validate` still
   builds, installs and `namcap`s the package in an Arch container, which is
   the part that protects the AUR, and the recipe pushed below is the one it
   validated.

   > **These blocks are POSIX shell.** If your login shell is `fish`, as this
   > project's maintainer's is, start one first — `bash` — and run them there.
   > `VAR=value`, `${VAR}`, `if … then … fi` and `unset` all differ in fish, and
   > the variables set in step 1 are used by every later step, so they have to
   > share one shell session.

   Everything below happens inside one throwaway directory, so the last step
   removes every trace in one command. Run the stages in order and look at the
   output between them — the push reaches a public registry and is not worth
   pasting blind.

   **1 — collect the validated recipe.**

   ```sh
   VER=0.174.0                                   # the version you just published
   WORK=$(mktemp -d)                             # never empty, so step 6 is safe
   RUN=$(gh run list --workflow=aur-publish.yml --limit 1 --json databaseId \
         --jq '.[0].databaseId')

   gh run download "$RUN" -n aur-recipe -D "$WORK"
   ```

   Use the run whose `publish` job failed: its `validate` job passed, so its
   recipe is the validated one. **`aur-recipe` is a workflow artifact, not a release asset** — it
   is not attached to the GitHub Release and will not appear there. In a browser
   it is at the bottom of the run's summary page, under *Artifacts*.

   **2 — regenerate the file the artifact cannot carry, and check it.**

   ```sh
   cd "$WORK"
   makepkg --printsrcinfo > .SRCINFO

   curl -sL -o "$WORK/tag.tar.gz" \
     "https://github.com/forskscope/forskscope/archive/refs/tags/${VER}.tar.gz"

   grep -E '^(pkgver|pkgrel)=' PKGBUILD
   if [ "$(sha256sum "$WORK/tag.tar.gz" | cut -d' ' -f1)" \
        = "$(grep -oP "(?<=sha256sums=\(')[0-9a-f]{64}" PKGBUILD)" ]; then
       echo "source hash matches the published tag"
   else
       echo "HASH MISMATCH - do not push"
   fi
   ```

   `pkgver` must equal the release and `pkgrel` must be `1`. The hash is compared
   rather than printed for you to match by eye, because two 64-character strings
   are exactly what an eye skips.

   **3 — look at what you are about to publish.**

   ```sh
   cat "$WORK/PKGBUILD" "$WORK/.SRCINFO"
   ```

   **4 — push, and only these two files.**

   ```sh
   git clone ssh://aur@aur.archlinux.org/forskscope.git "$WORK/aur"
   cp "$WORK/PKGBUILD" "$WORK/.SRCINFO" "$WORK/aur/"
   git -C "$WORK/aur" add PKGBUILD .SRCINFO
   git -C "$WORK/aur" commit -m "${VER}-1"
   git -C "$WORK/aur" push
   ```

   **5 — confirm it landed.** Two caches sit between a successful push and what
   you see, and **both will show you the previous version**:

   - the **RPC listing** (`rpc/v5/info`) rebuilds on a delay — do not use it here;
   - and **cgit itself serves a cached page** for a short while after a push.

   So read the package's git state with a cache-busting parameter that is
   **different on every invocation** — `$(date +%s%N)`, not a literal:

   ```sh
   curl -s "https://aur.archlinux.org/cgit/aur.git/plain/.SRCINFO?h=forskscope&_=$(date +%s%N)" \
     | head -4
   ```

   **A fixed buster gets cached like any other URL.** This step first shipped with
   `&_=1`, and the very next release's confirmation returned the previous `pkgver`
   anyway — because `&_=1` had already been fetched during the *previous* release's
   confirmation, so it had a cache entry of its own. A unique value per call is the
   whole point; a constant one just moves the cache key.

   Observed across the `0.177.0`, `0.178.0` and `0.179.0` publishes, each with the
   workflow reporting success on both jobs.

   **6 — clean up.** The clone, the downloaded archive and the recipe all live
   under `$WORK`, so one command removes them:

   ```sh
   rm -rf "$WORK" && unset WORK RUN VER
   ```

   Run it from outside that directory — `cd ~` first if step 2's `cd` left you
   inside it. If the shell has been closed since, `mktemp -d` paths live under
   `/tmp` and go on the next reboot regardless.

   **If every dispatch above is skipped, nothing fails loudly until the next
   day.** The AUR simply stays on the previous version — it sat three
   releases behind between `0.170.1` and `0.173.0` for exactly that reason,
   with nothing reporting it at the time. `audit.yml`'s scheduled check now
   catches this within a day either way (F147).
6. **Submit to the Microsoft Store by dispatching
   `.github/workflows/store-submit.yml` yourself** (RFC-079) — publishing the
   release above does not start it either (F147/F158, handoff 061):

   ```sh
   gh workflow run store-submit.yml -f tag=${VER} -f dry_run=false
   ```

   **No submission has succeeded since 0.174.0.** The dispatch fails at the
   Partner Center step, which waits on the owner's account work (F106 (b)).
   - So **the Store listing is not updated with each release** (F189), and the
     user guide says so.
   - The listing copy is tracked in `packaging/windows/store-listing/`.

   What follows describes the dispatched path as designed, and applies once
   that account work is done. It checks out
   the released tag, builds the MSIX, validates it (manifest version against
   the tag, `Identity`/`Publisher`/`PublisherDisplayName` against the tracked
   Store identity, every manifest-referenced asset present, and — the
   expensive check — **installs and launches the package for real**, signed
   with a throwaway validation-only certificate the workflow generates and
   discards; the real, unsigned MSIX that gets uploaded is never touched by
   that signing step), then submits through the Microsoft Store submission
   API. **This is submission, not publication** — Microsoft's certification
   runs asynchronously and can take hours to days, so the workflow reports a
   submission ID and its status at the time polling ended and stops; watch
   [Partner Center](https://partner.microsoft.com/dashboard) for the
   certification outcome. A failure before submission leaves Partner Center
   untouched; a rejection after submission arrives by mail and is a human
   recovery (see below) — never fixed by editing the published GitHub
   release, which is immutable.

   > ### Do not open an automated submission in Partner Center
   >
   > **Once the API creates a submission, change it only through the API.**
   > This is Microsoft's own constraint, not a project convention:
   >
   > > If you use Partner Center to change a submission that you originally
   > > created by using the API, **you will no longer be able to change or
   > > commit that submission by using the API**. In some cases, the submission
   > > could be left in an error state where it cannot proceed … you must
   > > delete the submission and create a new submission.
   >
   > **This is easy to walk into precisely because the manual habit is the
   > right one everywhere else.** Every release before RFC-079 was published by
   > opening Partner Center and working there, so opening an automated
   > submission to adjust one field is the natural reflex — and it strands the
   > submission, requiring deletion and a fresh one.
   >
   > **Reading Partner Center is fine**, and is what step 6 above tells you to
   > do for the certification outcome. **Editing a submission the API created
   > is not.** If something needs changing, either re-run the workflow (see
   > *Resubmitting to the Store*) or delete the submission in Partner Center
   > first and then create a new one — never edit in place.
   >
   > Recorded as **F106(a)**, from Microsoft's submission-API prerequisites.

## A packaging-only fix, with no new release

**There is no between-release path for this any more** (F176; RFC-081
amended 2026-11-27). `aur-publish.yml` used to offer a `recipe-fix` mode
for exactly this, but it compared `main`'s own checked-out `PKGBUILD`
against the AUR's, and `main`'s `pkgver` moves to the next version in
the post-release bump commit within minutes of every tag — so between
releases, the only time a recipe fix would be needed, it always
refused. All 5 real runs ever made were rehearsals, all 5 refused at
validation; the one packaging-only fix this project has ever needed
(F81's missing `xdotool` `depends`) predated the mode and simply rode
along with the next regular release instead.

**A packaging-only fix now ships as a patch release**, through step 5
above, the one path that is validated and works.

## Resubmitting to the Store, with no new release

Recovering from a rejected Store submission, or a packaging-only fix, uses the
same `store-submit.yml` dispatch as step 6 above, against the already-published
tag that needs resubmitting:

```sh
gh workflow run store-submit.yml -f tag=0.170.1 -f dry_run=false
```

It builds and validates exactly as a release dispatch does, then deletes
any existing pending submission for the app before creating a new one — a
second run never leaves two submissions in flight, it replaces the first.

**Rehearse first if in doubt**: `gh workflow run store-submit.yml -f
tag=0.170.1 -f dry_run=true` (the default) authenticates against Partner
Center and reads the application's current state — proving the credential
and connectivity — then stops before creating, uploading, or committing
anything. Unlike the AUR path, this dry run still needs the real credential:
Partner Center has no anonymous read the way the AUR's git remote does, so
there is no zero-credential way to prove the connection works.

---

## Checking the Rust edition and MSRV

The workspace `Cargo.toml` declares `rust-version = "1.91"` (the minimum
supported Rust version). Verify the build succeeds on the declared MSRV before
releasing.

```sh
rustup install 1.91
cargo +1.91 test -p forskscope-commands -p forskscope-compare -p forskscope-desktop -p forskscope-edit -p forskscope-report -p forskscope-ui-logic
```
