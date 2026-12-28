# Handoff 157 — RFC-105: Microsoft Store submission from the release tag

**Added 2026-12-26.** **Scoped by:** the architect. **RFC:** 105, accepted 2026-12-26. Read it
whole first.

**Source material:**
- **The omriss team's letter:**
  `.git-exclude/upstream/omriss/receive/omriss-to-app-teams-release-pipeline-2026-12-24.md`.
  Read §2–§6.
- **Their scripts and workflow** at commit `0549785`. The letter's §4.6 has the links.

## When, and what you may run

- **Start after handoff 156,** the `0.206.0` cut. Nothing here goes into `0.206.0`.
- **Commit on local `main`, and hold.** I check it and push it.
- **The `microsoft-store` environment's tag-only rule is set and proved** (2026-12-26, run
  `51954786298`; RFC §1). Even so, no CI run of yours may name `microsoft-store`. That means
  no push, no dispatch and no scratch branch.
- **You never read, print or set a secret.** The tests use fakes only.

## Required implementation

### 1. The scripts, in `packaging/windows/store/`

Start from omriss's `install-msstore.sh`, `msstore-cli.pin`, `store-check.sh`,
`store-release-notes.sh` and `test-store-release-notes.sh`. **Adapt them, don't vendor them
blind.**

**Each file's header** says it is adapted from the omriss project's `scripts/<name>`
(Apache-2.0), at commit `0549785`.
- Name no person, and give no URL.
- If a source file carries a notice of its own, quote it in the reply before you copy it. I
  decide how it is kept.

**`install-msstore.sh` and the pin:**
- One fixed CLI release, over https only, and its SHA-256 compared with the hash in the pin.
- On a mismatch it deletes the download and unpacks nothing.
- **Use `v0.4.5` unless a newer release is verified the same way.**
- Before recording the hash, check it three ways and put all three in the reply:
  - computed by you;
  - GitHub's `digest` for the asset;
  - the release's own `.sha256.txt`, which is UTF-16.

**`store-check.sh`:** RFC §2's four steps, plus two more:
- the expiry warning from 60 days before (RFC §5);
- the release-notes templates exist, and each holds both `{version}` and `{url}`.

**`store-submit.sh`** (omriss's `store-release-notes.sh`, renamed): RFC §2's steps 2–8. Every
safeguard in the letter's §4.5 and RFC §3 is kept:
- the mask on `FileUploadUrl`, and the SAS kept in a file;
- Python's stdout set to `newline="\n"`;
- URL-shaped text passed as files, not arguments;
- no CLI stdout printed;
- the status read with a time limit, and never `msstore submission poll`.

**`store-submit.sh` adds one check the letter doesn't have** (RFC Goal 3). It checks for a
pending submission at its own start, because time passes between `store-check` and
`store-submit`:
- **on run attempt 1,** it refuses any pending submission;
- **on attempt 2 or later,** it replaces only a pending submission whose status is
  `PendingCommit`. That is an uncommitted draft from this run's failed attempt. Any other
  status is refused, with the message to look in Partner Center first.

**Messages say which side of the commit the failure is on** (RFC §2).

**The tests** (`test-store-scripts.sh`) use a fake `msstore` and a fake upload. They cover every
case in RFC §6:
- the app present, and absent;
- a pending draft, and a committed pending submission;
- CRLF output;
- a banner line before the JSON;
- an unknown status;
- a 4xx and a 5xx upload;
- a draft replaced between steps;
- a listing language with no template;
- run attempt 1 against attempt 2.

### 2. `release.yml`

**`store-check` and `store-submit`, exactly as RFC §2 says:**
- `windows-latest`;
- environment `microsoft-store`;
- `permissions: contents: read`;
- every action pinned to a 40-character SHA, with its version in a comment;
- `actions/checkout` of the tag with `persist-credentials: false`;
- secrets passed only through `env:`, and quoted.

**Both jobs' `if`:**
```yaml
if: ${{ vars.STORE_PUBLISH == 'true' && github.event_name == 'push' && github.ref_type == 'tag' }}
```
The workflow is tag-only already, but the structure test (§5) checks one form.

**`store-submit`'s `needs: [preflight, store, store-check, release]`.** It downloads
`store-msix-<tag>` from this run. It never rebuilds.

**Summaries:**
- **The `release` job's Store paragraph:**
  - with `STORE_PUBLISH` set to `true`, it says that `store-submit`'s summary reports the
    submission;
  - otherwise, today's manual text, unchanged.
- **`store-submit` writes its own summary:**
  - on success, the submission's result;
  - on a failure before the commit, a `failure()` step prints today's manual instructions;
  - on a failure after the commit, the step prints "look in Partner Center first".
- **No `always()` anywhere.**

### 3. "What's new" templates

`packaging/windows/store-listing/en-us/release-notes.txt`:
```
ForskScope {version}. Release notes: {url}
```
`packaging/windows/store-listing/ja-jp/release-notes.txt`:
```
ForskScope {version}。リリースノート: {url}
```
- `{url}` is `https://github.com/forskscope/forskscope/releases/tag/<tag>`.
- The JSON sent is pure ASCII, with the Japanese `\u`-escaped.
- Update `store-listing/README.md` to say what these two files are for.

### 4. The Windows rehearsal, in `store-package.yml`

Add a job, "Rehearse the Store scripts":
- `windows-latest`, with no secret and no environment;
- it checks out **`${{ github.sha }}`**, the workflow's own commit, not `inputs.tag`. A
  dispatch from `main` then rehearses `main`'s scripts against an old tag's package;
- it installs the pinned CLI through the real `install-msstore.sh`;
- it runs `test-store-scripts.sh`;
- it makes **one real `curl` call to an address that can't answer**. That call must fail at
  the connection, not on an option (the letter's §4.5).

It runs on every tag, through `release.yml`'s call, and on every dispatch. **It must not block
the build job:** the two jobs are independent.

### 5. Two xtask checks, both in `ci.yml`

**`cargo xtask release-workflow`** parses `.github/workflows/*.yml` and enforces every rule in
RFC §6.
- Each rule is falsified by a mutation in its tests. A copy of the file breaks that rule,
  the check goes red and names the rule.
- List every mutation in the reply, with the line that caught it.

**`cargo xtask store-key-expiry`** reads `packaging/windows/store-credential-expiry.txt`, which
holds one line, `2028-12-26`.
- It fails from 30 days before that date, in UTC, and names the fix: the owner adds a new
  key in Partner Center, sets the secret, and updates the date.
- It takes the date to compare as a function argument, so tests can inject one.
- Test it with `TZ=UTC` and with this machine's zone.

### 6. Documents, in the same commits as the code

- **`threat-model.md` §6:**
  - rewrite it for the new flow: the credential's path, the tag-only rule, `STORE_PUBLISH`,
    the pinned and hashed CLI, the SAS handling, and the expiry check;
  - keep the dated record of the old credential's deletion.
- **If you add the CLI to the "Dependency surface" table,** check what `audit-deps`'s
  table-wide version check makes of a row that isn't a crate. Report it.
- **`release.md`:** add RFC §8's operating rules, F106 (a), F106 (b) and how to watch runs, to
  the Store step, before the first automated submission exists.
  - **Leave step 6's manual instructions as they are.** They stay true until the first tag
    proves the new path, and I rewrite them then.
- **`testing.md`:** list the two new `ci.yml` steps.
- **Not `installation.md`, and no CHANGELOG entry.** Nothing changes for users until the
  proof.

## Required checks

- **Every gate in `ci.yml`**, the xtask's own fmt, clippy and tests, and a YAML parse of
  every workflow.
- **The script tests on Linux,** and once more with every fake's output converted to CRLF.
- **`git grep` must find none of these** in tracked files, outside RFC-105 and this handoff:
  - `microsoft-store-apppublisher`;
  - `submission poll`;
  - `secrets.` inside a `run:` block of the two new jobs;
  - a person's name, or a URL to the omriss repository.
- **No CI run.** After my push, I dispatch `store-package.yml` for `0.206.0` from `main`, which
  rehearses the scripts on Windows.

## Non-change scope

- **Not GitHub's settings.** The environment's rule is set and proved. `STORE_PUBLISH` is the
  owner's, set after my review.
- **Not RFC-105's text** (mine), and **not `ROADMAP.md`'s statuses** (mine).
- **Not `aur-publish.yml`** (F277 is separate).
- **Not `store-build.ps1` or `store-validate.ps1`.**
- **Not `release.md` step 6's manual text, and not `installation.md`.**

## Reply

`.git-exclude/review-request/243-store-submission.md`, with evidence in `243-evidence/`.
- **Every log ends with its command's exit status.**
- **First line:** whether the CLI hash agrees three ways.

## Round 2 (2026-12-27, review 402)

**Start after handoff 156's round 6** (the `0.206.0` cut commit). This handoff's commits are
pushed after the `0.206.0` tag, so `0.206.0`'s `release.yml` is unchanged, as RFC-105 says.

**Fix review 402's findings 1–9,** in a new commit on top of `4f0bae5f`. Don't amend it.
1. **Step 0 calls `submission get` with the product ID.** Then it requires the draft's `Id` to
   be the pending ID, and its `Status` to be `PendingCommit`. The fake refuses any command
   whose ID isn't `STORE_PRODUCT_ID`. Show the new test failing on `4f0bae5f` first.
2. **`bash <script>` in every `release.yml` call,** the scripts set to mode `100755`, and a
   `release-workflow` rule for it.
3. **The three missing RFC §6 rules:**
   - `microsoft-store` named in any other workflow file;
   - a checkout before the first script call;
   - no approval job.

   Each gets its mutation test, and the file-wide `always()` check gets its own.
4. **A "cargo test (xtask)" step in `ci.yml`** (F278).
5. **`store-check.sh app`** compares the answer's `id` with `STORE_PRODUCT_ID`.
6. **`PHASE=committing`** around the commit call, with its own wording and a test.
7. **The temporary folder:** a step makes it, and the script refuses one that is missing or not
   empty.
8. **`threat-model.md` §6 and `release.md`,** worded as review 402 gives.
9. **The nits:**
   - a template's trailing newline stripped;
   - the exact versions in the pin comments;
   - one step numbering;
   - `env:` for `github.ref_name` and `runner.temp` in `run:` blocks.

**Reply:** `.git-exclude/review-request/243b-store-submission-round-2.md`, with evidence in
`243b-evidence/`. For each finding, give the commit hunk and the test or command that shows it.

## Round 3 (2026-12-27, review 405)

**The Windows rehearsal failed.** `store-package.yml` ran for `0.206.0` from `main` at
`c9bb2efb` (run `52104304186`). The MSIX build, the real CLI download and its hash check, and
43 script cases passed. **20 `store-submit.sh` cases failed, with one cause:**
- Git Bash converts an MSYS path such as `/tmp/tmp.…` only when it is a command-line argument
  or an environment variable.
- A path written **inside a file**, or pasted **into Python source**, reaches native Windows
  Python unchanged. Windows has no `/tmp`.

On Linux the two forms are the same string, so the suite passed. **The owner does not set
`STORE_PUBLISH` until this round is accepted.**

**Start from `main`** (`c9bb2efb` or later). Commit on top. Don't amend.

1. **`store-submit.sh` never gives Python a path inside data.**
   - Lines 401–409 write `lang<TAB>/full/path` into `notes-manifest`, which `py_ notes` and
     `py_ compare` then open. The manifest carries only the language codes. Python finds
     `notes-<lang>.txt` beside the manifest it was given as an argument.
   - Then check every `py_` subcommand and every file the script writes for Python to read.
     Each path Python opens must come from its own arguments, not from a file's contents.
     List what you checked in the reply.
2. **The harness does the same.** Lines 362 and 366 put `$tmp/sb/update.json` inside
   `python -c` source. Pass it as an argument (`"$PY" - "$tmp/sb/update.json" <<'PY'` with
   `sys.argv[1]`). Check the rest of `test-store-scripts.sh` and the fakes for the same thing.
3. **The script tests run on Windows on every push.**
   - Add a job to `ci.yml`: `runs-on: windows-latest`, `permissions: contents: read`, no
     secret, no environment.
   - It runs `bash packaging/windows/store/test-store-scripts.sh`, plain and with `--crlf`.
   - This is what would have caught this on the first push, not on the rehearsal after the
     release. It must pass `cargo xtask release-workflow` unchanged. If a rule there blocks it,
     say which; don't loosen the rule.
4. **A Linux reproduction, if it is cheap.** If you find a small way to make Linux behave as
   Windows does here, add it to the harness and show it failing on `c9bb2efb`. For example, a
   `PYTHON` wrapper that can reach `$tmp` only through paths rewritten in its arguments. If
   it isn't cheap, say why in the reply. Item 3's Windows job is then the guard.
5. **Proof on Windows, before the reply.** You may make **one** scratch branch,
   `scratch/157-round-3`, holding your round-3 commits on top of `main`.
   - Dispatch `store-package.yml` on it:
     `gh workflow run store-package.yml --ref scratch/157-round-3 -f tag=0.206.0`.
   - Item 3's job needs a push to `main` or a pull request to run, so it can't run there.
     Run its two commands in the rehearsal's own job, which already does.
   - Give the run ID. Delete the branch once the run is done, and say so.
   - Nothing else may be dispatched, and nothing may name `microsoft-store`.

**Reply:** `.git-exclude/review-request/243c-store-submission-round-3.md`, with evidence in
`243c-evidence/`:
- for each item, the commit hunk and the test or run that shows it;
- the Windows run's job and step list, all green;
- the scratch branch's deletion.

**Round 3 accepted 2026-12-28 (review 406).** The architect's own commit makes the call-order
check name the published package again (it had been normalized to `MSIX`). What remains of
RFC-105 is the owner's `STORE_PUBLISH` and the first tag after it (§7), then the architect's
document follow-ups.
