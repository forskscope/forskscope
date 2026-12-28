# Comparing Directories

ForskScope compares two directory trees at two levels:

- **Explorer panes** (default) — shows the current directory on each side with equality indicators for same-name files.
- **Directory Report** — scans both directory trees recursively and produces a flat report of every differing file.

---

## Explorer panes

When you launch ForskScope without arguments, the Explorer workspace opens with two side-by-side directory panes.

**Navigating:**

- Click a folder to select it, click its **▸** caret to expand or collapse it,
  or double-click it to enter it.
- Click `↑` or press `Alt+↑` to go up one level.
- Use the `←` / `→` history buttons, or `Alt+←` / `Alt+→`, to go back and forward.
- Click the breadcrumb's current folder name (or the **⋯** menu's **Edit
  path** item) to turn the path bar into a text field, type a path, and press
  Enter.

**Status icons per file:**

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

The Directory Report below uses the same icons.

**Opening a comparison:**

- **Double-click** a file that appears on both sides (`=` or `≠`) to open a file comparison.
- **Click** a file on one side, **click** a file on the other side, then press **Compare** to compare two differently-named files.

---

## Selecting a row

One row in the Directory Report's table is always selected — the first row
when the list appears, and again whenever a filter change removes whichever
row was selected. Only the selected row shows its action buttons (**Compare**,
**Copy to right**, **Copy to left** — whichever apply); every other row shows
none, so nothing is ever a call to action until you've actually landed on it.

- **Click** a row to select it.
- **Double-click** a row, or press **Enter** on the selected row, to open its
  comparison — the same as clicking its **Compare** button, where one appears.
- **↑** / **↓** move the selection up and down the visible list.

## Copying files between sides

The selected file row, when it is not equal, shows explicit direction buttons:

- **Copy to right** — copies the left-side file to the right directory.
- **Copy to left** — copies the right-side file to the left directory.
- **Changed** entries show both buttons; one-sided entries show only the valid direction.

An **empty one-sided directory** (see below) shows neither button and cannot
be opened for comparison — there is no file to copy or compare, only a path
that exists on one side and not the other.

Clicking a button opens a confirmation dialog showing the full source and destination paths. If the destination already exists, a green notice confirms that a `.bak` backup will be created first. **Cancel** is the default-focused button.

---

## Deep compare mode

Open a Directory Report tab by selecting two directories in the Explorer and clicking **Compare**. It cannot be opened from the command line: two arguments always mean two files.

ForskScope walks both directory trees in the background and builds a flat report. The scan runs in two phases:

1. **Fast listing** — identifies all files and their one-sided/common status immediately.
2. **Digest comparison** — computes file equality for same-name pairs one by one. The `checking N/total…` counter in the status line tracks progress.

An **empty directory present on only one side** is listed too, under the same `←`/`→` icon a one-sided file gets — a folder your tree has that the other side's does not is still a real difference, even with nothing inside it to list.

**Result table columns:**

| Column | Content |
|--------|---------|
| Status icon | One of the [status icons](#explorer-panes) above: `=` equal, `≠` different, `←` left only, `→` right only, `…` computing, `⊘` unreadable, `↗` symlink not followed |
| Path | Relative path from the root |
| Size | File size (or `old → new` if sizes differ) |
| Compare button | Opens a file comparison for differing files — shown on the selected row only (see [Selecting a row](#selecting-a-row)) |

**A failed file row says why**, the same way the Explorer's does — hover
the `⊘` icon, or check the row's name, for the reason. See [Explorer
panes → Status icons](explorer.md#status-icons) for the list of reasons;
this view shows the generic "Unreadable" whenever the failure's side
cannot be told apart.

**Filtering results:** use the **Different / All / Equal only** buttons (same as browse mode).

**Batch copy:** when differing files exist, **Copy to right N** and **Copy to left N** buttons appear in the toolbar. Clicking shows a confirmation with the file count and a note that a restore manifest will be saved.

After a batch copy completes, a **result summary** shows the number of files succeeded and failed, and the path to the manifest JSON file written to `$XDG_DATA_HOME/forskscope/manifests/` on Linux, `%APPDATA%\forskscope\manifests\` on Windows. The manifest records every file copied, its backup path, and any errors — it can be used to audit or reverse the operation.

---

## Tips

- **Compare profiles** affect the file comparison that opens when you click Compare in the explorer. Set "Ignore whitespace" as the active profile if you're comparing generated files with inconsistent formatting.
- The last-used left and right directories are remembered across launches **when Settings → Advanced → Remember Explorer directories is on** (the default). When it is off, the Explorer always starts at your home directory, and turning it off forgets the stored locations.
- There is no re-run button for an open deep-compare tab — to compare a
  different pair of directories, open a new deep compare from the Explorer.
