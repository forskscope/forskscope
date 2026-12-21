# Handoff 149: F263, the filter row above the path bars, *Move together* first

**RFC:** 069 (§"Header/footer composition", restated by its 0.188.0 amendment: the filter
row, then the two path bars, then the trees).
**Added 2026-12-09.** **Raised by:** the owner, 2026-12-09. **Finding:** F263 (`ROADMAP.md`).
**Release:** `0.206.0` (the owner, 2026-12-09). **Start now,** before handoff 146's next
round: it ships in `0.206.0`, and B3 doesn't.

## Why

The owner found three problems in the Explorer:

1. **Opening *Filter* moves *Move together*.** The row is *Filter*, then *Move together*.
   Opening *Filter* inserts its input (`.filter-input { flex: 1 }`) between them, so *Move
   together* jumps to the far end of the row. F187 made the dot always render "so *Move
   together* never shifts", but that covers the dot, not the open bar.
2. **The filter row sits between the path bars and the tree.** RFC-069's stack puts it above
   the path bars: controls for the whole view first, then each pane's location, then the
   tree. The code has never followed it (`explorer.rs`, since `e76dc2d4`). As built, the row
   separates each path bar from the column it names.
3. **The guide calls the feature "Sync panes",** while the button says *Move together*, so
   the owner couldn't find it. It also places *Filter* "between the path bars and the tree".

## What to change

1. **The row goes first** in `explorer-browse`, before `explorer-path-bars`.
   - **The DOM order is the visual order.** No CSS `order` and no reversed flex, so Tab and a
     screen reader meet the controls in the order they're seen.
2. **In the row, *Move together* comes first, then *Filter*,** then *Filter*'s own controls
   directly after it. The reason found in handoff 074 still holds: nothing comes between
   *Filter* and what it discloses.
3. **Nothing else changes:**
   - both buttons' labels, names, tooltips, `aria-pressed` and `aria-expanded`;
   - *Filter*'s dot and *Move together*'s on state;
   - **whatever has focus when the Explorer opens.** Say what that is, before and after;
   - the narrow layout, where the path bars stack (`90-responsive.css`).
4. **Borders: check the cascade, don't assume it.** The row's `border-bottom` now sits above
   the path bars. Say which rule draws each line between the row and the path bars, and
   between the path bars and the tree. There must be no doubled or missing line.
5. **Comments that would turn false:** `filter.rs`'s note on the order, and the F187 comment
   in `10-view-explorer.css`. Make them say what's true now.

## Tests and evidence

**Cheapest level first.**
- **Unit (SSR):**
  - the row is rendered before `explorer-path-bars`;
  - in the row, *Move together* comes before *Filter*;
  - with the filter open, the input comes after *Filter*.

  **Show each assertion fails** when you put back the old order, then restore it.
- **Real UI, once** (an isolated session, AT-SPI only, no keystrokes): read both buttons'
  x positions in four states:
  - at rest;
  - with *Filter* open;
  - with a filter in effect and the bar closed;
  - with *Move together* on.

  The positions must not change. Each button has a fixed label and a fixed border width, so
  they shouldn't, but this is a measurement, not a claim.
- **The gates:** `cargo xtask css`, `i18n`, `keyboard-docs` and `ui-logic-docs`, and Windows
  GNU clippy.

## The guide

`docs/src/users/explorer.md`:
- the section heading **"Sync panes" becomes "Move together"**, the button's name. Keep
  "sync" once in the first sentence, so a search for it still lands there;
- **where the buttons are:** above the path bars, *Move together* first. Fix the *Filter* and
  *Move together* sentences that say otherwise;
- check `features.md`'s *Filter bar* line, and fix it only if it places the button.

## Pictures (after the code is reviewed, not before)

These show the row in its old place:
- the README's and the site's `docs/src/assets/screenshot-explorer.png`;
- the Linux listing's `packaging/linux/screenshots/explorer.png`.

**Retake them by handoff 120's rules:**
- privacy first: invented demo files, a sandboxed home, the isolated session;
- the same scenes;
- check each image in full, and zoomed on the path bars and title.

**Nothing is committed until the owner approves the images.** The metainfo's pinned URL moves
at the cut; that's mine. The Store's `02-explorer-view.png` (en and ja) belong to the owner's
listing. **The owner, 2026-12-09: not retaken.**

## Rules

- **Local runs follow handoff 146's "Local-run safety" rules (2026-12-12):** isolated
  environment, checked on the process itself; stop only your own PIDs; home listing before and
  after.
- **Commits:** the code and its tests in one, the guide in one. Check each with
  `git show --stat` against this list. The pictures come later, after approval.
- **Don't touch F263's status** in the register. It's mine.

**Reply:** `.git-exclude/review-request/238-f263-the-filter-row-above-the-path-bars.md`.

## Round 2 (2026-12-12, after reply 238 and review 311)

**Pushed:** the code and the guide (`26207210`, `b6077ad7`, cherry-picked onto `origin/main`;
the filter tests and `cargo xtask css --check` pass there). The borders, the focus on opening
and the four measured positions are right.

1. **The pictures are due now.** "Not retaken" was about the Store's two pictures only. The
   README's and site's `screenshot-explorer.png` and the Linux listing's `explorer.png` show
   the old row. Retake them by handoff 120's rules and the local-run safety rules. Send them
   in the reply, with what you checked in each, and commit nothing; the owner approves first.
2. **Two comments, in one small commit:**
   - **`10-view-explorer.css`, the F187 comment:** it now says the dot's reason "no longer
     applies". It still does. The dot keeps *Filter*'s width fixed, so *Filter*'s own
     controls don't shift when a filter turns on or off. Say that, with no history, and spell
     it "color".
   - **`explorer.rs`'s tests module:** cut the 12-line note about a test that doesn't exist
     to one line, naming the driver that measures the order.

**Reply:** `.git-exclude/review-request/238b-f263-pictures.md`.

## Round 3 (2026-12-13, after reply 238b and review 312)

**The pictures are right.** They show only the invented paths, the new row, and the same
scenes as before. They go to the owner now. **Commit them only after the owner approves,**
then tell me, and the metainfo URL moves at the cut.

**The comment is still wrong, and in the wrong file.** Round 2 named the F187 comment in
`10-view-explorer.css`; that one is unchanged. The new one in `filter.rs` says the dot keeps
"this button's own disclosed controls (the filter dot itself)" from shifting. Use these
words exactly:
- **`10-view-explorer.css`,** above `.filter-dot`:
  `/* F187: always rendered, so Filter keeps one width whether a filter is in effect or not,
  and the controls after it never move; only its color changes. */`
- **`filter.rs`,** above the `span`: `// Always rendered (F187): see .filter-dot in
  10-view-explorer.css.`

Amend `07a63d22` with both, plus `cargo xtask css`. The pictures follow in their own commit,
after approval.

**Reply:** `.git-exclude/review-request/238c-f263-approved-pictures.md`, once the owner has
answered.

## Round 4 (2026-12-21): the owner approved the pictures

The owner reviewed and accepted both pictures on 2026-12-21. These are the files in
`.git-exclude/review-request/evidence-238b/`, as they are now:
- `explorer.png` → `packaging/linux/screenshots/explorer.png`;
- `screenshot-explorer.png` → `docs/src/assets/screenshot-explorer.png`.

**Commit them alone**, as `docs: F263, the Explorer pictures with the filter row (handoff 149,
owner-approved)`. Copy them byte for byte, with no re-encode and no crop, and check each with
`cmp` against its evidence file. Run `mdbook build docs`.
- Hold it with the other local commits, and name it in the reply. I push it.
- The metainfo screenshot URL moves at the `0.206.0` cut, as round 3 says. Not now.
- **Don't touch F263's status** in the register.

**Reply:** `.git-exclude/review-request/238c-f263-approved-pictures.md`.

## Closed (2026-12-21, review 374)

The pictures commit is pushed, byte-identical to the approved files (checked with `cmp`), and
`mdbook build` is clean. One item remains, at the `0.206.0` cut: the metainfo screenshot URL.
That belongs to the cut's own checklist, not this handoff.
