# Troubleshooting

## Diagnosing startup problems

Run `forskscope --diagnostics` from a terminal before filing a bug report.
This prints platform information (OS, architecture, CPU count, app version,
Rust version) and exits without launching the UI. Copy the output into your
bug report — see
[Print platform diagnostics](../intermediate/cli.md#print-platform-diagnostics)
for an example of exactly what it prints.

---

## Linux: app fails to start — missing WebView library

**Symptom:** The app exits immediately with an error like:
```
error while loading shared libraries: libwebkit2gtk-4.1.so.0: cannot open
shared object file: No such file or directory
```

**Cause:** ForskScope uses Dioxus Desktop, which requires **WebKitGTK 4.1**
at runtime. Some distributions package only WebKitGTK 4.0 (`libwebkit2gtk-4.0`)
by default.

**Fix — Debian / Ubuntu:**
```sh
sudo apt-get install libwebkit2gtk-4.1-0 libgtk-3-0
```

If `libwebkit2gtk-4.1-0` is not found:
```sh
apt-cache search webkit2gtk
```
Look for a `4.1` variant. On Ubuntu 20.04 / Debian Bullseye you may need to
add a newer package source or use a distribution that ships WebKitGTK 4.1
(Ubuntu 22.04+, Debian Bookworm+).

**Fix — Fedora / RHEL / Rocky:**
```sh
sudo dnf install webkit2gtk4.1 gtk3
```

**Fix — Arch Linux:**
```sh
sudo pacman -S webkit2gtk-4.1 gtk3
```

---

## Linux: blank white window on launch

**Symptom:** The app opens but shows a blank white window; no content
appears.

**Possible causes and fixes:**

1. **NVIDIA GPU + Wayland / DMA-BUF issue.** Try disabling the DMA-BUF
   renderer:
   ```sh
   WEBKIT_DISABLE_DMABUF_RENDERER=1 forskscope
   ```
   If this fixes it, add the variable to your shell profile or create a
   wrapper script.

2. **Wrong WebKitGTK version.** Check which version is installed:
   ```sh
   pkg-config --modversion webkit2gtk-4.1
   ```
   If the command fails, WebKitGTK 4.1 is not installed. See the section
   above.

3. **Wayland compositor issue.** Try running under X11:
   ```sh
   GDK_BACKEND=x11 forskscope
   ```

---

## Linux: file picker dialog does not open

**Symptom:** Clicking **Open folder…** (in the Explorer's **⋯** menu), or any
action that opens a save/export file dialog, does nothing — or the app hangs
briefly and nothing appears. (ForskScope has no "Open files" button and does
not support drag-and-drop; every file and folder is chosen through the
Explorer or one of these dialogs.)

**Cause:** The file picker (`rfd`) uses the OS portal on Wayland and the
GTK file chooser on X11. Missing portal or XDG desktop portal services can
block it.

**Fix:**
```sh
# Install the portal service:
sudo apt-get install xdg-desktop-portal xdg-desktop-portal-gtk  # Debian/Ubuntu
sudo dnf install xdg-desktop-portal xdg-desktop-portal-gtk      # Fedora
```

Then restart your desktop session.

---

## macOS: "ForskScope" Not Opened (or "is damaged", before 0.206.0)

**Symptom:** the first time you open a copy downloaded with a web browser,
macOS says *"ForskScope" Not Opened. Apple could not verify "ForskScope" is
free of malware that may harm your Mac or compromise your privacy.*

**Cause:** this means Apple hasn't checked the app - it doesn't mean a
problem was found. From `0.206.0` it's signed ad hoc — not with an Apple
Developer ID, and not notarized — and macOS says this about any downloaded
app with no verified developer identity, signed or not. To be sure your
copy is the one we published, see
[Verifying your download](installation.md#verifying-your-download).

**Fix:** choose **Done**, not **Move to Trash**. Then run this once in
Terminal, and open ForskScope as usual:
```sh
xattr -d com.apple.quarantine /Applications/ForskScope.app
```

**Before `0.206.0`,** the bundle wasn't signed at all, and macOS showed a
different message instead — *"ForskScope" is damaged and can't be opened.
You should move it to the Trash.* with **Cancel** in place of **Done**;
the same `xattr` command fixes it.

---

## macOS: app crashes after macOS upgrade

If ForskScope was working before an OS upgrade and stops working after,
the WebView runtime may need to be reset. Try relaunching; if that does
not help, reinstall from the latest release.

---

## Windows: app does not start — WebView2 missing

**Symptom:** ForskScope shows a message box titled "ForskScope" saying the
Microsoft Edge WebView2 Runtime is not installed, and offering to open the
download page. Either button closes ForskScope (exit code 3) — there is
nothing to render into without the runtime.

**Cause:** Dioxus Desktop uses the Microsoft Edge WebView2 runtime on
Windows. ForskScope checks for it at every startup and reports this
specific case, rather than failing silently or opening a blank window.

**Fix:** Choose "Yes" on the message box, or download and install the
WebView2 Evergreen Runtime directly from
[Microsoft](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).
The "Evergreen Standalone Installer" is the easiest option.

---

## Windows: long path issues

If you see errors opening files in deep directory structures, enable long
path support:

1. Open **Group Policy Editor** (`gpedit.msc`).
2. Navigate to **Computer Configuration → Administrative Templates →
   System → Filesystem**.
3. Enable **Enable Win32 long paths**.

Or via PowerShell (as Administrator):
```powershell
Set-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" `
    -Name "LongPathsEnabled" -Value 1
```

---

## Settings reset after upgrading to 0.200.0–0.203.0

Versions 0.200.0 to 0.203.0 kept your settings and restored tabs one folder
too deep (a second `forskscope` folder inside the usual one), so after
upgrading they started with the default settings and no restored tabs.
0.204.0 through 0.206.x moved them back automatically the first time they
started; 0.207.0 onward no longer does this (F246, F248) — move them by
hand instead:

1. Quit ForskScope.
2. In the config folder listed below, look for a `forskscope` subfolder
   containing `settings.json`/`session.json`.
3. Move `settings.json` and `session.json` out of that subfolder, into the
   config folder itself, overwriting the files already there if you want
   the older ones back.
4. The now-empty `forskscope` subfolder can be deleted.

A portable copy is the same, inside its data folder: the files may be in a
`forskscope` subfolder there.

---

## A settings or session file from 0.165.0 or earlier is not read

0.207.0 onward, a settings or session file this old is left exactly as it
is — ForskScope starts with its defaults instead, and anything you change
this run is not saved unless you reset it from the dialog it shows (F248).

To bring such a file forward: install any version from 0.166.0 through
0.206.x once, let it start (which converts the file to the current
format), quit, then upgrade to the current version.

If you already chose **Reset** in that dialog, the old file was kept beside
the new one as `settings.json.reset.bak` (or `session.json.reset.bak`).
Quit, rename it back to `settings.json` (or `session.json`), replacing the
new file, then follow the steps above.

---

## Session not restored on restart

ForskScope saves open file comparison tabs, and which one was active, when
the tab list changes. Folder comparisons (Deep compare) are not saved, and
reopening them is not automatic — pick the folders again in the Explorer. If
a file comparison tab is not restored:

1. Check that the config directory is writable:
   - Linux: `~/.config/forskscope/`
   - macOS: `~/Library/Application Support/forskscope/`
   - Windows: `%APPDATA%\forskscope\`

2. Run `forskscope --diagnostics` to confirm the config path the app is
   using.

---

## Filing a bug report

Include:

- Output of `forskscope --diagnostics`
- Operating system and version
- Desktop environment (GNOME, KDE, etc.) and display server (Wayland / X11)
- How to reproduce the problem
- What you expected vs what happened

See [CONTRIBUTING.md](https://github.com/forskscope/forskscope/blob/main/CONTRIBUTING.md)
for the issue tracker link.
