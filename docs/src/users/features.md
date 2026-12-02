# Features

## Core workflow

- **Side-by-side two-pane comparison** — Left / Old and Right / New panes with
  a fixed divider. Each pane has its own horizontal scroll bar, mirrored
  between panes so matched content stays aligned as you scroll either side.
- **Line-level diff** — insertions (green), deletions (red), and replacements
  (amber) with colour-independent gutter marks: `−` on the left/old side of a
  removed or replaced line, `+` on the right/new side of an added or replaced
  line.
- **Hunk navigation** — ◀ ▶ buttons (F7/F8) jump between changes; a position
  indicator shows `current / total`.
- **Inline character diff** — for replaced lines, toggle character-level
  highlighting to see exactly what changed within the line.
- **Context collapse** — long runs of equal lines collapse automatically;
  click the `···` divider to expand.
- **Selective merge** — apply individual hunks left → right; skip the ones
  you do not want.
- **Undo / redo** — every merge action is reversible; Ctrl+Z / Ctrl+Y.
- **Safe save** — external-modification detection before writing; automatic
  `.bak` backup; atomic write (a reader never sees a partial file — see
  [Merging](merging.md#saving-the-result) for exactly what this does and
  does not guarantee).

---

## Explorer

- Two directory panes with lazy-loading tree views.
- Path bar with history ← →, Alt+↑ to go up, and a **⋯** menu for Home
  folder, a directory picker dialog, and Edit path.
- Status icons on every row: equal, different, computing, unreadable, left only, right only, not compared (see the table below).
- Full keyboard navigation: arrows to move, Space to select, Enter to
  expand/collapse a folder, **F6** to switch focused pane.
- **Alt+↑** navigates the focused pane up one level.
- Same-name file shortcut: double-click to compare immediately.
- **Empty state** shown when no entries are visible, with a first-run orientation hint.
- **Binary file policy** — binary files show a `bin` badge and are
  non-actionable by default; enable in **Settings → Advanced**.
- **Filter bar** — the **Filter** button reveals a name-pattern input plus
  "Hide binary" / "Hide identical" checkboxes (session-only, not persisted);
  it marks whenever a filter is active, even with the bar closed.
- **Two layouts** (Settings → Advanced): Compact, the default for new installs,
  packs each pane and pairs entries by position; Aligned pairs same-name entries
  with spacer rows. Both scroll together and take the same keys.
- **Targets label** in the footer always shows the pending comparison pair
  with progressive guidance when only one pick is set.
- **Async tab opening** — tabs open immediately with a ⟳ spinner; loading and
  diff run in the background so the app never freezes.
- Multiple comparisons open as independent tabs; switch freely.

### Status icons

<!-- status-glyphs:begin -->
| Icon | Meaning |
|------|---------|
| `=` | **Equal** — same name on both sides, with identical content |
| `≠` | **Different** — the content differs (in the Explorer, also when one side is a file and the other a folder, or a same-named folder pair has a subdirectory only one side has) |
| `…` | **Computing** — the comparison is still running |
| `⊘` | **Unreadable** — something could not be read, so nothing was compared. This is not a verdict: the two sides may or may not match |
| `←` | **Left only** — present only on the left |
| `→` | **Right only** — present only on the right |
| `–` | **Not compared** — a same-named folder pair that has not been examined. Select the row and rest on it to compare names and sizes; use a Directory Report to compare contents (Explorer only) |
| `≈` | **Metadata matches; contents not compared** — the two folders have the same names and sizes throughout (a file pair: the same size), and no file was read. This is not "identical": an edit that keeps a file's size goes unnoticed (Explorer only) |
| `↗` | **Symlink**, not followed — a symbolic link is listed, and its target is not compared (Directory Report only) |
<!-- status-glyphs:end -->

---

## Directory compare (Deep compare)

- **Directory Report** mode recursively scans both directory trees.
- Two-phase scan: fast listing first, then background digest comparison.
- Status per file: the same icons as the Explorer, plus a symlink that is not followed.
- Filter results: **Different** / **All** / **Equal only**.
- **Per-file copy** — explicit `Copy to right` / `Copy to left` buttons; confirmation shows full source and destination paths; `.bak` backup created when destination exists.
- **Batch copy** — explicit direction buttons (`Copy to right N` / `Copy to left N`); confirmation and result summary; restore manifest written to `$XDG_DATA_HOME/forskscope/manifests/` on Linux,
`%APPDATA%\forskscope\manifests\` on Windows.

---

## Diff options (per-tab)

Accessed via **More ▼** in the toolbar:

| Option | What it does |
|--------|-------------|
| Inline diff | Character-level highlighting in replaced lines |
| Wrap | Wrap long lines instead of scrolling horizontally |
| Ignore whitespace | Treat whitespace-only differences as equal |
| Ignore case | Treat case differences as equal |
| Algorithm | Myers, Patience, or Histogram |

---

## Compare profiles

Store a named combination of diff options as a profile. Built-in profiles:
**Exact (default)** (Myers), **Ignore whitespace**, **Ignore case**,
**Histogram**. Add custom profiles in Settings; **More options ▸**, hidden
by default, sets when character-level highlighting turns on for a comparison
opened under that profile.

---

## File types

| Type | Diff | Merge / Save |
|------|------|--------------|
| Text (any encoding) | Line + inline | ✓ |
| Excel `.xlsx` | Structural (sheet and cell) comparison, read-only. Rows are matched by content where that shows less change; an edited row reads as removed and re-inserted. A pair too large to compare, or that cannot be read, is reported as an error | — |
| Binary | Hex preview | — |
| Missing (one side) | One-sided diff | Saving creates the file |

Encoding is detected automatically (`chardetng`/`encoding_rs`). Save preserves
the original encoding. UTF-8 BOM is round-tripped.

---

## Exporting a comparison

Save what a comparison found, as a self-contained **HTML report** (with the
SHA-256 of every file it describes) or a **unified-diff patch** — from a
file comparison or a folder comparison. See
[Exporting a comparison](../intermediate/patch-export.md).

---

## Git mergetool (two-way)

Use ForskScope as a `git mergetool` to resolve conflicts. It compares your
version against theirs and saves the result to the file git expects —
there's no base/ours/theirs three-way view:

```sh
git config merge.tool forskscope
git config mergetool.forskscope.cmd 'forskscope "$LOCAL" "$REMOTE" "$MERGED"'
```

See [Git integration](../intermediate/git-integration.md) for full setup.

---

## Scripts and AI agents

ForskScope is also two commands for a script or an AI agent, in the same
program:

- **`forskscope compare`** prints a comparison as text, versioned JSON, a
  patch or an HTML report, with `diff`-style exit codes.
- **`forskscope mcp`** is a Model Context Protocol server, so an AI agent can
  compare inside the folders you name with `--root`.

Both are read-only (a build check keeps them from writing), open no network
connection, and keep nothing between runs. With `--allow-show`, the agent can
open the ForskScope window on what it found, and you review and merge there.
See [Using ForskScope from scripts and AI agents](../intermediate/scripts-and-agents.md).

---

## Appearance and localisation

- Three built-in themes: **Dark** (default), **Light**, **Night**.
- A **red–green safe** colour palette (Settings → Colour vision). In either
  palette every change also carries a `+`/`−`/`=`/`≠` mark, so colour is never
  the only cue.
- Buttons, rows and their states are **named for assistive technology**, and
  moving between changes, applying them, searching and switching panes all
  work from the [keyboard](../intermediate/keyboard.md).
- Configurable **diff font size** (8–32 pt).
- Configurable **diff font family** — five presets: Monospace (default),
  Sans-serif, Serif, Courier New, Consolas / Menlo.
- **English** and **日本語** (Japanese) interfaces — all labels, dialogs,
  and status messages are translated.

---

## Privacy

No accounts, no telemetry, no cloud upload. Everything stays on your
machine, with one exception you control: clicking **Check for updates** in
the About dialog sends a single request to GitHub to read the latest
version number. Nothing else is sent, nothing runs in the background, and
nothing is ever sent without that click.
