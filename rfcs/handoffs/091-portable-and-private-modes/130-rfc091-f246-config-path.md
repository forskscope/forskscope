# Handoff 130 — F246: settings and the session back where they belong

**From:** architect. **Date:** 2026-12-01. **RFC:**
`rfcs/done/091-portable-and-private-modes.md` (where the data lives), with
RFC-076's versioned persistence. **A defect in released versions,**
`0.200.0` to `0.203.0`. Read F246's row and review 256 §3.

**The defect:** since `beaeb9d` (F237), `config_file_path` adds
`forskscope/` on top of `config_dir()`, which already ends in `forskscope`.
So settings and the session go to `<config dir>/forskscope/forskscope/`
(`forskscope-data/forskscope/` when portable) instead of the documented
`<config dir>/forskscope/`. **Every upgrade to `0.200.0` or later started
with default settings and no restored session.** The old files are still
there, unread.

## Do

### 1. The path, with a test that fails today

- **One function decides the folder**, for production and for tests alike.
  The test override names the same folder `config_dir()` would return
  (the `forskscope` folder itself), so **the production join is what the
  tests exercise.** Update the tests that build `…/forskscope/settings.json`
  by hand.
- **The test first:** an installed-style root gives `root/settings.json`,
  and a portable root gives `forskscope-data/settings.json`. **Show it
  failing on today's code.**

### 2. Bring the files back, once, at startup

**First, measure and report when each file is written:** on a user's
change only, at startup, or at exit. **The rule below depends on it.**

For `settings.json` and `session.json`, each on its own:
- **Only the misplaced file exists:** move it to the right place.
- **Only the right one exists:** nothing to do.
- **Both exist:** the misplaced one was written by `0.200.0`–`0.203.x`,
  which never read the other, so **it holds the user's more recent
  choices,** provided those versions write settings only on a change and the
  session only at exit. Then:
  - **the misplaced one wins** and is moved into place;
  - **the one it replaces is kept,** renamed `settings.json.before-0.204`
    (or `session.json.…`), **never deleted.**
  - **If the measurement shows settings are written without a user's
    change** (at startup, say), **stop and tell me** before choosing a rule.
    A file of defaults must not overwrite real choices.
- **Then remove the misplaced `forskscope/` folder, only if it's empty.**
  Never remove a folder with anything else in it.

**Also:**
- **Every file goes through RFC-076's versioned loader,** as now. A migrated
  file that fails to load takes the existing recovery path, never a
  silent default.
- **Moves use the existing atomic write and rename primitives.** A failure
  leaves both files as they were, and the app reads the one the rule
  picks, without writing.
- **Private mode** is unchanged: it writes nothing.
- **A read-only portable folder:** read by the rule, write nothing.
- **No new notice in the UI.** A successful move is invisible; a failure
  goes through the existing recovery messages only.

### 3. The guide

The guide already names the right folder. **Check `settings.md`,
`troubleshooting.md` and `installation.md`** say nothing untrue after the
fix, and change only what is. I'll write the CHANGELOG line at the cut.

## Show

- **The failing-then-passing path test**, for installed and portable.
- **The write-timing measurement** (§2), with how you measured it.
- **Unit tests for each case in §2:** only misplaced, only right, both
  (misplaced wins, old kept), the folder removed only when empty, a failed
  move, read-only portable, Private.
- **One live check in the isolated session** (`session.sh`, fixtures only):
  seed each case under the session's own config folder, launch, and show
  the seeded setting took effect (a theme or text size, read from the UI by
  AT-SPI, or the window) and where the files are afterwards.
- **Falsify:** put the double `forskscope` back, and the path test fails.
- **Test names diffed;** CI green, Windows GNU clippy included.

## Gates

The standard set. **The register is mine.** `git log origin/main..main`
before every push. **After any real-UI run,** list the home folder's config,
cache, data and state folders (names and times only).

Reply in `.git-exclude/review-request/218-config-path.md`.

## Round 2 (2026-12-01, review 257)

**The path, the rule and the wiring are approved.** Three fixes:
1. **Every replaced file is kept.** Today the second time both files exist
   (an older version re-wrote the misplaced one), the backup name is taken,
   so no copy is made and the correct file is overwritten. Use an unused
   name each time (`.before-0.204`, `.before-0.204-2`, …). Test: both exist
   twice in a row; all three contents survive.
2. **The copy fallback writes a temporary file, then renames it.**
   `fs::copy` over an existing file can leave it half-written. Reuse the
   repository's atomic write if it fits.
3. **`session.sh` seeds the correct path,** with its comment corrected.
   Show the diff. A plain launch then leaves no `forskscope/` folder.

Reply in `.git-exclude/review-request/218b-config-path.md`.

## Closed (2026-12-01, review 258)

**Complete.** F246 is done (`663b4f4`, `8f303a1`).
