# Windows Packaging — MSIX for the Microsoft Store

**Status: built and validated on every release, uploaded by hand.** The
project has no Microsoft Store API token, so there is no submission step —
`.github/workflows/store-package.yml` (RFC-079, amended 2026-12-07) builds
and validates the MSIX, as a `release.yml` job on every tag and as a
dispatchable workflow for any already-released tag. A maintainer downloads
the result and uploads it in Partner Center.

---

## Getting the package

### From the release that just shipped

Every tagged release runs the "Microsoft Store package" job. Find the tag's
release run, then download its package:

```sh
gh run list --workflow release.yml --branch <version> --limit 1   # shows the run ID
gh run download <run-id> -n store-msix-<version>
```

You get `forskscope-<version>.msix` in the current folder, where `<version>` is the tag, for
example `0.206.0`.

### For an older tag, or after the artifact's 90 days

The artifact expires. Dispatch the packaging workflow for the tag, then
download the same way:

```sh
gh workflow run store-package.yml -f tag=0.193.0
gh run list --workflow store-package.yml --limit 1   # shows the run ID
gh run download <run-id> -n store-msix-0.193.0
```

The artifact's name carries the tag, so picking the wrong run fails instead of
giving you another version.

## Uploading in Partner Center

Upload the downloaded `.msix` to the app's submission page, and submit.

- **Signing is not part of this.** The package's `Publisher` is a
  Store-assigned identity, and Microsoft signs the package itself (RFC-079
  §2a).
- **Keep the package until the upload is accepted** — it is the file you
  would upload again.
- **The version must be higher than the last one submitted.** A version is
  spent once it is uploaded (F103) — Partner Center will not accept the same
  or a lower one again.

---

## Building on your own Windows PC

The fallback, for a tag whose CI artifact is gone and you would rather not
wait on a dispatch, or when working offline.

**You need:**

- Windows 10 or 11, with the Windows SDK (for `makeappx.exe`);
- **PowerShell 7** (`pwsh`) — not *Windows PowerShell*, the older `powershell.exe`
  that ships with Windows itself. Every script here starts with `#Requires
  -Version 7.0` and refuses to run under it, with that message, before doing
  anything;
- Rust (MSVC toolchain), with the `llvm-tools` component
  (`rustup component add llvm-tools`) — `check-imports.ps1` needs its
  `llvm-objdump`;
- Git;
- **a Git clone of this repository** — not a ZIP download. A ZIP marks the
  scripts it contains as downloaded from the internet, and PowerShell 7's
  default execution policy (`RemoteSigned`) then blocks them from running at
  all. A `git clone` carries no such mark. Do not change your execution policy
  to work around this — clone instead.

### 1. Fetch the released tag

```powershell
git fetch --tags
```

### 2. Build and check the package, in one command

```powershell
pwsh -File ./packaging/windows/store-package.ps1 -Tag 0.193.0
```

This never touches your checkout — it builds in a temporary `git worktree`,
detached at the tag, so your own branch, any uncommitted changes, and your
current folder are all untouched throughout. There is nothing to switch back to
afterwards. **The packaging scripts come from your checkout; what is packaged
comes from the tag** — so a packaging fix on `main` applies to every past
release you package with it, and the release itself is never rebuilt from
anything but its own source.

- **If the tag is not fetched yet,** it stops and tells you to run `git fetch
  --tags` first — it never fetches on its own.
- It builds the same binary the release zip uses, labelled as the Store build
  so *Check for updates* sends users to the Store, and packs exactly four
  things: the program, the manifest, the `Assets\` images, and nothing else.
- It then validates the package — the right version, ForskScope's registered
  Store identity, every file the manifest names — with no administrator rights
  and no change to your PC (`-SkipInstall`; the install-and-launch check that
  needs those runs only in CI).
- It writes only to this repository's own `target/store/0.193.0/`, already
  ignored by Git, clearing that one folder first so a file left from an earlier
  run cannot hide a missing one. `cargo clean` removes it along with everything
  else under `target/`; there is nothing else to clean up by hand.
- It prints the package's path last:
  `<repo>\target\store\0.193.0\forskscope-0.193.0.msix`.

### 3. Upload in Partner Center

Follow "Uploading in Partner Center" above with the printed `.msix`.
