# Known Limitations

This page documents current limitations of ForskScope and, where relevant,
the recommended workaround.

---

## Diff view

### Three-way merge workspace not yet available

`ThreeWayMergeSession` and the conflict resolution model are fully implemented
in core (v0.40.0), but the conflict resolution UI workspace has not shipped
yet (RFC-034). Three-way merge is available as a `git mergetool` workflow
(see [Git integration](../intermediate/git-integration.md)), where the merge
is performed left-to-right and saved; it is not yet available as a
graphical conflict navigator.

---

### Inline character diff is only available for Replace hunks

Inline highlighting is computed only for lines that appear on both sides but
differ (Replace hunks). Pure insertions and deletions show the full line
without inline highlighting because there is no counterpart line to compare
against.

---

### Inline diff skips lines that differ broadly, and is off for large files

Character-level highlighting is skipped for a changed line pair when what
actually differs — after trimming the characters the two sides share at the
start and end of the line — is over 2,000 characters; such a row shows a
**Long line** badge and the toolbar warns that some hunks were too large. A
minified line (one enormous line) changed in only one place is **not** this
case: the shared parts are trimmed away first, so it still gets
character-level highlighting regardless of how long the line itself is. The
bound only applies when a long line differs broadly, throughout its length —
not to length alone. Refining cost is quadratic in the length of what
differs (release build, `similar` 3.2.0: about 0.1 ms for a 200-character
difference, 1.1–1.4 ms at 1,000, 4.3 ms at 2,000), and the view refines every
changed pair it renders, so a file with hundreds of lines that are each
broadly different near the limit pauses the window when the toggle is turned
on (250 such pairs at 1,900 characters: 1.3 s; 1,000 pairs: 4.9 s). A
difference under about 200 characters is unaffected either way.

For files over 512 KiB the **Inline diff** button is disabled and the load shows
"Large file — inline diff disabled."

---

### Very large files may produce approximate diffs, or none at all

Files over 512 KiB show a warning banner but still load. Files over 4 MiB ask
for confirmation before loading; once confirmed, the diff itself is
time-bounded at 5 seconds — the result is correct for the differences found
but may miss some changes deep in a large file, and a warning is shown in the
diff view when this occurs. Files over 64 MiB ask for confirmation too, but
show metadata and a binary summary only — there is no text diff at that size.

---

## Explorer

### GTK clipboard warning on Linux

On some Linux systems, pressing **Ctrl+C** in the diff view produces a GTK
warning in the terminal:

```
Gdk-WARNING: Error writing selection data: Error writing to file descriptor: Broken pipe
```

This is a known GTK/WebKitGTK clipboard pipe issue and does not affect
functionality. The copy operation itself may or may not succeed depending
on the desktop environment and clipboard manager. If clipboard operations
are unreliable, try installing or restarting a clipboard manager such as
`xclip`, `xsel`, or `wl-clipboard` (Wayland).

---

### Digest computation restarts when you navigate

Background digest computation restarts when you navigate to a new directory.
There is no persistent cache across sessions. For large directory trees,
repeated navigation re-triggers the scan. Concurrent digest tasks are limited
to 32 at a time to avoid overwhelming the system on very large trees.

A file pair of the same size, 64 MiB or larger, is not read for this
background comparison — see [Status icons](explorer.md#status-icons) for what
its row shows instead. A **Verify** button on that row reads it anyway, on
request; Deep Compare (Directory Report) is also unaffected, and reads a file
pair of any size when you ask it to.

---

### Directory merge operations are limited

The Explorer's **Directory Report** mode supports per-file copy (both directions)
and batch copy via the **Copy to right N** / **Copy to left N** toolbar buttons.
Each copy shows a confirmation with the full source and destination path; existing
files receive a `.bak` backup. A restore manifest is written to
`$XDG_DATA_HOME/forskscope/manifests/` on Linux, `%APPDATA%\forskscope\manifests\`
on Windows, after every batch operation.

Delete and full directory-sync operations are not supported and are not planned
for v1 (non-goal NG-004 in the product policy).

---

## File types

### BOM-less UTF-16 is not detected

UTF-16 files are supported when they carry a byte-order mark (BOM) — the
common case for files produced by Windows tools. A UTF-16 file with **no**
BOM is not detected as text and is treated as binary instead.

This is a deliberate limitation, not an oversight: distinguishing BOM-less
UTF-16 from a genuine binary file requires a heuristic, and a wrong guess in
that direction — treating a binary file as editable text — is worse than
refusing a legitimate one. If you have a BOM-less UTF-16 file to compare, add
a BOM to it first with another tool, or convert it to UTF-8.

---

### Binary merge is not available

Binary files (files with NUL bytes in the first 8 KB) show a hex preview diff
but cannot be merged or saved from within ForskScope.

---

## Platform

### Linux: display server dependency

ForskScope requires WebKitGTK 4.1 on Linux. Some distributions package
WebKit2GTK 4.0 (`libwebkit2gtk-4.0`) and 4.1 (`libwebkit2gtk-4.1`) separately;
the 4.1 variant is required. On systems with only 4.0, the binary will fail
to launch with a missing-library error.

Install on Debian/Ubuntu:
```sh
sudo apt-get install libwebkit2gtk-4.1-dev libgtk-3-dev
```

---

### Linux: passive notices aren't spoken by screen readers

An error or a warning always takes keyboard focus when it appears, so a
screen reader speaks it on every platform, Linux included — this is not
the limitation below.

**Messages that don't need your attention stay passive:** a success or
informational notice (such as "Large file — inline diff disabled."), the
number of search matches, the Explorer's status, and a change to an
ignore list. They're marked as live regions, the standard way to have a
screen reader read text that appears without moving focus. On Linux,
WebKitGTK doesn't send the accessibility event any form of live region
depends on, so Orca stays silent for these. **On Windows, success and
information notices are announced** while ForskScope is the active
window (measured with the shipped app through UI Automation, three runs
out of three); **the search count and the ignore list are announced too,
measured the same way** (three runs out of three each). **The Explorer
announces two results: a folder's, once you rest on it, and *Verify*'s;
on Windows both are spoken, measured the same way (three runs out of
three each).** The results the Explorer finds by itself as the list
loads are announced as one summary once every file in that pass has a
result (for example "Files compared — 3 different, 10 identical"), not
read out file by file. **On Windows, that summary is announced**
(measured the same way over 20 comparisons: 19 announced). Like the rest of this paragraph,
the summary isn't spoken on Linux. Measured with WebKitGTK 2.54.3 and
Orca 51.2.

Until a WebKitGTK release changes this, passive notices on Linux are
visible on screen but not announced. Nothing else is affected: every
error and warning is spoken, because it takes focus, regardless of
platform.

---

### macOS: unverified-developer warning

The app is signed ad hoc (from `0.206.0`) but not with an Apple Developer ID,
and not notarized. The first time you open a copy downloaded with a web
browser, macOS says it "Not Opened. Apple could not verify..." (before
`0.206.0`, it said "is damaged and can't be opened" instead). This means
Apple hasn't checked the app - it doesn't mean a problem was found. Choose
**Done** (or **Cancel**, before `0.206.0`), then run this once in Terminal:
```sh
xattr -d com.apple.quarantine /Applications/ForskScope.app
```
See [Troubleshooting](troubleshooting.md#macos-forskscope-not-opened-or-is-damaged-before-02060).

---

### Windows: long path support

On Windows, paths longer than 260 characters may cause issues if long-path
support is not enabled. Enable it via Group Policy or the registry:
`HKLM\SYSTEM\CurrentControlSet\Control\FileSystem\LongPathsEnabled = 1`.

---

## Not limitations — intentional non-goals

The following are not planned features. They are out of scope by design:

- Cloud or network file access
- Git GUI (commit, branch, push)
- Plugin system
- AI-assisted merge
- Collaborative editing

See the [non-goals policy](https://github.com/forskscope/forskscope/blob/main/rfcs/notes/feature-completion-scope-control.md)
for the full list.
