# Accessibility

## Text size

Settings → *Text size* enlarges the whole app: text, controls, click
targets and the code panes together. It adds to whatever your system
already does. See [Settings → Text size](settings.md#text-size) for the
setting, and the [Keyboard Reference](../intermediate/keyboard.md#text-size)
for **Ctrl+=**/**Ctrl++**/**Ctrl+-**/**Ctrl+0**.

### Your system's own text size

On **Windows** (*Settings → Accessibility → Text size*) and on **GNOME in a
Wayland session** (*Large Text*, or `text-scaling-factor`), your system's
text size already applies to ForskScope by itself. ForskScope's *Text
size* adds to it.

Other systems and desktops haven't been checked. If your system's text
size doesn't seem to reach ForskScope, use ForskScope's *Text size*: it
works the same everywhere.

---

## Contrast and text

In every theme and color-vision option:
- text meets the WCAG AA contrast minimum of 4.5:1;
- the edges of fields and buttons meet 3:1;
- no text is smaller than 12 px.

A check in the project's build verifies this on every change. Disabled
buttons are the exception, as WCAG allows: they are dimmed on purpose.

For more, choose [Settings → Contrast → High](settings.md#contrast), or
*System* to follow your system's contrast setting.

### Windows contrast themes

Under a Windows contrast theme, Windows replaces the app's colors with the
theme's own. Changed lines then keep a bar in the theme's highlight color
beside their line numbers, as well as their `−`/`+` marks.

---

## Light and dark

[Settings → Theme → System](settings.md#theme) follows your system's
light/dark setting, on Windows and on Linux desktops with the standard
settings service.

---

## Less motion

When your system asks for reduced motion, the loading spinners stop turning.
Their progress is still shown in words. There is no setting for this in
ForskScope: it follows the system on Windows, macOS and Linux.

---

## Color vision

See [Settings → Color vision](settings.md#color-vision): a red–green-safe
diff palette, and every change is marked with a glyph as well as color, in
both palettes.

## Screen readers

Every control has a name a screen reader can read, and the whole app works
from the keyboard (see the [Keyboard reference](../intermediate/keyboard.md)).

**Errors and warnings are spoken everywhere.** An error or a warning (for
example, an unrecognized encoding replaced with UTF-8, or a failed save)
briefly takes keyboard focus when it appears, with its own *Dismiss*
button named and described by the message — so your screen reader speaks
it, on every platform, Linux included. Escape, or *Dismiss*, closes it and
returns focus exactly where it was; anything you were typing is kept.

**Other notices — a success or an informational message — stay passive**
(the number of search matches, the Explorer's status, a change to an
ignore list, "Large file — inline diff disabled."): they never take focus,
so you can keep typing or navigating right through one. **Not yet on
Linux:** the web engine ForskScope uses there (WebKitGTK) doesn't pass
the accessibility event any form of that region needs, so Orca stays
silent for these specifically — focus-taking messages are unaffected.
**On Windows, success and information notices are spoken** while
ForskScope is the active window, which it is whenever you're working in
it (measured with the shipped app through UI Automation, three runs out
of three). **The search-match count and a change to an ignore list are
spoken too, measured the same way** (three runs out of three each). **The Explorer announces two results: a folder's, once you rest on it,
and *Verify*'s; on Windows both are spoken, measured the same way
(three runs out of three each).** The results the Explorer finds by
itself as the list loads are announced as one summary once every file in
that pass has a result (for example "Files compared — 3 different, 10
identical"), not read out file by file; on Windows, not yet measured.
Moving to a row with ↓ or ↑ still reads its own name and status together,
for example "report.txt, Different" — a failed file row names the reason
instead, for example "report.txt, Comparison failed: you don't have
permission to read the left file". See
[Known limitations](known-limitations.md#linux-passive-notices-arent-spoken-by-screen-readers).
