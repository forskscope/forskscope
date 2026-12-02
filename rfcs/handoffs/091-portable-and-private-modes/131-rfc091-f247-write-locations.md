# Handoff 131 — F247: every place ForskScope writes, tested against the guide

**From:** architect. **Date:** 2026-12-02. **Release:** `0.205.0`.
**RFC:** `rfcs/done/091-portable-and-private-modes.md` (where the data lives;
the promise that portable and private modes keep it). **Register:** F247.
Scope accepted by the owner, 2026-12-02.

**Why:** F246 shipped because the production branch of a path function
couldn't run in tests. F237's guard makes it panic under `cfg(test)`, so the
folder it built was never compared with the one the guide documents. Handoff
130 fixed that for `settings.json` and `session.json`. **Every other place
the app writes still builds its path in code no test reaches.** This handoff
closes that, so there's no second F246.

## 1. The inventory first

**List every place ForskScope itself writes,** on Linux and Windows, in
each mode. Find them in the code, not from this list. Known so far:

| What | Code | What the guide says |
|---|---|---|
| Batch-copy restore manifests | `startup_mode::manifest_dir` | `$XDG_DATA_HOME/forskscope/manifests/` (`directory-compare.md`, `features.md`, `known-limitations.md`); inside the data folder when portable (`installation.md`). **Windows isn't stated.** |
| The web view's storage | `startup_resolve::configure_webview_data_dir` | "the web view's own storage", inside the data folder when portable |
| Linux XDG redirect | `startup_resolve::redirect_xdg_dirs` | covered by "nothing of ForskScope's own goes to the usual platform locations" |
| Private run's temporary folder | `startup_resolve` (`forskscope-private-<pid>`) | "a temporary folder removed when ForskScope exits" |
| Backups beside settings and the session | `repository.rs` (`.reset.bak`), the v0 import (`.pre-v2.bak`), `relocate.rs` (`.before-0.204…`) | `settings.md`, `troubleshooting.md` |

**Out of scope:** the user's own files and what's written next to them on
purpose (a save, a batch copy's `.bak`). Those go where the user chose.

**Report the table complete,** with anything you add and anything the guide
gets wrong or doesn't say.

## 2. One test per location, through the production join

- **Same shape as handoff 130:** the test override supplies only the root a
  platform call would return. **The join the product uses is the join the
  test checks.** No test builds the expected path from the code's own
  helpers; it writes the guide's path out literally.
- **Each location, in each mode:**
  - installed;
  - portable by the marker folder;
  - `--data-dir`;
  - a read-only portable folder: **nothing written,** and nothing falls
    back to the home folder;
  - `--private`: nothing persistent, and the temporary folder removed at
    exit.
- **Platform differences stay honest.** Where Linux and Windows differ (for
  example the manifests' `data_dir()` on Windows), test both with
  `cfg(target_os)`. Windows GNU clippy runs in CI, and so do these tests.
- **Falsify one:** change the manifests' join, and its test fails.

## 3. If a test finds a defect

**Stop and report it** with the test that shows it, before fixing. The
register and the fix's scope are mine. **No behaviour change** in this
handoff otherwise.

## 4. The guide

**Correct only what's wrong or missing** (the manifests' Windows location,
for one). Every location in §1 should be findable from
`settings.md` → *Where your settings and session are stored* or
`installation.md` → *Running portably*. Show the diff.

## Show

- §1's table, complete.
- Test names diffed (`cargo test -- --list`), and each new test against its
  table row.
- The falsification.
- The guide diff.
- CI green, Windows GNU clippy included.

**No real-UI run is needed.** Unit tests reach all of this. If you find you
need one, say why first.

## Gates

The standard set, `xtask`'s own `fmt --check` included. **The register is
mine.** `git log origin/main..main` before every push. Tests never touch the
real home folder (F237).

Reply in `.git-exclude/review-request/219-write-locations.md`.

## Round 2 (2026-12-02, review 260)

**Approved, with one fix.** `manifest_dir()` now resolves the platform
data folder in every mode, because `real_data_dir()` is passed eagerly.
Make the root lazy, so only the Installed arm resolves it. Test: Private
and Portable with a root closure that panics. Also:
- correct the `%APPDATA%\Roaming` comments;
- fix the backwards falsification note;
- mark the companion test `#[ignore]`;
- add one sentence in `settings.md` naming the manifests' folder.

Reply in `.git-exclude/review-request/219b-write-locations.md`.

## Closed (2026-12-02, review 262)

**Complete.** F247 is done (`b854395`, `d966d54`; reviews 260 and 262).
