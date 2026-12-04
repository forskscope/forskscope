# Handoff 135 — F251: Tab stays inside an open dialog

**From:** architect. **Date:** 2026-12-04. **Release:** `0.205.0`
(owner, 2026-12-04).
**RFC:** `rfcs/done/009-settings-theme-localization-accessibility.md`,
which promises "Modal focus is trapped until closed" and lists "Modal
focus trap works" among its checks. **Register:** F251. Read its row and
review 269 §2 first.

**The defect:** no dialog keeps keyboard focus. All 20 are `div`s with
`role="dialog"` and `aria-modal="true"`. `aria-modal` tells a screen
reader the rest is inert, but it doesn't stop `Tab`. In Settings, `Tab`
from *Close* (its last control) focuses the window behind the dialog.

## 1. The design

**Make the content behind the dialog `inert`,** rather than catching keys:
- **The app's main content** (everything but the dialog layer and the
  permanent notice regions) gets the `inert` attribute while any dialog
  is open, and loses it when the last one closes.
- **An inert subtree can't be focused, clicked or reached by a screen
  reader.** `Tab` then has nowhere to go but the dialog's own controls,
  and wraps within them. No key handler and no list of focusable elements
  to keep in sync.
- **One place:** wherever the app decides "a dialog is open"
  (`store.modal`, and the recovery dialogs), not in each of the 20
  dialogs.
- **The permanent notice regions stay outside the inert subtree** (F241).
  Measure whether they're still announced while a dialog is open; don't
  claim it either way. If `aria-modal` is what hides them, say so with the
  evidence. Removing `aria-modal` would be my decision, in the next round.
- **Unchanged:** each dialog's initial focus (F69, RFC-087's safe-action
  rule), `Escape` closing (RFC-060), and the global key gate while a
  dialog is open.

## 2. Measure first

**Does each engine support `inert`?**
- **WebKitGTK:** the version CI and the AUR build use;
- **WebView2:** Windows CI;
- **WKWebView:** macOS CI.

A one-line probe of `HTMLElement.prototype.hasOwnProperty('inert')` in
the existing layout-probe build is enough. **If any engine lacks it,
stop and report before building.**

## 3. Then build, one commit each

1. **The `inert` switch** in one place, with a unit test of the decision
   (dialog open → inert; last dialog closed → not).
2. **The guide:** where it describes dialogs or the keyboard, one
   sentence that `Tab` stays inside an open dialog. Only if the guide
   says something about dialog focus today; don't add a section.

## Show

- §2's support table.
- **A live keyboard check, Linux** (the keyboard is under test, so keys
  are allowed, with a focus check before each key by `find_descendant`
  with the focused state). Settings open:
  - `Tab` from *Close* lands on Settings' first control;
  - `Shift+Tab` from the first control lands on *Close*;
  - **falsified:** without the `inert` switch, the same `Tab` lands
    behind the dialog (today's behaviour, review 269's screenshot).
- **The same check on one other dialog,** a confirmation dialog (for
  example closing a tab with unsaved changes).
- **Windows:** the same `Tab` and `Shift+Tab` checks through the existing
  Windows CI harness, if it can send keys there. Otherwise say so, and
  give the unit test and the support probe as the evidence.
- **The notice regions** while a dialog is open (§1): what AT-SPI
  reports, measured.
- `layout-check`, `contrast` and CI green, Windows GNU clippy included.
  Test names diffed. **The home folders after the live run.**

## Gates

The standard set, `xtask`'s own `fmt --check` included. **The register is
mine.** `git log origin/main..main` before every push. **Unready work
stays on a local branch.** Reply files take a round suffix.

Reply in `.git-exclude/review-request/223-dialog-focus.md`.
