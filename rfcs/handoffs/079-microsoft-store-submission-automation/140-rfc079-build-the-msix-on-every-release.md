# Handoff 140 — RFC-079 amended: build the MSIX on every release; submit by hand

**Added 2026-12-07.** **Scoped by:** the architect. **RFC:** 079, *Amendment, 2026-12-07*
(read it first; it's short).

## Why

- **The project has no Microsoft Store API token,** so `store-submit.yml`'s submission job can
  never run. Every Store release since 0.174.0 was uploaded by hand.
- **Building the package locally needs four installs a Windows PC doesn't have:** Rust, the
  Visual Studio C++ build tools, the Windows SDK and PowerShell 7. The owner hit the first
  missing one today.
- **The owner decided, 2026-12-07:**
  - CI builds the package on every release;
  - the maintainer downloads it with one command and uploads it in Partner Center;
  - the submission path is retired.

## Required implementation

### 1. One packaging workflow, callable and dispatchable

- **Rename it:** `git mv .github/workflows/store-submit.yml .github/workflows/store-package.yml`.
- **Triggers:**
  - `workflow_call`, with input `tag` (string, required);
  - `workflow_dispatch`, with input `tag` (required).
  - **Drop `dry_run`.**
- **Read the tag as `inputs.tag` everywhere.** `github.event.inputs` is empty under
  `workflow_call`.
- **Keep one job, "Build and validate", with its steps as they are:**
  - checkout at the tag;
  - `llvm-tools`;
  - `store-build.ps1`;
  - `store-validate.ps1` with the install-and-launch check.
- **The artifact:**
  - named `store-msix`, holding only the `.msix`;
  - `retention-days: 90`, the repository's maximum (checked: `maximum_allowed_days` is 90);
  - `if-no-files-found: error`.
- **Concurrency:**
  - group `store-package-${{ inputs.tag }}`, not `github.workflow`, which names the
    *caller* in a called workflow;
  - keep `cancel-in-progress: false`.
- **Remove:**
  - the `publish` job;
  - the `store-publish` environment reference;
  - the three `STORE_*` secrets.
- **Permissions:** `contents: read`.
- **Rewrite the header comment to what the file does now,** in a few lines, citing the
  amendment. Keep only the history that still explains a line of the file:
  - F103: why it checks out the tag;
  - F175: why runs queue rather than cancel.

### 2. `release.yml`

- **Add a job `store`** ("Microsoft Store package"):
  - `needs: preflight`;
  - `uses: ./.github/workflows/store-package.yml`;
  - `with: tag: ${{ github.ref_name }}`;
  - `permissions: contents: read`.
- **The `release` job does not wait for it.** A Store packaging failure must not hold back the
  GitHub release. The run still goes red, and the recovery is a dispatch for that tag. Say so
  in a one-line comment.
- **"Say what is left to do":**
  - Keep the AUR dispatch line.
  - Replace the Store line and the F106 sentence with:
    `gh run download ${{ github.run_id }} -n store-msix`, then upload
    `forskscope-${VER}.msix` in Partner Center.
  - If the `store` job failed, the summary must not claim the package is there. Either:
    - make the summary job `needs: [store]` with `if: always()` and branch on its result; or
    - word the line so it holds either way.

    State which you chose.
- **The `create_release` comment** names `store-submit.yml`. Make it name `aur-publish.yml`
  only.

### 3. Remove the submission script and what only it read

- **Delete `packaging/windows/store-submit.ps1`.**
- **`store_id` in `store-listing/en-us/identity.toml`:**
  - `git grep` for its readers once the script is gone;
  - if nothing reads it, remove the field and its comment;
  - if something does, keep it and correct the comment. Quote the grep either way.
- **Comments that name `store-submit.ps1` or the API:**
  - `store-build.ps1:16`;
  - `store-package.ps1:44`;
  - `store-listing/README.md`;
  - both `listing.toml` files;
  - `identity.toml`.

  Make them say what's true now: nothing in this repository reads the listing files; they are
  copied into Partner Center by hand.

### 4. The documents

**`packaging/windows/README.md`: rewrite, in this order.**
1. **Status:** built and validated on every release, uploaded by hand.
2. **Getting the package:**
   - from the release run: `gh run download <run-id> -n store-msix`, and how to find the run
     ID (`gh run list --workflow release.yml`);
   - for an older tag, or after 90 days: dispatch `store-package.yml` with the tag, then the
     same download.
3. **Uploading in Partner Center:**
   - keep "signing is not part of this" and "keep the package until the upload is accepted";
   - **add:** the version must be higher than the last one submitted. A version is spent once
     it's uploaded (F103).
4. **Building on your own Windows PC**, the fallback: the existing section. Its requirements
   list gains **`rustup component add llvm-tools`**, which `check-imports.ps1` needs and the
   list leaves out today.

**Remove:**
- the owner setup;
- the API description;
- the F106 (a) warning, which only applied to API-created submissions.

**`docs/src/maintainers/release.md`:**
- **Step 6** matches the README's steps 2 and 3, and drops "No submission has succeeded since
  0.174.0".
- **The note near line 311** names `store-submit.yml`.
- **"Resubmitting to the Store"** becomes: dispatch `store-package.yml` for the tag, download,
  upload.
- **The F106 (a) call-out goes.**

**`docs/src/maintainers/threat-model.md`:**
- **§6's Store flow** (around lines 240–285) describes a credential that no longer exists in
  CI. Replace it with what's true: the Store channel holds no credential in CI.
- **Add a history row** for the next version, as `v0.170.2`'s row recorded the flow's
  addition.

**`docs/src/users/installation.md`:**
- **Search its Store section,** and change only what's now wrong.
- **Quote each hit in the reply,** changed or not.

**`CHANGELOG.md`:**
- **This is a maintainers' change.** Check whether `0.176.0` recorded F156 and F158, which
  moved these same workflows.
- **Follow that precedent,** and quote it. With no precedent, there's no entry.

## Required checks

- **`actionlint`** on both workflows, if it's installed. If it isn't, say so; don't install it.
- **`git grep -nE "store-submit|STORE_|store-publish|dry_run"`:** quote the full output.
  The only hits left should be:
  - history: `CHANGELOG.md`, `rfcs/done/`, `ROADMAP.md`;
  - RFC-079 itself;
  - `aur-publish.yml`'s own `dry_run`.
- **`mdbook build` and `cargo xtask pages-link-check`.**
- **No Rust changes,** so the Rust gates aren't required. If you touch any `.rs` file, run the
  full list from handoff 139.
- **No CI dispatch and no push.** Once I push, I dispatch `store-package.yml` for `0.205.0` and
  check the artifact myself. The `workflow_call` path is proven at the next tag.

## Non-change scope

- **Not RFC-079's text** (mine) and **not `ROADMAP.md`'s statuses** (mine).
- **Not `aur-publish.yml`.**
- **Not the scripts' logic:** `store-build.ps1`, `store-validate.ps1`, `store-package.ps1`
  and `check-imports.ps1` change in comments only.
- **Not GitHub's settings.** Deleting the `store-publish` environment and its secrets is the
  owner's, after this ships.
- **Commit on local `main`; I check it and push it.**

## Reply

`.git-exclude/review-request/229-build-the-msix-on-every-release.md`, evidence in
`229-evidence/`.
- **Every log ends with its command's exit status.**
- **First line:** whether the `git grep` above leaves only the expected hits.

## Closed (2026-12-07)

**Accepted with the architect's changes** (review 296), and pushed as `96b10ee7`:
- the artifact is named `store-msix-<tag>`;
- the threat model's §6 names the old credential as a residual concern until the owner
  removes it.

**Proven by dispatch for `0.205.0`** (run `47722374508`): the package was built, installed,
launched and downloaded. It has the Store identity, `0.205.0.0`, is unsigned and holds the
three license files. **The call from `release.yml` is proven at the next tag.**
