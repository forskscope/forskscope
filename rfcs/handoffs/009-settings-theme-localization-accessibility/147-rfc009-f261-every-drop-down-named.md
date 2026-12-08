# Handoff 147: F261, every drop-down has a name

**RFC:** 009 (§8 and its screen-reader requirements: every control has a name), the same
promise handoffs 135 (F251) and 141 (F257) keep.
**Added 2026-12-08.** **Scoped by:** the architect. **Finding:** F261 (`ROADMAP.md`).
**Release:** `0.206.0`, "every Explorer row is heard". It's the same promise, and it's small.

## Why

The guide promises: "Every control has a name a screen reader can read"
(`docs/src/users/accessibility.md:69`). Nine drop-downs break it.

**What we know** (reply 235c item 7, confirmed by the architect against `main`):
- `SelectField` (`ui/component/select_field.rs`) passes `id`, `aria_label` and `title` through,
  and has no name of its own.
- **Eight in Settings pass none of them** (`ui/view/settings/modal.rs`): Text size, Theme,
  Contrast, Color vision, Language, Diff font family, Explorer layout, Context lines. The
  visible words are a bare `span`, which names nothing.
- **One in the new-profile form** (`ui/view/settings/profile.rs:84`): the diff algorithm.
- An earlier live session found the `span` never reaches the AT-SPI tree at all
  (`f232-settings-open-advanced-and-scroll.py`).
- **Named today:**
  - `profile.rs:113` (character-level highlighting) through `label for` and `id`;
  - the toolbar's text-encoding drop-down, through `aria_label`;
  - five through `title` only: the toolbar's diff algorithm (`diff/toolbar.rs:231`), and
    *Format* and *Paths* in each of the two export dialogs (`export_report.rs`,
    `export_dir_report.rs`).

**So a screen-reader user opening Settings hears "combo box" eight times, with no idea which
is which.**

## What to do

1. **Name all nine with the F228 shape:** a real `label { r#for: "<id>" }` holding the visible
   words, and the same `id` on the `SelectField`.
   - It is what the two Advanced checkboxes already use (`modal.rs`, the F228 comment).
   - The CSS already has `.modal .field > label:first-child`; check it lays the row out the
     same as the `span` rule did, in both widths. A screenshot pair (before, after) is enough.
   - `cargo xtask css` and `cargo xtask i18n` stay green. No new strings should be needed.
2. **Check the `title`-only drop-downs too.** A `title` is the last fallback for a name, and
   some engines expose it as a description instead.
   - If AT-SPI and UI Automation both give each one its name, keep them.
   - If either doesn't, give that one a visible `label for` where it has visible words, or an
     `aria_label` where it has none.
3. **Make it impossible to add an unnamed drop-down.** A guard that fails when someone writes
   a `SelectField` with no name.
   - **Preferred:** at compile time, for example a required name prop on `SelectField`
     (the label's `id`, or the `aria-label` text), so an unnamed one doesn't build.
   - **Otherwise:** a test that fails on any `SelectField` with neither a labelled `id` nor an
     `aria_label`. It must check the real call sites, not a copy.
   - Show it fail: one unnamed `SelectField` in a scratch build, the failure quoted, then
     removed.

## Evidence

- **Linux, live** (AT-SPI on a private bus, isolated XDG, no keystrokes): open Settings and
  list every combo box's role and name. All eight Settings names, plus the profile form's,
  in English and Japanese. Quote the list.
- **Windows and macOS:** these come from B4's `p12` (handoff 146). Once this lands, `p12`
  finds the Settings drop-downs **by name**, not by position. That change is the evidence, and
  it belongs to handoff 146's next round, not this one.
- Unit tests and gates as usual: `cargo test`, clippy (native and `x86_64-pc-windows-gnu`),
  `cargo fmt --all`, the `cargo xtask` gates.

## Not in scope

- Other control types. If you find another unnamed control while here, report it. Don't fix
  it in this handoff.
- The guide. Its promise is already right; this makes it true.

**Reply:** `.git-exclude/review-request/236-f261-every-drop-down-named.md`.

## Round 2 (2026-12-08, after reply 236 and review 303)

**Not pushed yet.** Most of it is right: the eight Settings names, live, in English and
Japanese; the five `title`-only drop-downs given an `aria_label`; a layout that is
byte-for-byte unchanged. Three things are left.

1. **The guard still lets an unnamed drop-down build.** `LabelledBy(id)` sets an `id` and
   nothing else, so a call site with a `span` and no `label for` compiles, which is exactly
   F261's defect. Close it: **`SelectField` renders its own visible label.**
   - Replace `LabelledBy(id)` with a variant that carries the label's text and the `id`,
     for example `Visible { id, text }`. `SelectField` renders `label { r#for: id }` and then
     the `select`, as siblings, so `.modal .field > label:first-child` still applies.
   - The call sites drop their own `label`.
   - `AriaLabel(text)` stays, for compact places with no visible words (the toolbar, the
     export dialogs).
   - Then no variant can produce a nameless drop-down. Show the compile failure again.
2. **The profile form's diff algorithm gets a visible label.** A sighted user sees "Myers" in
   that row with nothing saying what it chooses, so it confuses them too, not only a screen
   reader. Use `Visible`, and let the row wrap where it must. `cargo xtask layout-check`
   stays at 0 failures. Add a screenshot pair of that form (before, after) in both languages.
3. **The doc comments moved.** `SelectField`'s own doc comment (the part ending "…is not
   enough).") now sits above `SelectFieldName`, so rustdoc attaches it to the enum, and
   `SelectField` has none. Put the enum above it, with its own comment.

**Also, from your gates:** `cargo xtask ui-logic-docs` isn't failing on `main`. The two
missing modules, `explore/batch_announcement` and `explore/failed_row`, come from handoff
145's commit, which isn't reviewed yet. Your `git stash` check ran on local `main`, which
holds that commit. Handoff 145's review covers it. Say so in reply 234 if you've already
fixed it there.

**Reply:** `236b-f261-every-drop-down-named.md`.

## Closed (2026-12-08, review 304)

Accepted and pushed. `SelectField` renders its own label, so no variant can be nameless, and
the compiler refuses a drop-down with no name. All ten Settings and profile-form drop-downs
are named live in English and Japanese, and the five compact ones have an `aria_label`. The
layout is unchanged (`layout-check`, 0 failures). Windows and macOS: B4's `p12` switches to
finding the Settings drop-downs by name (handoff 146, round 5), and that is their evidence.
