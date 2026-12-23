# Handoff 155: the desktop entry is validated and matches the window

**RFC:** 095 (§5, the listing's files pass Flathub's checks). **Added 2026-12-23** by the
architect, after comparing our files with another team's first Flathub submission.
**Release:** `0.206.0` if it's ready before the cut; otherwise the next one.

## Why

The MetaInfo is already checked: `appstreamcli validate --strict` runs in CI, and
`xtask metainfo-release` checks the newest `<release>`. Two things the submission also relies on
are not checked:
1. **The desktop file is never validated.** `packaging/linux/io.github.forskscope.forskscope.desktop`
   has no `desktop-file-validate` step in CI.
2. **Nobody has checked that the window matches the desktop entry.** The file says
   `StartupWMClass=forskscope`. On Wayland a desktop shell matches a window to its entry
   through the window's app id. If that's `forskscope` and not the entry's name
   (`io.github.forskscope.forskscope`), the Flatpak's window can show a generic icon and fail to
   group under its launcher. We don't know what it is today.

## 1. Measure (no product change)

In the isolated session (`session.sh`, a demo folder pair, no keystrokes), with the app built
from `main`, record:
- **Wayland:** the window's `app_id` (`niri msg -j windows`);
- **X11:** `WM_CLASS` (`xprop -id <window>`, from `session.sh --backend x11`).

Also say where it comes from in our stack: tao/GTK's program name, and whether tao or
dioxus-desktop can set it. Quote the API if it exists. Include the XDG listing as always.

Then **recommend:** leave it, or set it, and to what. Weigh `StartupWMClass` (X11 grouping),
the AUR package's desktop entry and the Flatpak's. Remember that the settings folder must not
move: an app id change must not change where `settings.json` and `session.json` live. Check
that, don't assume it. **I decide before any product change.**

## 2. Add the desktop-file gate (do it now)

- A CI step next to the MetaInfo lint: `desktop-file-validate` on the desktop file, from the same
  digest-pinned `flatpak-builder-lint` image if it carries `desktop-file-utils` (say whether it
  does). Otherwise use a pinned alternative, and say which.
- **Warnings fail too,** the same as `--strict` for the MetaInfo. If the file has findings today,
  fix the file, and list each one.
- **Falsify:** add an unknown key (`Foo=bar`), and the step fails. Show both runs locally with
  the same command CI uses.

## Not in scope

- The Flathub manifest and `cargo-sources.json`: they're the owner's, and Flathub's AI policy
  applies.
- Any CI job that prepares Flathub updates. That's a later decision, after the listing is live.

## Checks

The full gate list, plus the new step run locally both ways.

**Reply:** `.git-exclude/review-request/237-desktop-entry.md`.
