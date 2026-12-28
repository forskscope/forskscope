# Settings Reference

Open Settings via the **Settings** button at the right end of the tab bar.
Close Settings with **Esc**, the **Close** button, or by clicking outside
the dialog.

---

## Appearance

### Text size

| Value | Description |
|-------|-------------|
| **100%** (default) | The standard size. |
| 125%, 150%, 175%, 200% | Enlarges the whole app — text, controls, click targets and the code panes — on top of whatever your system's own text size already does. |

This is relative, not absolute: it adds to your system's own text-scaling
setting rather than replacing it, so two people with different system
settings who both pick the same ForskScope text size still see different
final sizes, each scaled from their own system's.

*Diff font size* (below) still sets the code panes' size relative to the
rest, as it always has.

Changes take effect immediately. Also adjustable without opening Settings:
**Ctrl+=**/**Ctrl++** (larger), **Ctrl+-** (smaller), **Ctrl+0** (reset to
100%) — see the [Keyboard Reference](../intermediate/keyboard.md#text-size).

### Theme

| Value | Description |
|-------|-------------|
| **System** | Light or Dark, following your system's light/dark setting, and switching when it changes. |
| **Dark** | Dark background, light text. Suitable for low-light environments. |
| **Light** | Light background, dark text. |
| **Night** | Deeper blacks. |

*System* is offered on **Windows**, and on **Linux** desktops that provide
the standard settings service (GNOME and KDE do, and so does the Flatpak).
It isn't offered on macOS yet. A new install starts on *System* where it is
offered, and on *Dark* elsewhere. A theme you have already chosen is kept.

If *System* was chosen on a computer that offers it, and the same settings
are used where it isn't (for example a portable copy), the list shows
*System (not available here; Dark is used)*, and your choice is kept for the
next time it is available.

Changes take effect immediately.

**The window's title bar follows this choice too, not only the content:**

| Platform | What follows |
|----------|--------------|
| **Windows** | The title bar, through the system's own dark title bar. |
| **macOS** | The window's appearance. |
| **Linux, GTK's own title bar** (client-side — GNOME, and the Flatpak) | Follows, and so do GTK-drawn dialogs (for example the file picker). |
| **Linux, a title bar the desktop draws itself** (server-side — KDE by default) | Stays as the desktop draws it; the app has no title bar of its own to change there. |

### Contrast

| Value | Description |
|-------|-------------|
| **Standard** (default) | The usual contrast, which meets WCAG AA in every theme. |
| **High** | Stronger contrast: all text at 7:1 or more, field and button edges and the diff's marks at 4.5:1 or more, a thicker focus ring, and disabled buttons with a dashed edge. |
| **System** | *High* when your system asks for more contrast, otherwise *Standard*. |

Combines with every theme and color-vision choice. Changes take effect
immediately.

### Color vision

| Value | Description |
|-------|-------------|
| **Standard** (default) | Today's diff colors. |
| **Red–green safe (blue and orange)** | Removed lines and marks use orange, added lines and marks use blue, and replaced lines use a muted teal, instead of red, green and amber — distinguishable under deuteranopia and protanopia, the common forms of red–green color vision deficiency. |

Combines with every theme — it is a second, independent choice beside
*Theme*, not a fourth theme. Changes take effect immediately. Every change is
still marked with a `+`/`−`/`=`/`≠` glyph as well as color, in both
palettes, so color is never the only cue.

### Diff font size

Pixel size for text in the diff panes. Range: 8–32 px. Default: 14.

Only the diff panes are affected — the UI chrome (toolbar, tabs, status bar)
is not.

### Diff font family

Font family used in the diff panes. Five presets:

| Preset | Font stack |
|---|---|
| **Monospace (default)** | System default fixed-pitch (`ui-monospace, monospace`) |
| **Sans-serif** | System default proportional (`system-ui, sans-serif`) |
| **Serif** | System default serif (`Georgia, serif`) |
| **Courier New** | Classic fixed-pitch (`Courier New, Courier, monospace`) |
| **Consolas / Menlo** | Developer fixed-pitch (`Consolas, Menlo, monospace`) |

Changes take effect immediately. The UI chrome is unaffected.

---

## Language

| Value | Description |
|-------|-------------|
| **English** (default) | English interface. |
| **日本語** | Japanese interface. All labels, buttons, dialogs, and notices are translated. |

Changes take effect immediately across all open workspaces.

---

## Advanced settings

Click **▸ Advanced** at the bottom of the Settings dialog to reveal advanced
options. Click **▾ Hide advanced** to collapse them again.

The following settings are inside the Advanced section.

### Enable binary comparison

When **off** (default), binary files (detected by NUL-byte sniff) cannot be
opened for comparison. They appear in the Explorer with a `bin` badge and are
non-actionable.

When **on**, binary files can be compared using a hex-dump preview. Because
binary diffs are often voluminous and rarely meaningful, this is off by default.
The comparison runs asynchronously so the app does not freeze on large binaries.

### Explorer layout

Controls how entries are displayed in the two-pane Explorer.

| Value | Behavior |
|---|---|
| **Aligned** | Same-name entries share a row across panes; spacer rows fill gaps where one side is missing. The panes scroll together. |
| **Compact (no spacer rows, default)** | Each pane packs its own entries, and row *n* shows each pane's *n*-th entry; the two are not the same entry. The panes scroll together. This is the default for new installs. Existing installs keep the layout they have. |

### Remember Explorer directories

**On** (the default): the Explorer reopens the last directory shown in each
pane. **Off**: it always starts at your home directory, and turning the setting
off forgets the stored locations so they are not kept on disk.

### Context lines

Number of unchanged lines shown above and below each change before the rest
collapses.

| Value | Behavior |
|-------|-----------|
| **0 (show all)** | Never collapse — show the entire file. |
| **3 (default)** | Three lines of context on each side of a change. |
| **5** | Five lines. |
| **10** | Ten lines. |

Click any `···` divider in the diff to expand a collapsed region.

---

### Ignore patterns

These filters apply to the Explorer tree and to **folder comparison** (Deep
Compare, and the Explorer's quick folder check). A directory that matches is not
entered and does not appear; a file that matches is not listed. Both sides use
the same rules, so an ignored entry that exists on one side only is not reported
as a difference — two checkouts that differ only inside `.git` compare as
identical once `.git` is ignored.

A change takes effect immediately: the Explorer panes reload under the new rules
(an expanded tree collapses back to its root) and an open folder comparison
re-scans. **Opening a specific file always compares it**, whatever the ignore list
says.

#### Ignore file extensions

A comma-separated list of extensions to hide (no leading dot required). Example:

```
o, class, tmp, pyc
```

Matching is case-insensitive.

#### Ignore directory names

A comma-separated list of directory names or glob patterns (using `*` as a
wildcard) to hide. Example:

```
target, node_modules, *.cache, __pycache__
```

#### Hide hidden files

Off by default — hidden entries (dotfiles such as `.gitignore` and `.env`, plus
folders like `.github`) are shown and are part of every comparison. Turn this on
to exclude them from the Explorer tree **and** from folder comparison, the same
way the two filters above do: an entry that matches is treated as absent on both
sides, so a pair that differs only in a hidden file or folder compares as
identical once this is on.

On Windows, this also excludes entries carrying the filesystem's own hidden
attribute, whether or not their name starts with a dot.

---

### Compare profiles

A profile stores a combination of diff options and an algorithm choice.
Selecting a profile in Settings makes it the default for new comparisons.
Open tabs are unaffected; change their options directly in the toolbar's
**More ▼** section.

**Built-in profiles (read-only):**

| Profile | Algorithm | Ignore whitespace | Ignore case |
|---------|-----------|-----------|-------------|
| **Exact (default)** | Myers | — | — |
| **Ignore whitespace** | Myers | ✓ | — |
| **Ignore case** | Myers | — | ✓ |
| **Histogram** | Histogram | — | — |

Built-in profiles cannot be deleted (no **×** button).

**Adding a custom profile:**

1. Click **+ New profile** at the bottom of the profile list.
2. Enter a name.
3. Check **Ignore whitespace**, **Ignore case**, and/or **Ignore line-ending
   differences (CRLF/LF)** if desired. The line-ending option treats CRLF and
   LF as equal; it does not hide any other difference.
4. Pick an algorithm.
5. Optionally, open **More options ▸** to set when character-level
   highlighting turns on for comparisons opened under this profile — see
   [Inline (character-level) diff](../intermediate/diff-options.md#inline-character-level-diff).
6. Click **Add**.

The profile is saved immediately and appears in the list.

**Deleting a custom profile:** click the **×** button next to its name.

---

## About and Diagnostics

The **ℹ About** button in the Settings dialog's own header opens the About
dialog. It shows:

- Version
- Rust (the `rustc` version it was built with)
- OS
- Arch
- CPUs (logical processor count)

A **Check for updates** button checks the latest release and offers to open
its release page (or points you to your AUR helper / the Microsoft Store,
depending how you installed it). Click **Copy diagnostics** to copy this
information to the clipboard for use in bug reports.

---

## Where your settings and session are stored

ForskScope keeps two small JSON files in your platform config directory
(typically `~/.config/forskscope/` on Linux, `%APPDATA%\forskscope\` on
Windows): `settings.json` for everything on this page, and `session.json` for
your open tabs (see [My session was not restored](faq.md#my-session-was-not-restored-after-restarting)).
Both files stay on this computer — nothing here is uploaded.

A batch copy's restore manifest goes in your platform data directory instead
(typically `~/.local/share/forskscope/manifests/` on Linux,
`%APPDATA%\forskscope\manifests\` on Windows) — see [Deep compare
mode](directory-compare.md#deep-compare-mode) for what it records.

Running with `--data-dir` or `--private` changes where these files live, or
whether they are read and written at all — see [Running
portably](installation.md#running-portably).

If one of these files can't be used as-is — it was written by a newer version
of ForskScope, or it's unreadable/corrupted — a dialog appears at startup
instead of silently falling back to defaults. What it offers depends on why:

| Situation | What you see |
|---|---|
| File is from a newer ForskScope version | **Exit**, or **Continue with defaults** for this session. The file itself is left untouched — a future version can still read it. |
| File is unreadable/corrupted | **Continue with defaults**, or **Reset and back up**, which backs up the unreadable file (as `<name>.reset.bak`, next to the original) before writing a fresh one. |

Either way, until you choose an action, nothing you change in that session is
saved — the dialog says so explicitly. Choosing **Continue…** lets you keep
using ForskScope for the session without touching the file on disk; closing
and reopening will show the same dialog again until the underlying file is
fixed, replaced, or reset.

**Downgrading ForskScope:** if you install an older version after having run a
newer one, the older version will not understand the current file format and
will show the "newer version" dialog above. Your settings/session are not
lost — install the newer version again to read them, or use **Reset and back
up**/reinstall to start fresh.

**A settings or session file written by ForskScope 0.165.0 or earlier is not
read** (0.207.0 onward, F248) — see
[troubleshooting](troubleshooting.md#a-settings-or-session-file-from-01650-or-earlier-is-not-read)
for how to bring it forward.
