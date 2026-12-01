# Handoff 129 — RFC-103: stepping through changes, with F245 first

**From:** architect. **Date:** 2026-11-30. **Release:** `0.204.0`.
**RFC:** `rfcs/accepted/103-stepping-through-changes.md`, accepted by the
owner on 2026-11-30. **Read it whole first:** the design is there; this
handoff gives the order and the evidence.
**GitHub issues:** #108, #109. **Register:** F245.

## 1. F245 first, in its own commit

**The defect:** the highlight, the counter, F7/F8 and the ◀ ▶ buttons index
`tab.focused_change` into every change; Enter (`apply_focused_hunk`) indexes
the same number into pending changes only. **With A, B, C, three Enters
apply A, then C while B is highlighted, then nothing.** The full shape is in
RFC-103 §Motivation and F245's row.

1. **Write the test first, and show it fails on today's code:** three
   changes, Enter three times, exactly A, B and C applied in order, with the
   highlight on each as it's applied.
   - Where the code mixes the store and the page (`spawn`, `eval`), **move
     the decision into a pure function** and test that. RFC-103 §Risks: the
     decision stays in testable Rust.
2. **The fix:** RFC-103 §1. The tab holds **the focused change's hunk id**,
   not an index. The highlight, the counter, Next, Previous and Enter all
   read it.
   - **Undo and redo:** confirm a hunk keeps its id (`MergeTransaction`), and
     test Enter after an undo.
   - **A new comparison or a reload** focuses the first change. Check every
     place that sets `focused_change = 0` today (`state/tab.rs`,
     `state/compare.rs`, and the struct literals in `tabs.rs` and
     `statusbar.rs`).
3. **Behaviour otherwise unchanged in this commit:** it still wraps. Stopping
   at the ends is §2.

## 2. RFC-103 §2 to §5

**One commit per section, in the RFC's order:**
- **§2,** stop at the ends, with `aria-disabled` (not `disabled`);
- **§3,** start from what's on screen;
- **§4,** Enter applies only a change on screen, then moves to the next
  pending one;
- **§5,** the guide.

**Notes:**
- **Availability and action come from one function.** The button's state and
  what a press does must never disagree. Test that for every case.
- **"On screen" is read once, when scrolling stops** (about 100 ms), and
  when a press needs it. **Not on every scroll event.**
- **An `aria-disabled` button ignores clicks, Enter and Space,** in its
  handler. Its look comes from the attribute, and **`cargo xtask contrast`
  must cover it.** If it doesn't, extend the gate in the same commit.
- **F7/F8 go through `global_key_action`,** as today. Extend its tests for
  the ends.
- **Search's Next/Previous match is unchanged.** It still wraps (RFC-103
  §Non-goals).
- **No new strings** are expected. If one turns out to be needed, add it in
  both languages and show it in the reply.

## Show

- **F245:** the failing test's output on today's code, then passing.
- **The case table from RFC-103 §Checks:** each case, the test that covers
  it.
- **Falsify two things:**
  - drop the hunk-id change, and F245's test fails;
  - make Next ignore the on-screen start, and §3's test fails.
- **One live check, real UI, Linux,** under the GUI rules (`session.sh`,
  the private bus, a fixture pair with at least three changes). Step to the
  last change with the keyboard. **Focus stays on *Next change*,** and it
  reports as unavailable, both read by AT-SPI. **Check *Undo* and *Redo*
  the same way** (RFC-103 §Risks): if they drop focus when they become
  unavailable, give them §2's treatment in the same change, and say so.
- **`cargo xtask layout-check`** green (the disabled look doesn't move the
  toolbar), CI green.
- **Test names diffed.**
- **After the real-UI run,** list the home folder's config, cache, data and
  state folders (names and times only).

## Gates

The standard set, `xtask`'s own `fmt --check` included. **The register is
mine.** `git log origin/main..main` before every push. **Unready work stays
on a local branch.**

Reply in `.git-exclude/review-request/217-stepping-through-changes.md`.

## Round 2 (2026-12-01, review 255)

**F245 is done.** Four fixes and a tidy, details in review 255:
1. **Enter moves to the next *pending* change** after the one applied
   (RFC-103 §4), not the next change of any kind. Test: B applied first by
   its own button, then Enter twice applies A, then C. The guide: "the next
   change not yet applied".
2. **Availability is never stale, and a click never contradicts it:**
   - the geometry belongs to one diff, and rects with foreign ids are
     ignored;
   - it's refreshed after a tab switch, a re-compare, apply, undo, redo and
     a resize;
   - the toolbar's handlers return early when the button shows unavailable.
3. **With the focus off screen and no change ahead in view,** Next (or
   Previous) is unavailable. No fallback to stepping from the stale focus.
4. **One change, off screen:** §3 applies (RFC-103 §2, clarified). Test both
   positions.
5. **Tidy:** RFC-103's navigation moves to its own module, with no
   behaviour change in that commit. Test-name moves listed.

**The live check again after item 2:** reach a one-change tab by a tab
switch; both buttons read unavailable by AT-SPI.

**The local layout-check failures** (`explorer 800x560 125%`) go into
handoff 127's reply as F244 data, not here.

Reply in `.git-exclude/review-request/217b-stepping-through-changes.md`.

## Round 3 (2026-12-01, review 256)

**Round 2 is approved,** except the resize bridge:
- **one `window` resize listener for the app's lifetime,** installed once.
  Today one is added per mount and never removed;
- **it refreshes whichever diff tab is active when it fires.** Today it
  keeps the index it started with, and `DiffWorkspace` isn't remounted on a
  tab switch;
- **tidy:** the revision check moves from a signal write during render
  into a `use_effect`.

**Show:** a resize after a tab switch makes Next available on the new tab
(live, AT-SPI), and one listener after three Explorer round trips.

Reply in `.git-exclude/review-request/217c-stepping-through-changes.md`.

## Round 4 (2026-12-01, review 258)

**Round 3 is approved,** including the hunk ids sent as strings (they were
past 2^53, so §3 had never run in the real app). **One tidy:** keep the
last-seen revision in a `use_hook(|| Rc<RefCell<…>>)` instead of a signal
written during render, and spawn the refresh as now. **Don't pursue
`use_effect` further.** Show the commit, CI green and the tab-switch live
check passing once.

Reply in `.git-exclude/review-request/217d-stepping-through-changes.md`.

## Closed (2026-12-01, review 259)

**Complete.** RFC-103 is implemented on `main` (`4a89970`…`5a116ec`;
reviews 255–259). **Still owed:** `217d` with one passing tab-switch live
check, for the record.
