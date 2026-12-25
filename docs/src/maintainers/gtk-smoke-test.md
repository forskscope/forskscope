# GTK Smoke Test Checklist

This checklist covers the three RFC-041 items that require a running GTK
display server. Run these checks after building the UI crate in a GTK
environment.

## Prerequisites

```sh
# Linux: WebKitGTK 4.1 required
sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev pkg-config

# Build
cargo build --release -p forskscope

# Smoke diagnostics (no GTK needed)
./target/release/forskscope --diagnostics
```

On Niri/Wayland, use the compositor-native message API for visual evidence:

```sh
niri msg -j windows
niri msg action screenshot-window --id <WINDOW_ID> --path "$PWD/.git-exclude/runtime-smoke/linux-wayland-cli-open.png"
```

The full headless test suite must pass before running UI smoke tests:

```sh
cargo test -p forskscope-commands -p forskscope-compare -p forskscope-desktop -p forskscope-edit -p forskscope-report -p forskscope-ui-logic
cargo clippy -p forskscope-commands -p forskscope-compare -p forskscope-desktop -p forskscope-edit -p forskscope-report -p forskscope-ui-logic -- -D warnings
```

---

## Automated rendering check (F34)

`packaging/render_check.py` runs in the Linux release job (`release.yml`),
against the actual just-built release binary, under a virtual display and a
real AT-SPI bus (`xvfb-run` + `dbus-run-session`). It drives
`tests/fixtures/text/{left,right}_all_hunk_kinds.txt` (one Replace, one
Delete, one Insert hunk) and asserts every diff row's on-screen geometry
matches its neighbours in the same pane — the visual symptom F32 actually
had (a screen-reader label rendered outside `.cell` shifted Delete/Replace
rows one column right, with content clipped). This does not replace the
checklist below; it only covers column alignment, not the interactive flows.

## RFC-041 item 1 — Two-way file compare works end to end

### 1a. Open via CLI

```sh
./target/release/forskscope tests/fixtures/text/left_function.txt \
                             tests/fixtures/text/right_function.txt
```

Expected: diff tab opens, left and right panes render, changed lines
highlighted with gutter markers.

### 1b. Open via file picker

- Launch `./target/release/forskscope`
- Click `+` (Add tab) or drag two files onto the window
- Verify diff renders with line-level highlighting

### 1c. Navigate hunks

| Action | Expected |
|--------|----------|
| Press **F7** | Focus moves to previous changed hunk |
| Press **F8** | Focus moves to next changed hunk |
| Focused hunk has visible outline | ✓ |
| Status bar shows hunk count | ✓ |

### 1d. Apply a hunk

- Navigate to a changed hunk
- Press **Enter** (or click the → merge button)
- Expected: right-side lines update to match left; hunk becomes equal;
  tab title gains `*` dirty marker

### 1e. Undo

- Press **Ctrl+Z**
- Expected: hunk reverts to original right-side content; dirty marker
  removed if no other changes remain

### 1f. Save

- Apply at least one hunk
- Press **Ctrl+S**
- Expected: save dialog appears with target path; after confirming, dirty
  marker removed; file on disk updated

### 1g. Search

- Press **Ctrl+F**
- Type a string that appears in the diff
- Expected: matching rows highlighted; **F3** / next button advances through
  matches

### 1h. Git mergetool mode (RFC-077)

```sh
./target/release/forskscope tests/fixtures/text/left_function.txt \
                             tests/fixtures/text/right_function.txt \
                             /tmp/merge-smoke-output.txt
```

- Expected on open: left/right headers show the two compared inputs (never
  the third path); a quiet, non-interactive `Result: /tmp/merge-smoke-output.txt`
  line appears under the file header; tab title carries a `(merge)` suffix
- Apply at least one hunk, press **Ctrl+S**
- Expected: `/tmp/merge-smoke-output.txt` is created with the merge result;
  neither of the two compared input files changed
- Re-run the same command a second time (target now exists), apply a hunk,
  save again
- Expected: `.bak` sibling backup created next to the target holding its
  pre-save content

---

## RFC-041 item 2 — Directory compare works for practical trees

### 2a. Explorer loads

- Launch without arguments
- Expected: Explorer workspace visible; left and right directory panes
  show current working directory contents

### 2b. Navigate directories

| Action | Expected |
|--------|----------|
| Click directory row | Opens that directory in the pane |
| Click ↑ (Up) button | Navigates to parent |
| Click ◀ / ▶ (history) | Back / forward through visited directories |

### 2c. Digest indicators

- Point both panes at directories that share some files
- Wait a few seconds
- Expected: ✓ appears beside identical same-name files; ⚠ appears beside
  differing same-name files; unique files show no icon

### 2d. Open same-name file diff

- Both panes show a directory with a common file that differs
- Double-click the file on either side
- Expected: new diff tab opens comparing the two versions

### 2e. Deep compare

- Click the **Directory Report** mode button
- Expected: recursive scan starts; progress visible; entries show
  status (different / equal / unique)
- Click a "different" entry
- Expected: diff tab opens for that file pair

### 2f. Per-file copy

- In Directory Report, find a "different" or left-only/right-only entry
- Click the **Copy to right** or **Copy to left** button on the row
  (Changed entries show both; one-sided entries show only the valid direction)
- Expected: confirmation modal appears showing full source and destination paths;
  if destination exists, a green backup notice appears; **Cancel** is focused by default
- Confirm the copy
- Expected: file copied; for single-file success a toast confirms;
  a manifest JSON is written to `$XDG_DATA_HOME/forskscope/manifests/`

---

## RFC-041 item 3 — Basic keyboard navigation is complete

### 3a. Explorer keyboard

| Key | Expected |
|-----|----------|
| **↑ / ↓** | Moves focus through file/directory rows |
| **Enter** on a directory | Opens that directory |
| **Space** | Selects file as comparison candidate |
| **F6** | Switch focused pane (left ↔ right) |
| **Alt+↑** | Navigates up to parent directory |
| **Alt+←** | Back in the focused pane's directory history (same as ◀) |
| **Alt+→** | Forward in the focused pane's directory history (same as ▶) |
| **Alt+Home** | Go to your home directory (focused pane only) |

### 3b. Diff keyboard

| Key | Expected |
|-----|----------|
| **F7** | Previous changed hunk |
| **F8** | Next changed hunk |
| **Enter** | Apply focused hunk |
| **Ctrl+Z** | Undo last applied hunk |
| **Ctrl+Y** | Redo |
| **Ctrl+S** | Save merge result |
| **Ctrl+F** | Open / close inline search |
| **F3** | Next search match |
| **Shift+F3** | Previous search match |
| **Ctrl+W** | Close active tab (with dirty-state guard) |
| **Ctrl+/** | Open keyboard shortcut reference modal |
| **Escape** | Close open modal or search bar |

### 3c. Tab navigation

| Key | Expected |
|-----|----------|
| Click Explorer tab | Returns to Explorer workspace |
| Click diff tab | Activates that comparison |
| Click × on dirty tab | Shows unsaved-changes dialog |

---

## Pass criteria

All items checked → tick the three RFC-041 boxes:

```
[x] Two-way file compare works end to end
[x] Directory compare works for practical trees
[x] Basic keyboard navigation is complete
```

Then update `rfcs/proposed/041-v1-product-stabilization-and-rfc-governance.md`
and cut a release.

---

## Known GTK-environment issues

### NVIDIA + Wayland blank window

```sh
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./target/release/forskscope
```

### Missing WebKitGTK library

```
error while loading shared libraries: libwebkit2gtk-4.1.so.0
```

Install: `sudo apt-get install libwebkit2gtk-4.1-0 libgtk-3-0`

See `docs/src/users/troubleshooting.md` for full platform-specific guidance.
