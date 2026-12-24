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

## Closed (2026-12-24, review 398)

**Measured:**
- Wayland `app_id` is `forskscope`; X11 `WM_CLASS` is `"forskscope", "Forskscope"`. Both come
  from `g_get_prgname()`, because tao gets no `GApplication` id (that would make the app
  single-instance).
- In the Flatpak, `apply_flatpak_startup_changes` sets the program name to the app id, so the
  window matches the entry's file name there. That's read from the code, not run.
- The settings folders come from `dirs_next` and the literal `"forskscope"`, never from the app
  id.

**Decision:** leave `StartupWMClass=forskscope`. It's what makes the AUR install's window match,
and it's harmless in the Flatpak.

**The gate is pushed:** `desktop-file-validate` from the pinned image, where any output fails.
Today's file is clean, and both falsifications are shown. I changed the step to
`output=$(…) || status=$?`: under `bash -e`, the bare assignment would have ended the step
before printing the finding.

**For the owner's first Flatpak run:** confirm the window's `app_id` there
(`io.github.forskscope.forskscope`) and that the launcher groups it. That's a line for B4's
checklist.
