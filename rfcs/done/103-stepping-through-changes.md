# RFC 103: Stepping Through Changes — Stop at the Ends, Start From What's on Screen

**Status.** Implemented in `0.204.0` (handoff 129; reviews 255–259).
**Proposed.** 2026-11-30 by the architect, for GitHub issues #108 and #109.
The owner accepted the scope and the direction the same day, with `0.204.0`'s
scope: Next and Previous **stop at the first and last change** instead of
wrapping ("Your recommendation is accepted").
**Accepted.** 2026-11-30 by the project owner ("RFC-103 is accepted.").
**Scheduling.** `0.204.0`, handoff 129.
**Clarified.** 2026-12-01 by the architect (review 255 §2.4): §2's
one-change rule applies while that change is on screen; off screen, §3
decides. Same direction, no change of intent. **F245 is fixed first,** in the same handoff,
because this design can't be built on two different counts of the changes.
**Touches.**
- `crates/forskscope-ui`: `diff_actions.rs` (`move_focus`,
  `apply_focused_hunk`), the tab's focus state (`state/tab.rs`), the diff
  toolbar, and the keyboard handler's F7/F8/Enter;
- the guide's diff pages (`diff-workflow.md`, `comparing-files.md`,
  `quick-start.md`, `features.md`).

## Summary

- **Next and Previous stop at the ends.** At the last change, *Next change*
  is unavailable and F8 does nothing. The same applies to *Previous change*
  and F7 at the first change. No silent jump to the other end.
- **They start from what's on screen.** If you've scrolled the change you
  were on out of view, Next and Previous continue from what you're looking
  at, not from where you were.
- **Enter applies only a change you can see.** If the focused change is out
  of view, Enter first brings it into view; the next Enter applies it.
- **One definition of "the focused change"** for the highlight, the
  position counter, Next, Previous and Enter (F245).

## Motivation

**#108** (open since 2025-03-30) asks for Next and Previous to be disabled
at the first and last change. **#109** (the same day) asks whether they
could start from the part of the file on screen.

**Today:**
- **At the last change, Next jumps silently to the first** (`move_focus`
  wraps with `rem_euclid`), and Previous jumps from the first to the last.
  The guide doesn't mention it. A user stepping through a long file can't
  tell they've gone round, apart from the small `3 / 3` → `1 / 3` counter.
- **After scrolling by hand, Next continues from the change last stepped
  to,** which may be far from what's on screen, so the view jumps back.

### F245: Enter can apply a different change from the one highlighted

Found while reading this code for the RFC:
- **the highlight, the counter, Next and Previous** count every change
  (`kind.is_change()`), applied or not;
- **Enter** (`apply_focused_hunk`) counts only **pending** changes
  (`is_pending_change()`), using the same index.

**So as soon as any change before the focused one has been applied, the
two lists disagree.** With changes A, B and C, pressing Enter three times:
1. applies A, and the highlight moves to B;
2. **applies C, while B is highlighted;**
3. does nothing, because the pending list has only one entry, B.

**B is left unapplied, and the user, who pressed Enter once per change,
reasonably believes every change was applied.** Undo exists and the
result is on screen, so it's recoverable. But it's the write path, and
what's applied isn't what's shown. This is a defect, not a design
question, and it's fixed first.

## Design

### 1. One focused change (F245)

- **The tab remembers the focused change by its hunk id,** not by an index
  into a list. An index changes meaning when a change is applied; the id
  doesn't. Undo and redo keep a hunk's id.
- **The highlight, the counter (`n / m`), Next, Previous and Enter** all
  read that one id.
- **The counter counts every change,** applied or not, as today. Applied
  changes stay visible in the diff and stay steppable.
- **A new comparison or a reload** focuses the first change, as today.

### 2. Stop at the ends

- **At the last change,** *Next change* is unavailable and F8 does nothing.
  **At the first,** the same for *Previous change* and F7.
- **One change only:** both are unavailable **while it's on screen.** Off
  screen, §3 applies: Next or Previous takes you to it. *(Clarified
  2026-12-01, review 255 §2.4.)*
- **No changes:** both are unavailable (today they do nothing).
- **The buttons stay focusable.** They use `aria-disabled="true"` and a
  disabled look, **not the `disabled` attribute.** A keyboard user presses
  Next repeatedly to reach the end, so the button becomes unavailable
  *while it has focus*, and a `disabled` button drops focus to the page.
  - A screen reader says the button is unavailable.
  - Clicking it, Enter or Space on it, does nothing.
  - **The contrast gate covers the disabled look,** as it covers *Undo*'s.
- **The rule for whether a button is available is the rule for what
  pressing it would do** (§3). A button is never shown available when
  pressing it would do nothing, nor the reverse.

### 3. Start from what's on screen

- **A change is on screen** when any part of it is inside the diff's
  visible area.
- **If the focused change is on screen,** Next and Previous move from it,
  as today.
- **If it isn't,** they start from the view:
  - **Next** goes to the first change that starts at or below the top of
    the visible area;
  - **Previous** goes to the last change that starts at or above the
    bottom of the visible area;
  - so a change already on screen is never skipped.
- **The buttons' availability follows the same rule.** It's recomputed
  when scrolling stops (about 100 ms after the last scroll event), not on
  every scroll event.
- **Scrolling never moves the focus or the highlight by itself.** Only
  Next, Previous and Enter do, as today.

### 4. Enter

- **Enter applies the focused change only if it's on screen and pending.**
  - **Out of view:** Enter scrolls it into view and applies nothing. The
    next Enter applies it.
  - **Already applied:** Enter does nothing.
- **After applying, focus moves to the next pending change after it,** so
  pressing Enter repeatedly applies each change once, in order.
- **After the last pending change, focus stays where it is.** No wrap, as
  in §2.

### 5. The guide

- **`diff-workflow.md` and `comparing-files.md`:** Next and Previous stop at
  the ends; they continue from what's on screen; Enter brings an
  out-of-view change into view before applying it.
- **`quick-start.md` and `features.md`:** only if a line there becomes
  untrue.

## Checks

- **Unit tests, in `forskscope-ui`'s pure state code where possible:**
  - **F245 first:** A, B, C; Enter three times applies exactly A, B and C,
    in that order, with the highlight on each as it's applied. **The test
    fails on today's code;**
  - the same after undo and redo in between;
  - stop at both ends; one change; no changes;
  - the off-screen starting point: given which changes are on screen,
    Next and Previous pick the documented change;
  - **availability and action agree:** for every case above, the button is
    available exactly when pressing it changes the focus.
- **The keyboard:** F7 and F8 at the ends, through `global_key_action`, as
  the existing tests do.
- **One live check, real UI, Linux,** under the GUI rules: step to the last
  change with the keyboard; **focus stays on *Next change*,** confirmed by
  AT-SPI; it reports as unavailable.
- **`cargo xtask layout-check` green.** The disabled look must not move the
  toolbar.

## Non-goals

- **Announcing "last change" to a screen reader.** The button reports as
  unavailable, and the counter shows `n / n`. A spoken notice would need
  the live region that Linux doesn't speak (F226).
- **Wrapping as an option.** One behaviour, the one #108 asks for.
- **Context menus** (#111), and the other Explorer requests. Separate RFCs.
- **Search's Next and Previous match.** They wrap today, and a search's
  wrap is a common, expected convention. Unchanged.

## Risks

- **"On screen" needs the page's geometry,** read through the web view, as
  the existing `scrollIntoView` already does. **The pure decision** (given
  which changes are visible, which one is next) **stays in testable Rust;**
  only the reading of the geometry is in the page.
- ***Undo* and *Redo* use the `disabled` attribute** and may drop focus the
  same way. **The dev team checks this in the live check.** If they do,
  they get §2's treatment in the same change, as a refinement in the same
  direction.
