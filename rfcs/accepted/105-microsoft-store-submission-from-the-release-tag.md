# RFC 105: Microsoft Store Submission from the Release Tag

**Status.** Accepted 2026-12-26 by the owner ("Yes to Q1 and Q4"). Implemented by handoff 157.
Moves to `done/` when the first tag proves it (§7).
**Amends, on acceptance.** RFC-079's amendment of 2026-12-07 ("build on every release; submit
by hand"). The build and validation it kept (§1, §3) stay unchanged. Its retirement of the
submission half is reversed, in the new shape below, not in RFC-079's original §2 and §4.
**Scheduling.** The first release after acceptance. **Not `0.206.0`:** that tag is cut today
with the manual upload, unchanged.
**Tracks.** Release pipeline; Windows distribution; credential handling. Revives F106.
**Touches.** `release.yml`, `store-package.yml`, new scripts under `packaging/windows/`, an
xtask check, `release.md`, the threat model (§6), `installation.md`'s Store section.

## Why now

The 2026-12-07 amendment retired the submission because the project had no Store API
credential that Partner Center would accept. The rehearsal of 2026-09-17 (run `35167492914`)
signed in, then got *"A valid account could not be found"*: Partner Center didn't know the
Entra application.

The omriss team has since solved exactly that, and released through it. Their letter of
2026-12-26 ("the letter" below, §4.1) is kept outside this repository. An individual developer account creates its own Entra tenant in Partner
Center, signs in as that tenant's administrator, and creates the Entra application there,
with the Manager role.

On 2026-12-26 the owner followed it. The owner:
- created the GitHub environment `microsoft-store` with the letter's five secrets;
- deleted the `store-publish` environment.

So the blocker is gone, except for the proof, which is the first tag (§7).

## Goals

1. A pushed release tag submits the MSIX it built to the Store and commits the submission.
   Nobody downloads, uploads or clicks.
2. **The owner's act stays one act: the tag.** No approval click, no reviewer on the
   environment. The owner already authorizes each release before the tag.
3. **Nothing is lost.** A draft someone is preparing in Partner Center is never deleted. A
   submission in review is never replaced by a rerun.
4. **The credential reaches only the jobs that need it, on release tags only**, and only
   programs whose bytes are checked receive it.
5. **"What's new" names the right version** in every listing language.
6. **The manual path stays** as the fallback, and is what the release summary prints
   whenever the submission didn't happen.

## Non-goals

- Listing text, screenshots, pricing or availability. They stay in Partner Center, by hand.
- A dry-run switch on `release.yml`. It has no `workflow_dispatch`, and gets none.
- Changing the GitHub Release's own gates. The GitHub Release still doesn't wait on anything
  Store-related (the reason in `release.yml`'s comment above `release:` stands).

## Design

### 1. The environment

`microsoft-store` gets:
- **no reviewers**;
- **a deployment rule that accepts tags only**, pattern `[0-9]*.[0-9]*.[0-9]*`, type `tag`.

With no rule, any branch with a workflow naming the environment can read the five secrets.
That's the state today, so the rule is set **at acceptance, before any job names the
environment**.

**The rule is proved by trying to break it** (the letter's §2.2):
- a throwaway branch named `0.0.0-env-probe` runs one `echo` job on `microsoft-store`, and
  one on a control environment that has the same pattern as a *branch* rule;
- the real environment must refuse before any step runs, and the control must accept;
- then the branch, the run, the deployment records and the control environment are deleted.

This is a new CI surface and leaves a public trace. It runs only with the owner's go-ahead
(§9 Q2).

**Set and proved, 2026-12-26.** The probe ran 2026-12-26 as run `51954786298`, from a parentless commit holding only the
probe workflow, so no other workflow ran. The `microsoft-store` job was refused before any
step: *Branch "0.0.0-env-probe" is not allowed to deploy to microsoft-store due to
environment protection rules.* The control job ran its step. Then the branch, the run, both
deployment records and the control environment were deleted. `microsoft-store` kept its
five secrets, and has no reviewer and no wait timer.

The repository variable **`STORE_PUBLISH`** is the kill switch: the Store jobs run only when
it is `true`. A job-level `if` can read `vars` but not `secrets`, so it has to be a variable.
The owner sets it after the probe passes.

### 2. Jobs in `release.yml`

```
preflight ─┬─ linux ──┐
           ├─ macos ──┼─ release (GitHub Release, unchanged)
           ├─ windows ┘        │
           ├─ store (MSIX build + validation, unchanged)
           └─ store-check ─────┴──────────────┐
                                              ▼
                                     store-submit
```

**`store-check`** runs `if: vars.STORE_PUBLISH == 'true'`, on environment `microsoft-store`,
needs `preflight`, and is read-only:
1. **All five secrets are present**, each refused by name if empty. Without this, an empty
   `--tenantId` swallows the next flag (the letter's §4.3).
2. **Sign-in:** `msstore reconfigure`; a non-zero exit fails the job.
3. **The app exists, and nothing is pending:** one `msstore apps get`. Fail unless the answer
   is an object with an `id` equal to `STORE_PRODUCT_ID`. Fail if `PendingApplicationSubmission`
   is set, read without regard to case. `msstore publish` doesn't fail on a pending draft: it
   **deletes** it.
4. It never prints the answer: it is seller data, in a public log.

**`store-submit`** runs:
- with `if: vars.STORE_PUBLISH == 'true' && github.event_name == 'push' && github.ref_type == 'tag'`;
- `needs: [preflight, store, store-check, release]`. A Store version never exists without its
  GitHub Release;
- on `windows-latest`, environment `microsoft-store`.

Its order is Microsoft's documented one, create → update → upload → commit (the letter's §4.5):
1. download the `store-msix-<tag>` artifact this run built. **Never rebuild it.**
2. `msstore publish <msix> -id <id> --noCommit`, with `TMP` and `TEMP` in an empty folder.
3. `submission get`, then check this draft is the pending one. Record its `Id` and
   `ApplicationPackages`.
4. Set `Listings.<lang>.BaseListing.ReleaseNotes` in every language (§4), and nothing else.
   Write it back with `submission update`.
5. `get` again. Fail unless every language reads the text, and `Id` and `ApplicationPackages`
   are unchanged.
6. Upload the CLI's own `Upload.zip` again, the same bytes, to `FileUploadUrl`, and require
   201.
7. Check the pending submission is still ours, then `submission publish` (the commit).
8. Read `Status` and `StatusDetails.Errors` with a time limit. Fail on any `…Failed`,
   `Canceled`, an error, or a status not known to the script. **Never** use
   `msstore submission poll`: it exits 0 on almost everything and has no timeout.

**Failure messages say which side of the commit they are on:**
- Before the commit, a rerun is safe: it replaces only our own draft.
- After the commit, the message says to look in Partner Center first. A blind rerun would
  delete a submission in review.

**The release summary** prints one of:
- the submission's result; or
- the current manual instructions, unchanged (`gh run download … -n store-msix-<tag>`), when
  `STORE_PUBLISH` isn't `true` or the submission failed before the commit.

### 3. What receives the secret

- **The `msstore` CLI is installed by a script, not by `microsoft/microsoft-store-apppublisher`.**
  That action installs the CLI at `latest`, even when the action itself is pinned.
  - The script fetches one fixed release over https only and compares its SHA-256 with a hash
    tracked in the repository.
  - On a mismatch it deletes the download and unpacks nothing.
  - The hash is checked three ways before it is recorded: computed by us, GitHub's asset
    digest, and the release's own `.sha256.txt`.
- **Every action in `store-check` and `store-submit` is pinned to a commit SHA**, with its
  version in a comment.
  - `actions/checkout` uses `persist-credentials: false`.
  - Pinning the rest of the repository's workflows is a separate finding, not this RFC.
- **Secrets reach commands as environment variables, quoted,** never as `${{ }}` text inside a
  script.
- **`FileUploadUrl` is a credential** (a SAS that can write to the submission):
  - it is masked with `::add-mask::` as soon as it is read;
  - it is kept in a file, not an argument;
  - the CLI's stdout from `get` and `update` is never printed.
- **On Windows runners:**
  - Python's stdout is set to `newline="\n"`. A trailing `\r` would stop `::add-mask::` from
    matching the SAS, which is what the omriss team caught.
  - Anything URL-shaped is passed as a file, because MSYS rewrites path-like arguments.

### 4. "What's new"

A new submission copies the last one, listing included, so "What's new" would show the
previous version's text.

The text comes from a tracked template per listing language,
`packaging/windows/store-listing/<lang>/release-notes.txt`, with `{version}` and `{url}`
filled from the tag. For example: *ForskScope 0.207.0. Release notes: <the release's URL>.*

A listing language with no template fails `store-submit` at step 4, before the commit. Only
the draft says which languages the Store has, and `store-check` makes only its two read
calls. The templates' own shape is checked by the script tests in CI. The JSON is written as
pure ASCII, with Japanese text `\u`-escaped.

### 5. The client secret's expiry

RFC-079 §2's requirement stands: an Entra client secret expires (24 months at most), and a
release must not be the first place that shows it.
- The owner gives the **date only**. It is recorded in
  `packaging/windows/store-credential-expiry.txt`: **2028-12-26** (owner, 2026-12-26: two
  years from the key's creation).
- **`cargo xtask store-key-expiry`, in `ci.yml`, fails from 30 days before that date** (UTC),
  and names what to do. The owner adds a new key in Partner Center, sets the secret, and
  updates the date.
- `store-check` prints a warning from 60 days before.

### 6. Tests

**`cargo xtask release-workflow`, in `ci.yml`,** parses `release.yml` and fails if:
- a Store job can run on anything but a tag push, or without `STORE_PUBLISH`;
- `store-submit` stops needing any of `preflight`, `store`, `store-check` or `release`;
- `microsoft-store` is named by any other job, in any workflow;
- an action in a Store job is not pinned to a 40-character SHA;
- a secret appears inside a `run:` script;
- `store-check` runs anything but the presence check, `reconfigure` and `apps get`;
- an approval job returns, `release.yml` gets a `workflow_dispatch`, or an `always()`
  appears;
- a Store job that calls a script has no checkout of the tag (the letter's lesson 8: a
  job the dry run never runs can't show what it's missing).

Every rule is falsified by a mutation: a copy of the file breaks that rule, the check goes
red, and it names the rule.

**The scripts are tested against a fake `msstore` and a fake upload,** covering every answer
the scripts can meet:
- present and absent apps;
- a pending draft;
- CRLF output;
- a banner line before the JSON;
- an unknown status;
- a 4xx/5xx upload;
- a draft replaced between steps.

The tests run in `ci.yml` on Linux. **On `windows-latest` they run inside `store-package.yml`,
on every tag and every dispatch.** That job reads no secret, and it also installs the pinned
CLI through the real script.

**The scripts start from the omriss project's** (Apache-2.0, the same license as ForskScope;
the letter's §4.6). Each file's header names that source and keeps any notice it carries
(§9 Q5). They are adapted, not vendored blind.

### 7. Proof, and what the guide says

- **The probe (§1)** proves the tag-only rule before any job names the environment.
- **The first tag after implementation is the proof** of sign-in, the pending check, the
  submission, "What's new" and the commit.
  - Until then, the manual path is the fallback, so a failure there costs one manual upload,
    as today.
  - The owner confirms the submission in Partner Center, and that "What's new" reads the new
    version.
- **The guide changes only after that proof.** `installation.md`'s Store section and
  `release.md` step 6 move from "uploaded by hand, behind the GitHub release" to the new
  path. Until then they stay true as they are.

### 8. Operating rules, written into `release.md` before the first automated submission

- **F106 (a).** Once the API creates a submission, change it only through the API. Editing it
  in Partner Center strands it: the API can no longer commit it, and it must be deleted and
  recreated. If the owner wants to edit the listing, they do it between releases, on a
  submission they create in the browser, and commit or delete it before the next tag.
  `store-check` refuses while that draft is pending.
- **F106 (b).** If Partner Center shows *Review price per market* (Pricing Version 2), the API
  can't change pricing. Nothing here changes pricing, so this is recorded and not acted on.
  The owner checks once.
- **Watching runs:** poll every minute or two. Never run several `gh run watch` sessions at
  once: they use up the account's API limit (the omriss team's release-day 403s).

### 9. Questions for the owner

**Answered by the owner, 2026-12-26.** Q1: **yes**. Q3: **2028-12-26**. Q4: **yes**, revoked.
Q5: left to the architect. Naming the omriss project as the source is ordinary credit for
Apache-2.0 code, and that project is public. So the headers name it, and give no personal
name and no URL. Q2: **yes** (the same day). The rule was set, and the probe proved it (§1).

- **Q1.** Accept this RFC, for the first release after `0.206.0`?
- **Q2.** May the architect set `microsoft-store`'s tag-only deployment rule now, and then run
  the probe of §1 on a throwaway branch? The probe leaves a run in the public Actions history.
- **Q3.** The client secret's expiry date (the date only, never the value).
- **Q4.** The old `store-publish` Entra application's client secret: has it been revoked? The
  threat model's §6 records that status, and it is still blank.
- **Q5.** May the adapted scripts' headers name their source project publicly, or should they
  credit it in words that don't?

## Acceptance

- The probe's refusal and the control's acceptance are recorded with run IDs, and the probe's
  leftovers are deleted.
- `release-workflow` and `store-key-expiry` run in `ci.yml`, each with every rule falsified.
- The script tests pass on Linux in `ci.yml` and on `windows-latest` in a `store-package.yml`
  dispatch.
- The first tag's run is green through `store-submit`, and the owner confirms the submission
  and its "What's new" in Partner Center.
- Then `installation.md` and `release.md` step 6 describe the new path, and RFC-105 and
  RFC-079 move to `done/`.
- **The threat model's §6 changes with the code, not after the proof.** Once the jobs are on
  `main`, CI holds a path to the credential, and the threat model must say so from that commit.
