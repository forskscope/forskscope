# Handoff 160: F279, a restore manifest is never replaced

**RFC:** 023. Read its *Amendment, 2026-12-29* (at the end) first. The owner accepted it on
2026-12-29.
**Added 2026-12-29.** **Scoped by:** the architect. **Finding:** F279.
**Release:** `0.207.0`.

**First, resync** local `main` to `origin/main` (back up, reset, then cherry-pick back anything
you hold).

**The idea in one line:** two copies in the same second each keep their own manifest.

## Part 1: the ID

- In `crates/forskscope-edit/src/dir/batch.rs`, `OperationId::new` becomes
  `op-<unix_secs>-<pid>-<seq>`. `seq` comes from one process-wide atomic counter, starting
  at 1.
- Update the doc comment on `OperationId` and on `new` to say what makes it unique.

## Part 2: the write

- `write_to_dir` opens its file with `create_new`, never `fs::write`.
- **On `AlreadyExists`:** take a fresh `OperationId`, set it on the manifest (the JSON's
  `operation_id` must match the file name), and try again. Stop after a small fixed number of
  tries, and return the error you already return for a failed write.
- Any other error: as today.
- `manifest_path` is set only after a successful write.

## Part 3: tests (`crates/forskscope-edit/src/tests/batch_tests.rs`)

- **Replace `operation_id_is_unique_across_two_calls`.** It doesn't check uniqueness: its own
  comment says the two IDs may be equal. The new test makes many IDs in a tight loop (all in
  the same second) and checks that they're all distinct.
- **Two `batch_copy` calls back to back** into the same manifest folder leave two files. Each
  file holds its own entries.
- **An existing file is never replaced:** put a file at the name the next write would use,
  then write. The old file's bytes are unchanged, the manifest lands under another name, and
  its `operation_id` matches that name. Build the collision directly; don't depend on timing.
- **Positive control, reported in the reply:** put back `fs::write` and the old format, and
  show which of these tests fail. Then restore.

## Part 4: the record

- **CHANGELOG,** under *Fixed*: two copies in the same second no longer lose the first one's
  restore manifest (F279).
- **The guide:** check `directory-compare.md`, `known-limitations.md` and `settings.md` for the
  ID format. Change it only where it's stated.
- **Don't touch** the `ROADMAP.md` status column.

## Evidence

- The gates, as usual. Name the new tests in the reply. Compare test names, not counts.
- **No new CI run** for this. Windows `p07`'s batch section is proven against `0.207.0` after
  the cut.

**Reply:** `.git-exclude/review-request/246-f279-manifest-never-replaced.md`.

**Accepted and pushed (review 421), 2026-12-29. Handoff 160 is complete.**
