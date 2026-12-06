# RFC 104: Tabs You Can Tell Apart

**Status.** Implemented in `0.205.0` (handoff 134; review 275).
**Proposed.** 2026-12-02 by the architect, for GitHub issue #76 ("tab title
whole text"). The owner chose to include it in `0.205.0` the same day
("2. 0.205.0."); this RFC is the design for acceptance.
**Accepted.** 2026-12-02 by the project owner ("Yes. Authorized.").
**Scheduling.** `0.205.0`, handoff 134.
**Touches.**
- `crates/forskscope-ui`: the tab bar (`ui/layout/tabs.rs`), the titles
  (`state::tab_title`, `state::dir_tab_title`), the window title (`app.rs`,
  RFC-089 §2), and opening a comparison (`state/compare.rs`);
- `crates/forskscope-ui-logic`: the new labelling rule, as a pure
  function;
- `assets/css/02-layout-shell.css` (the tab);
- the guide's tab and window-title sections.

## Summary

- **The whole text on demand.** Hovering a tab shows both full paths. A
  screen reader hears them as the tab's description.
- **Two tabs never look the same.** When two tabs would show the same name,
  each also shows the nearest folder that tells them apart, for example
  `main.rs · app-a` and `main.rs · app-b`.
- **That part is never the part cut off.** A long name shortens first.
- **The same comparison opened twice selects the tab that's already open,**
  rather than opening a second one that can't be told apart from it.

## Motivation

**Today a tab shows only the file name** (`tab_title`): `main.rs`, or
`old.rs ↔ new.rs` when the names differ. A directory tab does the same with
the folder names. **Tabs are at most 22 characters wide** and cut the name
with "…".

So:
- **two comparisons of `main.rs`, from two projects, show identical tabs.**
  The window title, which follows the selected tab (RFC-089 §2), is
  identical too;
- **a screen reader hears the same name twice,** because the accessible
  name is the same text;
- **a long name is cut off, and nothing shows the rest.** There's no
  tooltip and no description. That's #76;
- **the same pair can be opened twice,** as far as the code shows (no
  check in `open_compare`). That gives two tabs that can't be told apart,
  and two edit sessions on one file.

**The only way to tell them apart today is to open each one** and read the
paths in the panes.

## Design

### 1. The whole text: tooltip and description

- **Each file tab and directory tab gets a tooltip** (`title`) with both
  full paths, one per line, in the form "Left: …" and "Right: …". A
  three-way merge-tool tab adds "Result: …".
- **The same text is the tab's accessible description** (`aria-describedby`
  to a hidden element), so it's read after the name. It isn't part of the
  name.
- **Paths go through the existing safe display:** `escape_to_plain_marker`
  for plain strings, `BidiText` where rendered (F235). A name with a
  bidirectional control character shows its marker, never the raw
  character.
- **New strings** ("Left", "Right", "Result" in this form, if the catalog
  doesn't already have them) are added in both languages.

### 2. Two tabs never look the same

**The rule, one pure function** in `forskscope-ui-logic`:
- **Input:** every open comparison tab's paths and kind.
- **Output:** each tab's label.

- **A tab whose title is unique keeps its title as today.** No change for
  the common case.
- **Tabs whose titles are equal** each add a **context**: the nearest folder
  above the file in which their paths differ.
  - **If folders lie between that folder and the file,** a "…" stands for
    them: `main.rs · app-a/…`.
  - **Left paths decide first.** If two tabs' left paths are the same,
    their right paths decide.
- **Directory tabs follow the same rule,** with the folders themselves.
- **Labels are worked out again whenever a tab opens or closes,** so a
  context appears when it's needed and goes when it isn't. **Nothing new is
  stored;** the session file doesn't change.
- **Equal after both paths** can only mean the same comparison, and §4
  prevents that. **A merge-tool tab** is a different comparison (it writes
  to a different place), and its "(merge)" suffix already tells it apart.

**One label everywhere:**
- the tab;
- its accessible name;
- **the window title,** which calls the same function (RFC-089 §2 already
  shares one title function between the tab and the window, and this keeps
  that).

### 3. The context is never cut off

**Clarified by the architect, 2026-12-04 (review 273):** in a tab bar so
crowded that a tab can't hold even its context, everything shrinks: tabs
have no minimum width (RFC-087). **The context gives way only after the
name is gone,** because it's the part that tells the two tabs apart.
`layout-check` asserts that order.


- **The name shrinks first,** with its "…" as today.
- **The context keeps its width,** up to a limit of about 12 characters,
  beyond which it shortens at its own end.
- **The context is shown in a quieter colour,** as secondary text. It must
  pass `cargo xtask contrast` in both themes.
- **The tab's maximum width doesn't change.**
- **`cargo xtask layout-check` covers a tab with a context,** at the
  narrowest window and the largest text size, and must show the context
  visible.

### 4. The same comparison opened twice

- **Opening a pair that's already open selects its tab.** This holds for
  the Explorer, the command line, a session restore and a second launch
  passing paths to the first, whichever ways exist today.
- **Pairs are the same when both paths name the same files** (compared
  after resolving symbolic links, falling back to the paths as given if
  that fails).
- **A tab with unsaved changes is selected, never replaced,** so the
  changes aren't lost.
- **First, measure whether a duplicate can be opened today, and how.** If
  it can't, §4 is only a test that keeps it so.

### 5. The guide

- **What a tab shows,** when the context appears, and the tooltip: the
  tab-bar section.
- **The window title:** it follows the same label.
- **Opening a pair that's already open selects it.**

## Checks

| Case | Expected |
|---|---|
| One tab | Title as today; tooltip with both paths |
| Two tabs, different names | Titles as today |
| `a/src/main.rs` and `b/src/main.rs` | `main.rs · a/…`, `main.rs · b/…` |
| `x/a/main.rs` and `x/b/main.rs` | `main.rs · a`, `main.rs · b` |
| Same left, different right | Context from the right paths |
| Three tabs, two equal | Context on the two only |
| One of two equal tabs closed | The other's context goes |
| Two directory tabs with the same folder names | Context, as for files |
| A long name with a context, narrowest window, 200 % text | Context fully visible |
| A bidi control character in a context folder | Marker shown, not the raw character |
| The same pair opened again | The existing tab selected; no new tab |
| The same pair through a symbolic link | The existing tab selected |
| The same pair, the existing tab with unsaved edits | Selected, edits kept |
| The window title of a tab with a context | The same label |
| A screen reader on a tab (AT-SPI, Linux) | Name is the label; description is the paths |

**The labelling rule is tested as a pure function,** with the table's path
cases built in the test. The rendering, the description and the
window title are each tested at the cheapest level that reaches them. **One
live AT-SPI check** reads a context tab's name and description.

## Non-goals

- **No change to the tab's width,** to drag-to-reorder, or to how many tabs
  fit.
- **No full path in the tab itself.** It's on hover and in the
  description.
- **No renaming of tabs by the user.**
- **The Explorer tab is unchanged.**

## Risks

- **Labels that shift when tabs open and close.** A context appears on a
  tab that already existed when its twin opens. This is intended: it
  appears at the moment it becomes needed. It's never announced.
- **Paths in a tooltip can be long.** The tooltip is the platform's own,
  so it wraps or clips as the platform does. The description carries the
  whole text regardless.
- **§4 changes what opening does.** A user who wanted two views of the same
  pair (a scratch comparison, say) can't have them. **Two live edit
  sessions on one file can each save over the other,** so selecting the
  open tab is the safe choice.
