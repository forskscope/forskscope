# Handoff 158 — RFC-076 amended, F248: the two settings migrations come out

**Added 2026-12-28.** **Scoped by:** the architect. **RFC:** 076. Its amendment of 2026-12-28
was accepted by the owner the same day. Read that amendment whole first, at the end of
`rfcs/done/076-versioned-runtime-persistence.md`. **Finding:** F248 (`ROADMAP.md`). **Release:**
`0.207.0`.

## When, and what you may run

- **Start now.** Nothing here depends on another handoff.
- **Commit on local `main`, and hold.** I check it and push it.
- **Tests and local runs only.** No push, no dispatch, no scratch branch.
- **A local GUI check,** if you need one, follows the standing rules:
  - an isolated XDG home and a private AT-SPI bus;
  - before and after listings of `~/.config`, `~/.cache`, `~/.local/share` and
    `~/.local/state`;
  - stop only processes you started.

  The owner's own settings are never read, moved or written.

## Required implementation, in this order

### 1. The precondition, proven first (a separate commit)

Write a runtime-path test through the loaders `App` uses (the RFC's *Runtime-path tests*, not
only the schema unit tests). Give it a settings file and a session file that today's code
can't read: valid JSON, with no `schema_name`, and not the legacy shape.

Each file must:
- reach the recovery dialog's outcome (`CorruptPreserved`);
- have bytes unchanged after a start and a quit;
- lead to no save, unless the user resets.

**This must pass on today's code.** If it doesn't, stop and report. F248's own rule is: fix
that before removing anything.

### 2. The v0 test, shown failing before the removal

A v0 settings file and a v0 session file, using the existing fixtures `settings-v0.json` and
`session-v0.json`, must:
- reach the dialog as `Corrupt` with the new reason `PersistenceError::Unversioned`;
- show the new text, in English and in Japanese;
- have bytes unchanged.

Show it failing on today's code, where the file converts. Commit it with item 3, not before,
so that no commit leaves the suite red.

### 3. The v0 import comes out

- **A new `PersistenceError::Unversioned`** for a top-level object with no `schema_name`. It
  is never `UnrecognizedLegacyShape`, and never a migration.
- **The dialog says why,** for this reason only:
  - two new keys, one for settings and one for session, worded exactly as the RFC's table,
    in both catalogs;
  - the title is unchanged;
  - every other `Corrupt` reason keeps today's sentence.
- **Removed:**
  - `settings/legacy.rs`;
  - `LegacyAppSettingsV0` and `LegacySessionStateV0`;
  - the v0 migration functions;
  - `PersistenceLoad::MigratedLegacy`;
  - the `Migrated(…)` runtime outcomes, and every UI path and i18n key that only they use
    (*…upgraded to the current format*, *…could not be upgraded*, the `migration-failed`
    bodies);
  - their tests.
- **Before deleting each key or type,** `git grep` it. If anything else uses it, keep it and
  say so in the reply.
- **The repository's backup machinery** (`.pre-v2.bak`) goes only if nothing but the
  migration uses it. `.reset.bak` stays. Files already on users' disks are never touched.

### 4. F246's relocation comes out (Q2 (a))

- **Removed:** `persist::schema::relocate`, its startup call, its outcome type, any notice
  or `.before-0.204` naming, and its tests.
- **A test proves the app no longer looks there:** with a file in the doubled folder
  (`<config>/forskscope/forskscope/settings.json`) and none at the right path, the app
  - starts as on a first run;
  - reads nothing from the doubled folder;
  - writes nothing there, and leaves its bytes unchanged.

### 5. The evidence harnesses (the RFC's *Consequences*)

- **The first check of P08 changes,** in `packaging/evidence/linux_harness.py` (`p08`,
  launch 1) and `macos_harness.py` (the filesystem-only v0 check). It now checks that a v0
  file reaches the `Unversioned` dialog with its bytes unchanged, and that no `.pre-v2.bak`
  appears. Its `--break` must still fail for its own reason.
- **Exit, Continue and Reset are unchanged.**
- **Write in each docstring** that P08 is valid only against `0.207.0` or later.
- **The Windows harness** has no v0 check: confirm it.
- No dispatch. Each harness change runs against `0.207.0` once it is tagged.

### 6. The documents

- **CHANGELOG `[Unreleased]`,** under `### Removed`, one line for each migration. Each line
  says who is affected and what to do:
  - a file from `0.165.0` or earlier: it is kept and isn't read. Run any version from
    `0.166.0` to `0.206.0` once to convert it;
  - settings from `0.200.0`–`0.203.0`, one folder too deep: move them up by hand.

  The wording is mine to review.
- **`troubleshooting.md`:**
  - *Settings reset after upgrading to 0.200.0–0.203.0* becomes manual steps: quit, then
    move `settings.json` and `session.json` up out of the second `forskscope` folder, for
    each platform's path, and for a portable folder;
  - a new entry for a file from `0.165.0` or earlier, as in the RFC's rule 6.
- **`claims-inventory.md`:** the relocation claim (line 114) comes out, and the two
  rewritten entries go in as claims.
- **`architecture.md` line 91, and every code comment** naming v0 migration or the
  relocation: corrected. A comment stating a removal condition goes with its code.
- **`git grep -n -i "v0\b\|legacy\|relocat\|before-0.204\|pre-v2"`** over `crates/`, `docs/`,
  `packaging/` and `CONTRIBUTING.md`. List every remaining hit in the reply, with why it
  stays. Dated release-evidence pages stay as written.

## Required checks

- **Every gate in `ci.yml`,** including:
  - `TZ=UTC cargo test --workspace`;
  - clippy for `--target x86_64-pc-windows-gnu`;
  - `cargo xtask i18n`;
  - the xtask's own fmt, clippy and tests.
- **Test names, not counts.** Diff `cargo test -- --list` before and after. List every
  removed test with the item it belonged to, and every new test with what it proves.
- **The precondition test's result on today's code** (item 1), and **the v0 test's failure**
  on today's code (item 2), as logs ending with their exit status.

## Non-change scope

- **Not the v2 schema,** future-version handling, portable or private modes, or the dialog's
  title and buttons.
- **Not any file already on a user's disk.** Nothing deletes or renames a `.pre-v2.bak`, a
  `.before-0.204` or a `.reset.bak`.
- **Not `rfcs/`** (mine), and **not `ROADMAP.md`'s statuses** (mine).
- **Not `matrix-plan.md`'s rows.** P08's definition is unchanged. Only its harness check
  moves, as the RFC records.

## Reply

`.git-exclude/review-request/244-f248-migrations-removed.md`, with evidence in
`244-evidence/`:
- for each item, its commit hunk, and the test or command that shows it;
- the `git grep` list from item 6;
- the test-name diff.
