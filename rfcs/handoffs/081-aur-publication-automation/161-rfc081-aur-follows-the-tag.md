# Handoff 161: the AUR publish follows the release tag

**RFC:** 081. Read its *Amendment, 2026-12-30* (at the end) first. The owner requested it on
2026-12-30. **Added 2026-12-30.** **Scoped by:** the architect. **Finding:** F277 (the key's
home). **Release:** `0.208.0`, whose tag is the first real run.

**First, resync** local `main` to `origin/main` (back up, reset, then cherry-pick back anything
you hold).

## Part 1: `aur-publish.yml` can be called

- Add `workflow_call` with the same two inputs: `tag` (string, required) and `dry_run`
  (boolean). Keep `workflow_dispatch` as it is, with `dry_run` defaulting to `true`.
- **Read `inputs.*` everywhere,** never `github.event.inputs.*`, which is empty in a called
  workflow. `dry_run` is a boolean under both triggers, so compare it as one. Today's
  `== 'false'` is a string comparison.
- **Concurrency:** keep one publish per tag. Check in GitHub's documentation where
  `concurrency` takes effect in a called workflow, cite the page in the reply, and put it there.
- **The key:** read `AUR_SSH_PRIVATE_KEY` through the step's `env:` and write it from the
  variable. No `${{ secrets.… }}` inside `run:`.
- **After the push,** clone the AUR repository fresh (`--depth 1`). Its `.SRCINFO` must show
  `pkgver = <tag>` and the `sha256sums` the job computed. If not, fail with what each says.
- Update the header comment: the dispatch is now for rehearsals and retries, and cite the
  amendment.

## Part 2: `release.yml` calls it

- A job named **"Publish to the AUR"**: `needs: release`, the same tag-push condition the
  Store jobs use, `uses: ./.github/workflows/aur-publish.yml`, with
  `tag: ${{ github.ref_name }}` and `dry_run: false`. Give it `permissions: contents: read`.
  **No `secrets: inherit`:** the publish job's `environment: aur-publish` supplies the key.
- **"Say what is left to do"** no longer tells anyone to dispatch the AUR. It says this run's
  AUR job publishes it, and how to retry if that job failed.

## Part 3: the gate

`cargo xtask release-workflow` checks:
- the AUR job: it needs `release`, has the tag-only condition, calls the local workflow and
  passes `dry_run: false`;
- `aur-publish.yml`'s publish job keeps `environment: aur-publish`, and nothing uses
  `secrets: inherit`.

Each rule gets a test that changes the YAML and shows the check fails.

## Part 4: the documentation

- `release.md` step 5: the AUR publish is automatic. A dispatch is for a dry-run rehearsal or a
  retry. Keep F223 and the clone check, and remove "by hand".
- Search for any other "dispatch the AUR" instruction (`grep -rn "aur-publish" docs
  packaging .github`), and fix each one.
- **The threat model's AUR row and §8:** the key lives in the environment, reachable only
  from a release tag or `main`.

## Evidence

- The gates, including `release-workflow`'s new tests. Name them in the reply.
- **`actionlint`** must pass on both files (CI runs it).
- **One dry-run dispatch** of `aur-publish.yml` from `main` for `tag=0.207.0`, after I push:
  the validate job runs, the publish job is skipped, and the clone check doesn't run on a dry
  run. This needs no new CI surface; the dispatch exists already.
- The called path is proven by `0.208.0`'s tag. Write down here what that run must show.

## The owner's part, before `0.208.0` (F277)

Move `AUR_SSH_PRIVATE_KEY` into the `aur-publish` environment. Set its rule to allow release
tags (`*.*.*`) and `main`. Delete the repository-level `AUR_SSH_PRIVATE_KEY` and
`AUR_EMAIL`. I'll ask for this when Parts 1–4 are pushed.

**Reply:** `.git-exclude/review-request/247-aur-follows-the-tag.md`.

## Round 2 (2026-12-30, after reply 247 and review 427)

**Accepted and pushed.** Then:
1. **Concurrency:** cite GitHub's documentation on whether a called workflow's top-level
   `concurrency` is honored. If it isn't, move the group onto the `publish` job.
2. **Dry-run dispatch:** `aur-publish.yml` from `main`, `tag=0.207.0`, `dry_run=true`.
   `validate` succeeds, and `publish` is skipped, its fresh-clone step with it. Read the job
   list, not just the run's conclusion.

**Reply:** `.git-exclude/review-request/247b-aur-follows-the-tag-round-2.md`.

**Round 2 accepted and pushed (review 429).** The concurrency group is now on the `publish` job.
Next, the dry-run dispatch: `aur-publish.yml` from `main`, `tag=0.207.0`, `dry_run=true`.
**Reply:** `.git-exclude/review-request/247c-dry-run.md`. Then `0.208.0`'s tag proves the
called path.

**Dry run accepted (review 430):** run `52653157287`. Validate succeeded and publish was skipped.
The AUR already had `0.207.0`, so the skip had two causes. **The dev team's part is done.**
Handoff 161 closes when `0.208.0`'s release run shows "Publish to the AUR" pushing, with the
fresh-clone line for `0.208.0`. First, the owner moves the key (F277).
