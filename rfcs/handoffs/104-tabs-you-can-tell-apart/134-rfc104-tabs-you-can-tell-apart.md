# Handoff 134 — RFC-104: tabs you can tell apart

**From:** architect. **Date:** 2026-12-02. **Release:** `0.205.0`.
**RFC:** `rfcs/accepted/104-tabs-you-can-tell-apart.md`, accepted by the
owner on 2026-12-02. **Read it whole first:** the design and the case
table are there. This handoff gives the order and the evidence.
**GitHub issue:** #76.

## 0. Measure first (§4)

**Can the same comparison be open twice today, and by which ways?**
- **Two files:** the Explorer, the command line, a session restore, and
  re-opening from an error tab.
- **Two folders:** the same ways.
- `main.rs:213` says the app isn't single-instance, so a second launch is
  a second window, not a second tab. Confirm it, and leave it out of §4.

Report each way: duplicate possible or not, with the test or the code
path that shows it. **Then build §4 on what you found.**

## 1. The order, one commit each

1. **The labelling rule (§2)** as a pure function in
   `forskscope-ui-logic`, with the RFC's path cases as unit tests built in
   the test. Nothing wired yet.
2. **Wire it (§2, §3):**
   - the tab's visible label and accessible name, for file and directory
     tabs;
   - the window title, through the same function (RFC-089 §2 keeps one
     title function for both);
   - the context's style and its "never cut off" layout.
3. **The tooltip and description (§1),** with any new strings in both
   languages, shown in the reply.
4. **The same comparison selects the open tab (§4),** for each way §0
   found.
   - **A restored session that holds a duplicate,** written by an earlier
     version, opens it once.
   - **A tab with unsaved changes is selected, never replaced.**
5. **The guide (§5).**

## 2. Notes

- **Nothing new is stored.** The label is computed from the open tabs'
  paths, and the session file doesn't change. If you find you need to
  store something, stop and tell me.
- **F235 holds everywhere a path or folder name is shown:**
  `escape_to_plain_marker` in attributes and accessible text, `BidiText`
  in the page. Test a bidi control character in a context folder and in
  the tooltip.
- **The context's colour passes `cargo xtask contrast`** in both themes.
  Extend the gate if it doesn't reach the new element.
- **`cargo xtask layout-check`** covers a tab with a context at the
  narrowest window and the largest text size. The context must be fully
  visible and the toolbar mustn't move. Extend the probe plan if needed.
- **The merge-tool tab keeps its "(merge)" suffix,** and is a different
  comparison from a plain one of the same two files.
- **Paths are compared after resolving symbolic links,** falling back to
  the paths as given if that fails. The test uses a link inside a temp
  folder, never the home folder (F237).

## Show

- **§0's report.**
- **The case table from RFC-104 §Checks:** each case, and the test that
  covers it.
- **Falsify two things:**
  - make the rule ignore the right paths, and the "same left, different
    right" case fails;
  - drop §4's check in one opening path, and its test fails.
- **One live check, real UI, Linux,** under the GUI rules (`session.sh`,
  the private bus, fixtures only):
  - two fixture pairs with the same file name in different folders;
  - by AT-SPI: each tab's name carries its context, and its description
    carries both paths;
  - the window title matches the selected tab's label;
  - **then open one pair again:** the tab count is unchanged and the
    existing tab is selected.
- **`cargo xtask layout-check` and `contrast`** green; CI green, Windows
  GNU clippy included.
- **Test names diffed.**
- **After the real-UI run,** list the home folder's config, cache, data and
  state folders (names and times only).

## Gates

The standard set, `xtask`'s own `fmt --check` included. **The register is
mine.** `git log origin/main..main` before every push. **Unready work stays
on a local branch.**

Reply in `.git-exclude/review-request/222-tabs-you-can-tell-apart.md`.

## Round 2 (2026-12-04, review 273)

**Read review 273 first.** The product work is approved in substance.
Four things before the push:

1. **The live check's re-open step, again, with no keys.**
   - Select the two files as AT-SPI table rows and activate *Compare
     selected*; or restore a session holding the pair twice.
   - Say which `DISPLAY` the earlier `xdotool type` used.
   - The driver aborts unless `SESSION_DIR` is set and inside
     `.git-exclude/`.
2. **`layout-check` asserts §3.**
   - **For every tab with a context:** if the context is cut, the name is
     already at its floor. Falsified by swapping the two `flex-shrink`
     values.
   - **The context shows in full** with only the two colliding tabs open,
     at the narrowest window (100 % text).
3. **Split `04f91dec` into the handoff's five commits,** tests with their
   code, `cargo test` green at each.
4. **The window title:** say the live check proves the wiring. The unit
   test covers the composition only.

**No spelling changes.** Then reply. I approve the push after reading it.

Reply in `.git-exclude/review-request/222b-tabs-you-can-tell-apart.md`.

## Round 3 (2026-12-04, review 274)

**Approved.** Push the five commits (`20463ffb`…`9155183b`) to `main`
after `git log origin/main..main` shows only them. Then show CI green,
Windows GNU clippy included.
- **Optional, in this push only:** the one-line bound behind 300:1 in the
  CSS comment (review 274 §1).
- **Reply files take a round suffix from now on.**

Reply in `.git-exclude/review-request/222c-tabs-you-can-tell-apart.md`.

## Closed (2026-12-04, review 275)

**RFC-104 is implemented on `main`** (`1efdb953`…`8e8ff95a`; reviews
273–275; CI `47315408206`). It moves to `done/` when `0.205.0` ships.
