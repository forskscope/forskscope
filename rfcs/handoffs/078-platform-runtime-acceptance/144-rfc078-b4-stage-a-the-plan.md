# Handoff 144: B4 stage A, the plan (RFC-078, "Restarting B4 for v1")

**Added 2026-12-07.** **Scoped by:** the architect. **RFC:** 078. Read its amendment
"Restarting B4 for v1" (R1–R4) first; this handoff is its stage A.
**Runs in parallel with `0.206.0`** (owner-accepted 2026-12-07). It's desk work, with no
product change.

## Why

v1.0.0 needs Gate D (owner, 2026-12-02), and B4 is the longest part of it.
`docs/src/maintainers/release-evidence/matrix-plan.md` was frozen on 2026-08-13 for
`0.167.x`. Since then the app has gained:
- one program with `compare` and `mcp`;
- portable and private modes;
- screen-reader and forced-color support;
- three channels.

**Stage A writes the plan that stage B builds harnesses for.** It's the cheapest stage at
which to get the scope right.

## Required work

### 1. The inventory of claims (R1)

**Read every page of `docs/src/users/` and `docs/src/intermediate/`,** and list each
**platform-dependent claim.** A claim is platform-dependent if it could be true on one
platform and false on another. For example:
- a key;
- a path;
- a permission;
- a dialog;
- what a screen reader hears;
- an install step;
- a file-system behavior.

**For each claim, one row:**
- the page and line;
- the claim, quoted (short);
- the platforms it names, or "all" if it names none;
- **the case that covers it:** P01–P15, or "none yet";
- **for "none yet", your proposal:**
  - a step in an existing case; or
  - a new case; or
  - **narrowing the guide** (quote the replacement sentence).

  I decide each.

**Claims that are platform-independent** (pure logic, covered by unit tests) **are listed
separately and briefly,** with the test that covers each. That shows they were read, not
skipped.

**Known now, so they must appear:**
- **F257:** Explorer row names (P15). **Plan it as fixed:** handoff 141 is in `0.206.0`.
- **F256:** automatic results announced (P15). Plan it as fixed if the owner accepts
  RFC-080's amendment.
- **F251:** `Tab` stays inside dialogs on Windows (P15, already in R3).
- **Linux passive notices aren't spoken** (`known-limitations.md`). This is a **stated
  limitation,** not a claim to prove. Say how a limitation is recorded in the plan.

### 2. The refreshed `matrix-plan.md`

**Rewrite it against R2–R4:**
- **The rows,** including `linux-flatpak` (new) and `windows-11` (CI only).
- **The case-to-row mapping,** with P13–P15 added.
- **P01 on every shipped artifact:** `tar.gz`, the AUR source build, the Flatpak, the zip,
  the **MSIX** (now built on every tag by `store-package.yml`, `store-msix-<tag>`) and the
  DMG.
- **Each case's steps,** concrete enough that stage B can write a harness from them:
  - inputs (the demo or fixture folder, never real files);
  - the action;
  - **the observable:** the file, the exit code, the AT-SPI or UIA property, or the screenshot
    region;
  - **the expected value.**

**Section 3, "Known facts":**
- **Keep each fact and mark it** current, superseded (by what) or resolved (by what).
- **Don't delete history.**
- **F70** (no Explorer rows on Windows CI in August): mark it **"re-measured in stage B"**,
  per R2.

**The status line** says "Unfrozen for stage A (RFC-078 amendment, 2026-12-02)". It freezes
again only when the owner and I agree the plan (R4).

### 3. What stage B needs, listed, not built

**For each harness** (`packaging/evidence/*`, `m5-evidence-*.yml`):
- what is hard-wired to `0.167.1` or its interface (file and line);
- what changes so it takes the tag as an input.

**This is a list.** Stage B makes the changes.

## Non-change scope

- **No harness, workflow or product code changes.** No CI runs.
- **The guide isn't edited in this stage.** Narrowing proposals stay proposals until I
  decide.
- **`matrix-plan.md` is the only tracked file changed.** The inventory may be a section of it
  or a sibling file in `release-evidence/`: your choice, with your reason.

## Checks

- **`mdbook build` and `pages-link-check`,** if the inventory lands under `docs/src/`.
- **Every page of the two folders is named in the reply** as read, with its claim count
  (zero is fine).

## Reply

`.git-exclude/review-request/233-b4-stage-a.md`.
**Commit on local `main`; I check it and push it.** The plan's agreement is then the owner's
and mine (R4).

## Round 2 (2026-12-07, after reply 233 and review 297)

**Kept:** the six rows, most of the case table, §3's known facts, and the stage B list.

1. **The inventory is a standing document.** State its rule: a guide change that adds,
   removes or changes a platform-dependent claim updates it in the same commit.
2. **The Flatpak's claims are held, not missing** (`670fbdc7`).
   - Inventory them from `670fbdc7^`, in their own section.
   - P13 and P09 on `linux-flatpak` become Required.
   - P14 follows the held text.
3. **The MSIX is not a guide gap.** Users install from the Store.
4. **Replace the "never announced, by design" row** with F256's accepted claim. Keep the
   cancelled-batch and nothing-to-read checks.
5. **A claim that names a desktop** (GNOME, KDE) names its host, or proposes a narrowing to
   what was measured. Name the compositor of `linux-wayland`'s session.
6. **Guide edits:**
   - the non-x86_64 build-from-source sentence;
   - mark the Visual C++ row "fixed (F260)" (`f77849a1`);
   - mark the doubled-folder row "claim removed by F248".
7. **Record the stage C narrowing** of `installation.md`'s "Tested on Windows 11" to R2's
   wording.

**Reply:** `.git-exclude/review-request/233b-b4-stage-a.md`.

## Round 2 accepted (2026-12-07, review 298)

The architect's last decisions are in `8a46f885`:
- **P14 on `linux-flatpak` is Required.** The code has no Flatpak branch, and a folder beside
  the program can't exist in the sandbox.
- **The KDE System-theme half is covered by testing the mechanism.**
- **KDE's server-side title bar is a stated limitation.**
- **The guide's build-from-source sentence** is reworded for users.

**Stage A's plan now waits for the owner's agreement (R4).** It freezes again once the owner
and the architect agree it.

## Closed (2026-12-07)

**The owner agreed the plan** ("Yes. Agreed."), and it is frozen again. Stage B is handoff 146.
