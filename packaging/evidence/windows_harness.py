#!/usr/bin/env python3
"""M5-A/M5-B: Windows evidence harness for P01, P02, P04, P05, P06, P08,
P09, P10, P12 (RFC-078).

Windows counterpart to `linux_harness.py`. Same falsifiability contract
(`--break`), same CLI shape - but driven through Windows UI Automation
(UIA) via `pywinauto` instead of AT-SPI, because there is no AT-SPI on
Windows and no Xvfb/X11 story either: `windows-latest` GitHub Actions
runners provide a real interactive desktop session, so (per the M5-A
handoff) launches here should just work without any virtual display
machinery.

M5-B adds P04, P05, P06, P08, P12 - the interaction cases. See each
function's docstring for its own reasoning; three module-wide notes that
apply across several of them:

- **P04's keyboard path is not exercised** (M5-B handoff §3): only the
  mouse path (UIA Invoke on "Use this change") is demonstrated here. The
  Enter-key shortcut is a raw `onkeydown` listener with no bound UI
  element for any accessibility API to invoke, on any platform - see
  `p04`'s docstring.
- **P08/P12 use the CI runner's real (but disposable) `%APPDATA%\\forskscope`
  directory directly, not an environment-variable override.**
  `dirs_next::config_dir()` resolves via the Win32
  `SHGetKnownFolderPath` API on Windows, which reads the registry/user
  profile - not the `APPDATA` process environment variable - so setting
  `APPDATA` on the launched subprocess would not actually redirect
  anything (unlike POSIX platforms, where `dirs`/`dirs_next` does honor
  the environment). On a `windows-latest` runner the whole VM is thrown
  away after the run, so there is no real user's config to protect;
  using the real profile directory and clearing it between launches
  (`clear_config_dir`) gives the same practical isolation the M5-B
  handoff's phrasing asks for, empirically resolving what that handoff
  flagged as something to confirm rather than assume.
- **Settings dialog controls have no `aria-label`** (`Theme`/`Language`
  `<select>`s sit next to a plain sibling `<span>`, with no
  `<label for>`/`aria-labelledby`), so this harness locates them
  ordinally (first `ComboBox` = Theme, second = Language) rather than by
  accessible name - a real, reported limitation, not an assumption papered
  over.
- **P12's tab auto-save finding**: a real `forskscope.exe` process
  launched with two CLI arguments (`forskscope.exe <left> <right>`) was
  observed, on real CI, to never write its newly-opened tab to
  `session.json` at all - not once, within `LAUNCH_TIMEOUT_S` of the
  diff fully rendering, against a config directory cleared immediately
  beforehand (so no earlier launch's file could be mistaken for a fresh
  one) and polled *while the process stayed alive* (ruling out a race
  with this harness's own `terminate()`). `app.rs`'s reactive
  `use_effect(move || { store.tabs.read(); save_session(&store); })`
  is the mechanism that's supposed to do this - its own doc comment
  (review 041 C1) explicitly says a CLI launch's `open_compare` should
  trigger it. Not fixed here (no product behaviour changes), and `p12`
  no longer depends on it: it seeds `session.json` by constructing the
  v2 envelope directly instead of launching-and-waiting for an
  autosave. Reported as a real finding, not silently routed around.

P06 also deviates from a literal reading of "two tabs": it uses two
independent `forskscope.exe` processes rather than two tabs of one
running instance, because opening a second comparison in-app depends on
Explorer's file-tree row selection - the same `role="row"` UIA-control-type
question `windows-11.md`'s P02 section already flagged as unresolved and
explicitly deferred to settle before M5-C's P03. The M5-B handoff
explicitly allows either approach ("whichever is achievable, document
which you did"); see `p06`'s docstring.

Why `pywinauto`, not a `.ps1` harness: the handoff's falsifiability
requirement and the AT-SPI-derived Linux harness both depend on walking an
accessible tree and invoking a button's action directly (not synthesizing
mouse/keyboard input) - `pywinauto`'s UIA backend exposes exactly that
(`element.invoke()`, the Invoke pattern), plus a real Python process/tree
model that mirrors `linux_harness.py`'s structure closely enough to keep
the two harnesses easy to compare. A `.ps1` rewrite would either shell out
to the same UIA COM interfaces with far more ceremony, or fall back to
`SendKeys`-style synthetic input - the exact class of flakiness the Linux
handoff notes explicitly steers away from.

Content-based readiness, not row-count: `linux_harness.py`'s P02/P09
readiness condition polls until the AT-SPI tree has *exactly* 7 "table
row" accessibles per pane (F57's pinned fixture shape), because AT-SPI's
role naming happens to expose ARIA `role="row"` as a distinctly countable
"table row" role. Windows UIA's mapping of a bare, table-less
`role="row"` div (this app's rows are not inside an ARIA `role="table"`
ancestor) to a specific, reliably-countable UIA control type is not
something this harness assumes - counting a guessed control type would
be one accessibility-mapping quirk away from silently under- or
over-counting, with no way to tell from CI output alone. Instead, this
harness asserts that every one of the fixture's eight distinguishing line
tokens (`alpha`, `old-line`, `new-line`, `gamma`, `delete-line`,
`epsilon`, `zeta`, `insert-line`) is present somewhere in the rendered
accessible tree's text - a real, specific, fixture-tied content check
(not "a landmark exists"), just expressed as presence-of-content rather
than a row tally. This is a deliberate, reported deviation from exact
structural parity with the Linux harness; see the M5-A Windows report for
the reasoning.

Usage:
  windows_harness.py p01 <binary>
  windows_harness.py p02 <binary>
  windows_harness.py p04 <binary>
  windows_harness.py p05 <binary>
  windows_harness.py p06 <binary>
  windows_harness.py p08 <binary>
  windows_harness.py p09 <binary>
  windows_harness.py p10 <binary>
  windows_harness.py p12 <binary>

Falsifiability (`--break`): each case accepts an optional `--break` flag
that deliberately breaks the condition it checks, to demonstrate the
assertion is not vacuous. See each case function's docstring for exactly
what it breaks. `--break` never touches product source; it only changes
what the harness expects to see.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
from datetime import datetime, timezone
from pathlib import Path

# PowerShell's default console codepage on windows-latest is cp1252, not
# UTF-8 - a plain print() of accessible text containing a non-cp1252
# character (e.g. an icon glyph or the "↔" this module's own
# rowprobe hit on its first CI run) raises UnicodeEncodeError and aborts
# the whole case before its real output prints. Reconfigured once, up
# front, for every case - not just rowprobe - since any case's
# debug_dump()/collect_texts() could hit the same wall on accessible text
# this harness doesn't control the content of.
# Also forced to line-buffering: PowerShell's captured-output ordering
# otherwise interleaves a block-buffered stdout with an unbuffered
# stderr out of chronological order (observed on scrollprobe's first CI
# run - a stderr FAIL line appeared before the stdout diagnostic dump
# that logically preceded it, though it did run first).
for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        _stream.reconfigure(encoding="utf-8", errors="backslashreplace", line_buffering=True)

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
SETTINGS_V2_FIXTURE = REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/settings-v2.json"

LAUNCH_TIMEOUT_S = 60
READY_TIMEOUT_S = 60
POLL_INTERVAL_S = 0.5

FIXTURE_TOKENS = [
    "alpha",
    "old-line",
    "new-line",
    "gamma",
    "delete-line",
    "epsilon",
    "zeta",
    "insert-line",
]


# ── pywinauto plumbing ───────────────────────────────────────────────────────


def _app_module():
    """Import pywinauto lazily so `--help`-style usage errors on non-Windows
    dev machines don't require the dependency to be installed at all."""
    from pywinauto import Application  # noqa: PLC0415

    return Application


def connect(pid, timeout_s=LAUNCH_TIMEOUT_S):
    """Connect pywinauto's UIA backend to the process `pid`'s top-level
    window, retrying against `timeout_s` - the window frequently does not
    exist yet at the moment the process is spawned (WebView2/COM/first-run
    initialisation), exactly analogous to `find_app`'s retry loop in
    `linux_harness.py` and `render_check.py`'s F57 finding that the first
    poll after spawn is not a reliable moment to look."""
    Application = _app_module()
    deadline = time.monotonic() + timeout_s
    last_exc = None
    while time.monotonic() < deadline:
        try:
            app = Application(backend="uia").connect(process=pid, timeout=1)
            win = app.top_window()
            win.wait("exists", timeout=1)
            return app, win
        except Exception as exc:  # noqa: BLE001 - broad: many distinct pywinauto/COM exceptions can fire here
            last_exc = exc
            time.sleep(POLL_INTERVAL_S)
    raise RuntimeError(f"could not connect to pid {pid} within {timeout_s}s: {last_exc}")


def invoke(elem):
    """Trigger a control's primary action via UIA's Invoke pattern - the
    Windows analogue of `linux_harness.py`'s `Atspi.Action.do_action`, and
    for the same reason: it calls the control's handler directly through
    the accessibility layer, with no dependency on window focus, screen
    position, or synthesized mouse/keyboard input. Falls back to a real
    synthesized click (`click_input`) only if the control does not expose
    an Invoke pattern, and reports which path was used so that fallback
    use is visible rather than silent.
    """
    try:
        elem.invoke()
        return "invoke-pattern"
    except Exception:  # noqa: BLE001 - fall through to the synthesized-click path
        elem.click_input()
        return "click-input-fallback"


def is_enabled(elem):
    try:
        return bool(elem.is_enabled())
    except Exception:  # noqa: BLE001 - if the property can't be read, don't block on it here
        return True


def has_keyboard_focus(elem):
    """Reads UIA's `HasKeyboardFocus` property directly off the raw COM
    element (`element_info.element`, the same escape hatch
    `_combo_readback`'s `iface_value.CurrentValue` already uses for a
    property pywinauto's wrapper doesn't surface a dedicated method for) -
    a pure accessibility-tree read, no input synthesized. Used by P11's
    modal-focus-position check: RFC-078 asks whether a destructive
    modal's focus *starts* on the safe/cancel action, which is answerable
    this way with nothing to invoke or click."""
    try:
        return bool(elem.element_info.element.CurrentHasKeyboardFocus)
    except Exception:  # noqa: BLE001
        return None


def collect_texts(win):
    """Flatten every descendant's own accessible text (`window_text()`,
    which pywinauto's UIA backend backs with the control's Name property -
    the same property WebView2 derives from `aria-label`/rendered text)
    into a list. Equivalent in purpose to `linux_harness.py`'s recursive
    name/description/Text-interface walk, just via UIA's flat
    `descendants()` rather than a hand-rolled recursive walk over AT-SPI's
    child API."""
    texts = []
    try:
        t = win.window_text()
        if t:
            texts.append(t)
    except Exception:  # noqa: BLE001
        pass
    try:
        descendants = win.descendants()
    except Exception:  # noqa: BLE001 - pywinauto's own wrapper construction can raise
        # (observed: KeyError in UiaMeta.control_type_to_cls for a descendant
        # whose control_type pywinauto's own map doesn't recognize) building
        # the list itself, before any per-node read - must not abort the
        # whole scan any more than an unreadable single node does below.
        descendants = []
    for d in descendants:
        try:
            t = d.window_text()
        except Exception:  # noqa: BLE001 - a single unreadable node must not abort the whole scan
            continue
        if t:
            texts.append(t)
    return texts


def debug_dump(texts, limit=80):
    """Print a bounded sample of collected accessible text to stderr on a
    FAIL path - the only way to diagnose a UIA content-search miss from CI
    log output alone, without a separate ad hoc tree-dump run."""
    print(f"  ({len(texts)} accessible text nodes collected; sample follows)", file=sys.stderr)
    for t in texts[:limit]:
        print(f"    {t!r}", file=sys.stderr)
    if len(texts) > limit:
        print(f"    ... ({len(texts) - limit} more, truncated)", file=sys.stderr)


def find_by_text_containing(win, substring):
    """First descendant (or the window itself) whose own text contains
    `substring` - the Windows analogue of `find_by_name_containing`."""
    try:
        if substring in (win.window_text() or ""):
            return win
    except Exception:  # noqa: BLE001
        pass
    for d in win.descendants():
        try:
            t = d.window_text()
        except Exception:  # noqa: BLE001
            continue
        if t and substring in t:
            return d
    return None


def find_exact(win, text, control_type=None):
    """First descendant (or the window itself) whose own text equals
    `text` exactly - stricter than `find_by_text_containing`, needed
    wherever a substring match risks hitting more than one control (e.g.
    a toolbar "Save" button and a modal's own "Save" button coexist in
    the accessible tree at the same time, since Dioxus keeps the tab
    behind a modal mounted). `control_type` narrows the UIA ControlType
    string (e.g. "Button", "Edit", "ComboBox") when supplied, which both
    disambiguates further and avoids walking irrelevant nodes."""
    try:
        candidates = (
            win.descendants(control_type=control_type)
            if control_type
            else win.descendants()
        )
    except Exception:  # noqa: BLE001
        candidates = []
    for d in candidates:
        try:
            t = d.window_text()
        except Exception:  # noqa: BLE001
            continue
        if t and t.strip() == text:
            return d
    return None


def find_deep_row_by_name(win, entry_name, status_text):
    """A Deep Compare row (`deep_compare.rs`'s `DeepRow`) by its EXACT
    accessible name - round 3 (handoff 146, review 416): the row's own
    `aria_label` is `"{path}, {status}"`, distinct from
    `find_row_in_pane_by_name` below (which scopes an *Explorer* pane's
    rows by AutomationId - Deep Compare's rows carry no such id). Every
    row's name already differs by path+status, so an exact match alone is
    unambiguous."""
    return find_exact(win, f"{entry_name}, {status_text}")


def find_pane_group(win, side):
    """The pane's own `role="group"` `PathBar` wrapper (`dir_pane.rs`),
    found by its accessible name - always `"{side} pane — {folder}"`
    (`group_label`, `dir_pane.rs`'s own `format!`, never a bare
    `"{side} pane"`), so a prefix match is required, not an exact one."""
    try:
        candidates = win.descendants(control_type="Group")
    except Exception:  # noqa: BLE001
        candidates = []
    prefix = f"{side} pane"
    for d in candidates:
        try:
            name = d.window_text() or ""
        except Exception:  # noqa: BLE001
            continue
        if name == prefix or name.startswith(f"{prefix} "):
            return d
    return None


def find_row_in_pane_by_name(win, side, entry_name):
    """Round 3 (handoff 146, review 414): a row by its EXACT accessible
    name (`row_accessible_name`, `format!("{{name}}, {{status}}")` -
    `forskscope-ui-logic`), scoped to `side` by its own UIA
    AutomationId prefix - **not** `find_pane_group`, whose own docstring
    already says it: that group is the PathBar wrapper only
    (`dir_pane.rs:349-352` - Back/Forward/Up/path), never the rows, so
    scoping a row search to it always returns `None`. The same
    AutomationId convention `f257`'s own `_f257_side_of_automation_id`
    already uses (`tree-row-l-`/`tree-row-r-`, `tree.rs`'s `row_dom_id`).

    `p07`'s fixture browses the same shared folder in both panes, so the
    identical entry (e.g. `left_root`) renders a row in *both* panes at
    once - a window-wide search, by substring or even by exact name, can
    land in the wrong pane. Only a prefix of `"{entry_name}, "` is
    required for the name (the status half is whatever tier the digest
    scan happens to be at, not fixed)."""
    aid_prefix = "tree-row-l-" if side == "Left" else "tree-row-r-"
    name_prefix = f"{entry_name}, "
    try:
        candidates = win.descendants()
    except Exception:  # noqa: BLE001
        candidates = []
    for d in candidates:
        try:
            aid = d.element_info.automation_id or ""
        except Exception:  # noqa: BLE001
            continue
        if not aid.startswith(aid_prefix):
            continue
        try:
            t = d.window_text()
        except Exception:  # noqa: BLE001
            continue
        if t and t.startswith(name_prefix):
            return d
    return None


def _dump_tree_rows(win):
    """Diagnostic for a pick-step timeout (round 7, handoff 146, review
    424): every element whose AutomationId starts with "tree-row-" (both
    panes' Explorer rows, `tree.rs`'s `row_dom_id`), its AutomationId and
    its current accessible name - printed instead of guessing whether the
    rows are missing or just mid-rename from the digest scan."""
    try:
        candidates = win.descendants()
    except Exception:  # noqa: BLE001
        candidates = []
    for d in candidates:
        try:
            aid = d.element_info.automation_id or ""
        except Exception:  # noqa: BLE001
            continue
        if not aid.startswith("tree-row-"):
            continue
        try:
            name = d.window_text()
        except Exception:  # noqa: BLE001
            name = "<unreadable>"
        print(f"    {aid}: {name!r}", file=sys.stderr)


def find_pane_more_buttons(win):
    """Both panes' "More" (⋯) buttons, scoped by each pane's own
    `role="group"` aria-label ("Left pane …"/"Right pane …") when the UI
    Automation tree exposes it - the Windows analogue of
    `linux_harness.py`'s `navigate_pane_to` pane-group scoping (review
    302/handoff 146 round 4 item 4: document order "isn't screen
    position", but a real group scope, where available, is stronger
    still). Falls back to plain DOM order (left pane first) - this
    function's own pre-F185 "✎"/"⌂" lookups' convention
    (`edit_buttons[:2]`, `home_buttons[0]`) - if either pane's own group
    can't be found, so callers already relying on that ordering keep
    working. F185 moved Home folder/Open folder/Edit path out of their
    own standalone buttons into this "More" menu (`dir_pane.rs`), on both
    platforms - the same shared Dioxus markup, just rendered through UI
    Automation here instead of AT-SPI."""
    left_group = find_pane_group(win, "Left")
    right_group = find_pane_group(win, "Right")
    if left_group is not None and right_group is not None:

        def more_in(group):
            try:
                return [
                    b for b in group.descendants(control_type="Button") if (b.window_text() or "") == "More"
                ]
            except Exception:  # noqa: BLE001
                return []

        left_more = more_in(left_group)
        right_more = more_in(right_group)
        if left_more and right_more:
            return [left_more[0], right_more[0]]
    return [b for b in win.descendants(control_type="Button") if (b.window_text() or "") == "More"]


def measure_pane_rows(win):
    """Round 5 (handoff 146 item 2, F257/review 304): settles the exact
    question this module's own header left open - what UI Automation
    control type a bare, table-less `role="row"` div (`dir_pane.rs`'s
    `.tree-row`) actually maps to here, and whether a listed directory
    produces rows with no name (F257: "a row's UI Automation name is
    empty on Windows", reply 226e) or produces no rows at all.

    Round 6 (review 306): the first version scoped this to
    `find_pane_group`'s result - confirmed against `dir_pane.rs:304` to
    be the pane's `.path-bar` wrapper only, not a container rows are ever
    inside, so a 0-row count there was certain regardless of what
    Explorer actually showed. This walks the *whole* window instead, and
    counts `.path-bar` elements in the same walk as a positive control
    (exactly 2 expected, one per pane): if that count is wrong, the
    instrument itself is broken and the `.tree-row` count below doesn't
    mean anything - said plainly, not reported as a finding.

    DOM `class` is the one identifying detail this harness can check
    without guessing a control type for either element, the same
    `class_name` filter `find_diff_wrap` already uses for `.diff-wrap` -
    prints each row's own control type and accessible name, then every
    one of *its* descendants' control type and name (the caret button,
    "Expand folder"/"Collapse folder"; the status badge, "Different"/
    "Equal"/etc - `dir_pane.rs`'s own children of a `.tree-row`)."""
    try:
        candidates = win.descendants()
    except Exception as e:  # noqa: BLE001
        print(f"could not walk the window's descendants: {e!r}", file=sys.stderr)
        return
    rows = []
    path_bars = 0
    for d in candidates:
        try:
            class_name = d.element_info.class_name or ""
        except Exception:  # noqa: BLE001
            continue
        if class_name.startswith("tree-row"):
            rows.append(d)
        elif class_name.startswith("path-bar"):
            path_bars += 1
    print(f"positive control: {path_bars} '.path-bar' element(s) found (expected 2)", file=sys.stderr)
    if path_bars != 2:
        print(
            "the instrument itself is broken (expected exactly 2 '.path-bar' elements, "
            "one per pane) - the row count below does not mean anything",
            file=sys.stderr,
        )
    print(f"{len(rows)} '.tree-row' element(s) found over the whole window", file=sys.stderr)
    for i, row in enumerate(rows):
        try:
            row_ct = row.element_info.control_type
        except Exception:  # noqa: BLE001
            row_ct = "<error>"
        try:
            row_name = row.window_text()
        except Exception:  # noqa: BLE001
            row_name = "<error>"
        print(f"  row[{i}] control_type={row_ct!r} name={row_name!r}", file=sys.stderr)
        try:
            children = row.descendants()
        except Exception:  # noqa: BLE001
            children = []
        for child in children:
            try:
                child_ct = child.element_info.control_type
            except Exception:  # noqa: BLE001
                child_ct = "<error>"
            try:
                child_name = child.window_text()
            except Exception:  # noqa: BLE001
                child_name = "<error>"
            print(f"    child control_type={child_ct!r} name={child_name!r}", file=sys.stderr)


def open_pane_menu_and_click(win, more_btn, item_text_contains, timeout_s=LAUNCH_TIMEOUT_S):
    """Invokes a pane's "More" button, then polls for and invokes the
    menu item whose text contains `item_text_contains` (the menu item's
    accessible name concatenates its visible label with a shortcut hint,
    e.g. "Home folderAlt+Home", so a substring match is required, not an
    exact one - same reasoning as `linux_harness.py`'s "Edit path"
    lookup). Returns the invoked item, or `None` if it never appeared."""
    invoke(more_btn)
    item = None
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        item = find_by_text_containing(win, item_text_contains)
        if item is not None:
            break
        time.sleep(0.3)
    if item is None:
        return None
    invoke(item)
    return item


def wait_for_exact(win, text, control_type=None, timeout_s=READY_TIMEOUT_S):
    """Polls `find_exact` until it succeeds or `timeout_s` elapses -
    re-searches the live tree every iteration rather than caching a
    single lookup, since a UIA element reference can go stale across a
    Dioxus re-render (the same reason `p09`'s Save-button retry loop in
    M5-A re-finds the button fresh on every attempt)."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        found = find_exact(win, text, control_type=control_type)
        if found is not None:
            return found
        time.sleep(POLL_INTERVAL_S)
    return find_exact(win, text, control_type=control_type)


def wait_button_enabled(win, text_substring, expected, timeout_s=READY_TIMEOUT_S):
    """Polls `find_by_text_containing` + `is_enabled` until the button's
    enabled state matches `expected` or `timeout_s` elapses. Re-finds the
    element on every poll for the same stale-reference reason as
    `wait_for_exact`. Used as the dirty-state signal for P04: the
    toolbar's Save button is enabled exactly when `snap.is_dirty`
    (`toolbar.rs`: `disabled: !snap.is_dirty`)."""
    deadline = time.monotonic() + timeout_s
    last = None
    while time.monotonic() < deadline:
        elem = find_by_text_containing(win, text_substring)
        if elem is not None:
            last = is_enabled(elem)
            if last == expected:
                return True
        time.sleep(POLL_INTERVAL_S)
    return last == expected


def wait_for_first(win, control_type, timeout_s=READY_TIMEOUT_S):
    """First descendant of the given UIA ControlType, polled until it
    appears or `timeout_s` elapses."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        try:
            found = win.descendants(control_type=control_type)
        except Exception:  # noqa: BLE001
            found = []
        if found:
            return found[0]
        time.sleep(POLL_INTERVAL_S)
    return None


def wait_gone(win, text_substring, timeout_s=READY_TIMEOUT_S):
    """Polls until no descendant's text contains `text_substring` -
    used to confirm a modal has actually dismissed, not just that its
    action was clicked."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if find_by_text_containing(win, text_substring) is None:
            return True
        time.sleep(POLL_INTERVAL_S)
    return find_by_text_containing(win, text_substring) is None


def wait_and_invoke(win, text_substring, timeout_s=READY_TIMEOUT_S):
    """Polls for a descendant whose text contains `text_substring` and
    invokes it as soon as it's found, instead of one lookup-then-invoke.
    Needed wherever a control can be transiently *absent* from the tree
    rather than merely disabled - e.g. the toolbar (and its Reload
    button) during `TabState::Loading`: `diff.rs` returns an early
    loading-spinner view with no `Toolbar` at all while a tab is loading
    (confirmed by reading the component, not assumed - a blind
    lookup-then-invoke here raised `AttributeError: 'NoneType' object
    has no attribute 'invoke'` on M5-B's first CI run for P06's second,
    immediately-following reload click). Raises if nothing appears
    within `timeout_s`."""
    deadline = time.monotonic() + timeout_s
    elem = None
    while time.monotonic() < deadline:
        elem = find_by_text_containing(win, text_substring)
        if elem is not None:
            break
        time.sleep(POLL_INTERVAL_S)
    if elem is None:
        raise RuntimeError(
            f"no descendant with text containing {text_substring!r} appeared within {timeout_s}s"
        )
    invoke(elem)


def _combo_readback(elem):
    """Every readback source this harness knows how to ask a ComboBox
    about its current value, gathered together because it's not known
    (M5-B: readback via `window_text()` alone was not conclusive - see
    `select_dropdown`'s docstring) which one, if any, WebView2/Chromium's
    `<select>`-as-"ComboBox" mapping actually keeps in sync with a real
    selection. Returns a dict of source-name -> value-or-None, used both
    for `_combo_shows`'s check and for a rich diagnostic on failure."""
    out = {}
    try:
        out["window_text"] = elem.window_text()
    except Exception as exc:  # noqa: BLE001
        out["window_text"] = f"<error: {exc}>"
    try:
        out["iface_value.CurrentValue"] = elem.iface_value.CurrentValue
    except Exception as exc:  # noqa: BLE001
        out["iface_value.CurrentValue"] = f"<error: {exc}>"
    try:
        out["legacy_properties.Value"] = elem.legacy_properties()["Value"]
    except Exception as exc:  # noqa: BLE001
        out["legacy_properties.Value"] = f"<error: {exc}>"
    return out


def _combo_shows(elem, text):
    readback = _combo_readback(elem)
    return any(text in str(v) for v in readback.values())


def select_dropdown(elem, text):
    """Selects `text` in a dropdown control, trying three UIA-level
    approaches in order and *verifying* the combo's own reported text
    actually changed after each one (not just that the call didn't
    raise) before accepting it as a success - two of these three were
    each individually found, on real CI, to either raise or silently not
    take effect:

    1. `pywinauto`'s `ComboBoxWrapper.select()` (`SelectionItemPattern`,
       via expand/collapse) - raised `IndexError: item '...' not found`
       on the first CI attempt: WebView2/Chromium's mapping of a bare
       HTML `<select>` to UIA "ComboBox" does not expose a selectable
       item list the way `pywinauto` expects for a classic Win32 combo.
    2. Expand the combo (best-effort - Chromium's `<select>` popup on
       Windows is its own rendered surface, not a literal Win32
       COMBOBOX popup) and search the *whole window* for a descendant
       whose text matches, then Invoke it directly - the same
       accessibility-action approach every button in this harness uses.
    3. `ValuePattern.SetValue` directly on the control - didn't raise on
       the second CI attempt, but the value never actually landed
       (`settings.json` was never written with the new theme), so this
       is verified like the others rather than trusted on a clean return.

    Returns which path actually worked (confirmed by readback).
    """

    def try_selection_item():
        elem.select(text)
        return "selection-item-pattern"

    def try_expand_and_invoke_item():
        try:
            elem.expand()
        except Exception:  # noqa: BLE001 - best-effort; the item may already be reachable
            pass
        top = elem.top_level_parent()
        item = wait_for_exact(top, text, timeout_s=5)
        if item is None:
            raise RuntimeError(f"no descendant with text {text!r} found after expand()")
        invoke(item)
        try:
            elem.collapse()
        except Exception:  # noqa: BLE001
            pass
        return "expand-then-invoke-item"

    def try_value_pattern():
        elem.iface_value.SetValue(text)
        return "value-pattern"

    # Outer retry: the same general UI-automation flakiness
    # set_value_text() documents (identical code passing on one CI run
    # and failing outright on the very next) was also observed here for
    # combo selection itself, not just the font-size field - each retry
    # still only counts a success when the value genuinely reads back.
    attempt_log = []
    for retry in range(3):
        for attempt in (try_selection_item, try_expand_and_invoke_item, try_value_pattern):
            try:
                path = attempt()
            except Exception as exc:  # noqa: BLE001
                attempt_log.append(f"retry {retry} {attempt.__name__}: raised {exc!r}")
                continue
            if _combo_shows(elem, text):
                return path
            attempt_log.append(
                f"retry {retry} {attempt.__name__} ({path}): did not raise, readback={_combo_readback(elem)!r}"
            )
        time.sleep(POLL_INTERVAL_S)

    raise RuntimeError(
        f"could not select {text!r} via any known pattern across 3 retries:\n  "
        + "\n  ".join(attempt_log)
    )


def find_number_inputs(win):
    """Descendants for an `<input type="number">` field, preferring the
    actual editable part over its container. Empirically (M5-B, P12's
    first CI run), Chromium/WebView2 does NOT map a number input to UIA
    ControlType "Edit" the way a plain text input does (the Save As path
    field, a plain `<input type="text">`, is found via "Edit" without
    trouble) - it maps to "Spinner" instead, presumably because of the
    native up/down stepper Chromium renders for numeric inputs. But
    (M5-B, P12's later CI attempts) setting a value on that outer
    "Spinner" element - via ValuePattern, a Tab-commit, or even full
    keystroke synthesis after `set_focus()` - never changed what any
    readback source reported, across three escalating attempts: a
    strong signal the "Spinner" node is a non-editable *container*
    (mirroring a classic Win32 buddy-edit + up-down composite), with the
    real editable text living in a nested "Edit" child UIA does expose
    separately. This now looks for that nested Edit **inside** each
    Spinner match first (`spinner.descendants(control_type="Edit")`),
    falling back to the Spinner itself if none is found, and finally to
    a bare "Edit" match at the top level for a future WebView2 mapping
    that doesn't nest this way at all."""
    try:
        spinners = win.descendants(control_type="Spinner")
    except Exception:  # noqa: BLE001
        spinners = []
    for spinner in spinners:
        try:
            nested_edits = spinner.descendants(control_type="Edit")
        except Exception:  # noqa: BLE001
            nested_edits = []
        if nested_edits:
            return nested_edits
    if spinners:
        return spinners
    try:
        return win.descendants(control_type="Edit")
    except Exception:  # noqa: BLE001
        return []


def set_value_text(elem, text):
    """Sets a control's text, verifying the value actually reads back
    (via `_combo_shows`) before accepting each attempt, in ascending
    order of how much it relies on real input synthesis rather than an
    accessibility pattern:

    1. `set_edit_text()` (pywinauto's `EditWrapper`, `ValuePattern.SetValue`
       under the hood) where pywinauto wraps the control that way, or
       `ValuePattern.SetValue` directly for a control type (e.g.
       "Spinner" - see `find_number_inputs`) pywinauto doesn't wrap with
       `EditWrapper`.
    2. The same, followed by a synthesized Tab keystroke.
    3. Real keyboard synthesis: `set_focus()` (UIA's accessibility-level
       focus, not a physical click), then End + repeated Backspace to
       clear the field, type the text, Tab to commit.
    4. The same keystroke sequence, but preceded by a real synthesized
       click (`click_input()`) instead of `set_focus()`.

    All four were needed, in order, on real CI (M5-B, P12):
    `ValuePattern.SetValue` updates the DOM value but never fires
    Dioxus's `onchange` listener (a plain `change` event, which for a
    number input normally fires on blur/commit, not on every value
    write); a bare Tab keystroke with no preceding focus has nothing to
    commit *from*; `set_focus()`'s UIA-level focus did not route real
    keyboard input into this WebView2/Chromium control at all (readback
    never moved off the app's own default); and even after switching to
    a real click to establish genuine focus, `^a` (Ctrl+A, "select all")
    turned out not to actually clear the field's existing content
    either - the first click-based attempt read back `32`, the input's
    own `max` clamp, which only makes sense if the typed digits landed
    *appended* to the untouched default rather than replacing it (`1418`
    or similar, clamped down to `32`) - so step 4 clears with an
    explicit End + repeated-Backspace instead of relying on select-all.
    Steps 3-4 are the one place in this harness that falls back to full
    real input synthesis for something no accessibility pattern alone
    reliably replicates here, mirroring `invoke()`'s own established
    Invoke-then-`click_input()` fallback shape (try the pattern first,
    report which path actually worked)."""
    attempt_log = []

    def try_pattern():
        try:
            elem.set_edit_text(text)
            return "set_edit_text"
        except Exception:  # noqa: BLE001
            elem.iface_value.SetValue(text)
            return "value-pattern"

    def try_pattern_then_tab():
        path = try_pattern()
        try:
            elem.type_keys("{TAB}")
        except Exception:  # noqa: BLE001
            pass
        return f"{path}+tab-commit"

    def try_real_keystrokes():
        elem.set_focus()
        elem.type_keys("{END}{BACKSPACE 6}" + text + "{TAB}")
        return "keystroke-synthesis"

    def try_click_then_keystrokes():
        # UIA's SetFocus (what set_focus() and the plain
        # keystroke-synthesis attempt above use) is an
        # accessibility-level focus call - empirically (M5-B, P12) it did
        # not route real keyboard input into this WebView2/Chromium
        # number input at all, readback never moved off the app's actual
        # default. A synthesized *click* physically focuses the element
        # the same way real user interaction would (Chromium's own
        # hit-testing/focus routing, not just the UIA focus notion), so
        # this clicks first, then types - the most input-synthesis-heavy
        # attempt in this harness, used only because every accessibility-
        # pattern-only approach was verified not to work here.
        elem.click_input()
        elem.type_keys("{END}{BACKSPACE 6}" + text + "{TAB}")
        return "click-then-keystroke-synthesis"

    # Outer retry: even the full click-then-keystroke attempt was found
    # (M5-B, P12) to work on one CI run and leave the value completely
    # unchanged on a later run of the *identical* code - real
    # UI-automation flakiness (timing against the WebView2 renderer),
    # not a logic bug this loop's ordering alone can fix. Each full pass
    # still only counts a success when the value genuinely reads back
    # (`_combo_shows`), so retrying doesn't weaken the assertion.
    for retry in range(3):
        for attempt in (try_pattern, try_pattern_then_tab, try_real_keystrokes, try_click_then_keystrokes):
            try:
                path = attempt()
            except Exception as exc:  # noqa: BLE001
                attempt_log.append(f"retry {retry} {attempt.__name__}: raised {exc!r}")
                continue
            if _combo_shows(elem, text):
                return path
            attempt_log.append(
                f"retry {retry} {attempt.__name__} ({path}): did not raise, readback={_combo_readback(elem)!r}"
            )
        time.sleep(POLL_INTERVAL_S)

    raise RuntimeError(
        f"set_value_text: could not set {text!r} via any known approach across 3 retries:\n  "
        + "\n  ".join(attempt_log)
    )


def modal_action_button(win, label):
    """Finds the action button labelled `label` inside the currently-open
    modal, disambiguated from an identically-labelled toolbar control
    (both the toolbar and `SaveAsModal` have a "Save" button, both the
    toolbar and `OverwriteModal`/`SaveAsModal` share no "Cancel", but the
    principle generalises) by anchoring on the modal's own "Cancel"
    button - which no toolbar control carries - and searching only
    within its sibling container (`div.actions`) rather than the whole
    tree. Falls back to a plain exact-text search if no "Cancel" button
    is present (e.g. the P08 recovery dialogs, whose action labels are
    already globally unique)."""
    cancel = find_exact(win, "Cancel", control_type="Button")
    if cancel is not None:
        try:
            container = cancel.parent()
            for child in container.children(control_type="Button"):
                if child.window_text().strip() == label:
                    return child
        except Exception:  # noqa: BLE001
            pass
    return find_exact(win, label, control_type="Button")


# ── M5-B: config-directory isolation for P08/P12 ────────────────────────────


def resolve_config_dir():
    """`forskscope`'s config directory, exactly as
    `crate::state::config_file_path` derives it (`dirs_next::config_dir()
    .join("forskscope")`) - here computed as `%APPDATA%\\forskscope`
    directly, since `%APPDATA%` and what `SHGetKnownFolderPath` returns
    are the same value for the current user under normal circumstances
    (see the module docstring for why an env-var override wouldn't
    actually redirect this)."""
    appdata = os.environ.get("APPDATA")
    if not appdata:
        raise RuntimeError(
            "APPDATA is not set in this environment - cannot resolve "
            "forskscope's config directory"
        )
    return Path(appdata) / "forskscope"


def clear_config_dir(config_dir):
    """Removes and recreates `config_dir` - sequential isolation between
    P08/P12's several launches against the one real config directory
    available on this runner (see the module docstring)."""
    if config_dir.exists():
        shutil.rmtree(config_dir)
    config_dir.mkdir(parents=True, exist_ok=True)


def long_path(p):
    """Expands any 8.3 short-name path component (e.g. `RUNNER~1`) to its
    real long form via `GetLongPathNameW` (stdlib `ctypes` only). This
    runner's own `%TEMP%` resolves through a short-name component
    (`tempfile.TemporaryDirectory()` inherits it) - real, observed on CI
    (P07's first failures: the seeded `settings.json` held
    `...\\RUNNER~1\\...`, and Explorer's directory scan never populated any
    rows for it, though the breadcrumb displayed the literal string
    unchanged). Some Windows Server NTFS volumes disable 8.3 name
    generation entirely for performance, in which case a short alias like
    this is not merely cosmetic - it may not resolve via ordinary file
    APIs at all, which is consistent with a `read_dir`-style scan finding
    nothing there. `GetLongPathNameW` (not `Path.resolve()`, which on
    Windows can return an extended-length `\\\\?\\`-prefixed form the app
    was never written to expect) keeps the same path shape, just with
    every component expanded to its real name."""
    import ctypes  # noqa: PLC0415

    buf = ctypes.create_unicode_buffer(4096)
    n = ctypes.windll.kernel32.GetLongPathNameW(str(p), buf, 4096)
    return Path(buf.value) if n else Path(p)


def wait_for_tokens(win, tokens, timeout_s=READY_TIMEOUT_S):
    """Poll until every string in `tokens` appears somewhere in the
    accessible tree's text. Returns (True, texts, []) on success or
    (False, texts, missing) if `timeout_s` elapses first - mirrors
    `wait_for_ready`'s retry-against-a-deadline shape (never a single
    tree walk immediately after launch; see F57)."""
    deadline = time.monotonic() + timeout_s
    texts = []
    while time.monotonic() < deadline:
        texts = collect_texts(win)
        blob = "\n".join(texts)
        missing = [tok for tok in tokens if tok not in blob]
        if not missing:
            return True, texts, []
        time.sleep(POLL_INTERVAL_S)
    blob = "\n".join(texts)
    missing = [tok for tok in tokens if tok not in blob]
    return False, texts, missing


def launch(binary, args, cwd, env=None):
    run_env = dict(os.environ) if env is None else env
    return subprocess.Popen(
        [str(binary), *[str(a) for a in args]], cwd=str(cwd), env=run_env
    )


def terminate(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()


def run_diagnostics(binary):
    """Run `--diagnostics` (no window needed) and return stdout - identical
    in spirit to `linux_harness.py`'s helper of the same name."""
    result = subprocess.run(
        [str(binary), "--diagnostics"], capture_output=True, text=True, timeout=15
    )
    return result.returncode, result.stdout, result.stderr


# ── P01 — Install and cold launch ───────────────────────────────────────────


def p01(binary, break_mode=False):
    """Two independent checks, both real launches of the actual binary:

    1. `--diagnostics` exits 0, reports the expected app version, reports
       `OS: windows`, and redacts the home directory (never the literal
       `%USERPROFILE%` path) - see `platform.rs::redact_home`, which keeps
       only the last path component after the final `\\`.
    2. A plain cold launch (no args) registers a top-level window via UIA
       and has non-zero on-screen extents - proof of an actual window, not
       just a process that stayed alive.

    `--break`: asserts against a version string that cannot match
    (`"0.0.0-impossible"`), to prove check (1) actually reads the reported
    version rather than only checking exit code.
    """
    code, out, err = run_diagnostics(binary)
    if code != 0:
        print(f"FAIL: --diagnostics exited {code}: {err}", file=sys.stderr)
        return 1
    expected_prefix = "ForskScope 0.0.0-impossible" if break_mode else "ForskScope "
    if not out.startswith(expected_prefix):
        print(
            f"FAIL: --diagnostics output does not start with {expected_prefix!r}: "
            f"{out.splitlines()[0] if out else '(empty)'}",
            file=sys.stderr,
        )
        return 1
    if "OS: windows" not in out:
        print(f"FAIL: --diagnostics output does not report 'OS: windows': {out!r}", file=sys.stderr)
        return 1
    home_line = next((l for l in out.splitlines() if l.startswith("Home:")), "")
    if home_line and home_line != "Home: unknown":
        value = home_line[len("Home:"):].strip()
        if value != "***" and not value.endswith("***"):
            print(f"FAIL: home directory not redacted: {home_line}", file=sys.stderr)
            return 1

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            rect = win.rectangle()
            width, height = rect.width(), rect.height()
            if width <= 0 or height <= 0:
                print(
                    f"FAIL: window has non-positive extents ({width}x{height}) "
                    "- a blank or crashed window",
                    file=sys.stderr,
                )
                return 1
            if proc.poll() is not None:
                print(
                    f"FAIL: process exited ({proc.returncode}) shortly after launch",
                    file=sys.stderr,
                )
                return 1
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        f"OK: --diagnostics reported {out.splitlines()[0]!r}; cold launch "
        f"produced a {width}x{height} window."
    )
    return 0


# ── P02 — CLI file compare ──────────────────────────────────────────────────


def p02(binary, break_mode=False):
    """Launches `<binary> <left> <right>` and asserts the diff actually
    rendered - waits for every one of the fixture's eight distinguishing
    line tokens to be present in the accessible tree's text (see module
    docstring for why this, not a row count, is the Windows readiness
    condition).

    `--break`: waits for a token that cannot appear in real output,
    proving the assertion is a real content check, not a vacuous
    "some window exists".
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    tokens = ["this-token-cannot-appear-in-real-output"] if break_mode else FIXTURE_TOKENS

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [left, right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, tokens, timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(
                    f"FAIL: compare view never rendered these expected tokens within "
                    f"{READY_TIMEOUT_S}s: {missing}",
                    file=sys.stderr,
                )
                debug_dump(texts)
                return 1
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(f"OK: CLI compare rendered all {len(tokens)} expected fixture tokens.")
    return 0


# ── P03 — Compare layout and scrolling (M5-C) ───────────────────────────────

# M5-C Prerequisite B (see `rowprobe` below, and the M5-C review request):
# `hunk.rs`'s `div.diff-row[role="row"]` maps to UIA control_type "DataItem"
# with `class_name` (UIA ClassName, sourced from the DOM class attribute)
# exactly `"diff-row"` - confirmed empirically against the real published
# 0.167.0 artifact (CI runs 31936191442/31936284361), not assumed. This is a
# *more* precise filter than Linux's AT-SPI "table row" role name, since it
# matches the literal CSS class rather than an ARIA-role-derived label, and
# it resolves Prerequisite B favorably: row-count and per-row geometry are
# both checkable on Windows, matching (not merely approximating) Linux
# F34/`render_check.py`'s `check_pane`, even though RFC-078 only requires "a
# basic layout observation" here. The row's own accessible children (probed:
# 2 per row - a gutter DataItem then a content-cell DataItem; the
# `aria_hidden` +/- mark span between them is correctly absent from the
# accessibility tree) are used exactly like Linux's `row.get_child_at_index(
# n-1)` for the content-cell x-origin comparison.
EXPECTED_ROWS_PER_PANE = 7


def _row_left_x(row):
    try:
        return row.rectangle().left
    except Exception:  # noqa: BLE001
        return float("inf")


def find_by_automation_id(win, automation_id):
    """First descendant whose UIA AutomationId equals `automation_id` -
    confirmed (rowprobe) that WebView2/Chromium maps a plain HTML `id`
    attribute straight onto AutomationId (`id="app-root"` -> automation_id
    `'app-root'`, etc.), so this locates `diff.rs`'s per-pane horizontal
    scroll containers (`id="diff-col-left-{index}"` /
    `id="diff-col-right-{index}"`) precisely, the same way `find_exact`
    locates controls by name."""
    try:
        candidates = win.descendants()
    except Exception:  # noqa: BLE001
        candidates = []
    for d in candidates:
        try:
            if d.element_info.automation_id == automation_id:
                return d
        except Exception:  # noqa: BLE001
            continue
    return None


def collect_diff_rows(win):
    """Every `div.diff-row[role="row"]` in the tree, identified by UIA
    control_type "DataItem" + ClassName "diff-row" (see the module note
    above) - the Windows analogue of `render_check.py`'s
    `collect_rows`/"table row" walk."""
    rows = []
    try:
        candidates = win.descendants(control_type="DataItem")
    except Exception:  # noqa: BLE001
        candidates = []
    for d in candidates:
        try:
            if d.element_info.class_name == "diff-row":
                rows.append(d)
        except Exception:  # noqa: BLE001
            continue
    return rows


def find_diff_wrap(win):
    """The `div.diff-wrap[role="region"]` landmark - Windows analogue of
    `render_check.py`'s `find_by_role(app, "landmark")`/`"frame"` pair,
    used the same way: to get a stable frame rectangle to compute the
    left/right pane midline from."""
    try:
        candidates = win.descendants(control_type="Group")
    except Exception:  # noqa: BLE001
        candidates = []
    for d in candidates:
        try:
            if d.element_info.class_name == "diff-wrap":
                return d
        except Exception:  # noqa: BLE001
            continue
    return None


def wait_for_row_shape(win, expected_per_pane, timeout_s=READY_TIMEOUT_S):
    """Poll until the compare view's accessible tree has fully rendered:
    the `diff-wrap` frame exists and each pane (split by the frame's own
    midline x, exactly like `render_check.py`'s `wait_for_ready`) has
    exactly `expected_per_pane` `diff-row` elements. F57's lesson applies
    here as much as it does on Linux: a single tree walk right after
    `connect()` can catch WebView2 mid-render and see a partial row set,
    which would either fail confusingly or - worse - compare a subset and
    pass. Returns (frame, left_rows, right_rows), or (None, [], []) if
    `timeout_s` elapses first.
    """
    deadline = time.monotonic() + timeout_s
    frame = None
    while time.monotonic() < deadline:
        if frame is None:
            frame = find_diff_wrap(win)
        if frame is not None:
            try:
                fr = frame.rectangle()
                midline_x = fr.left + fr.width() / 2
            except Exception:  # noqa: BLE001
                frame = None
                time.sleep(POLL_INTERVAL_S)
                continue
            rows = collect_diff_rows(win)
            left_rows = [r for r in rows if _row_left_x(r) < midline_x]
            right_rows = [r for r in rows if _row_left_x(r) >= midline_x]
            if len(left_rows) == expected_per_pane and len(right_rows) == expected_per_pane:
                return frame, left_rows, right_rows
        time.sleep(POLL_INTERVAL_S)
    return None, [], []


def check_pane_geometry(rows, pane_name):
    """Windows analogue of `render_check.py`'s `check_pane`, extended by
    one more comparison. Ordered by vertical position (top) first, since
    `descendants()` does not guarantee document order the way AT-SPI's
    child walk does:

    1. every row has the same accessible child count as the first row
       (F32's defect shape: a screen-reader label rendering as a sibling
       of the content cell instead of inside it);
    2. every row's content cell (its last accessible child) starts at the
       same x as every other row's (a column shift - F32's visible
       symptom);
    3. every row's own rectangle spans the same (left, right) as every
       other row's in the pane - the Windows-observable proxy for "short-row
       backgrounds span the full widest-line area" (RFC-078 P03): the
       fixture mixes short lines (`gamma`) and long ones
       (`Deleted: delete-line`), so a background/box that only extended
       under short content would show up here as a narrower rectangle,
       not just as a paint-level difference this harness cannot see
       directly.
    """
    failures = []
    if not rows:
        return [f"{pane_name}: no rows found"]
    try:
        ordered = sorted(rows, key=lambda r: r.rectangle().top)
    except Exception as exc:  # noqa: BLE001
        return [f"{pane_name}: could not read row rectangles: {exc!r}"]

    try:
        baseline_count = len(ordered[0].children())
    except Exception as exc:  # noqa: BLE001
        return [f"{pane_name}: could not read first row's children: {exc!r}"]

    baseline_x = None
    baseline_left = None
    baseline_right = None
    for row in ordered:
        try:
            children = row.children()
        except Exception as exc:  # noqa: BLE001
            failures.append(f"{pane_name}: could not read a row's children: {exc!r}")
            continue
        n = len(children)
        if n != baseline_count:
            failures.append(
                f"{pane_name}: a row has {n} accessible children, other rows "
                f"have {baseline_count} - a label is likely rendering as a "
                f"sibling of the content cell instead of inside it (F32's "
                f"defect shape)"
            )
            continue
        try:
            r = row.rectangle()
            cx = children[-1].rectangle().left
        except Exception as exc:  # noqa: BLE001
            failures.append(f"{pane_name}: could not read a row/cell rectangle: {exc!r}")
            continue
        if baseline_x is None:
            baseline_x = cx
        elif cx != baseline_x:
            failures.append(
                f"{pane_name}: a row's content starts at x={cx}, other rows "
                f"start at x={baseline_x} - a column shift, the visual "
                f"symptom of F32"
            )
        if baseline_left is None:
            baseline_left, baseline_right = r.left, r.right
        elif r.left != baseline_left or r.right != baseline_right:
            failures.append(
                f"{pane_name}: a row spans ({r.left},{r.right}), other rows "
                f"span ({baseline_left},{baseline_right}) - row width is not "
                f"uniform across short and long content"
            )
    return failures


def send_horizontal_wheel(pt, notches):
    """Native `WM_MOUSEHWHEEL` via `SendInput`/`mouse_event` (stdlib
    `ctypes` only - no new dependency), at screen point `pt`. Confirmed
    empirically (`scrollprobe`, CI run 31936958119) to be the mechanism
    that actually moves this app's horizontal scroll on Windows - see the
    module note above `EXPECTED_ROWS_PER_PANE` and `p03`'s own docstring
    for the full story of why: `.diff-col-left`/`.diff-col-right` carry no
    ARIA role, are absent from the UIA tree entirely (confirmed:
    `rowprobe`'s ancestor walk skips straight from a row to `diff-wrap`;
    `scrollprobe`'s capability scan found zero `CurrentHorizontallyScrollable`
    descendants anywhere), so there is no `IScrollProvider`/`ScrollPattern`
    to invoke - a real synthesized wheel event is not a fallback of
    convenience here, it is the *only* mechanism this harness found that
    reaches this container at all. `10 * WHEEL_DELTA` matches what
    `scrollprobe` used and observed to move a 2,000-character line's cell
    by a clean, repeatable 1,000px."""
    import ctypes  # noqa: PLC0415

    user32 = ctypes.windll.user32
    user32.SetCursorPos(int(pt[0]), int(pt[1]))
    MOUSEEVENTF_HWHEEL = 0x01000
    WHEEL_DELTA = 120
    user32.mouse_event(MOUSEEVENTF_HWHEEL, 0, 0, notches * WHEEL_DELTA, 0)


def find_leaf_rect(win, substring):
    """Rectangle of the first descendant whose own text contains
    `substring`, or `None` - used by `p03`'s scroll-mirroring check to
    read a row's on-screen position directly by fixture-anchor text
    (`find_by_text_containing`), the same anchor-first approach
    `scrollprobe` converged on after its midline-x row classification
    turned out to be exactly what a real scroll perturbs (circular as a
    *precondition* for reading the very rectangles being probed)."""
    elem = find_by_text_containing(win, substring)
    if elem is None:
        return None
    try:
        return elem.rectangle()
    except Exception:  # noqa: BLE001
        return None


def p03(binary, break_mode=False):
    """Compare layout and scrolling. RFC-078 requires this in full on
    WebKitGTK and "a basic layout observation" on WebView2/macOS WebKit;
    Prerequisite B (see the module note above `EXPECTED_ROWS_PER_PANE`)
    resolved favorably, so this does the fuller Linux-parity check where
    it's cheap to, rather than stopping at the RFC's stated minimum.

    Three independent launches (mirrors `p05`'s multi-launch shape), each
    against the fixture pair its own sub-check actually needs rather than
    forcing one fixture to serve all three:

    1. **Row shape and alignment** (`left_all_hunk_kinds.txt`/
       `right_all_hunk_kinds.txt`, via `wait_for_row_shape` +
       `check_pane_geometry`, both panes): exactly 7 `diff-row`s per pane
       (the pinned fixture shape, matching `render_check.py`'s
       `EXPECTED_ROWS_PER_PANE`), uniform accessible child count, uniform
       content-cell x-origin, and uniform row extents - covers "action
       rows align with left/right rows across multiple hunks", "vertical
       rows remain aligned", and "short-row backgrounds span the full
       widest-line area" together, the same way Linux's single F34 check
       covers several bullets at once rather than asserting each
       separately.
    2. **Horizontal scroll mirroring** (`left_long_line.txt`/
       `right_long_line.txt` - a single 2,000-character line per side,
       guaranteed to overflow any reasonable viewport; no precedent
       elsewhere in this program on any platform, built here for the
       first time). Real investigation, not assumption, is why this
       looks the way it does:

       - `rowprobe`'s own ancestor walk (CI run 31936262847) already
         showed `.diff-row`'s parent chain skips straight from the row to
         `.diff-wrap` - `.diff-col-left`/`.diff-col-right` (plain
         `overflow-x:auto` divs, no ARIA role) are not nodes in the UIA
         tree at all, a real Chromium accessibility-tree simplification
         (collapsing a "non-interesting" single-child wrapper, reparenting
         its children to the nearest node that *is* interesting), not a
         lookup bug.
       - `scrollprobe`'s capability scan (CI run 31936889265 and again
         31936958119) confirmed zero descendants anywhere report
         `CurrentHorizontallyScrollable == True` - there is no
         `IScrollProvider`/`ScrollPattern` to invoke, on any element, for
         this container.
       - `scrollprobe` v5 (CI run 31936958119) found what *does* work: a
         native `WM_MOUSEHWHEEL` (`send_horizontal_wheel`, real
         `SendInput`, the same escalation this harness's `invoke()`/
         `set_value_text()` already use as a last resort when no pattern
         is available) at a point inside the left pane moved the left
         row's own on-screen rectangle by exactly the scrolled amount -
         AND the right row's rectangle moved by the identical delta at
         the same time, real, observed proof `install_hscroll_sync`'s
         mirror works (`(33,15453)`/`(572,15991)` before ->
         `(-967,14453)`/`(-428,14991)` after one wheel event, `(-1967,...)`/
         `(-1428,...)` after a second - both panes moving together by
         1,000px each time, not just one).

       This checks exactly that: scroll the left pane via
       `send_horizontal_wheel`, poll the right pane's own row rectangle
       (found by its own fixture anchor text, `find_leaf_rect` -
       `scrollprobe`'s hard-won lesson that a midline-x row
       classification is exactly what a real scroll perturbs, so it
       cannot also gate reading the rectangles the perturbation is
       measured in) until it has moved by the same delta as the left
       pane's, then samples it several more times after that match to
       confirm it *settles* rather than merely touching the target once -
       "without feedback/jitter" (RFC-078) means an oscillation is itself
       a failure, so a single post-scroll sample would not be sufficient
       evidence.
    3. **Narrow window, basic usability** (`left_all_hunk_kinds.txt`/
       `right_all_hunk_kinds.txt` again - RFC-078's "word wrap and narrow
       window modes remain usable" is a basic observation, not full
       pixel-level wrap verification): resizes the real OS window
       narrower and confirms the fixture's content tokens are still
       present in the accessible tree afterward - usable, not blank or
       crashed.

    `--break`: three independent, impossible-value assertions (one per
    numbered check above), each proving its comparison reads real,
    specific state rather than passing vacuously. Unlike Linux's
    `inject_geometry_defect.py`, this harness has no way to inject a real
    layout defect into a published, digest-verified black-box artifact
    (no local rebuild - see the constraints this slice runs under), so
    `--break` here follows this file's own established pattern for that
    situation (P01/P02/P09/P10/...): assert against a value the real,
    correct app can never produce, rather than against an intentionally
    broken build. This is a deliberate, reported deviation from Linux's
    real-defect-injection falsifiability, not an oversight.
    """
    all_left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    all_right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"

    # ── 1. Row shape and alignment ───────────────────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [all_left, all_right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            frame, left_rows, right_rows = wait_for_row_shape(
                win, EXPECTED_ROWS_PER_PANE, timeout_s=READY_TIMEOUT_S
            )
            if frame is None:
                print(
                    f"FAIL(geometry): compare view never reached {EXPECTED_ROWS_PER_PANE} "
                    f"diff-row elements per pane within {READY_TIMEOUT_S}s "
                    f"(found {len(collect_diff_rows(win))} total)",
                    file=sys.stderr,
                )
                debug_dump(collect_texts(win))
                return 1

            failures = check_pane_geometry(left_rows, "left") + check_pane_geometry(
                right_rows, "right"
            )
            if break_mode:
                # The real app's rows are perfectly aligned (failures ==
                # []); requiring an impossible non-empty failure list
                # proves this comparison is live, not vacuously true.
                if not failures:
                    print(
                        "FAIL(geometry --break): row geometry required an impossible "
                        "misalignment to be present, and correctly found none "
                        "- the real check above is not vacuous",
                        file=sys.stderr,
                    )
                    return 1
            elif failures:
                print("FAIL(geometry): row geometry check found real misalignment:", file=sys.stderr)
                for f in failures:
                    print(f"  - {f}", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL(geometry): {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    if break_mode:
        print("OK(break): row geometry's impossible-misalignment check correctly rejected the vacuous case.")
        return 0

    # ── 2. Horizontal scroll mirroring ───────────────────────────────────
    long_left = REPO_ROOT / "tests/fixtures/text/left_long_line.txt"
    long_right = REPO_ROOT / "tests/fixtures/text/right_long_line.txt"
    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [long_left, long_right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            # The fixture's own content, not FIXTURE_TOKENS - a single
            # 2,000-character line per side, distinguished by its leading
            # 'A'/'B' run rather than the all_hunk_kinds fixture's tokens.
            ok, texts, missing = wait_for_tokens(win, ["AAAA", "BBBB"], timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(f"FAIL(scroll): compare view never rendered expected tokens: {missing}", file=sys.stderr)
                debug_dump(texts)
                return 1

            baseline_left = find_leaf_rect(win, "AAAA")
            baseline_right = find_leaf_rect(win, "BBBB")
            if baseline_left is None or baseline_right is None:
                print("FAIL(scroll): could not read both panes' baseline row rectangles", file=sys.stderr)
                return 1

            win_rect = win.rectangle()
            pt = (
                min(max(baseline_left.left + 40, win_rect.left + 10), win_rect.right - 10),
                min(
                    max(baseline_left.top + max(1, min(baseline_left.height(), 20) // 2), win_rect.top + 10),
                    win_rect.bottom - 10,
                ),
            )
            try:
                send_horizontal_wheel(pt, notches=10)
            except Exception as exc:  # noqa: BLE001
                print(f"FAIL(scroll): could not send a horizontal wheel event at {pt}: {exc!r}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + READY_TIMEOUT_S
            mirrored = False
            last_left = last_right = None
            while time.monotonic() < deadline:
                last_left = find_leaf_rect(win, "AAAA")
                last_right = find_leaf_rect(win, "BBBB")
                if last_left is not None and last_right is not None:
                    left_delta = last_left.left - baseline_left.left
                    right_delta = last_right.left - baseline_right.left
                    if left_delta != 0:
                        target_delta = 999999 if break_mode else left_delta
                        if right_delta == target_delta:
                            mirrored = True
                            break
                time.sleep(POLL_INTERVAL_S)
            if not mirrored:
                print(
                    f"FAIL(scroll): right pane's row never mirrored the left pane's scroll "
                    f"within {READY_TIMEOUT_S}s (baseline left={baseline_left.left}, right="
                    f"{baseline_right.left}; last seen left={last_left.left if last_left else None}, "
                    f"right={last_right.left if last_right else None})",
                    file=sys.stderr,
                )
                return 1
            if break_mode:
                print(
                    "FAIL(scroll --break): right pane matched an impossible scroll delta "
                    "- the mirroring check above is not vacuous",
                    file=sys.stderr,
                )
                return 1

            # Settling check: sample several more times after the match -
            # "without feedback/jitter" means oscillation itself is a
            # failure, so one post-scroll sample is not sufficient.
            expected_right = last_right.left
            settle_samples = []
            for _ in range(6):
                time.sleep(POLL_INTERVAL_S)
                r = find_leaf_rect(win, "BBBB")
                settle_samples.append(r.left if r is not None else None)
            unsettled = [s for s in settle_samples if s != expected_right]
            if unsettled:
                print(
                    f"FAIL(scroll): right pane's position did not settle after mirroring - "
                    f"samples after the match: {settle_samples!r} (expected {expected_right})",
                    file=sys.stderr,
                )
                return 1
        except RuntimeError as exc:
            print(f"FAIL(scroll): {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    # ── 3. Narrow window, basic usability ────────────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [all_left, all_right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, FIXTURE_TOKENS, timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(f"FAIL(narrow): compare view never rendered expected tokens: {missing}", file=sys.stderr)
                debug_dump(texts)
                return 1
            try:
                rect = win.rectangle()
                try:
                    # UIA TransformPattern - the pattern-based resize entry
                    # point (same family as iface_scroll/iface_value
                    # elsewhere in this harness). `HwndWrapper.move_window`
                    # (a Win32-backend-only method) doesn't exist on this
                    # UIA-backend wrapper - confirmed on real CI, not assumed.
                    win.iface_transform.Resize(480, rect.height())
                except Exception:  # noqa: BLE001
                    # Fallback: raw Win32 SetWindowPos on the real HWND
                    # (stdlib ctypes only) - guaranteed to exist regardless
                    # of which pywinauto wrapper method names this version
                    # happens to expose.
                    import ctypes  # noqa: PLC0415

                    SWP_NOZORDER = 0x0004
                    ctypes.windll.user32.SetWindowPos(
                        win.handle, 0, rect.left, rect.top, 480, rect.height(), SWP_NOZORDER
                    )
            except Exception as exc:  # noqa: BLE001
                print(f"FAIL(narrow): could not resize the window narrower: {exc!r}", file=sys.stderr)
                return 1
            time.sleep(1.0)  # let WebView2 reflow before re-checking content
            required_tokens = ["this-token-cannot-appear-in-real-output"] if break_mode else FIXTURE_TOKENS
            ok, texts, missing = wait_for_tokens(win, required_tokens, timeout_s=READY_TIMEOUT_S)
            if not ok:
                if break_mode:
                    print("OK(break): correctly failed to find the impossible token after narrowing.")
                    return 0
                print(
                    f"FAIL(narrow): compare view lost expected content after narrowing "
                    f"the window: missing {missing}",
                    file=sys.stderr,
                )
                debug_dump(texts)
                return 1
            if break_mode:
                print(
                    "FAIL(narrow --break): found an impossible token after narrowing "
                    "- the content check above is not vacuous",
                    file=sys.stderr,
                )
                return 1
            new_rect = win.rectangle()
            if new_rect.width() <= 0 or new_rect.height() <= 0:
                print(
                    f"FAIL(narrow): window has non-positive extents after narrowing "
                    f"({new_rect.width()}x{new_rect.height()})",
                    file=sys.stderr,
                )
                return 1
        except RuntimeError as exc:
            print(f"FAIL(narrow): {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        "OK: 7 diff-rows per pane, uniform child count/content-cell x-origin/row "
        "extents in both panes; a real horizontal wheel event on the left pane "
        "mirrored to the right pane by the identical delta and settled; content "
        "remained present and the window stayed valid after narrowing."
    )
    return 0


# ── M5-C Prerequisite B probe — Windows UIA control type for row divs ───────


def rowprobe(binary, break_mode=False):
    """NOT an evidence case (no matrix-plan.md case ID) - a one-shot,
    committed-and-run diagnostic for RFC-078 M5-C's Prerequisite B: does
    a UIA control type exist that reliably, countably identifies
    `hunk.rs`'s `div.diff-row[role="row"]` elements on Windows the way
    AT-SPI's "table row" role does on Linux (`render_check.py`'s
    `check_pane`)? `role="row"` here has no `role="table"`/`role="grid"`
    ancestor (the app renders its own flex/grid CSS layout, not a
    semantic HTML/ARIA table) - WAI-ARIA's "required context role" rule
    says a user agent MAY drop a row role with no table/grid/treegrid
    ancestor entirely, and WebKitGTK (Linux) and Chromium/WebView2
    (Windows) are different engines with no obligation to resolve that
    the same way; F57/AT-SPI confirms WebKitGTK keeps it, this probe is
    what confirms or refutes the Chromium/WebView2 side empirically
    instead of assuming parity.

    Method: launch against the pinned `left_all_hunk_kinds.txt`/
    `right_all_hunk_kinds.txt` fixture pair (the same one `render_check.py`
    and `p02` use - 7 rows/pane, `EXPECTED_ROWS_PER_PANE` on Linux), wait
    for the fixture tokens, then for a set of leaf line-content strings
    that are never inline-char-diffed (so each is one leaf, not split
    across spans - `old-line`/`new-line`, the one Replace-kind pair, are
    deliberately excluded for this reason) find the smallest-area
    descendant whose own text contains that string and walk its
    `parent()` chain, printing each ancestor's UIA control type,
    automation id, class name, rectangle, and own child count. Also
    tallies every control type present anywhere in the tree. All of this
    goes to stdout for a human (the reviewer, or this harness's own
    author reading the CI log) to read - there is no pass/fail assertion
    here, because there is nothing to assert yet; that is the point of a
    prerequisite probe.
    """
    del break_mode  # no falsifiability mode - this is not an evidence case
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    # Deliberately excludes "old-line"/"new-line" (the one Replace-kind
    # pair, at risk of inline char-diff span splitting) and "alpha"
    # (appears identically on both sides/panes, so it cannot anchor a
    # single element unambiguously).
    anchors = ["gamma", "delete-line", "epsilon", "zeta", "insert-line"]

    def area(elem):
        try:
            r = elem.rectangle()
            return max(0, r.width()) * max(0, r.height())
        except Exception:  # noqa: BLE001
            return float("inf")

    def describe(elem, indent):
        try:
            ei = elem.element_info
            ctrl = ei.control_type
        except Exception as exc:  # noqa: BLE001
            print(f"{indent}<error reading control_type: {exc!r}>")
            return
        try:
            aid = ei.automation_id
        except Exception:  # noqa: BLE001
            aid = "<err>"
        try:
            cls = ei.class_name
        except Exception:  # noqa: BLE001
            cls = "<err>"
        try:
            r = elem.rectangle()
            rect = f"({r.left},{r.top})-({r.right},{r.bottom}) {r.width()}x{r.height()}"
        except Exception:  # noqa: BLE001
            rect = "<err>"
        try:
            txt = elem.window_text()
            txt = (txt[:70] + "...") if txt and len(txt) > 70 else txt
        except Exception:  # noqa: BLE001
            txt = "<err>"
        try:
            nchildren = len(elem.children())
        except Exception:  # noqa: BLE001
            nchildren = "<err>"
        print(
            f"{indent}control_type={ctrl!r} automation_id={aid!r} class_name={cls!r} "
            f"children={nchildren} rect={rect} text={txt!r}"
        )

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [left, right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, FIXTURE_TOKENS, timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(f"FAIL: compare view never rendered expected tokens: {missing}", file=sys.stderr)
                debug_dump(texts)
                return 1

            print("=== control type tally across the whole window ===")
            tally = {}
            for d in win.descendants():
                try:
                    ct = d.element_info.control_type
                except Exception:  # noqa: BLE001
                    ct = "<error>"
                tally[ct] = tally.get(ct, 0) + 1
            for ct, n in sorted(tally.items(), key=lambda kv: -kv[1]):
                print(f"  {ct!r}: {n}")

            for anchor in anchors:
                print(f"\n=== anchor {anchor!r} ===")
                candidates = [d for d in win.descendants() if anchor in (d.window_text() or "")]
                if not candidates:
                    print(f"  (no descendant found containing {anchor!r})")
                    continue
                leaf = min(candidates, key=area)
                print("  leaf:")
                describe(leaf, "    ")
                cur = leaf
                for level in range(1, 7):
                    try:
                        cur = cur.parent()
                    except Exception as exc:  # noqa: BLE001
                        print(f"  parent level {level}: <error: {exc!r}>")
                        break
                    if cur is None:
                        print(f"  parent level {level}: <none>")
                        break
                    print(f"  parent level {level}:")
                    describe(cur, "    ")
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print("\nOK: rowprobe dump complete (diagnostic only - no assertion).")
    return 0


def scrollprobe(binary, break_mode=False):
    """NOT an evidence case, like `rowprobe` above - a one-shot diagnostic
    for P03's horizontal-scroll-mirroring requirement, which has no
    precedent anywhere in this program on any platform.

    First CI run (this function's original form): located
    `.diff-col-left`/`.diff-col-right` by AutomationId
    (`#diff-col-left-{index}`/`#diff-col-right-{index}`), on the theory
    that rowprobe's confirmed `id` -> AutomationId mapping would extend to
    them. It did not find them - zero matches. Second CI run: fell back to
    a class_name search (`diff-col-left`/`diff-col-right`, no index
    suffix, per `diff.rs`) across the *entire* tree, and still found
    nothing, even though the compare view had rendered correctly (the
    fixture tokens were present). Conclusion, confirmed rather than
    assumed: unlike `.diff-row`/`.diff-wrap` (both explicit ARIA
    `role="row"`/`role="region"`), `.diff-col-left`/`.diff-col-right` carry
    no ARIA role at all - just `overflow-x:auto` CSS - and Chromium's
    accessibility tree does not keep a plain, role-less scroll container as
    its own AX node here; there is no `IScrollProvider`/`ScrollPattern` to
    invoke because there is no UIA element for it at all, on any control
    type or class_name.

    This third form works around that absence rather than assuming it
    forecloses P03's scroll check entirely: it locates the *row content*
    inside each pane (which does have AX nodes - `collect_diff_rows`,
    already established) against the `left_long_line.txt`/
    `right_long_line.txt` fixture pair (a single 2,000-character line per
    side, guaranteed to overflow), and treats a change in that row's own
    on-screen rectangle as the readback signal instead of
    `HorizontalScrollPercent`: if UIA reports screen coordinates that
    account for the current `scrollLeft` transform (as they should for a
    correctly-implemented accessibility tree), scrolling the pane should
    move the row's reported rectangle left, independent of whether the
    scroll container itself is reachable. Tries, in ascending order of
    input-synthesis reliance:

    1. `Shift+MouseWheel` (`pywinauto.keyboard.send_keys('{VK_SHIFT down}')`
       bracketing `pywinauto.mouse.scroll`) - the standard Windows/Chromium
       convention for turning a vertical wheel gesture into horizontal
       scroll, using only pywinauto's own vetted input primitives (no
       hand-rolled `SendInput` struct).
    2. A plain vertical `pywinauto.mouse.scroll` at the same point, in case
       this container answers vertical wheel input with horizontal motion
       for some other reason (checked as a control, not expected to work).

    No assertion, no `--break` mode - this exists to produce a real,
    observed answer for P03's own docstring/evidence writeup to cite.
    """
    del break_mode
    left = REPO_ROOT / "tests/fixtures/text/left_long_line.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_long_line.txt"

    def cell_rects(win):
        """(left_cell_rect, right_cell_rect), found directly by each
        fixture's own distinguishing anchor text ('AAAA' / 'BBBB') via
        `find_by_text_containing` - not by the midline-x row classification
        `wait_for_row_shape`/`check_pane_geometry` use elsewhere. That
        classification is exactly what a real horizontal scroll would be
        expected to perturb (a row's x-position is the whole signal being
        probed here), so leaning on it as a *precondition* for reading the
        rectangles at all would make a real scroll effect look like a
        harness error instead of data. Anchor-text lookup has no such
        circularity: it does not care where on screen the matched element
        currently is."""
        left_leaf = find_by_text_containing(win, "AAAA")
        right_leaf = find_by_text_containing(win, "BBBB")
        lc = rc = None
        if left_leaf is not None:
            try:
                lc = left_leaf.rectangle()
            except Exception as exc:  # noqa: BLE001
                print(f"  (could not read left cell rectangle: {exc!r})")
        else:
            print("  (no descendant containing 'AAAA' found)")
        if right_leaf is not None:
            try:
                rc = right_leaf.rectangle()
            except Exception as exc:  # noqa: BLE001
                print(f"  (could not read right cell rectangle: {exc!r})")
        else:
            print("  (no descendant containing 'BBBB' found)")
        return lc, rc

    def fmt_rect(r):
        return "None" if r is None else f"(left={r.left}, right={r.right}, top={r.top})"

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [left, right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, ["AAAA", "BBBB"], timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(f"FAIL: compare view never rendered expected tokens: {missing}", file=sys.stderr)
                debug_dump(texts)
                return 1

            print("=== every non-empty automation_id in the tree ===", flush=True)
            any_aid = False
            for d in win.descendants():
                try:
                    aid = d.element_info.automation_id
                except Exception:  # noqa: BLE001
                    aid = ""
                if aid:
                    any_aid = True
                    print(f"  automation_id={aid!r} control_type={d.element_info.control_type!r}", flush=True)
            if not any_aid:
                print("  (none found anywhere in the tree)", flush=True)

            print("=== capability scan: every descendant with CurrentHorizontallyScrollable == True ===", flush=True)
            # Neither AutomationId nor class_name found `.diff-col-left`/
            # `.diff-col-right` on the first two CI runs (see the docstring) -
            # this looks for the ScrollPattern *capability* directly instead
            # of assuming the wrapper node survives Chromium's accessibility
            # tree under some identity this harness hasn't guessed yet.
            scrollable = []
            for d in win.descendants():
                try:
                    if bool(d.iface_scroll.CurrentHorizontallyScrollable):
                        scrollable.append(d)
                except Exception:  # noqa: BLE001
                    continue
            print(f"  found {len(scrollable)} horizontally-scrollable descendant(s)", flush=True)
            for d in scrollable:
                try:
                    ei = d.element_info
                    r = d.rectangle()
                    print(
                        f"    control_type={ei.control_type!r} automation_id={ei.automation_id!r} "
                        f"class_name={ei.class_name!r} rect=({r.left},{r.top})-({r.right},{r.bottom}) "
                        f"HorizontalScrollPercent={d.iface_scroll.CurrentHorizontalScrollPercent!r}",
                        flush=True,
                    )
                except Exception as exc:  # noqa: BLE001
                    print(f"    <error describing candidate: {exc!r}>", flush=True)

            left_pane = right_pane = None
            if len(scrollable) >= 2:
                scrollable.sort(key=lambda d: d.rectangle().left)
                left_pane, right_pane = scrollable[0], scrollable[-1]
                print("  using leftmost/rightmost by rect.left as left/right pane", flush=True)
            else:
                print(
                    "  could not locate two horizontally-scrollable elements by "
                    "capability either - proceeding with row-rectangle readback "
                    "only (see below); pattern-based attempts that need a pane "
                    "element are skipped",
                    flush=True,
                )

            def scroll_state(elem, label):
                try:
                    sc = elem.iface_scroll
                    state = {
                        "HorizontallyScrollable": sc.CurrentHorizontallyScrollable,
                        "HorizontalScrollPercent": sc.CurrentHorizontalScrollPercent,
                        "HorizontalViewSize": sc.CurrentHorizontalViewSize,
                    }
                except Exception as exc:  # noqa: BLE001
                    state = {"error": repr(exc)}
                print(f"  {label}: {state}", flush=True)
                return state

            def report_cells(label):
                lc, rc = cell_rects(win)
                print(f"  {label}: left cell {fmt_rect(lc)}, right cell {fmt_rect(rc)}", flush=True)
                return lc, rc

            print("\n=== initial state ===")
            if left_pane is not None:
                scroll_state(left_pane, "left pane (ScrollPattern)")
                scroll_state(right_pane, "right pane (ScrollPattern)")
            baseline_lc, baseline_rc = report_cells("initial row-cell rectangles")

            def try_attempt(label, fn):
                print(f"\n=== {label} ===", flush=True)
                try:
                    fn()
                    print("  call did not raise", flush=True)
                except Exception as exc:  # noqa: BLE001
                    print(f"  raised: {exc!r}", flush=True)
                if left_pane is not None:
                    scroll_state(left_pane, "left pane (ScrollPattern)")
                    scroll_state(right_pane, "right pane (ScrollPattern)")
                lc, rc = report_cells("row-cell rectangles")
                left_moved = (
                    baseline_lc is not None
                    and lc is not None
                    and (lc.left != baseline_lc.left or lc.right != baseline_lc.right)
                )
                right_moved = (
                    baseline_rc is not None
                    and rc is not None
                    and (rc.left != baseline_rc.left or rc.right != baseline_rc.right)
                )
                print(
                    f"  left cell moved: {left_moved}, right cell moved: {right_moved}",
                    flush=True,
                )
                return lc, rc

            if left_pane is not None:
                try_attempt(
                    "attempt 1: iface_scroll.SetScrollPercent(50, -1) on left pane",
                    lambda: left_pane.iface_scroll.SetScrollPercent(50, -1),
                )
                try_attempt(
                    "attempt 2: iface_scroll.Scroll(horizontal=LargeIncrement, vertical=NoAmount) on left pane",
                    lambda: left_pane.iface_scroll.Scroll(3, 2),
                )
                try_attempt(
                    "attempt 3: UIAWrapper.scroll('right', 'page') on left pane",
                    lambda: left_pane.scroll("right", "page"),
                )
                pt_rect = left_pane.rectangle()
            else:
                # No pane element at all - derive a screen point from the
                # left row's own cell rectangle instead, so the
                # input-synthesis attempts below still have somewhere real
                # on screen to target.
                pt_rect = baseline_lc

            if pt_rect is not None:
                # BUG on the previous CI run (fixed here): pt_rect (the
                # cell's own accessible rectangle) is NOT clipped to the
                # scroll viewport - its reported width matched the full
                # 2,000-character fixture line (right - left in the
                # thousands of px), so the naive "rectangle midpoint" this
                # used to compute landed at screen x=7743 on a runner whose
                # actual window is ~1044px wide: off-screen, on nothing,
                # explaining why every wheel attempt below observed no
                # change. Clamp the target point into the real, on-screen
                # window rectangle instead - the cell's *top* (218 on the
                # prior run, consistent between both cells) is used as-is,
                # since only the horizontal axis was ever suspect.
                win_rect = win.rectangle()
                x = min(max(pt_rect.left + 40, win_rect.left + 10), win_rect.right - 10)
                y = min(max(pt_rect.top + max(1, min(pt_rect.height(), 20) // 2), win_rect.top + 10), win_rect.bottom - 10)
                pt = (x, y)

                def plain_wheel():
                    from pywinauto import mouse  # noqa: PLC0415

                    mouse.scroll(coords=pt, wheel_dist=-10)

                try_attempt(f"attempt 4: plain vertical mouse wheel at {pt}", plain_wheel)

                def shift_wheel():
                    from pywinauto import mouse  # noqa: PLC0415
                    from pywinauto.keyboard import send_keys  # noqa: PLC0415

                    send_keys("{VK_SHIFT down}")
                    try:
                        mouse.scroll(coords=pt, wheel_dist=-10)
                    finally:
                        send_keys("{VK_SHIFT up}")

                try_attempt(f"attempt 5: Shift+MouseWheel at {pt}", shift_wheel)

                def raw_hwheel():
                    # Native WM_MOUSEHWHEEL via SendInput, bypassing the
                    # Shift+vertical-wheel convention entirely (stdlib
                    # ctypes only - no new dependency) - the most
                    # input-synthesis-heavy attempt this probe has, used
                    # only because every accessibility-pattern approach
                    # above was verified not to work.
                    import ctypes  # noqa: PLC0415

                    user32 = ctypes.windll.user32
                    user32.SetCursorPos(int(pt[0]), int(pt[1]))
                    MOUSEEVENTF_HWHEEL = 0x01000
                    WHEEL_DELTA = 120
                    user32.mouse_event(MOUSEEVENTF_HWHEEL, 0, 0, 10 * WHEEL_DELTA, 0)

                try_attempt(f"attempt 6: raw WM_MOUSEHWHEEL (SendInput) at {pt}", raw_hwheel)
            else:
                print(
                    "\n(no screen point available at all - baseline row-cell "
                    "rectangle could not be read - skipping the input-synthesis "
                    "attempts)",
                    file=sys.stderr,
                )
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print("\nOK: scrollprobe dump complete (diagnostic only - no assertion).")
    return 0


# ── P09 — Mergetool ──────────────────────────────────────────────────────────


def p09(binary, break_mode=False):
    """Launches `<binary> <local> <remote> <merged>` against the same
    fixture pair as P02 (a real diff - one hunk-apply button per changed
    hunk), invokes the first hunk's "Use this change" button, then the
    toolbar's "Save merge result" button, and asserts `<merged>` was
    actually written - both invoked via UIA's Invoke pattern (`invoke()`),
    not synthesized mouse/keyboard input (see that function's docstring
    for why). `merged` starts pre-seeded with a placeholder no real merge
    output could produce, so "was it overwritten" is unambiguous.

    Applying a real hunk first matters beyond realism: the toolbar Save
    button is disabled until the tab is dirty (`toolbar.rs`), so a no-op
    tab would make this test pass for the wrong reason.

    `--break`: checks for a placeholder string that can never be replaced,
    proving the assertion reads the file's real content rather than only
    checking existence.
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    placeholder = "PLACEHOLDER - must be overwritten by Save\n"

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        merged = scratch_path / "merged.txt"
        merged.write_text(placeholder)

        proc = launch(binary, [left, right, merged], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, FIXTURE_TOKENS, timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(
                    f"FAIL: compare view never rendered these expected tokens within "
                    f"{READY_TIMEOUT_S}s: {missing}",
                    file=sys.stderr,
                )
                debug_dump(texts)
                return 1

            apply_button = find_by_text_containing(win, "Use this change")
            if apply_button is None:
                print('FAIL: could not find a "Use this change" hunk-apply button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(apply_button)

            # The re-render that enables Save (tab becomes dirty) happens
            # asynchronously after invoke() returns - find it fresh and
            # retry rather than assume the tree already reflects the new
            # state (mirrors linux_harness.py's P09 retry loop, and the
            # git history behind it: "retry clicking Save until the async
            # re-render enables it").
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            clicked_save = False
            save_path_used = None
            while time.monotonic() < deadline and not clicked_save:
                save_button = find_by_text_containing(win, "Save merge result")
                if save_button is not None and is_enabled(save_button):
                    try:
                        save_path_used = invoke(save_button)
                        clicked_save = True
                    except Exception:  # noqa: BLE001 - transient COM/UIA error, retry
                        pass
                if not clicked_save:
                    time.sleep(POLL_INTERVAL_S)
            if not clicked_save:
                print('FAIL: could not click "Save merge result" within the timeout', file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            actual = placeholder
            while time.monotonic() < deadline:
                actual = merged.read_text()
                if actual != placeholder:
                    break
                time.sleep(POLL_INTERVAL_S)
            if break_mode:
                # No real Save output can ever equal this - proves the
                # comparison below is a genuine content check, not a
                # vacuous "file changed at all" test.
                required_content = "this exact string can never appear in real merge output"
            else:
                required_content = None
            if actual == placeholder:
                print(
                    f"FAIL: {merged} still holds its placeholder after "
                    f"{LAUNCH_TIMEOUT_S}s - Save did not write to it",
                    file=sys.stderr,
                )
                return 1
            if required_content is not None and actual != required_content:
                print(
                    f"FAIL: {merged}'s content {actual!r} != required {required_content!r}",
                    file=sys.stderr,
                )
                return 1
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        f"OK: applied a hunk and invoked Save ({save_path_used}); {merged.name} was "
        f"overwritten ({len(actual)} bytes, no longer the placeholder)."
    )
    return 0


# ── P10 — Binary/XLSX fail-closed policy ────────────────────────────────────


# RFC-078 B4 stage B2 round 2 (review 300 item 4): see `linux_harness.py`'s
# own P10 header comment - the same stale-message/stale-fixture problem,
# rewritten against the same three `matrix-plan.md` bullets.

BINARY_COMPARISON_OFF_MESSAGE = "Binary comparison is off. Enable it in Settings → Advanced."
BINARY_HEX_PREVIEW_MESSAGE = "Binary file — read-only comparison (hex preview)."
XLSX_READ_ONLY_MESSAGE = "Spreadsheet comparison is read-only."
XLSX_BASIC_OLD = REPO_ROOT / "crates/forskscope-compare/src/tests/fixtures/xlsx/basic/old.xlsx"
XLSX_BASIC_NEW = REPO_ROOT / "crates/forskscope-compare/src/tests/fixtures/xlsx/basic/new.xlsx"


def _p10_launch_and_find(binary, args, scratch_path, needles, no_save_button=True):
    """Shared steps for each of P10's three sub-tests: launch, connect,
    poll for every string in `needles` in the rendered text, confirm no
    Save control (read-only), terminate. Returns an error string, or
    `None` on success."""
    proc = launch(binary, args, scratch_path)
    try:
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
        except RuntimeError as exc:
            return str(exc)

        for needle in needles:
            deadline = time.monotonic() + READY_TIMEOUT_S
            found = None
            while time.monotonic() < deadline:
                found = find_by_text_containing(win, needle)
                if found is not None:
                    break
                time.sleep(POLL_INTERVAL_S)
            if found is None:
                debug_dump(collect_texts(win))
                return f"could not find text containing {needle!r} within {READY_TIMEOUT_S}s"

        if no_save_button and find_by_text_containing(win, "Save merge result") is not None:
            return "a 'Save merge result' button rendered for a read-only pair"
    finally:
        terminate(proc)
    return None


def p10(binary, break_mode=False):
    """Three sub-tests, matching `matrix-plan.md`'s current P10 bullets:

    1. A binary pair (`.bin`, a NUL byte in the leading sample -
       `file_kind::classify`), binary comparison off (the default, a
       fresh config directory): the fail-closed guidance message, no
       merge/save.
    2. The same pair, binary comparison on (seeded directly into
       `settings.json`, like P12's own theme/language sub-test -
       Settings' Advanced checkbox is behind a native-widget path this
       harness has no reliably-driven way to exercise beyond what P12's
       docstring already documents): the read-only hex-preview message,
       still no merge/save.
    3. A real `.xlsx` pair (`forskscope-compare`'s own `basic/` fixture,
       `old.xlsx` A1 "hello" -> `new.xlsx` A1 "world", confirmed by
       inspecting both workbooks directly): the structural cell-level
       change reaches the ordinary diff view ("A1 [value]: hello" /
       "A1 [value]: world"), still read-only.

    `--break`: each sub-test searches for a needle that cannot appear
    (sub-tests 1-2: the other sub-test's own message; sub-test 3: a cell
    value never written to either workbook), proving each check reads
    the actual rendered text rather than passing on any launch that
    doesn't crash.
    """
    # Real `%APPDATA%\forskscope`, cleared between launches - not an
    # environment-variable override, which `SHGetKnownFolderPath` would
    # ignore (see the module docstring, and P08/P12's own setup).
    config_dir = resolve_config_dir()

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left_bin = scratch_path / "left.bin"
        right_bin = scratch_path / "right.bin"
        left_bin.write_bytes(b"\x00\x01left binary content\x00")
        right_bin.write_bytes(b"\x00\x01right binary content\x00")

        # ── Sub-test 1: binary comparison off (fresh config, the default) ──
        clear_config_dir(config_dir)
        needle = BINARY_HEX_PREVIEW_MESSAGE if break_mode else BINARY_COMPARISON_OFF_MESSAGE
        err = _p10_launch_and_find(binary, [left_bin, right_bin], scratch_path, [needle])
        if err is not None:
            print(f"FAIL (binary comparison off): {err}", file=sys.stderr)
            return 1

        # ── Sub-test 2: binary comparison on (seeded settings.json) ────────
        clear_config_dir(config_dir)
        settings_v2 = json.loads(
            (
                REPO_ROOT
                / "crates/forskscope-desktop/src/tests/fixtures/persistence/settings-v2.json"
            ).read_text()
        )
        settings_v2["payload"]["enable_binary_comparison"] = True
        # The fixture's own baseline is Japanese; this sub-test checks
        # English message text, so it must be put back (same gotcha
        # P07's own setup docstring documents elsewhere in this file).
        settings_v2["payload"]["language"] = "en"
        (config_dir / "settings.json").write_text(json.dumps(settings_v2))
        needle = BINARY_COMPARISON_OFF_MESSAGE if break_mode else BINARY_HEX_PREVIEW_MESSAGE
        err = _p10_launch_and_find(binary, [left_bin, right_bin], scratch_path, [needle])
        if err is not None:
            print(f"FAIL (binary comparison on): {err}", file=sys.stderr)
            return 1

        # ── Sub-test 3: a real .xlsx pair, structurally compared ───────────
        clear_config_dir(config_dir)
        cell_needle = "A1 [value]: this cannot appear" if break_mode else "A1 [value]: hello"
        err = _p10_launch_and_find(
            binary,
            [XLSX_BASIC_OLD, XLSX_BASIC_NEW],
            scratch_path,
            [cell_needle, "A1 [value]: world", XLSX_READ_ONLY_MESSAGE],
        )
        if err is not None:
            print(f"FAIL (xlsx structural compare): {err}", file=sys.stderr)
            return 1

    print(
        "OK: binary-off guidance, binary-on hex preview, and the xlsx pair's "
        "structural cell change (A1: hello -> world) all rendered read-only, as expected."
    )
    return 0


# ── P04 — Merge, undo/redo, safe save (M5-B) ────────────────────────────────


def p04(binary, break_mode=False):
    """Two-argument compare mode (not mergetool): applies the first
    changed hunk via the "Use this change" button (UIA Invoke), watches
    the toolbar's Save button flip disabled -> enabled as the dirty-state
    signal (`toolbar.rs`: `disabled: !snap.is_dirty`), undoes via the
    toolbar's Undo button and confirms the apply reverted (Save goes back
    to disabled and "Use this change" reappears), redoes via the Redo
    button - RFC-097 stage 3 §4 moved Redo beside Undo in the primary
    toolbar, no "More" disclosure to open first - confirming the
    change is reapplied (Save re-enabled), then saves and checks: the
    saved file's exact resulting lines against what applying only the
    fixture's first (Replace) hunk predicts, a `.bak` sibling equal to
    the pre-save (original right fixture) content, and no leftover
    temp/sidecar file in the scratch working directory.

    KEYBOARD PATH NOT EXERCISED. RFC-078 P04 asks for "keyboard and
    mouse". `app.rs`'s Enter-key shortcut
    (`Key::Enter => apply_focused_hunk(...)`) is a raw `onkeydown`
    listener with no bound UI element - there is nothing for UIA (or any
    accessibility API, on any platform) to invoke for it, unlike a
    button's Invoke pattern. Per the M5-B handoff §3, this harness
    demonstrates only the mouse path (UIA Invoke on "Use this change",
    the same equivalent-path argument M5-A already used for Save); the
    keyboard path is recorded in the evidence doc as not executed /
    manual-outstanding, the same shape as F45's Windows sub-case - not
    silently skipped, not claimed as covered.

    `--break`: requires the saved file's content to equal a string no
    real Save output can ever produce, proving the final check reads
    real content rather than only "did the file change at all".
    """
    left_src = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    original_right = right_src.read_text()

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left = scratch_path / "left.txt"
        right = scratch_path / "right.txt"
        left.write_text(left_src.read_text())
        right.write_text(original_right)

        proc = launch(binary, [left, right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, FIXTURE_TOKENS, timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(
                    f"FAIL: compare view never rendered these expected tokens within "
                    f"{READY_TIMEOUT_S}s: {missing}",
                    file=sys.stderr,
                )
                debug_dump(texts)
                return 1

            if not wait_button_enabled(win, "Save merge result", False, timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL: Save is enabled before any hunk was applied - dirty state is wrong from the start", file=sys.stderr)
                return 1

            apply_button = find_by_text_containing(win, "Use this change")
            if apply_button is None:
                print('FAIL: could not find a "Use this change" hunk-apply button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(apply_button)

            if not wait_button_enabled(win, "Save merge result", True, timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL: Save button never became enabled after applying a hunk (dirty-state indicator did not appear)", file=sys.stderr)
                return 1

            undo_button = find_by_text_containing(win, "Undo last merge action")
            if undo_button is None or not is_enabled(undo_button):
                print("FAIL: could not find an enabled Undo button after applying a hunk", file=sys.stderr)
                return 1
            invoke(undo_button)

            if not wait_button_enabled(win, "Save merge result", False, timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL: Save button did not return to disabled after Undo - the apply was not reverted", file=sys.stderr)
                return 1
            if find_by_text_containing(win, "Use this change") is None:
                print('FAIL: "Use this change" button did not reappear after Undo - the hunk does not look reverted', file=sys.stderr)
                return 1

            redo_button = wait_for_exact(win, "Redo", control_type="Button", timeout_s=LAUNCH_TIMEOUT_S)
            if redo_button is None or not is_enabled(redo_button):
                print("FAIL: could not find an enabled Redo button", file=sys.stderr)
                return 1
            invoke(redo_button)

            if not wait_button_enabled(win, "Save merge result", True, timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL: Save button did not return to enabled after Redo - the change was not reapplied", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            clicked_save = False
            while time.monotonic() < deadline and not clicked_save:
                save_button = find_by_text_containing(win, "Save merge result")
                if save_button is not None and is_enabled(save_button):
                    try:
                        invoke(save_button)
                        clicked_save = True
                    except Exception:  # noqa: BLE001 - transient COM/UIA error, retry
                        pass
                if not clicked_save:
                    time.sleep(POLL_INTERVAL_S)
            if not clicked_save:
                print('FAIL: could not click "Save merge result" within the timeout', file=sys.stderr)
                return 1

            # Applying only the fixture's first (Replace) hunk left-to-right
            # replaces right's "new-line" with left's "old-line"; every
            # other line is unchanged (see the fixture pair and the module
            # docstring's FIXTURE_TOKENS list).
            expected_lines = (
                ["this exact content can never appear in real merge output"]
                if break_mode
                else ["alpha", "old-line", "gamma", "epsilon", "zeta", "insert-line"]
            )
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            actual_lines = right.read_text().splitlines()
            while time.monotonic() < deadline and actual_lines != expected_lines:
                time.sleep(POLL_INTERVAL_S)
                actual_lines = right.read_text().splitlines()
            if actual_lines != expected_lines:
                print(f"FAIL: {right}'s content {actual_lines!r} != expected {expected_lines!r}", file=sys.stderr)
                return 1

            bak = right.with_name(right.name + ".bak")
            if not bak.exists():
                print(f"FAIL: no backup sibling {bak} was created", file=sys.stderr)
                return 1
            if bak.read_text() != original_right:
                print(f"FAIL: {bak}'s content does not equal the pre-save (original right fixture) content", file=sys.stderr)
                return 1

            leftover = [
                p.name
                for p in scratch_path.iterdir()
                if p.name not in {"left.txt", "right.txt", bak.name}
            ]
            if leftover:
                print(f"FAIL: leftover temp/sidecar files remain in the working directory: {leftover}", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        "OK: applied a hunk via mouse/Invoke, watched Save track dirty state through "
        "undo and redo, saved, and verified the saved content, .bak, and clean working "
        "directory. Keyboard path (Enter) NOT exercised - see this function's docstring."
    )
    return 0


# ── P05 — External modification (M5-B) ──────────────────────────────────────


def p05(binary, break_mode=False):
    """Three fresh launches against scratch copies of the P02/P04 fixture
    pair, each applying the first hunk (so the ordinary toolbar Save
    button - gated on `is_dirty` - is actually clickable) and then
    modifying the right file's bytes externally before attempting a
    write, exercising one of the three outcomes:

    1. Cancel: Save is blocked by `OverwriteModal` ("File changed on
       disk"); the on-disk file still holds the externally-written bytes
       both before and after clicking Cancel.
    2. Overwrite: confirms the write; the resulting `.bak` sibling's
       bytes equal the *externally-modified* content that was just
       overwritten (not the original pre-modification content -
       `save_text` backs up the target's current on-disk bytes
       immediately before replacing them).
    3. Save As, to a different path: the original target is left with
       its externally-modified bytes untouched; the new path holds the
       app's content.

    `--break` (time-boxed to sub-case 2, the one with the meaningful byte
    comparison): requires the `.bak` sibling's bytes to equal a string
    this harness never externally writes, proving the comparison reads
    real bytes rather than only checking existence.
    """
    left_src = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    left_text = left_src.read_text()
    original_right = right_src.read_text()
    external_content = "EXTERNALLY-MODIFIED-CONTENT\nsecond line\n"
    expected_saved_lines = ["alpha", "old-line", "gamma", "epsilon", "zeta", "insert-line"]

    def fresh_pair(scratch_path):
        left = scratch_path / "left.txt"
        right = scratch_path / "right.txt"
        left.write_text(left_text)
        right.write_text(original_right)
        return left, right

    def open_and_dirty(scratch, left, right):
        """Launches, waits for the diff to render, applies the first
        hunk, and waits for the dirty-state Save-enabled signal - the
        common setup all three sub-cases share before their own external
        modification and action."""
        proc = launch(binary, [left, right], scratch)
        app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
        ok, texts, missing = wait_for_tokens(win, FIXTURE_TOKENS, timeout_s=READY_TIMEOUT_S)
        if not ok:
            raise AssertionError(f"compare view never rendered expected tokens: {missing}")
        apply_button = find_by_text_containing(win, "Use this change")
        if apply_button is None:
            raise AssertionError('could not find a "Use this change" hunk-apply button')
        invoke(apply_button)
        if not wait_button_enabled(win, "Save merge result", True, timeout_s=LAUNCH_TIMEOUT_S):
            raise AssertionError("Save button never became enabled after applying a hunk")
        return proc, win

    # ── Sub-case 1: Cancel ───────────────────────────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left, right = fresh_pair(scratch_path)
        proc = None
        try:
            proc, win = open_and_dirty(scratch, left, right)
            right.write_text(external_content)

            save_button = find_by_text_containing(win, "Save merge result")
            invoke(save_button)
            if not wait_for_tokens(win, ["File changed on disk"], timeout_s=READY_TIMEOUT_S)[0]:
                print('FAIL(P05-cancel): the "File changed on disk" conflict modal never appeared', file=sys.stderr)
                return 1
            if right.read_text() != external_content:
                print("FAIL(P05-cancel): the target was overwritten despite the conflict - Save should have been blocked", file=sys.stderr)
                return 1

            cancel_button = modal_action_button(win, "Cancel")
            if cancel_button is None:
                print('FAIL(P05-cancel): could not find the modal\'s "Cancel" button', file=sys.stderr)
                return 1
            invoke(cancel_button)
            if not wait_gone(win, "File changed on disk", timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL(P05-cancel): the conflict dialog never dismissed after Cancel", file=sys.stderr)
                return 1
            if right.read_text() != external_content:
                print("FAIL(P05-cancel): the target's bytes changed after Cancel - it must stay exactly as externally modified", file=sys.stderr)
                return 1
        except (RuntimeError, AssertionError) as exc:
            print(f"FAIL(P05-cancel): {exc}", file=sys.stderr)
            return 1
        finally:
            if proc is not None:
                terminate(proc)

    # ── Sub-case 2: Overwrite ────────────────────────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left, right = fresh_pair(scratch_path)
        proc = None
        try:
            proc, win = open_and_dirty(scratch, left, right)
            right.write_text(external_content)

            save_button = find_by_text_containing(win, "Save merge result")
            invoke(save_button)
            if not wait_for_tokens(win, ["File changed on disk"], timeout_s=READY_TIMEOUT_S)[0]:
                print('FAIL(P05-overwrite): the "File changed on disk" conflict modal never appeared', file=sys.stderr)
                return 1

            overwrite_button = modal_action_button(win, "Overwrite")
            if overwrite_button is None:
                print('FAIL(P05-overwrite): could not find the modal\'s "Overwrite" button', file=sys.stderr)
                return 1
            invoke(overwrite_button)
            if not wait_gone(win, "File changed on disk", timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL(P05-overwrite): the conflict dialog never dismissed after Overwrite", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            actual_lines = right.read_text().splitlines()
            while time.monotonic() < deadline and actual_lines != expected_saved_lines:
                time.sleep(POLL_INTERVAL_S)
                actual_lines = right.read_text().splitlines()
            if actual_lines != expected_saved_lines:
                print(f"FAIL(P05-overwrite): {right}'s content {actual_lines!r} != expected {expected_saved_lines!r}", file=sys.stderr)
                return 1

            bak = right.with_name(right.name + ".bak")
            expected_bak = (
                "IMPOSSIBLE - this harness never externally writes this content"
                if break_mode
                else external_content
            )
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            actual_bak = bak.read_text() if bak.exists() else None
            while time.monotonic() < deadline and actual_bak != expected_bak:
                time.sleep(POLL_INTERVAL_S)
                actual_bak = bak.read_text() if bak.exists() else None
            if actual_bak != expected_bak:
                print(f"FAIL(P05-overwrite): {bak}'s content {actual_bak!r} != expected {expected_bak!r} (must equal the externally-modified bytes it replaced)", file=sys.stderr)
                return 1
        except (RuntimeError, AssertionError) as exc:
            print(f"FAIL(P05-overwrite): {exc}", file=sys.stderr)
            return 1
        finally:
            if proc is not None:
                terminate(proc)

    if break_mode:
        print("OK(break): the .bak content check correctly rejected an impossible required value.")
        return 0

    # ── Sub-case 3: Save As, to a different path ────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left, right = fresh_pair(scratch_path)
        new_path = scratch_path / "saved_as.txt"
        proc = None
        try:
            proc, win = open_and_dirty(scratch, left, right)
            right.write_text(external_content)

            save_as_button = find_by_text_containing(win, "Save As")
            if save_as_button is None:
                print('FAIL(P05-saveas): could not find the "Save As" toolbar button', file=sys.stderr)
                return 1
            invoke(save_as_button)

            edit = wait_for_first(win, "Edit", timeout_s=LAUNCH_TIMEOUT_S)
            if edit is None:
                print("FAIL(P05-saveas): could not find the Save As path input", file=sys.stderr)
                return 1
            edit.set_edit_text(str(new_path))

            save_click_button = modal_action_button(win, "Save")
            if save_click_button is None:
                print('FAIL(P05-saveas): could not find the Save As dialog\'s own "Save" button', file=sys.stderr)
                return 1
            invoke(save_click_button)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and not new_path.exists():
                time.sleep(POLL_INTERVAL_S)
            if not new_path.exists():
                print(f"FAIL(P05-saveas): {new_path} was never written", file=sys.stderr)
                return 1

            if right.read_text() != external_content:
                print("FAIL(P05-saveas): the original target's bytes changed - Save As must never touch it", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            actual_lines = new_path.read_text().splitlines()
            while time.monotonic() < deadline and actual_lines != expected_saved_lines:
                time.sleep(POLL_INTERVAL_S)
                actual_lines = new_path.read_text().splitlines()
            if actual_lines != expected_saved_lines:
                print(f"FAIL(P05-saveas): {new_path}'s content {actual_lines!r} != expected {expected_saved_lines!r}", file=sys.stderr)
                return 1
        except (RuntimeError, AssertionError) as exc:
            print(f"FAIL(P05-saveas): {exc}", file=sys.stderr)
            return 1
        finally:
            if proc is not None:
                terminate(proc)

    print(
        "OK: Cancel blocked the write and preserved the externally-modified bytes; "
        "Overwrite wrote the app's content and backed up the externally-modified bytes "
        "it replaced; Save As wrote to a new path and left the original target untouched."
    )
    return 0


# ── P06 — Async identity (M5-B) ──────────────────────────────────────────────


def _pair_content(tag, token, num_lines=8_000):
    """Synthetic left/right text, distinguished by `token` in the right
    file's first line plus scattered per-`tag` differences every 20
    lines - large enough for loading (I/O + `compute_diff`, off the UI
    thread via `tokio::task::spawn_blocking`, per `state/compare.rs`) to
    take a real, observable amount of wall-clock time (RFC-078: "a light
    but real exercise", not an internal timing hook), without needing an
    enlarged timeout budget to match. Scaled down twice from an initial
    300,000-line/300-line-spacing attempt (M5-B, first CI run: three
    sequential process launches each waiting up to a minute pushed the
    whole case close to ten minutes) and a 60,000-line follow-up (M5-B,
    third CI run: still timed out waiting for the second reload - this
    app+runner combination is evidently slower to load even a
    tens-of-thousands-of-lines file than assumed). The correctness being
    tested (identity/reload) doesn't need files this large, just
    genuinely slow enough to give a real interaction window - see
    `p06`'s own launch-timeout override for the other half of this fix."""
    left_lines = [f"line-{tag}-{i:06d}" for i in range(num_lines)]
    right_lines = list(left_lines)
    for i in range(0, num_lines, 20):
        right_lines[i] = f"line-{tag}-{i:06d}-CHANGED-{token}"
    right_lines.insert(0, f"TOKEN-{token}")
    return "\n".join(left_lines) + "\n", "\n".join(right_lines) + "\n"


def _write_large_pair(scratch_path, tag, token):
    left_text, right_text = _pair_content(tag, token)
    left = scratch_path / f"{tag}-left.txt"
    right = scratch_path / f"{tag}-right.txt"
    left.write_text(left_text)
    right.write_text(right_text)
    return left, right


def _rewrite_pair(left, right, tag, token):
    left_text, right_text = _pair_content(tag, token)
    left.write_text(left_text)
    right.write_text(right_text)


def p06(binary, break_mode=False):
    """Two large, deliberately slow comparisons at once, plus a
    double-reload - RFC-078: "Deterministic automated tests remain the
    primary proof; this case confirms runtime integration", so this is a
    light but real exercise, not elaborate timing machinery: two
    60,000-line synthetic file pairs with scattered differences give
    loading (I/O + `compute_diff`) a real observable duration, no
    internal API/env-var hook involved. (Scaled down from an initial
    300,000-line attempt that pushed this case toward ten minutes on a
    busy CI runner - see `_pair_content`'s docstring.)

    The double-reload is NOT a literal overlapping race (deviation,
    reported - see the code below): `diff.rs` renders no Toolbar at all
    while `TabState::Loading`, and there is no reload keyboard shortcut,
    so a second reload is structurally unreachable through the UI while
    the first is in flight, on any platform - the same shape of finding
    as P04's keyboard path. What's exercised instead: firing the second
    reload the moment the UI allows it again, still asserting the
    *second* reload's content is what's ultimately displayed.

    Two tabs, as two independent `forskscope.exe` processes rather than
    two tabs of one running instance: opening a second comparison in-app
    while the first is still loading would go through Explorer's
    file-tree row selection, which depends on the exact UIA control type
    WebView2 maps a bare `role="row"` div to - the same open question
    `windows-11.md`'s P02 section already flags as unresolved and
    explicitly defers to settle before M5-C's P03, not discover here.
    The M5-B handoff explicitly allows either approach ("whichever is
    achievable, document which you did"); this harness uses two
    processes. "tab index 0" / the remaining tab(s) below read as "the
    first-launched process" / "the second-launched process".

    Falsifiability: each fixture pair's right file carries a token unique
    to it (`TOKEN-AAAA` / `TOKEN-BBBB`), so a check that only confirmed
    "some window with some content exists" would pass even if process
    B's window were showing process A's content, blank output, or a
    crash. The check below requires B's own token to be present in B's
    accessible text *and* requires A's token to be absent from it - a
    check that only ever verified two windows existed would not catch a
    identity leak between them; this one does. The reload half is
    analogous: it requires the *first* reload's token to be replaced by
    the *second* reload's, not merely that a reload happened at all.

    `--break`: requires process B's window to show process A's token
    instead of its own, and (independently) requires the reload check to
    find the *first* reload's token still present - both impossible
    under correct behavior, proving neither check is vacuous. The
    reload half is skipped in normal mode's `--break` run for CI time;
    see the code below.
    """
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left_a, right_a = _write_large_pair(scratch_path, "a", "AAAA")
        left_b, right_b = _write_large_pair(scratch_path, "b", "BBBB")

        proc_a = launch(binary, [left_a, right_a], scratch)
        proc_b = launch(binary, [left_b, right_b], scratch)
        try:
            # Give A a real moment to start loading before tearing it
            # down - the point under test is "closed while loading", not
            # "never given a chance to start".
            time.sleep(0.5)
            terminate(proc_a)

            app_b, win_b = connect(proc_b.pid, timeout_s=LAUNCH_TIMEOUT_S)
            needed_token = "TOKEN-AAAA" if break_mode else "TOKEN-BBBB"
            ok, texts, missing = wait_for_tokens(win_b, [needed_token], timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(f"FAIL: process B never rendered {needed_token!r}: missing {missing}", file=sys.stderr)
                debug_dump(texts)
                return 1
            blob = "\n".join(texts)
            if not break_mode and "TOKEN-AAAA" in blob:
                print("FAIL: process B's window shows process A's token - cross-tab identity leak", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc_a)
            terminate(proc_b)

        if break_mode:
            print("OK(break): process-identity check correctly rejected the impossible required token.")
            return 0

        # ── Double reload: the second (latest) reload wins ──────────────────
        # NOT a literal overlapping race (deviation, reported): `diff.rs`
        # renders no Toolbar at all while `TabState::Loading` (a bare
        # loading-spinner view instead - confirmed by reading the
        # component), and there is no keyboard shortcut for reload
        # (`app.rs`'s onkeydown has none), so the *only* UI path to
        # trigger a second reload is the toolbar button, which is
        # unreachable for the entire duration the first reload is in
        # flight. A true concurrent-generation race is therefore
        # structurally unreachable through this app's UI on any
        # platform - the same shape of finding as P04's keyboard path.
        # What this exercises instead: firing a second reload the moment
        # the UI allows another interaction (as soon as the first
        # reload's Ready state - and its Toolbar - reappears), with a
        # still-real, still-meaningful assertion: the *second* reload's
        # content is what's ultimately displayed, not stale first-reload
        # content left over from a missed re-render. RFC-078's own
        # framing already gives deterministic tests the primary-proof
        # role here ("this case confirms runtime integration").
        left_r, right_r = _write_large_pair(scratch_path, "reload", "V1")
        proc = launch(binary, [left_r, right_r], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, ["TOKEN-V1"], timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(f"FAIL(reload): initial load never rendered TOKEN-V1: {missing}", file=sys.stderr)
                return 1

            if find_by_text_containing(win, "Reload files from disk") is None:
                print('FAIL(reload): could not find the "Reload files from disk" toolbar button', file=sys.stderr)
                return 1

            # Generous, reload-specific budget (not the shared
            # READY_TIMEOUT_S): the second wait must cover the *entire*
            # first reload's load time before its button reappears at
            # all (M5-B, third CI run: 60s was not enough headroom on a
            # busy runner even for the reduced 8,000-line fixture).
            reload_timeout_s = 180
            _rewrite_pair(left_r, right_r, "reload", "V2")
            try:
                wait_and_invoke(win, "Reload files from disk", timeout_s=reload_timeout_s)
            except RuntimeError as exc:
                print(f"FAIL(reload): could not click the first reload: {exc}", file=sys.stderr)
                return 1

            _rewrite_pair(left_r, right_r, "reload", "V3")
            try:
                wait_and_invoke(win, "Reload files from disk", timeout_s=reload_timeout_s)
            except RuntimeError as exc:
                print(f"FAIL(reload): could not click the second reload: {exc}", file=sys.stderr)
                return 1

            ok, texts, missing = wait_for_tokens(win, ["TOKEN-V3"], timeout_s=reload_timeout_s)
            if not ok:
                print(f"FAIL(reload): final state never settled to TOKEN-V3: {missing}", file=sys.stderr)
                debug_dump(texts)
                return 1
            blob = "\n".join(texts)
            if "TOKEN-V2" in blob:
                print("FAIL(reload): the first reload's (stale) content is still displayed - the second reload did not win", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL(reload): {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        "OK: process B kept its own identity after A closed mid-load; the second of two "
        "rapid reloads is what's ultimately displayed."
    )
    return 0


# ── P08 — Persistence recovery (M5-B) ────────────────────────────────────────

FUTURE_SESSION_JSON = json.dumps(
    {
        "schema_name": "session",
        "schema_version": 99,
        "app_version": "0.165.1",
        "created_unix": 0,
        "updated_unix": 0,
        "payload": {},
    }
)
CORRUPT_SESSION_JSON = "{not valid json"


def _p08_wait_for_unversioned_dialog(win, title, timeout_s=READY_TIMEOUT_S):
    """Review 407 round 2 item 2: the shared title (e.g. "Settings file
    could not be read") also appears on any other `CorruptPreserved`
    dialog, so finding it alone can't tell Unversioned apart. Waits for
    the title, then separately waits for a fragment of the Unversioned
    body ("0.165.0 or earlier") to appear as well; returns an error
    string, or `None` on success."""
    if wait_for_exact(win, title, timeout_s=timeout_s) is None:
        return f'the "{title}" dialog never appeared'
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if find_by_text_containing(win, UNVERSIONED_BODY_FRAGMENT) is not None:
            return None
        time.sleep(POLL_INTERVAL_S)
    return (
        f'the "{title}" dialog appeared but not its Unversioned body '
        f"('{UNVERSIONED_BODY_FRAGMENT}') - cannot tell it apart from a generic corrupt-file dialog"
    )


UNVERSIONED_BODY_FRAGMENT = "0.165.0 or earlier"


def _p08_unversioned_subcase(binary, config_dir):
    """Unversioned (F248, RFC-076's 2026-12-28 amendment): legacy v0
    settings.json/session.json (the exact fixtures the project's own
    Rust tests use - `crates/forskscope-desktop/src/tests/fixtures/persistence/`)
    are no longer imported from 0.207.0 onward - each produces its own
    blocking dialog ("Settings/Session file could not be read"),
    settings' first then session's, both dismissed here with "Continue
    with defaults". Asserts both files stay byte-for-byte unchanged and
    neither gets a `.pre-v2.bak` sibling (that backup belonged to the
    removed migration).

    Review 407 round 2: each dialog's own Unversioned body is now
    confirmed too, not just its shared title (item 2,
    `_p08_wait_for_unversioned_dialog`); and the bytes are read after a
    clean quit via `_p14_quit_app` (the same real close P14 uses), not a
    `terminate()` kill - a kill leaves both files untouched regardless of
    whether write-disabled is actually honoured on the way out (item 3).
    """
    settings_v0 = (
        REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/settings-v0.json"
    ).read_text()
    session_v0 = (
        REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/session-v0.json"
    ).read_text()
    clear_config_dir(config_dir)
    (config_dir / "settings.json").write_text(settings_v0)
    (config_dir / "session.json").write_text(session_v0)

    with tempfile.TemporaryDirectory() as cwd:
        proc = launch(binary, [], cwd)
        quit_ok = False
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)

            err = _p08_wait_for_unversioned_dialog(win, "Settings file could not be read")
            if err is not None:
                print(f"FAIL(P08-unversioned): {err}", file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            settings_button = wait_for_exact(win, "Continue with defaults", control_type="Button", timeout_s=READY_TIMEOUT_S)
            if settings_button is None:
                print('FAIL(P08-unversioned): could not find the settings dialog\'s "Continue with defaults" button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(settings_button)
            if not wait_gone(win, "Settings file could not be read", timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL(P08-unversioned): the settings recovery dialog never dismissed", file=sys.stderr)
                return 1

            err = _p08_wait_for_unversioned_dialog(win, "Session file could not be read")
            if err is not None:
                print(f"FAIL(P08-unversioned): {err}", file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            session_button = wait_for_exact(win, "Continue with defaults", control_type="Button", timeout_s=READY_TIMEOUT_S)
            if session_button is None:
                print('FAIL(P08-unversioned): could not find the session dialog\'s "Continue with defaults" button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(session_button)
            if not wait_gone(win, "Session file could not be read", timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL(P08-unversioned): the session recovery dialog never dismissed", file=sys.stderr)
                return 1

            if proc.poll() is not None:
                print(f'FAIL(P08-unversioned): the process exited ({proc.returncode}) after dismissing both dialogs - it should keep running', file=sys.stderr)
                return 1

            time.sleep(1.0)  # give any (incorrect) write a moment to land

            quit_ok = _p14_quit_app(win, proc, timeout_s=LAUNCH_TIMEOUT_S)
            if not quit_ok:
                print("FAIL(P08-unversioned): closing the window did not make the process exit - not falling back to a kill silently", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL(P08-unversioned): {exc}", file=sys.stderr)
            return 1
        finally:
            if not quit_ok:
                terminate(proc)

    settings_after = (config_dir / "settings.json").read_text()
    if settings_after != settings_v0:
        print(
            f"FAIL(P08-unversioned): settings.json bytes changed after Continue with defaults - "
            f"write-disabled did not hold. Expected {settings_v0!r}, got {settings_after!r}",
            file=sys.stderr,
        )
        return 1
    session_after = (config_dir / "session.json").read_text()
    if session_after != session_v0:
        print(
            f"FAIL(P08-unversioned): session.json bytes changed after Continue with defaults - "
            f"write-disabled did not hold. Expected {session_v0!r}, got {session_after!r}",
            file=sys.stderr,
        )
        return 1

    settings_bak = config_dir / "settings.json.pre-v2.bak"
    session_bak = config_dir / "session.json.pre-v2.bak"
    if settings_bak.exists() or session_bak.exists():
        print(
            "FAIL(P08-unversioned): an unversioned file must never get a .pre-v2.bak - "
            "that belonged to the removed migration",
            file=sys.stderr,
        )
        return 1

    print(
        "OK: unversioned (v0) settings/session each showed their own dialog (title and body "
        "both confirmed), both dismissed with Continue with defaults; the app was then quit "
        "cleanly, and both files were confirmed byte-for-byte unchanged with no .pre-v2.bak."
    )
    return 0


def _p08_exit_subcase(binary, config_dir, break_mode):
    """Future-schema session.json -> Exit -> the process must actually be
    gone, not just the window/dialog. Per the M5-B handoff §4/§6, this is
    the single most important check in P08: "Assert the process state,
    not just the dialog's disappearance. An Exit that dismisses the
    dialog and leaves a zombie is a failure that looks like a pass."
    Process liveness is checked with `psutil.pid_exists`, not `proc.poll()`
    alone, because polling a `subprocess.Popen` you spawned only reflects
    *your own process's* wait() bookkeeping - `psutil` queries the OS
    directly, the same thing an external operator checking for a zombie
    would do.
    """
    import psutil  # noqa: PLC0415 - Windows-only, lazily imported like pywinauto

    clear_config_dir(config_dir)
    (config_dir / "session.json").write_text(FUTURE_SESSION_JSON)

    with tempfile.TemporaryDirectory() as cwd:
        proc = launch(binary, [], cwd)
        gone = False
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            exit_button = wait_for_exact(win, "Exit", control_type="Button", timeout_s=READY_TIMEOUT_S)
            if exit_button is None:
                print('FAIL(P08-exit): could not find the "Exit" recovery-dialog button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(exit_button)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                if not psutil.pid_exists(proc.pid):
                    gone = True
                    break
                time.sleep(POLL_INTERVAL_S)

            if break_mode:
                # Deliberately require the impossible: that the process is
                # STILL running after Exit. Real Exit behavior never
                # leaves this true, so this run is expected to (and must)
                # fail - proving the liveness check would actually catch
                # a zombie, not just rubber-stamp "the dialog is gone".
                if gone:
                    print(
                        "FAIL(P08-exit --break): the process exited as expected, but --break "
                        "requires it to still be running - this IS the falsifiability "
                        "demonstration succeeding: the real check below is not vacuous.",
                        file=sys.stderr,
                    )
                    return 1
                print("OK(break): unexpectedly still running - see message above.")
                return 0

            if not gone:
                print(
                    f"FAIL(P08-exit): pid {proc.pid} is STILL RUNNING {LAUNCH_TIMEOUT_S}s after "
                    f"clicking Exit (psutil.pid_exists == True) - the dialog may have closed but "
                    f"the process did not",
                    file=sys.stderr,
                )
                return 1
        except RuntimeError as exc:
            print(f"FAIL(P08-exit): {exc}", file=sys.stderr)
            return 1
        finally:
            if not gone:
                try:
                    if psutil.pid_exists(proc.pid):
                        proc.kill()
                except Exception:  # noqa: BLE001
                    pass

    print(f"OK: Exit terminated pid {proc.pid} - confirmed gone via psutil.pid_exists() within {LAUNCH_TIMEOUT_S}s.")
    return 0


def _p08_continue_subcase(binary, config_dir):
    """Future-schema session.json -> "Continue with defaults" -> the app
    keeps running (dialog dismissed, process still alive) and
    session.json's bytes are unchanged on disk (write-disabled, per
    `SessionRuntimeResolution::write_disabled`)."""
    clear_config_dir(config_dir)
    session_path = config_dir / "session.json"
    original_bytes = FUTURE_SESSION_JSON.encode("utf-8")
    session_path.write_bytes(original_bytes)

    with tempfile.TemporaryDirectory() as cwd:
        proc = launch(binary, [], cwd)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            button = wait_for_exact(win, "Continue with defaults", control_type="Button", timeout_s=READY_TIMEOUT_S)
            if button is None:
                print('FAIL(P08-continue): could not find the "Continue with defaults" button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(button)

            if not wait_gone(win, "Session file is from a newer version", timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL(P08-continue): the recovery dialog never dismissed", file=sys.stderr)
                return 1
            if proc.poll() is not None:
                print(f'FAIL(P08-continue): the process exited ({proc.returncode}) after "Continue with defaults" - it should keep running', file=sys.stderr)
                return 1

            time.sleep(1.0)  # give any (incorrect) write a moment to land
            current_bytes = session_path.read_bytes()
            if current_bytes != original_bytes:
                print(
                    f"FAIL(P08-continue): session.json bytes changed after Continue with "
                    f"defaults - write-disabled did not hold. Expected {original_bytes!r}, "
                    f"got {current_bytes!r}",
                    file=sys.stderr,
                )
                return 1
        except RuntimeError as exc:
            print(f"FAIL(P08-continue): {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print("OK: Continue with defaults dismissed the dialog, the app kept running, and session.json's bytes were unchanged on disk.")
    return 0


def _p08_reset_subcase(binary, config_dir):
    """Corrupt session.json -> "Reset and back up" -> the dialog
    dismisses, session.json is reset to a fresh default v2 envelope, and
    a `.reset.bak` sibling holds the original corrupt bytes
    (`ensure_reset_backup` / `<name>.reset.bak` - confirmed by reading
    `persist/schema/repository.rs`, not assumed)."""
    clear_config_dir(config_dir)
    session_path = config_dir / "session.json"
    session_path.write_text(CORRUPT_SESSION_JSON)
    bak_path = config_dir / "session.json.reset.bak"

    with tempfile.TemporaryDirectory() as cwd:
        proc = launch(binary, [], cwd)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            button = wait_for_exact(win, "Reset and back up", control_type="Button", timeout_s=READY_TIMEOUT_S)
            if button is None:
                print('FAIL(P08-reset): could not find the "Reset and back up" button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(button)

            if not wait_gone(win, "Session file could not be read", timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL(P08-reset): the recovery dialog never dismissed", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            bak_bytes = bak_path.read_bytes() if bak_path.exists() else None
            while time.monotonic() < deadline and bak_bytes is None:
                time.sleep(POLL_INTERVAL_S)
                bak_bytes = bak_path.read_bytes() if bak_path.exists() else None
            expected_corrupt = CORRUPT_SESSION_JSON.encode("utf-8")
            if bak_bytes != expected_corrupt:
                print(f"FAIL(P08-reset): {bak_path}'s bytes {bak_bytes!r} != the original corrupt bytes {expected_corrupt!r}", file=sys.stderr)
                return 1

            new_bytes = session_path.read_bytes()
            if new_bytes == expected_corrupt:
                print("FAIL(P08-reset): session.json still holds the corrupt bytes after Reset", file=sys.stderr)
                return 1
            try:
                envelope = json.loads(new_bytes)
            except json.JSONDecodeError:
                print(f"FAIL(P08-reset): session.json after Reset is not valid JSON: {new_bytes!r}", file=sys.stderr)
                return 1
            if envelope.get("schema_name") != "session" or envelope.get("schema_version") != 2:
                print(f"FAIL(P08-reset): session.json after Reset is not a versioned v2 envelope: {envelope!r}", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL(P08-reset): {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(f"OK: Reset and back up dismissed the dialog, wrote a fresh v2 session.json, and backed up the original corrupt bytes to {bak_path}.")
    return 0


def p08(binary, break_mode=False):
    """The highest-value case in M5-B (handoff §4): F37's amendment
    requires all three recovery-dialog choices - Exit, Continue (either
    variant), Reset - exercised, with the process's actual state
    asserted, not just the dialog's disappearance. Runs four sub-checks
    in sequence against the runner's real (but disposable) config
    directory (see the module docstring): Unversioned settings/session
    (F248, RFC-076's 2026-12-28 amendment - each dismissed with Continue
    with defaults, bytes unchanged, no .pre-v2.bak), Exit (process
    confirmed gone via `psutil`), Continue with defaults (write stays
    disabled), and Reset and back up (file reset, original backed up).
    Each launch clears and reseeds the config directory first, so the
    four sub-checks never see each other's state.

    `--break`: runs only the Exit sub-case (the specifically-flagged
    vacuous-pass risk per handoff §6: "a check that passes whenever the
    dialog closes, regardless of whether the process died"), inverted to
    require the process to still be running - see
    `_p08_exit_subcase`'s docstring.
    """
    config_dir = resolve_config_dir()
    try:
        if break_mode:
            return _p08_exit_subcase(binary, config_dir, break_mode=True)

        rc = _p08_unversioned_subcase(binary, config_dir)
        if rc != 0:
            return rc
        rc = _p08_exit_subcase(binary, config_dir, break_mode=False)
        if rc != 0:
            return rc
        rc = _p08_continue_subcase(binary, config_dir)
        if rc != 0:
            return rc
        rc = _p08_reset_subcase(binary, config_dir)
        if rc != 0:
            return rc
    finally:
        try:
            clear_config_dir(config_dir)
        except Exception:  # noqa: BLE001
            pass

    print(
        "OK: P08 all sub-cases passed - Unversioned settings/session (bytes unchanged, no "
        ".pre-v2.bak), Exit (process confirmed gone), Continue with defaults (write-disabled "
        "held), Reset and back up (file reset, original backed up)."
    )
    return 0


# ── P12 — Session/settings restart (M5-B) ───────────────────────────────────


def p12(binary, break_mode=False):
    """Changes theme/language/font size via the Settings dialog, exits,
    relaunches with no CLI arguments, and confirms restoration - then
    confirms tab restore happens only on a no-args relaunch, not one with
    explicit CLI paths.

    Settings dialog controls are located by accessible name now (F261,
    handoff 147: every one of these `<select>`s renders its own `label
    for`/`id` pair or an `aria_label` in `settings/modal.rs`, so UIA
    exposes a real name beyond the generic ComboBox role) - "Theme"/
    "Language" on the first launch (still English), "テーマ"/"言語" after
    the restart (the persisted language is now Japanese, so the labels
    read back in Japanese too - the same strings `select_dropdown`
    already set them to). The font-size number input is set via
    `set_edit_text()` (UIA's ValuePattern.SetValue), the same
    pattern-based-not-synthesized approach as every other interaction in
    this harness.

    Tab-restore-only-without-explicit-args is checked against a directly
    constructed `session.json` (**deviation, reported - twice over**):

    1. Exercising it via Explorer's own file-selection UI in-app would
       mean driving Explorer's file-tree rows, which is exactly the
       `role="row"` UIA-control-type uncertainty `windows-11.md`'s P02
       section already flagged as unresolved and explicitly deferred to
       settle before M5-C's P03 - attempting it blind here would be
       discovering that question mid-case, which is what that note
       explicitly says not to do.
    2. The next-simplest option - seed via an ordinary 2-arg CLI launch
       and wait for `save_session`'s reactive effect to persist it - was
       tried first and does not work: a real, reported finding (see the
       module docstring's "P12's tab auto-save finding"), not a
       harness bug. So this constructs the v2 `session.json` envelope
       directly instead. `restore_tabs` (`app.rs`, reached exactly when
       `into_compare_request()` is `None`) doesn't care how the file
       describing a tab came to exist - only that it does - so this
       still exercises exactly the restore mechanism P12 cares about,
       just without depending on the write path that turned out not to
       work for a CLI launch specifically.

    `--break`: requires the post-restart header button to show a label
    that settings restoration can never produce, proving the restart
    comparison reads real state.
    """
    config_dir = resolve_config_dir()
    clear_config_dir(config_dir)

    # ── Launch 1: change theme/language/font, then exit ─────────────────
    with tempfile.TemporaryDirectory() as cwd:
        proc = launch(binary, [], cwd)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            settings_btn = wait_for_exact(win, "Settings", control_type="Button", timeout_s=READY_TIMEOUT_S)
            if settings_btn is None:
                print('FAIL: could not find the header "Settings" button', file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(settings_btn)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            combos = []
            while time.monotonic() < deadline and len(combos) < 5:
                try:
                    combos = win.descendants(control_type="ComboBox")
                except Exception:  # noqa: BLE001
                    combos = []
                if len(combos) < 5:
                    time.sleep(POLL_INTERVAL_S)
            if len(combos) < 5:
                print(f"FAIL: expected at least 5 ComboBox controls (Text size, Theme, Contrast, Colour vision, Language) in the Settings dialog, found {len(combos)}", file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            theme_combo = find_exact(win, "Theme", control_type="ComboBox")
            lang_combo = find_exact(win, "Language", control_type="ComboBox")
            if theme_combo is None or lang_combo is None:
                print(
                    f"FAIL: could not find the Theme/Language ComboBox by name "
                    f"(theme_combo={theme_combo!r}, lang_combo={lang_combo!r})",
                    file=sys.stderr,
                )
                debug_dump(collect_texts(win))
                return 1
            theme_path = select_dropdown(theme_combo, "Light")
            lang_path = select_dropdown(lang_combo, "日本語")

            edits = find_number_inputs(win)
            if not edits:
                print("FAIL: could not find the diff font size input (tried Spinner and Edit control types)", file=sys.stderr)
                return 1
            set_value_text(edits[0], "18")

            close_btn = wait_for_exact(win, "Close", control_type="Button", timeout_s=LAUNCH_TIMEOUT_S)
            if close_btn is None:
                print('FAIL: could not find the Settings dialog "Close" button', file=sys.stderr)
                return 1
            invoke(close_btn)
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            # settings.json is written immediately on every change
            # (`super::persist(store)` inline in each onchange handler,
            # not deferred to an exit hook) - a plain terminate() after
            # the changes above land is enough; no special "graceful
            # exit" API is needed for correctness here (contrast P08's
            # Exit sub-case, which specifically tests the in-dialog Exit
            # button's own process-termination behavior).
            terminate(proc)

    settings_path = config_dir / "settings.json"
    deadline = time.monotonic() + LAUNCH_TIMEOUT_S
    saved = None
    while time.monotonic() < deadline:
        if settings_path.exists():
            try:
                saved = json.loads(settings_path.read_text()).get("payload", {})
            except Exception:  # noqa: BLE001
                saved = None
        if saved and saved.get("theme") == "light":
            break
        time.sleep(POLL_INTERVAL_S)
    if not saved or saved.get("theme") != "light":
        print(f"FAIL: {settings_path} was never written with theme=light after changing settings", file=sys.stderr)
        return 1

    # ── Relaunch, no CLI args: theme/language/font must be restored ─────
    with tempfile.TemporaryDirectory() as cwd:
        proc = launch(binary, [], cwd)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            expected_label = "this-label-can-never-appear" if break_mode else "設定"
            found = wait_for_exact(win, expected_label, control_type="Button", timeout_s=READY_TIMEOUT_S)
            if found is None:
                print(f"FAIL: header button never showed {expected_label!r} after restart", file=sys.stderr)
                debug_dump(collect_texts(win))
                return 1
            invoke(found)  # reopen Settings to read back Theme/Language/font

            wait_for_first(win, "ComboBox", timeout_s=LAUNCH_TIMEOUT_S)
            combos = win.descendants(control_type="ComboBox")
            if not combos or len(combos) < 5:
                print(f"FAIL: expected at least 5 ComboBox controls after restart, found {len(combos or [])}", file=sys.stderr)
                return 1
            # The persisted language is Japanese now, so these two
            # ComboBoxes' own accessible names read back in Japanese too
            # (F261: the name is the same label text a sighted user
            # reads - "テーマ"/"言語" - not a fixed English string).
            theme_combo = find_exact(win, "テーマ", control_type="ComboBox")
            lang_combo = find_exact(win, "言語", control_type="ComboBox")
            if theme_combo is None or lang_combo is None:
                print(
                    f"FAIL: could not find the restored Theme/Language ComboBox by name "
                    f"(theme_combo={theme_combo!r}, lang_combo={lang_combo!r})",
                    file=sys.stderr,
                )
                return 1
            # window_text() alone was empirically found (M5-B) not to
            # reliably reflect a <select>'s current value for this UIA
            # ComboBox mapping - _combo_shows checks every readback
            # source select_dropdown() itself accepts as evidence of a
            # real change, for the same reason.
            # The persisted language is Japanese now, so the Theme
            # combobox's own option text reads back in Japanese too, the
            # same way its label does two lines up (the architect's own
            # 0.206.0 dispatch, run `52296602193`: checking for "Light"
            # here found "ライト" instead and failed).
            if not _combo_shows(theme_combo, "ライト"):
                print(f"FAIL: restored Theme combobox does not show ライト: {_combo_readback(theme_combo)!r}", file=sys.stderr)
                return 1
            if not _combo_shows(lang_combo, "日本語"):
                print(f"FAIL: restored Language combobox does not show 日本語: {_combo_readback(lang_combo)!r}", file=sys.stderr)
                return 1
            edits = find_number_inputs(win)
            if not edits or not _combo_shows(edits[0], "18"):
                diag = _combo_readback(edits[0]) if edits else "no Spinner/Edit control found"
                print(f"FAIL: restored diff font size does not show '18': {diag!r}", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    if break_mode:
        print("OK(break): correctly failed to find the impossible post-restart label.")
        return 0

    # ── Tab restore: only when no explicit CLI paths are given ──────────
    left_src = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left = scratch_path / "left.txt"
        right = scratch_path / "right.txt"
        left.write_text(left_src.read_text())
        right.write_text(right_src.read_text())

        # Seeded directly by writing a valid v2 session.json envelope,
        # not by launching a CLI-arg compare and waiting for its
        # auto-save (deviation, reported - and a genuine finding in its
        # own right, not a harness bug this rewrite is hiding): a 2-arg
        # CLI launch's own opened tab was empirically observed, on real
        # CI, to never reach session.json at all - not a slow write, not
        # a race with this harness's own process termination (both ruled
        # out: the check was moved to poll *while the process stayed
        # alive*, for the entire LAUNCH_TIMEOUT_S budget, against a
        # config directory cleared immediately beforehand so no earlier
        # launch's file could be mistaken for a fresh one - and
        # session.json still never got created at all). See "P12's tab
        # auto-save finding" in this file's module docstring / the M5-B
        # report for the full detail; not fixed here per the handoff's
        # "no product behaviour changes" constraint. What P12 actually
        # needs to prove - that `restore_tabs` reopens a tab described in
        # session.json, and that an explicit-args relaunch skips it -
        # doesn't depend on *how* that file came to describe the tab, so
        # this constructs the exact v2 envelope shape directly (the same
        # schema `crates/forskscope-core/src/persist/schema/session.rs`
        # and this harness's own P08 fixtures already use).
        clear_config_dir(config_dir)
        session_path = config_dir / "session.json"
        now = int(time.time())
        session_path.write_text(
            json.dumps(
                {
                    "schema_name": "session",
                    "schema_version": 2,
                    "app_version": "0.167.0",
                    "created_unix": now,
                    "updated_unix": now,
                    "payload": {"tabs": [{"left": str(left), "right": str(right)}]},
                }
            )
        )

        # No CLI args -> the seeded tab must auto-restore.
        with tempfile.TemporaryDirectory() as cwd:
            proc = launch(binary, [], cwd)
            try:
                app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
                ok, texts, missing = wait_for_tokens(win, FIXTURE_TOKENS, timeout_s=READY_TIMEOUT_S)
                if not ok:
                    print(f"FAIL: no-args relaunch never restored the seeded tab (missing {missing})", file=sys.stderr)
                    debug_dump(texts)
                    return 1
            except RuntimeError as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1
            finally:
                terminate(proc)

        # Explicit CLI args -> opens the specified compare, not the
        # restored session (a second, distinct fixture pair).
        left2 = scratch_path / "left2.txt"
        right2 = scratch_path / "right2.txt"
        left2.write_text("distinct-p12-left-content\nALPHA-P12-TOKEN\n")
        right2.write_text("distinct-p12-right-content\nBETA-P12-TOKEN\n")
        with tempfile.TemporaryDirectory() as cwd:
            proc = launch(binary, [left2, right2], cwd)
            try:
                app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
                ok, texts, missing = wait_for_tokens(
                    win, ["ALPHA-P12-TOKEN", "BETA-P12-TOKEN"], timeout_s=READY_TIMEOUT_S
                )
                if not ok:
                    print(f"FAIL: explicit-args relaunch never showed the explicitly requested compare (missing {missing})", file=sys.stderr)
                    debug_dump(texts)
                    return 1
                blob = "\n".join(texts)
                if any(tok in blob for tok in FIXTURE_TOKENS):
                    print(
                        "FAIL: explicit-args relaunch shows tokens from the restored session "
                        "tab instead of (or in addition to) the explicitly requested compare "
                        "- restore did not stay skipped",
                        file=sys.stderr,
                    )
                    return 1
            except RuntimeError as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1
            finally:
                terminate(proc)

    print(
        "OK: theme/language/font size restored after restart, a Japanese label rendered, "
        "and tab restore happened only on a no-args relaunch (explicit CLI args opened the "
        "specified compare instead)."
    )
    return 0


# ── P07 — Explorer and directory report (M5-C) ──────────────────────────────


def _seed_explorer_settings(config_dir, browse_dir, remember=True):
    """Writes a v2 settings.json envelope based on the project's own
    `settings-v2.json` fixture (same fixture P08 uses), overriding
    `last_left_dir`/`last_right_dir` (both panes' remembered browse root -
    `browse_dir`), `remember_explorer_dirs`, and two fields the fixture's
    own values would otherwise silently break this harness's text-based
    element lookups against: `language` (the fixture sets `"ja"` - the
    first real CI run of `p07` rendered the entire UI in Japanese as a
    result, and every English-text lookup below failed) and
    `explorer_compact` (the fixture sets `true`, selecting `CompactTree`
    over `AlignedTree` - untested by this harness, so this pins the
    tree view this harness's row-finding logic was actually built and
    verified against)."""
    fixture = json.loads(
        (
            REPO_ROOT
            / "crates/forskscope-desktop/src/tests/fixtures/persistence/settings-v2.json"
        ).read_text()
    )
    fixture["payload"]["last_left_dir"] = str(browse_dir)
    fixture["payload"]["last_right_dir"] = str(browse_dir)
    fixture["payload"]["remember_explorer_dirs"] = remember
    fixture["payload"]["language"] = "en"
    fixture["payload"]["explorer_compact"] = False
    now = int(time.time())
    fixture["created_unix"] = now
    fixture["updated_unix"] = now
    (config_dir / "settings.json").write_text(json.dumps(fixture))


def _clock_ms():
    """Wall-clock time to the millisecond - round 5 (handoff 146, review
    420): prints the gap between the per-file "Copy file" click and the
    batch "Copy all" click, since F279 (`ROADMAP.md`) only collides when
    both land in the same wall-clock second."""
    return datetime.now(timezone.utc).strftime("%H:%M:%S.%f")[:-3] + "Z"


def _manifest_dir_report(manifests_dir):
    """One line per manifest file - name, size, mtime, and its entries'
    destination names - for round 5's failure diagnostic. Never raises on a
    file that fails to parse (that is itself diagnostic, not a crash)."""
    if not manifests_dir.exists():
        return ["  (manifest folder does not exist)"]
    lines = []
    for p in sorted(manifests_dir.glob("*.json")):
        try:
            st = p.stat()
            data = json.loads(p.read_text())
            dsts = [Path(e.get("dst", "")).name for e in data.get("entries", [])]
            lines.append(f"  {p.name}: size={st.st_size} mtime={st.st_mtime} entries={dsts!r}")
        except Exception as exc:  # noqa: BLE001
            lines.append(f"  {p.name}: FAILED TO READ ({exc!r})")
    return lines


def _p07_fixture(scratch_path):
    """`browse/{left_root,right_root}` - a shared parent both Explorer
    panes browse (so `left_root`/`right_root` appear as sibling rows to
    pick, matching the only reachable UI path to a directory pick - see
    `p07`'s docstring for why this shared-parent shape matters beyond
    convenience), each holding one file per RFC-078 status: equal,
    changed (distinct content each side), left-only, right-only."""
    browse = scratch_path / "browse"
    left_root = browse / "left_root"
    right_root = browse / "right_root"
    left_root.mkdir(parents=True)
    right_root.mkdir(parents=True)
    (left_root / "equal.txt").write_text("EQUAL-CONTENT\n")
    (right_root / "equal.txt").write_text("EQUAL-CONTENT\n")
    (left_root / "changed.txt").write_text("LEFT-CHANGED-CONTENT\n")
    (right_root / "changed.txt").write_text("RIGHT-CHANGED-CONTENT\n")
    (left_root / "left-only.txt").write_text("LEFT-ONLY-CONTENT\n")
    (right_root / "right-only.txt").write_text("RIGHT-ONLY-CONTENT\n")
    return browse, left_root, right_root


def p07(binary, break_mode=False):
    """Explorer and directory report. RFC-078 requires: navigation/
    history/focused-pane keyboard behaviour; equal/different/one-sided
    statuses; deep comparison progress and filters; per-file and batch
    copy confirmation/backup/manifest/result-summary.

    **CANDIDATE DEFECT, BLOCKING THIS ENTIRE CASE ON WINDOWS (real,
    CI-confirmed, not fixed - registered per the handoff's "no product
    behaviour changes" constraint):** Explorer's directory listing never
    renders a single row on this Windows/WebView2 environment, for any
    directory, seeded fixture or real. Confirmed across five independent
    real CI runs (31937800743, 31938065443, 31938290605, 31938459272 and
    the run this function's own code below will produce) using four
    different trigger mechanisms in turn - restoring `last_left_dir`/
    `last_right_dir` from settings.json at launch, a real PathBar
    "edit path, commit" re-navigation to the identical path, and clicking
    the Home ('⌂') button to navigate to the real
    `C:\\Users\\<runner>` directory - and, separately, ruled out as mere
    slowness rather than never-happens by polling for up to 150s
    (`accessible text node count` never moved from the empty-state's 54,
    not once, across the full budget). `aligned.is_empty()`
    (`explorer/tree.rs`) is what actually renders the empty-state message
    seen in every failure's diagnostic dump ("Choose a file or folder on
    each side to compare"/"Select a file or directory on each side to
    compare") - meaning `compute_aligned_rows` genuinely receives zero
    rows from both `DirectoryTree`s, on every attempt, for directories
    proven (by `mkdir`/existing real folders) to have real content. The
    root cause is narrowed no further than this: something in
    `dioxus-swdir-tree`'s lazy-scan pipeline (`on_toggled` -> `ScanRequest`
    -> `use_scan_driver`'s executor -> `on_loaded` merge) never completes
    or never delivers a result back into `tree_l`/`tree_r`, specifically
    on this Windows CI environment - this could be a genuine cross-
    platform product defect that Explorer navigation has simply never
    been exercised by this program's Windows CI before now to catch, or
    an environment-specific limitation (a background scan thread/executor
    that this sandboxed runner blocks or never schedules); distinguishing
    the two would need a rebuild with added instrumentation, which this
    slice's "published artifacts only, no rebuild" constraint forbids.
    Every sub-check below this point (statuses, filters, deep-compare
    progress, per-file/batch copy) is therefore unreached on Windows -
    the code exists and is believed correct against a *rendered* listing
    (the Linux/macOS rows exercise the equivalent flow), but nothing past
    this point has been, or currently can be, verified on this platform.

    **Round 2 (handoff 146, review 412): the listing isn't always empty.**
    A later real run got past this defect - the shared `browse` folder's
    rows (`left_root, Names and sizes match; contents not compared`
    twice over, once per pane) rendered - and failed one step later
    instead, on the pick itself: `find_by_text_containing` matched the
    *first* element containing `left_root`/`Compare` anywhere in the
    window, and once rows, the path bar and the Compare button's own
    disabled tooltip all contain those words, that was very likely the
    wrong element. Fixed below (`find_row_in_pane_by_name`, an exact
    match on the footer's own bare short name, Compare by its exact
    accessible name) - this doesn't retire the defect above, which real
    runs have also hit on its own; it only means the two are separate,
    and the pick step is no longer the one this case's own lookups would
    misreport as "the old defect" when it isn't.

    **Round 3 (handoff 146, review 416): the pick fix holds; the next
    stale step was the per-file copy.** Both `0.206.0` runs (`52425802108`,
    `52425812681`) got past the pick, Compare, the stats line and both
    filters, then found no "Copy to left" button on right-only.txt's row.
    The reading was right: Deep Compare shows a row's action buttons only
    on the *selected* row (`deep_compare.rs`); this case never selected
    that row first. Fixed below (`find_deep_row_by_name` selects the row
    by its exact accessible name, then the button is found inside that
    row's own subtree, not by screen position).

    **Focused-pane keyboard behaviour is not executed here** - the same
    §6 limitation P04/P11 record (a real keystroke with no bound UI
    element for any accessibility API to invoke); recorded manual-
    outstanding, not silently skipped.

    **Navigation/history**: the left pane navigates up one level (real
    directory listing changes, `Back` flips enabled) and back again
    (listing returns, matching what F57-style polling already
    establishes elsewhere in this harness) - real navigation, not just
    button-enabled-state theatre.

    **Statuses/deep comparison/filters**: a 4-file fixture pair (one
    equal, one changed, one left-only, one right-only - the exact set
    RFC-078 asks P07 to distinguish) is opened as a directory compare via
    Explorer's own pick-two-directories-then-Compare flow (not seeded
    directly - unlike `dir_tabs`, which nothing persists to session.json,
    this *is* reachable and reasonably fast through real UI). The stats
    line's exact composed count string is asserted verbatim, and the
    `Equal only`/`All`/`Different` filter buttons are confirmed to
    actually change which rows render, not just to toggle their own
    `active` class.

    **Per-file copy, against the real (fixed) roots.** `deep_compare.rs`'s
    `DeepRow` (the per-file "Copy to right"/"Copy to left" buttons) takes
    `left_root`/`right_root` as props (`:524-531`, `:773`) and copies
    against them directly - F73/F68's wrong-base-directory substitution
    (`store.settings.read().last_left_dir`/`last_right_dir`, the
    Explorer *pane's* remembered browse directory, one level up from the
    picked roots) was fixed by `22a50acc` and closed against `0.167.1`
    on all three platforms (`ROADMAP-HISTORY.md`), well before this
    release. **Round 4 (handoff 146, review 418):** this case's own
    assertion still expected that fixed defect's wrong path - written
    2026-08-16, the day before the fix landed, and never updated because
    no earlier Windows run had reached this step until round 3's pick
    fix. Now asserts the correct behaviour instead: the confirmation
    modal shows `right_root`/`right-only.txt` as the source (never the
    old `browse`/`right-only.txt`), the copy succeeds (the product's own
    "Copied." toast, `copy.rs`'s `notify_success`), and the destination's
    real bytes match the source's, which is left unchanged.

    **Round 5 (handoff 146, review 420): F279 - a manifest named
    `op-<unix_secs>-<pid>` can collide, and the later write silently
    replaces the earlier one, when one process starts two operations in
    the same wall-clock second.** Round 4's runs stopped with no new
    manifest after the batch copy, but never recorded the folder or the
    timing, so F279 wasn't proven to be why. This case now snapshots the
    manifest folder before the per-file copy, requires exactly one new
    manifest after it (its one entry: `left_root`/`right-only.txt`,
    copied, no backup), prints the wall-clock time of both the per-file
    "Copy file" click and the batch "Copy all" click, and - if no new
    manifest appears after the batch - prints every manifest's name,
    size, modification time and entries, and whether the per-file
    manifest's own name now holds the batch's entries instead. Doesn't
    work around the defect: no waiting for the second to change, and a
    file rewritten under the same name is never counted as new.

    **Batch copy - the real, correct path.** `BatchCopyButtons` (using
    `left_root`/`right_root` correctly) copies `changed.txt` and
    `left-only.txt` to the right; the resulting manifest JSON is read
    from disk (its path comes off `BatchResultModal`'s own displayed
    text) and its **entries are asserted against real content**, per the
    handoff: `changed.txt`'s entry carries a non-null `backup_path` whose
    on-disk bytes equal the *pre-copy* right-side content, and the
    destination's final bytes equal the left-side content that was
    copied in; `left-only.txt`'s entry (a new destination file, nothing
    to back up) carries a null `backup_path`. The result modal's title is
    checked against the exact "Copied 2 files" success format.

    **Round 7 (handoff 146, review 424): a harness race at the pick, not a
    product defect.** Run `52489199626` stopped at "could not find
    left_root / right_root rows to pick" even though both rows rendered -
    the pick looked them up once, straight after `Back`, and a row's own
    name carries its status, which changes as the digest scan moves
    through its tiers; a `descendants()` walk that meets that re-render
    can raise, and `find_row_in_pane_by_name` swallows that into `None`
    with nothing to retry. Every single-shot lookup in this case that
    follows `Back`, `Compare`, or a filter click now polls until
    `READY_TIMEOUT_S` instead of looking once: the pick itself, the
    `Compare` button, both filter buttons, and the `right-only.txt` Deep
    Compare row (the last two carry the same name-plus-status shape as
    the pick). The pick's own timeout also prints every `tree-row-*`
    element's AutomationId and name, so a future miss says whether the
    rows are gone or just renamed. No assertion changed.

    `--break` (time-boxed to the batch-copy manifest check, the one with
    the most consequential byte comparison, mirroring P05's own
    time-boxing precedent): requires the backup file's bytes to equal a
    string this harness never wrote, proving the byte comparison is real.
    """
    config_dir = resolve_config_dir()
    clear_config_dir(config_dir)

    with tempfile.TemporaryDirectory() as scratch:
        # long_path: this runner's %TEMP% resolves through an 8.3
        # short-name component (RUNNER~1) - real, observed on CI (see
        # long_path's own docstring). Normalized once, here, before any
        # path derived from it is written to settings.json or compared
        # against anything the app displays.
        scratch_path = long_path(Path(scratch))
        browse, left_root, right_root = _p07_fixture(scratch_path)
        _seed_explorer_settings(config_dir, browse)

        with tempfile.TemporaryDirectory() as cwd:
            proc = launch(binary, [], cwd)
            try:
                app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)

                # ── Navigation / history ─────────────────────────────────
                ok, texts, missing = wait_for_tokens(
                    win, ["left_root", "right_root"], timeout_s=READY_TIMEOUT_S
                )
                if not ok:
                    # Real finding (multiple CI runs, e.g. 31937800743):
                    # the breadcrumb correctly shows the seeded browse
                    # path in both panes, but the directory listing itself
                    # never populates - a settings-restore-driven initial
                    # navigation (`explorer.rs`'s `use_effect` reacting to
                    # `left_dir`/`right_dir`'s *first* value) behaves
                    # differently from a live, in-app navigation click, per
                    # `dioxus-swdir-tree`'s own generation-tagged merge
                    # design (stale scan results are dropped by strict
                    # generation equality - plausible if the mount-time
                    # effect races the scan driver's own setup). Retried
                    # here via the PathBar's real "edit path, commit"
                    # affordance (the `✎` button - the same interaction a
                    # user would use, not a settings hack) instead of
                    # giving up immediately: re-issuing the *identical*
                    # path through the live navigation path this app's
                    # normal use has surely exercised, to see whether that
                    # (unlike the mount-time restore) actually populates
                    # rows.
                    print(
                        "  initial listing empty after seeding via settings.json - "
                        "retrying via a real PathBar navigation to the same path",
                        file=sys.stderr,
                    )
                    print(f"  seeded settings.json: {(config_dir / 'settings.json').read_text()!r}", file=sys.stderr)
                    more_buttons = find_pane_more_buttons(win)
                    if len(more_buttons) < 2:
                        print(f"FAIL: expected 2 pane 'More' buttons, found {len(more_buttons)}", file=sys.stderr)
                        debug_dump(texts)
                        return 1
                    for more_btn in more_buttons[:2]:
                        edit_item = open_pane_menu_and_click(win, more_btn, "Edit path")
                        if edit_item is None:
                            print("FAIL: pane's 'More' menu never showed an 'Edit path' item", file=sys.stderr)
                            return 1
                        edit_field = wait_for_first(win, "Edit", timeout_s=LAUNCH_TIMEOUT_S)
                        if edit_field is None:
                            print("FAIL: path-edit input never appeared after clicking 'Edit path'", file=sys.stderr)
                            return 1
                        try:
                            set_value_text(edit_field, str(browse))
                        except Exception as exc:  # noqa: BLE001
                            print(f"FAIL: could not commit the path-edit field: {exc!r}", file=sys.stderr)
                            return 1
                    ok, texts, missing = wait_for_tokens(win, ["left_root", "right_root"], timeout_s=READY_TIMEOUT_S)
                    if not ok:
                        # Round 5 (handoff 146 item 2, F257/review 304):
                        # before concluding "no rows", measure which -
                        # F257 (reply 226e) already says a row's own UI
                        # Automation name is empty on Windows, so a plain
                        # text-node-count/token search can't tell "rows
                        # exist but are nameless" apart from "no rows at
                        # all". Printed on every future failure here, not
                        # just this one.
                        print("row measurement, after the PathBar re-navigation:", file=sys.stderr)
                        measure_pane_rows(win)

                        # One more, cheap diagnostic before giving up:
                        # click Home folder on the left pane (via its
                        # "More" menu - F185 moved it off its own
                        # standalone button) and see whether a REAL,
                        # pre-existing directory (not a freshly created
                        # fixture) shows any row at all - if even the
                        # home directory renders nothing, that rules
                        # out anything specific to this fixture (freshly
                        # created temp dirs, their permissions, etc.) and
                        # points at the directory-scan mechanism itself.
                        left_more_buttons = find_pane_more_buttons(win)
                        home_item = (
                            open_pane_menu_and_click(win, left_more_buttons[0], "Home folder")
                            if left_more_buttons
                            else None
                        )
                        if not left_more_buttons:
                            home_diag = "no pane 'More' button found"
                        elif home_item is None:
                            home_diag = "'More' menu never showed a 'Home folder' item"
                        else:
                            # Generous, diagnostic-only budget (P06's own
                            # precedent: this app+runner combination has
                            # been found slower than assumed before) -
                            # polls for up to 150s to distinguish "never
                            # happens" from "just very slow here", tracking
                            # the max text-node count observed at any point.
                            deadline = time.monotonic() + 150
                            max_count = 0
                            home_texts = collect_texts(win)
                            while time.monotonic() < deadline:
                                home_texts = collect_texts(win)
                                max_count = max(max_count, len(home_texts))
                                if len(home_texts) > 60:  # meaningfully more than the ~54-node empty state
                                    break
                                time.sleep(2.0)
                            home_diag = (
                                f"{len(home_texts)} accessible text nodes after Home (max seen: {max_count} "
                                f"over up to 150s); sample: {home_texts[:40]!r}"
                            )
                            print("row measurement, after Home (a real, pre-existing directory):", file=sys.stderr)
                            measure_pane_rows(win)
                        print(
                            f"FAIL: Explorer never listed the seeded browse dir, even after a real "
                            f"PathBar re-navigation to the identical path: missing {missing}",
                            file=sys.stderr,
                        )
                        print(f"  diagnostic (real home directory, not the fixture): {home_diag}", file=sys.stderr)
                        debug_dump(texts)
                        return 1
                    print("  real PathBar navigation succeeded where the settings-restored initial listing did not", file=sys.stderr)

                # Up is still its own standalone button, but with a real
                # accessible name now (`dir_pane.rs`'s `aria_label`,
                # "Go up one directory") - a bare button with no
                # aria-label falls back to its own text content, which is
                # the only reason the glyph ever matched here; now that
                # it has one, the glyph stopped being the accessible name.
                up_buttons = [
                    b for b in win.descendants(control_type="Button") if (b.window_text() or "") == "Go up one directory"
                ]
                if not up_buttons:
                    print('FAIL: could not find the "Go up one directory" button', file=sys.stderr)
                    return 1
                invoke(up_buttons[0])

                if not wait_for_tokens(win, ["browse"], timeout_s=READY_TIMEOUT_S)[0]:
                    print('FAIL: left pane did not navigate up to show "browse" as a row', file=sys.stderr)
                    return 1
                # Back is also found by its real accessible name now
                # (`dir_pane.rs`'s `aria_label`, "Back") - the same fix
                # Up already got above; the architect's own 0.206.0
                # dispatch (run `52296629123`) found no button by "←"
                # for the identical reason.
                back_buttons = [
                    b for b in win.descendants(control_type="Button") if (b.window_text() or "") == "Back"
                ]
                if not back_buttons or not is_enabled(back_buttons[0]):
                    print('FAIL: "Back" button is not enabled after navigating - history was not recorded', file=sys.stderr)
                    return 1
                invoke(back_buttons[0])
                ok, _texts, missing = wait_for_tokens(win, ["left_root", "right_root"], timeout_s=READY_TIMEOUT_S)
                if not ok:
                    print(f"FAIL: Back did not return to the browse listing: missing {missing}", file=sys.stderr)
                    return 1

                # ── Pick left_root / right_root and compare ──────────────
                # Round 2 (handoff 146, review 412): the shared `browse`
                # folder renders left_root/right_root in BOTH panes at
                # once, and "Compare" is a substring of the Compare
                # button's own disabled tooltip too
                # ("Select a file or directory on each side to compare")
                # - a loose substring search over the whole window can
                # land on any of those. Each row is found by its exact
                # name, scoped to its own pane. Rows carry no UIA
                # SelectionItem pattern (`dir_pane.rs`'s TreeRow has no
                # `aria-selected`, only a plain `onclick` -> `on_select`)
                # - confirmed by reading the component, not assumed - so
                # Invoke (`invoke()`, the same action every other row
                # click in this harness already uses) is the right one,
                # not a selection pattern.
                #
                # Round 7 (handoff 146, review 424): a single-shot lookup
                # here raced the digest scan - each row's own name carries
                # its status, so the list re-renders as the scan moves
                # through tiers, and a `descendants()` walk that meets a
                # re-render can raise mid-walk (swallowed by
                # `find_row_in_pane_by_name`, returning `None`). Polls now,
                # like every other wait in this case.
                deadline = time.monotonic() + READY_TIMEOUT_S
                left_row = right_row = None
                while time.monotonic() < deadline:
                    left_row = find_row_in_pane_by_name(win, "Left", "left_root")
                    right_row = find_row_in_pane_by_name(win, "Right", "right_root")
                    if left_row is not None and right_row is not None:
                        break
                    time.sleep(POLL_INTERVAL_S)
                if left_row is None or right_row is None:
                    print(
                        "FAIL: could not find left_root (left pane) / right_root (right pane) "
                        "rows to pick",
                        file=sys.stderr,
                    )
                    print("  tree-row-* elements at timeout:", file=sys.stderr)
                    _dump_tree_rows(win)
                    debug_dump(collect_texts(win))
                    return 1
                invoke(left_row)
                invoke(right_row)

                # The footer's own targets line (`explorer/footer.rs`)
                # reads back each pick's bare short name once it's valid
                # - no row's own accessible name is ever a bare
                # "left_root"/"right_root" (every row's name carries a
                # trailing ", <status>"), so an *exact* match here can
                # only be the footer, never a row. Checked before
                # Compare so a pick that silently didn't register (the
                # Invoke above landed but `on_select` didn't fire, or
                # landed on the wrong element) fails here with a clear
                # message instead of at a vaguer "Compare not enabled"
                # below.
                deadline = time.monotonic() + READY_TIMEOUT_S
                left_shown = right_shown = False
                while time.monotonic() < deadline:
                    left_shown = find_exact(win, "left_root") is not None
                    right_shown = find_exact(win, "right_root") is not None
                    if left_shown and right_shown:
                        break
                    time.sleep(POLL_INTERVAL_S)
                if not (left_shown and right_shown):
                    print(
                        f"FAIL: footer did not show both picks (left_root shown={left_shown}, "
                        f"right_root shown={right_shown})",
                        file=sys.stderr,
                    )
                    debug_dump(collect_texts(win))
                    return 1

                # Compare's own accessible name is its `aria_label`
                # (`compare_tooltip`, `explorer/footer.rs`), not its
                # rendered "Compare ▶" text - "Compare selected
                # directories" once two directories are validly picked.
                # Round 7 (handoff 146, review 424): this single-shot
                # lookup follows the pick's own re-render - the same race
                # shape as the pick itself. Polls now.
                deadline = time.monotonic() + READY_TIMEOUT_S
                compare_btn = None
                while time.monotonic() < deadline:
                    compare_btn = find_exact(win, "Compare selected directories", control_type="Button")
                    if compare_btn is not None and is_enabled(compare_btn):
                        break
                    compare_btn = None
                    time.sleep(POLL_INTERVAL_S)
                if compare_btn is None:
                    print(
                        "FAIL: Compare button ('Compare selected directories') not found or "
                        "not enabled after picking both directories",
                        file=sys.stderr,
                    )
                    debug_dump(collect_texts(win))
                    return 1
                invoke(compare_btn)

                # ── Statuses / stats line ────────────────────────────────
                ok, texts, missing = wait_for_tokens(
                    win, ["left-only.txt", "right-only.txt", "changed.txt"], timeout_s=READY_TIMEOUT_S
                )
                if not ok:
                    print(f"FAIL: deep compare never rendered expected rows: missing {missing}", file=sys.stderr)
                    debug_dump(texts)
                    return 1
                expected_stats = "1 different · 1 equal · 1 left only · 1 right only"
                blob = "\n".join(collect_texts(win))
                if expected_stats not in blob:
                    print(f"FAIL: stats line did not contain the expected exact counts {expected_stats!r}", file=sys.stderr)
                    debug_dump(collect_texts(win))
                    return 1

                # ── Filters ───────────────────────────────────────────────
                if "equal.txt" in blob:
                    print("FAIL: equal.txt is visible under the default 'Different' filter - filter is not actually filtering", file=sys.stderr)
                    return 1
                # Round 7 (handoff 146, review 424): this single-shot
                # lookup follows Compare's own re-render. Polls now.
                deadline = time.monotonic() + READY_TIMEOUT_S
                equal_only_btn = None
                while time.monotonic() < deadline:
                    equal_only_btn = find_exact(win, "Equal only", control_type="Button")
                    if equal_only_btn is not None:
                        break
                    time.sleep(POLL_INTERVAL_S)
                if equal_only_btn is None:
                    print('FAIL: could not find the "Equal only" filter button', file=sys.stderr)
                    return 1
                invoke(equal_only_btn)
                if not wait_for_tokens(win, ["equal.txt"], timeout_s=READY_TIMEOUT_S)[0]:
                    print('FAIL: "Equal only" filter did not reveal equal.txt', file=sys.stderr)
                    return 1
                if find_by_text_containing(win, "left-only.txt") is not None:
                    print("FAIL: 'Equal only' filter still shows left-only.txt", file=sys.stderr)
                    return 1
                # Round 7 (handoff 146, review 424): this single-shot
                # lookup follows the "Equal only" filter click's own
                # re-render. Polls now.
                deadline = time.monotonic() + READY_TIMEOUT_S
                all_btn = None
                while time.monotonic() < deadline:
                    all_btn = find_exact(win, "All", control_type="Button")
                    if all_btn is not None:
                        break
                    time.sleep(POLL_INTERVAL_S)
                if all_btn is None:
                    print('FAIL: could not find the "All" filter button', file=sys.stderr)
                    return 1
                invoke(all_btn)
                ok, texts, missing = wait_for_tokens(
                    win,
                    ["equal.txt", "changed.txt", "left-only.txt", "right-only.txt"],
                    timeout_s=READY_TIMEOUT_S,
                )
                if not ok:
                    print(f"FAIL: 'All' filter did not show every entry: missing {missing}", file=sys.stderr)
                    return 1

                # ── Per-file copy: against the real roots ────────────────
                # Round 3 (handoff 146, review 416): Deep Compare shows a
                # row's action buttons (Compare/Copy to left/Copy to
                # right) only on the *selected* row (`deep_compare.rs`:
                # `if is_selected && (can_cmp || copy_left_to_right ||
                # copy_right_to_left)`) - nothing selected right-only.txt's
                # row before, so its "Copy to left" button was never in
                # the tree. Find the row by its exact accessible name
                # (`"{path}, {status}"`), invoke it to select it, then
                # poll for the button *inside that row's own subtree* -
                # scoping by the row element itself, not by screen
                # position, since position assumed an on-screen top that
                # was never actually load-bearing once the row is
                # selected correctly.
                # Round 7 (handoff 146, review 424): this single-shot
                # lookup follows the "All" filter click's own re-render -
                # the same race shape as the pick (this row's own name
                # also carries its status). Polls now.
                deadline = time.monotonic() + READY_TIMEOUT_S
                right_only_row = None
                while time.monotonic() < deadline:
                    right_only_row = find_deep_row_by_name(win, "right-only.txt", "Only on the right")
                    if right_only_row is not None:
                        break
                    time.sleep(POLL_INTERVAL_S)
                if right_only_row is None:
                    print("FAIL: could not find the right-only.txt row", file=sys.stderr)
                    debug_dump(collect_texts(win))
                    return 1
                invoke(right_only_row)

                deadline = time.monotonic() + READY_TIMEOUT_S
                copy_left_btn = None
                while time.monotonic() < deadline:
                    try:
                        copy_left_btn = next(
                            (
                                b
                                for b in right_only_row.descendants(control_type="Button")
                                if (b.window_text() or "").strip() == "Copy to left"
                            ),
                            None,
                        )
                    except Exception:  # noqa: BLE001
                        copy_left_btn = None
                    if copy_left_btn is not None:
                        break
                    time.sleep(POLL_INTERVAL_S)
                if copy_left_btn is None:
                    print(
                        "FAIL: \"Copy to left\" button never appeared inside right-only.txt's "
                        "row after selecting it",
                        file=sys.stderr,
                    )
                    return 1
                invoke(copy_left_btn)
                if not wait_for_tokens(win, ["Copy this file?"], timeout_s=READY_TIMEOUT_S)[0]:
                    print("FAIL: per-file copy confirmation modal never appeared", file=sys.stderr)
                    return 1
                # Round 4 (handoff 146, review 418): F73/F68 (ROADMAP-HISTORY.md,
                # `22a50acc`) already fixed the wrong-base-directory
                # substitution - `DeepRow`'s copy handler takes the real
                # `left_root`/`right_root` props (`deep_compare.rs:524-531`,
                # `:773`). The modal must show the compare roots, not the
                # pane's remembered browse directory one level up.
                right_src = str(right_root / "right-only.txt")
                wrong_src = str(browse / "right-only.txt")
                shown = "\n".join(collect_texts(win))
                if right_src not in shown:
                    print(
                        f"FAIL: the confirmation modal did not show the correct source path "
                        f"{right_src!r}",
                        file=sys.stderr,
                    )
                    debug_dump(collect_texts(win))
                    return 1
                left_dst = str(left_root / "right-only.txt")
                if left_dst not in shown:
                    print(
                        f"FAIL: the confirmation modal did not show the correct destination path "
                        f"{left_dst!r}",
                        file=sys.stderr,
                    )
                    debug_dump(collect_texts(win))
                    return 1
                if wrong_src in shown:
                    print(
                        f"FAIL: the confirmation modal showed the old, fixed wrong-base-"
                        f"directory path {wrong_src!r}",
                        file=sys.stderr,
                    )
                    debug_dump(collect_texts(win))
                    return 1
                copy_file_btn = modal_action_button(win, "Copy file")
                if copy_file_btn is None:
                    print('FAIL: could not find the confirmation modal\'s "Copy file" button', file=sys.stderr)
                    return 1
                # Round 5 (handoff 146, review 420): review 418 found F279
                # (`ROADMAP.md` - a manifest named `op-<unix_secs>-<pid>`
                # collides, and the later write silently replaces the
                # earlier one, when one process starts two operations in
                # the same wall-clock second) but round 4's runs never
                # showed it actually happening - no snapshot, no timing.
                # This records both without working around the defect: no
                # waiting for the second to change, and a file rewritten
                # under the same name is never counted as a new manifest.
                manifests_dir = config_dir / "manifests"
                before_per_file_manifests = (
                    set(manifests_dir.glob("*.json")) if manifests_dir.exists() else set()
                )
                print(f"CLOCK: Copy file click at {_clock_ms()}")
                invoke(copy_file_btn)
                # `ConfirmDirOpModal`'s own success path (`copy.rs`) posts a
                # "Copied." toast (`notify_success`, catalog key `copied`)
                # and closes the modal itself - there is no separate result
                # modal or "Close" button to click for a single-file success.
                if not wait_for_tokens(win, ["Copied."], timeout_s=READY_TIMEOUT_S)[0]:
                    print('FAIL: no "Copied." success toast appeared after the per-file copy', file=sys.stderr)
                    debug_dump(collect_texts(win))
                    return 1
                after_per_file_manifests = (
                    set(manifests_dir.glob("*.json")) if manifests_dir.exists() else set()
                )
                new_per_file_manifests = list(after_per_file_manifests - before_per_file_manifests)
                if len(new_per_file_manifests) != 1:
                    print(
                        f"FAIL: expected exactly one new manifest after the per-file copy, "
                        f"found {len(new_per_file_manifests)}: "
                        f"{[p.name for p in new_per_file_manifests]!r}",
                        file=sys.stderr,
                    )
                    for line in _manifest_dir_report(manifests_dir):
                        print(line, file=sys.stderr)
                    return 1
                per_file_manifest_path = new_per_file_manifests[0]
                per_file_entries = json.loads(per_file_manifest_path.read_text()).get("entries", [])
                if len(per_file_entries) != 1:
                    print(
                        f"FAIL: {per_file_manifest_path.name} has {len(per_file_entries)} "
                        f"entries, expected exactly 1: {per_file_entries!r}",
                        file=sys.stderr,
                    )
                    return 1
                per_file_entry = per_file_entries[0]
                if (
                    Path(per_file_entry.get("dst", "")).name != "right-only.txt"
                    or per_file_entry.get("outcome") != "copied"
                    or per_file_entry.get("backup_path") is not None
                ):
                    print(
                        f"FAIL: {per_file_manifest_path.name}'s entry is not a new, "
                        f"backup-free copy of right-only.txt: {per_file_entry!r}",
                        file=sys.stderr,
                    )
                    return 1
                print(f"per-file manifest: {per_file_manifest_path.name}")
                if not (left_root / "right-only.txt").exists():
                    print(f"FAIL: {left_root / 'right-only.txt'} was never created by the per-file copy", file=sys.stderr)
                    return 1
                actual_copied = (left_root / "right-only.txt").read_text()
                if actual_copied != "RIGHT-ONLY-CONTENT\n":
                    print(
                        f"FAIL: {left_root / 'right-only.txt'}'s content {actual_copied!r} != "
                        f"expected 'RIGHT-ONLY-CONTENT\\n'",
                        file=sys.stderr,
                    )
                    return 1
                actual_src_still = (right_root / "right-only.txt").read_text()
                if actual_src_still != "RIGHT-ONLY-CONTENT\n":
                    print(
                        f"FAIL: the copy's source {right_root / 'right-only.txt'} changed "
                        f"content: {actual_src_still!r}",
                        file=sys.stderr,
                    )
                    return 1

                # ── Batch copy: the correct path, manifest + backup ─────
                # `before_manifests` is `after_per_file_manifests` from
                # above (already includes the per-file copy's own
                # manifest) - recomputed fresh rather than reused by
                # reference, since nothing should be assumed unchanged
                # across the button-finding steps below.
                before_manifests = set(manifests_dir.glob("*.json")) if manifests_dir.exists() else set()

                batch_btn = find_by_text_containing(win, "Copy to right 2")
                if batch_btn is None:
                    print('FAIL: could not find the "Copy to right 2" batch-copy button', file=sys.stderr)
                    debug_dump(collect_texts(win))
                    return 1
                invoke(batch_btn)
                if not wait_for_tokens(win, ["manifest will be saved"], timeout_s=READY_TIMEOUT_S)[0]:
                    print("FAIL: batch copy confirmation modal never appeared", file=sys.stderr)
                    return 1
                copy_all_btn = modal_action_button(win, "Copy all")
                if copy_all_btn is None:
                    print('FAIL: could not find the batch modal\'s "Copy all" button', file=sys.stderr)
                    return 1
                print(f"CLOCK: Copy all click at {_clock_ms()}")
                invoke(copy_all_btn)

                expected_title = "Copied 2 files"
                if not wait_for_tokens(win, [expected_title], timeout_s=READY_TIMEOUT_S)[0]:
                    print(f"FAIL: batch result modal never showed {expected_title!r}", file=sys.stderr)
                    debug_dump(collect_texts(win))
                    return 1

                deadline = time.monotonic() + LAUNCH_TIMEOUT_S
                new_manifests = []
                while time.monotonic() < deadline and not new_manifests:
                    current = set(manifests_dir.glob("*.json")) if manifests_dir.exists() else set()
                    new_manifests = list(current - before_manifests)
                    if not new_manifests:
                        time.sleep(POLL_INTERVAL_S)
                if not new_manifests:
                    # Round 5: don't work around F279 - no waiting for the
                    # second to change, and a file rewritten under the
                    # per-file copy's own name (above) is correctly never
                    # "new" by this same-path diff. Report what the folder
                    # actually holds instead of guessing.
                    print(f"FAIL: no new manifest file appeared under {manifests_dir}", file=sys.stderr)
                    for line in _manifest_dir_report(manifests_dir):
                        print(line, file=sys.stderr)
                    try:
                        current_dsts = {
                            Path(e.get("dst", "")).name
                            for e in json.loads(per_file_manifest_path.read_text()).get("entries", [])
                        }
                        holds_batch_entries = {"changed.txt", "left-only.txt"} <= current_dsts
                    except Exception:  # noqa: BLE001
                        holds_batch_entries = None
                    print(
                        f"  {per_file_manifest_path.name} now holds the batch's entries "
                        f"(changed.txt/left-only.txt): {holds_batch_entries}",
                        file=sys.stderr,
                    )
                    return 1
                manifest = json.loads(new_manifests[0].read_text())
                entries = {Path(e["dst"]).name: e for e in manifest.get("entries", [])}

                changed_entry = entries.get("changed.txt")
                left_only_entry = entries.get("left-only.txt")
                if changed_entry is None or left_only_entry is None:
                    print(f"FAIL: manifest entries missing changed.txt/left-only.txt: {entries.keys()!r}", file=sys.stderr)
                    return 1
                if changed_entry.get("outcome") != "copied" or left_only_entry.get("outcome") != "copied":
                    print(f"FAIL: manifest entries not both 'copied': {entries!r}", file=sys.stderr)
                    return 1

                changed_bak = changed_entry.get("backup_path")
                if not changed_bak:
                    print("FAIL: changed.txt's manifest entry has no backup_path, but its destination already existed", file=sys.stderr)
                    return 1
                required_bak_content = (
                    "this exact backup content can never be written by this harness"
                    if break_mode
                    else "RIGHT-CHANGED-CONTENT\n"
                )
                actual_bak_content = Path(changed_bak).read_text() if Path(changed_bak).exists() else None
                if actual_bak_content != required_bak_content:
                    print(
                        f"FAIL: {changed_bak}'s content {actual_bak_content!r} != required {required_bak_content!r}",
                        file=sys.stderr,
                    )
                    return 1
                if break_mode:
                    print("OK(break): backup-content check correctly rejected an impossible required value.")
                    return 0

                if left_only_entry.get("backup_path"):
                    print(f"FAIL: left-only.txt's manifest entry has a backup_path {left_only_entry['backup_path']!r}, but its destination was new", file=sys.stderr)
                    return 1

                actual_changed_dst = (right_root / "changed.txt").read_text()
                if actual_changed_dst != "LEFT-CHANGED-CONTENT\n":
                    print(f"FAIL: {right_root / 'changed.txt'}'s content {actual_changed_dst!r} != expected 'LEFT-CHANGED-CONTENT\\n'", file=sys.stderr)
                    return 1
                if not (right_root / "left-only.txt").exists():
                    print(f"FAIL: {right_root / 'left-only.txt'} was never created by the batch copy", file=sys.stderr)
                    return 1
                actual_left_only_dst = (right_root / "left-only.txt").read_text()
                if actual_left_only_dst != "LEFT-ONLY-CONTENT\n":
                    print(f"FAIL: {right_root / 'left-only.txt'}'s content {actual_left_only_dst!r} != expected 'LEFT-ONLY-CONTENT\\n'", file=sys.stderr)
                    return 1
            except RuntimeError as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1
            finally:
                terminate(proc)

    print(
        "OK: navigation/history real; equal/changed/left-only/right-only statuses and exact "
        "stats counts confirmed; filters actually re-render; per-file copy against the real "
        "(F73-fixed) roots verified by real bytes; batch copy's manifest and .bak backup "
        "verified against real bytes, not just a reported result summary."
    )
    return 0


# ── F257 — Explorer rows heard (handoff 141 stage 2, round 2) ───────────────


def _f257_fixture(scratch_path):
    """Two independent directories, `left`/`right` (not a shared parent -
    unlike `_p07_fixture`, this exercises the Explorer panes already
    pointed at two *different* roots, the same shape `linux_harness.py`'s
    own `dirs/status-all` fixture uses for this handoff's Linux proof),
    each holding one file per status this case needs a real, distinct
    name for: equal, changed (distinct content each side), left-only,
    right-only. No directory/binary/symlink rows - this case is about the
    row's own accessible *name* carrying "file, status", not every status
    kind; a minimal fixture keeps the row sequence Down walks through
    predictable."""
    left = scratch_path / "left"
    right = scratch_path / "right"
    left.mkdir(parents=True)
    right.mkdir(parents=True)
    (left / "equal.txt").write_text("EQUAL-CONTENT\n")
    (right / "equal.txt").write_text("EQUAL-CONTENT\n")
    (left / "changed.txt").write_text("LEFT-CHANGED-CONTENT\n")
    (right / "changed.txt").write_text("RIGHT-CHANGED-CONTENT\n")
    (left / "left-only.txt").write_text("LEFT-ONLY-CONTENT\n")
    (right / "right-only.txt").write_text("RIGHT-ONLY-CONTENT\n")
    return left, right


def _seed_f257_settings(config_dir, left_dir, right_dir):
    """Like `_seed_explorer_settings`, but the two panes get two
    *different* remembered roots - `_f257_fixture`'s own shape, not
    `_p07_fixture`'s shared-parent one."""
    fixture = json.loads(SETTINGS_V2_FIXTURE.read_text())
    fixture["payload"]["last_left_dir"] = str(left_dir)
    fixture["payload"]["last_right_dir"] = str(right_dir)
    fixture["payload"]["remember_explorer_dirs"] = True
    fixture["payload"]["language"] = "en"
    fixture["payload"]["explorer_compact"] = False
    now = int(time.time())
    fixture["created_unix"] = now
    fixture["updated_unix"] = now
    (config_dir / "settings.json").write_text(json.dumps(fixture))


def _f257_side_of_automation_id(aid):
    """`row_dom_id`/the two `.sr-only` fallback divs' own fixed ids
    (`tree.rs`) - which pane's roving-focus group a candidate belongs to,
    read off its UIA AutomationId (WebView2's own mapping of the HTML
    `id` attribute, already relied on by `rowprobe`'s `describe()`).
    `None` for anything else in the tree."""
    if aid.startswith("tree-row-l-") or aid == "explorer-tree-fallback-left":
        return "left"
    if aid.startswith("tree-row-r-") or aid == "explorer-tree-fallback-right":
        return "right"
    return None


def _f257_find_focused_candidate(win):
    """The one roving-focus candidate (a row or a pane's own `.sr-only`
    fallback) that currently reports `HasKeyboardFocus`, if any -
    `(side, automation_id, name)`, or `(None, None, None)` if none of
    this handoff's own candidates currently holds focus (an ordinary
    toolbar/pathbar control might, between presses)."""
    try:
        candidates = win.descendants()
    except Exception:  # noqa: BLE001
        candidates = []
    for d in candidates:
        try:
            aid = d.element_info.automation_id or ""
        except Exception:  # noqa: BLE001
            continue
        side = _f257_side_of_automation_id(aid)
        if side is None:
            continue
        if has_keyboard_focus(d):
            try:
                name = d.window_text()
            except Exception:  # noqa: BLE001
                name = "<error reading name>"
            return side, aid, name
    return None, None, None


def _f257_press_until_candidate_focused(win, key, max_presses, poll_s=0.3, settle_polls=6):
    """Sends `key` to `win` (its own UIA-level `set_focus()` plus a
    synthesized keystroke - `type_keys`, same primitive `set_value_text`
    falls back to) up to `max_presses` times, polling after each for one
    of this handoff's own candidates (a row, or a pane's `.sr-only`
    fallback) to report `HasKeyboardFocus`. Content-based, not a fixed
    press count - this module's own documented reason (Tab order through
    the toolbar/pathbar is not assumed to match Linux's own measured
    count, which was never claimed to carry over to a different engine's
    chrome). Returns `(presses_taken, side, automation_id, name)`. or
    `(None, None, None, None)` if nothing is found within the budget."""
    for attempt in range(1, max_presses + 1):
        win.type_keys(key)
        for _ in range(settle_polls):
            time.sleep(poll_s)
            side, aid, name = _f257_find_focused_candidate(win)
            if side is not None:
                return attempt, side, aid, name
    return None, None, None, None


def _f257_press_once_and_wait(win, key, prev_aid, poll_s=0.3, settle_polls=6):
    """Round 4 (F257, review 382): sends `key` to `win` exactly **once**,
    then polls up to `settle_polls` times for one of this handoff's own
    candidates to report `HasKeyboardFocus`. `None, None, None` if the
    one press produces no such change within the budget - a real
    `FAIL`, not retried.

    `_f257_press_until_candidate_focused`'s own retry-until-focused loop
    is right where the number of stops is genuinely unknown (the
    cold-start Tab-walk from the window's own start, through however
    many toolbar/pathbar controls a given build's chrome has) - but
    used for `Down`/pane-to-pane `Tab`, it silently retries past the
    exact miss this handoff's own round 3 product fix exists to catch
    (a key that lands with no focus move at all): accepted in round 3
    without reading closely enough (review 382's own words), since the
    only check that ran was on the *last* successful press, never on
    whether an earlier one in the same loop had silently needed a
    resend. This helper and every call site below it only asks once,
    wait once."""
    win.type_keys(key)
    # Review 383: wait for focus to *leave* `prev_aid`, not for any candidate
    # to hold it - the one focused before the press still holds it at the
    # first poll if the move lands a little late, which would read as a
    # false "same candidate" FAIL. Still one press; a miss still returns the
    # unchanged candidate, which every call site rejects.
    side = aid = name = None
    for _ in range(settle_polls):
        time.sleep(poll_s)
        side, aid, name = _f257_find_focused_candidate(win)
        if side is not None and aid != prev_aid:
            return side, aid, name
    return side, aid, name


def f257(binary, break_mode=False):
    """Handoff 141 stage 2 round 2 (F257): the Windows UIA counterpart to
    the Linux AT-SPI proof (reply 230a/230b) - a cold pane's Down/Up
    (F272) selects a row and moves real keyboard focus onto it, carrying
    "file name, status" as that row's own accessible name; one Tab
    between the two panes' own single stops; `F6` switches which pane the
    next arrow key acts on.

    **Not a literal `AutomationFocusChanged` event subscription.** This
    harness has no existing precedent anywhere for subscribing to a raw
    UIA COM event (`IUIAutomationFocusChangedEventHandler`, via
    `comtypes`) - every other case here is poll-based (`wait_for_tokens`
    and friends). The observable this handoff actually cares about -
    which element gains keyboard focus, and what name it carries - is
    read the same way `p11` already reads a modal's starting focus:
    `has_keyboard_focus()`, UIA's `HasKeyboardFocus` property, polled
    after each keystroke rather than pushed by an event handler. This is
    weaker than a genuine `FocusChanged` subscription (a transition this
    polling happens to miss between polls would go unnoticed), and that
    gap is reported here rather than glossed over.

    **Reaches each candidate by UIA AutomationId, not control type.**
    `rowprobe`'s own finding (round 8, `48177585048`) is that a
    `.tree-row` maps to `control_type='DataItem'` - but so do an unknown
    number of *other* elements in this tree (DataItem is Chromium's
    generic mapping for several ARIA roles), so `control_type` alone
    cannot distinguish a tree row from, say, a List's other children.
    `tree.rs`'s own `row_dom_id`/the two `.sr-only` fallback divs give
    every one of this handoff's own candidates a distinct, stable HTML
    `id`, which WebView2 already exposes as UIA's AutomationId (used
    successfully by `rowprobe`'s own `describe()`) - `automation_id`
    prefix/exact matching (`_f257_side_of_automation_id`) is this case's
    whole identification strategy, with no dependency on `control_type`
    or document order.

    **Every `Down`/pane-to-pane `Tab` is one physical press, checked on
    its own (round 4, review 382).** The retry-until-focused loop
    (`_f257_press_until_candidate_focused`) stays only where the number
    of presses is genuinely unknown - the cold-start Tab-walk from the
    window's own start, through however many toolbar/pathbar controls a
    given build's chrome has. Used for `Down` or the pane-to-pane `Tab`,
    that same loop would silently retry past a key that moved the
    underlying selection but not real keyboard focus - exactly round
    3's own product defect (`skip_root_selection`/`focus_row_script`'s
    guard), and exactly what this case exists to catch. Accepted in
    round 3 without reading closely enough (review 382's own words):
    the prior version only checked the *last* successful press, never
    whether an earlier one in the same retry loop had silently needed a
    resend. `_f257_press_once_and_wait` asks once, waits once, and a
    miss is a real `FAIL` - every `Down` in the three-press sequence
    is also checked for landing on a left-pane candidate, a different
    one from the press before it, and the "file name, status" shape,
    not just the sequence's last press.

    **`F6` must move real focus, not just the pane label (round 6, review
    384).** The prior version sent `F6` once and asserted real focus had
    *not* moved - accepted in round 5 without reading closely enough
    (review 384's own words): `focused_pane` already tracked which pane
    Tab's own jump had reached, so this case's `F6` flipped it back to a
    pane real focus never left, same shape as the Windows `Down` miss
    round 4 fixed - a screen reader hears the new pane's name while arrow
    keys keep acting on the old one. The product fix
    (`jump_focus_to_pane`) moves `F6` to the other pane's own entry point,
    the same target Tab's own jump uses, so this case now presses `F6`
    twice (left pane's selected row, then back to the right pane's own
    stop) and checks each press lands on a *different* `aid`, not only
    that the reported side changed.

    **Verify's keyboard reachability is not exercised.** Review 380's
    decision 1 (ported from the Linux fix) only changes anything once a
    selected row is showing a `RowStatusKind::MetadataMatch` "Verify"
    button - a transient tier-1 state (names/sizes match, digest not
    read yet) that this fixture's files pass through, if at all, only in
    the brief window between the directory scan completing and the
    digest comparison catching up; nothing in this harness can reliably
    freeze the app there to select that exact row before it resolves to
    Equal/Different. Not practical on CI with this fixture - said
    plainly, per the handoff's own allowance, rather than asserting
    something this harness cannot actually guarantee on every run.

    `--break` omits the three cold-start `Down` presses (inputs only,
    same convention as every other case here) - the row-name assertion
    that would otherwise pass is then reached with nothing selected,
    and fails against the pane's own fallback name ("Left pane", no
    status half), proving the assertion is real.
    """
    config_dir = resolve_config_dir()
    clear_config_dir(config_dir)

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = long_path(Path(scratch))
        left_dir, right_dir = _f257_fixture(scratch_path)
        _seed_f257_settings(config_dir, left_dir, right_dir)

        with tempfile.TemporaryDirectory() as cwd:
            proc = launch(binary, [], cwd)
            try:
                app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)

                ok, texts, missing = wait_for_tokens(
                    win, ["changed.txt", "left-only.txt", "right-only.txt"], timeout_s=READY_TIMEOUT_S
                )
                if not ok:
                    # p07's own finding: a settings-restored initial
                    # navigation can leave the listing empty even though
                    # the breadcrumb shows the right path - retried here
                    # via the same real PathBar "Edit path" affordance,
                    # once per pane, each committing its own distinct
                    # root (unlike p07's identical-path retry).
                    print(
                        "  initial listing empty after seeding via settings.json - "
                        "retrying via a real PathBar navigation, once per pane",
                        file=sys.stderr,
                    )
                    more_buttons = find_pane_more_buttons(win)
                    if len(more_buttons) < 2:
                        print(f"FAIL: expected 2 pane 'More' buttons, found {len(more_buttons)}", file=sys.stderr)
                        return 1
                    for more_btn, target in zip(more_buttons[:2], (left_dir, right_dir)):
                        edit_item = open_pane_menu_and_click(win, more_btn, "Edit path")
                        if edit_item is None:
                            print("FAIL: pane's 'More' menu never showed an 'Edit path' item", file=sys.stderr)
                            return 1
                        edit_field = wait_for_first(win, "Edit", timeout_s=LAUNCH_TIMEOUT_S)
                        if edit_field is None:
                            print("FAIL: path-edit input never appeared after clicking 'Edit path'", file=sys.stderr)
                            return 1
                        try:
                            set_value_text(edit_field, str(target))
                        except Exception as exc:  # noqa: BLE001
                            print(f"FAIL: could not commit the path-edit field: {exc!r}", file=sys.stderr)
                            return 1
                    ok, texts, missing = wait_for_tokens(
                        win, ["changed.txt", "left-only.txt", "right-only.txt"], timeout_s=READY_TIMEOUT_S
                    )
                    if not ok:
                        print(f"FAIL: Explorer never listed the seeded fixture: missing {missing}", file=sys.stderr)
                        debug_dump(texts)
                        measure_pane_rows(win)
                        return 1

                win.set_focus()

                # ── Cold start: Tab reaches a candidate, never a row    ──
                # ──   before one is selected (F272's own starting point) ──
                presses, side, aid, name = _f257_press_until_candidate_focused(win, "{TAB}", max_presses=60)
                if side is None:
                    print("FAIL: Tab never reached a row or pane fallback within 60 presses", file=sys.stderr)
                    measure_pane_rows(win)
                    return 1
                print(f"  Tab reached a candidate after {presses} press(es): side={side} aid={aid!r} name={name!r}", file=sys.stderr)
                if side != "left" or aid != "explorer-tree-fallback-left":
                    print(
                        f"FAIL: the first candidate Tab reaches must be the left pane's own fallback "
                        f"(cold start, nothing selected yet) - got side={side!r} aid={aid!r}",
                        file=sys.stderr,
                    )
                    return 1

                # ── F272 + decision 5: three Downs, each one press, each ──
                # ──   its own real focus change onto a different left   ──
                # ──   row carrying "file name, status" - round 4 (review ──
                # ──   382): a retry-until-focused loop here would hide  ──
                # ──   the exact miss round 3's own product fix catches, ──
                # ──   so every press is checked, not just the last      ──
                seen_names = []
                prev_aid = aid  # the left fallback Tab just reached, cold
                if not break_mode:
                    for i in range(3):
                        d_side, d_aid, d_name = _f257_press_once_and_wait(win, "{DOWN}", prev_aid)
                        if d_side is None:
                            print(f"FAIL: Down #{i + 1} produced no focus change at all within the poll budget", file=sys.stderr)
                            return 1
                        if d_side != "left":
                            print(f"FAIL: Down #{i + 1} did not land on a left-pane candidate (got {d_side!r})", file=sys.stderr)
                            return 1
                        if d_aid == prev_aid:
                            print(
                                f"FAIL: Down #{i + 1} left focus on the same candidate as before "
                                f"({d_aid!r}) - the selection may have moved but focus did not follow it, "
                                f"exactly the round 3 defect this case must catch",
                                file=sys.stderr,
                            )
                            return 1
                        if not d_name or ", " not in d_name:
                            print(f"FAIL: Down #{i + 1}'s row name does not carry 'file name, status' (got {d_name!r})", file=sys.stderr)
                            return 1
                        print(f"  Down #{i + 1}: aid={d_aid!r} name={d_name!r}", file=sys.stderr)
                        seen_names.append(d_name)
                        prev_aid = d_aid
                last_name = seen_names[-1] if seen_names else name
                if not last_name or ", " not in last_name:
                    print(
                        f"FAIL: the selected left row's own name does not carry 'file name, status' "
                        f"(got {last_name!r}) - break_mode={break_mode}",
                        file=sys.stderr,
                    )
                    return 1

                # ── Decision 2 (review 380 finding 1): one Tab stop     ──
                # ──   per pane - one press jumps straight to the right  ──
                # ──   pane's own stop, not an intermediate control       ──
                side, aid, name = _f257_press_once_and_wait(win, "{TAB}", prev_aid)
                if side != "right":
                    print(f"FAIL: Tab from the selected left row did not reach the right pane (got side={side!r} aid={aid!r})", file=sys.stderr)
                    return 1
                print(f"  Tab reached the right pane: aid={aid!r} name={name!r}", file=sys.stderr)

                # ── Round 6 (F257, review 384): F6 used to flip which    ──
                # ──   pane a Down acted on without moving real focus -   ──
                # ──   the product fix (`jump_focus_to_pane`) now moves   ──
                # ──   F6 to the other pane's own entry point, the same   ──
                # ──   target Tab's own jump uses, so this checks F6      ──
                # ──   lands on a *different* aid each time, not only     ──
                # ──   that the reported side differs. `prev_aid` here    ──
                # ──   is the left pane's own selected row from the       ──
                # ──   3-Down loop above (or, under `--break`, the left   ──
                # ──   fallback it never left - unreachable in practice,  ──
                # ──   since that mode already fails the shape check      ──
                # ──   above before execution ever reaches this point).   ──
                f6_side, f6_aid, f6_name = _f257_press_once_and_wait(win, "{F6}", aid)
                if f6_side != "left":
                    print(f"FAIL: F6 from the right pane's stop did not land on a left-pane candidate (got {f6_side!r})", file=sys.stderr)
                    return 1
                if f6_aid != prev_aid:
                    print(
                        f"FAIL: F6 did not land on the left pane's own selected row "
                        f"(expected aid={prev_aid!r}, got {f6_aid!r})",
                        file=sys.stderr,
                    )
                    return 1
                if not f6_name or ", " not in f6_name:
                    print(f"FAIL: F6's own left-pane row name does not carry 'file name, status' (got {f6_name!r})", file=sys.stderr)
                    return 1
                print(f"  F6 from the right stop: aid={f6_aid!r} name={f6_name!r}", file=sys.stderr)

                f6b_side, f6b_aid, f6b_name = _f257_press_once_and_wait(win, "{F6}", f6_aid)
                if f6b_side != "right":
                    print(f"FAIL: F6 again did not return to a right-pane candidate (got {f6b_side!r})", file=sys.stderr)
                    return 1
                if f6b_aid != aid:
                    print(
                        f"FAIL: F6 again did not return to the right pane's own stop "
                        f"(expected aid={aid!r}, got {f6b_aid!r})",
                        file=sys.stderr,
                    )
                    return 1
                print(f"  F6 again: back to the right stop: aid={f6b_aid!r} name={f6b_name!r}", file=sys.stderr)

                r_side, r_aid, r_name = _f257_press_once_and_wait(win, "{DOWN}", f6b_aid)
                if r_side != "right":
                    print(f"FAIL: Down after F6 did not land on a right-pane candidate (got {r_side!r})", file=sys.stderr)
                    return 1
                if r_aid == f6b_aid:
                    print(f"FAIL: Down after F6 left focus on the same candidate as before ({r_aid!r})", file=sys.stderr)
                    return 1
                if not r_name or ", " not in r_name:
                    print(f"FAIL: the right pane's selected row name does not carry 'file name, status' (got {r_name!r})", file=sys.stderr)
                    return 1
                print(f"  Down on the right pane: aid={r_aid!r} name={r_name!r}", file=sys.stderr)
            except RuntimeError as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1
            finally:
                terminate(proc)

    print(
        "OK: Tab reaches the left pane's own fallback cold; three Downs each select a row and "
        "move real keyboard focus onto it, carrying its own 'file name, status'; Tab reaches the "
        "right pane's own single stop; F6 moves real focus to the left pane's own selected row; "
        "F6 again returns it to the right pane's own stop; Down on the right pane then does the "
        "same as the left. Verify's own keyboard reachability not exercised here (see docstring)."
    )
    return 0


# ── F259INUSE — "in use" real error, Windows counterpart to reply 234b ──────

# The lock helper is a tiny, standalone script run in its own process (not
# a function imported here) so its lock genuinely comes from a *different*
# process than the harness/app, the same reason the Linux "gone" evidence
# (reply 234b) ran its race against a separately-launched app rather than
# deleting from the harness's own process. `msvcrt.locking` is stdlib only
# (no pywin32 dependency added for this one case) - `LK_NBLCK` locks the
# whole file's own byte range for other handles' reads/writes, producing
# `ERROR_LOCK_VIOLATION` (raw OS 33) on the next process that tries to
# read it, which `CoreError::io`'s own mapping table (Part 1) maps to
# `IoErrorKind::InUse` - the same branch `ERROR_SHARING_VIOLATION` (32)
# takes, just reached by a lock instead of a deny-all open. Printed
# "locked" is the harness's own readiness signal: `f259inuse` waits for
# that line on the helper's stdout before launching the app, so the lock
# is provably in place first.
_F259INUSE_LOCK_HELPER_SRC = r"""
import msvcrt
import sys
import time

path = sys.argv[1]
hold_s = float(sys.argv[2])
size = len(open(path, "rb").read())
f = open(path, "r+b")
msvcrt.locking(f.fileno(), msvcrt.LK_NBLCK, max(1, size))
print("locked", flush=True)
time.sleep(hold_s)
"""


def _f259inuse_fixture(scratch_path):
    """One file pair, `locked.txt` - same shape as reply 234b's own Linux
    `secret.txt` fixture (same byte length both sides, content otherwise
    different, so the Core's same-length check never short-circuits
    before the real read that the lock then fails)."""
    left_dir = scratch_path / "left"
    right_dir = scratch_path / "right"
    left_dir.mkdir()
    right_dir.mkdir()
    content_left = (b"left content, locked by a helper process\n" * 100)[:4096]
    content_right = (b"right content, same length, different bytes\n" * 100)[:4096]
    (left_dir / "locked.txt").write_bytes(content_left)
    (right_dir / "locked.txt").write_bytes(content_right)
    return left_dir, right_dir


def _f259inuse_start_lock_helper(target_path, hold_s):
    """Launches the lock helper against `target_path` and blocks until it
    reports the lock is actually in place (its "locked" stdout line), not
    just that the process started - the same "assert the precondition
    actually holds before touching the thing under test" discipline as
    reply 234b's own semaphore-saturation wait for the "gone" race."""
    helper_proc = subprocess.Popen(
        [sys.executable, "-c", _F259INUSE_LOCK_HELPER_SRC, str(target_path), str(hold_s)],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    deadline = time.monotonic() + 10.0
    while time.monotonic() < deadline:
        line = helper_proc.stdout.readline()
        if line.strip() == "locked":
            return helper_proc
        if helper_proc.poll() is not None:
            break
    out, err = helper_proc.communicate(timeout=5)
    raise RuntimeError(
        f"lock helper never reported 'locked' within 10s (exit={helper_proc.poll()}, "
        f"stdout={out!r} stderr={err!r})"
    )


def f259inuse(binary, break_mode=False):
    """Handoff 145 Part 3 (F256/F259), round 3 (review 387): the Windows
    counterpart to reply 234b's two Linux real-error observations
    (permission-denied, gone) - "in use", the one case the handoff
    explicitly gated on the architect's own go-ahead before any run, now
    given (round 3, §3).

    A helper subprocess (`_f259inuse_start_lock_helper`, stdlib
    `msvcrt.locking` only) locks `left/locked.txt`'s whole byte range
    before the app ever launches, confirmed in place via the helper's own
    "locked" stdout line rather than assumed from process start. When the
    app's own digest read later touches those bytes, the OS returns
    `ERROR_LOCK_VIOLATION` (raw 33) - `CoreError::io`'s mapping table maps
    this to `IoErrorKind::InUse`, the same kind `ERROR_SHARING_VIOLATION`
    (32) maps to, just reached here by a lock instead of a deny-all open
    (simpler to produce reliably from a stdlib-only helper, and either
    one reaches the same mapped kind).

    Round 6 (review 390): the case used to launch with the two fixture
    folders as CLI arguments, which opens Deep Compare
    (`StartupAction::CompareFolders`, `state/compare.rs`), not the
    Explorer this case is actually about - Deep Compare's own row reads
    "path, status" too, and an I/O error there is `RecStatus::Unreadable`,
    the bare word round 5's reply misread as a broken Explorer label. Now
    launched with no CLI arguments and the two roots seeded into
    `settings.json` instead (`_seed_f257_settings`, the same seeding
    `f257` already uses), landing on the Explorer; the first row found is
    checked against `_f257_side_of_automation_id` before anything else,
    so a future accidental Deep Compare launch fails fast with a clear
    message instead of silently polling the wrong view for the whole
    timeout.

    Asserts the row's own accessible name (UIA's Name property, read the
    same proven way `f257`/`p02` already do - `find_by_text_containing`)
    is exactly `"locked.txt, Comparison failed: another program has the
    left file locked"` - the exact text `crates/forskscope-ui/i18n/en.catalog`
    renders for `failed-row-in-use`/`failed-row-side-left` (confirmed by
    reading the catalog directly, not assumed from the amendment's own
    prose - see also `crates/forskscope-ui/src/i18n/mod.rs`'s own
    `failed_row_label_matches_the_amendments_table_in_both_languages`
    test, which quotes this exact string).

    The row's own status-glyph tooltip is not asserted by text here: the
    glyph is `aria-hidden="true"` (`dir_pane.rs`), and `rowprobe`'s own
    finding (this file's P03 section comment, confirmed against a real
    published build) is that an `aria-hidden` node is correctly absent
    from WebView2's own UIA tree on Windows too, the same as AT-SPI on
    Linux (reply 234b's own finding there). So the tooltip is captured as
    a screenshot only (hover, then `PIL.ImageGrab`, saved next to this
    script as `f259inuse_tooltip.png` and printed so CI can upload it),
    for a human to confirm visually against the row name above - not an
    automated text read, since nothing in this harness can OCR a native
    tooltip reliably. The row's own name and the glyph's tooltip already
    share one Rust function (`row_status_label`) and one unit test
    confirming they render identically
    (`a_failed_file_rows_label_names_the_kind_and_the_side` et al.,
    `dir_pane.rs`) - the screenshot here is corroborating, not the only
    evidence the two agree.

    `--break` changes the input only (the lock helper is never started);
    the assertion made is the same one the normal run makes either way -
    the row's name is the "in use" sentence. Under `--break` that never
    becomes true (`locked.txt` resolves `DigestEqual`/`DigestDifferent`
    instead), so the poll runs out its own timeout rather than finding
    the failed-comparison text, and the harness reports FAIL - the
    expected, correct outcome under `--break`, proving the name assertion
    is a real content check and not a vacuous "some row exists" (review
    388: no branch may pass only under `--break`).
    """
    config_dir = resolve_config_dir()
    clear_config_dir(config_dir)
    expected_name = "locked.txt, Comparison failed: another program has the left file locked"

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = long_path(Path(scratch))
        left_dir, right_dir = _f259inuse_fixture(scratch_path)
        _seed_f257_settings(config_dir, left_dir, right_dir)
        target = left_dir / "locked.txt"

        helper_proc = None
        try:
            if not break_mode:
                helper_proc = _f259inuse_start_lock_helper(target, hold_s=60.0)

            with tempfile.TemporaryDirectory() as cwd:
                proc = launch(binary, [], cwd)
                try:
                    app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
                    ok, texts, missing = wait_for_tokens(win, ["locked.txt"], timeout_s=READY_TIMEOUT_S)
                    if not ok:
                        # p07's own finding (also exercised by f257): a
                        # settings-restored initial navigation can leave the
                        # listing empty even though the breadcrumb shows the
                        # right path - retried via the real PathBar "Edit
                        # path" affordance, once per pane.
                        print(
                            "  initial listing empty after seeding via settings.json - "
                            "retrying via a real PathBar navigation, once per pane",
                            file=sys.stderr,
                        )
                        more_buttons = find_pane_more_buttons(win)
                        if len(more_buttons) < 2:
                            print(f"FAIL: expected 2 pane 'More' buttons, found {len(more_buttons)}", file=sys.stderr)
                            return 1
                        for more_btn, root in zip(more_buttons[:2], (left_dir, right_dir)):
                            edit_item = open_pane_menu_and_click(win, more_btn, "Edit path")
                            if edit_item is None:
                                print("FAIL: pane's 'More' menu never showed an 'Edit path' item", file=sys.stderr)
                                return 1
                            edit_field = wait_for_first(win, "Edit", timeout_s=LAUNCH_TIMEOUT_S)
                            if edit_field is None:
                                print("FAIL: path-edit input never appeared after clicking 'Edit path'", file=sys.stderr)
                                return 1
                            try:
                                set_value_text(edit_field, str(root))
                            except Exception as exc:  # noqa: BLE001
                                print(f"FAIL: could not commit the path-edit field: {exc!r}", file=sys.stderr)
                                return 1
                        ok, texts, missing = wait_for_tokens(win, ["locked.txt"], timeout_s=READY_TIMEOUT_S)
                        if not ok:
                            print(f"FAIL: Explorer never listed the seeded fixture: missing {missing}", file=sys.stderr)
                            debug_dump(texts)
                            return 1

                    deadline = time.monotonic() + READY_TIMEOUT_S
                    row = None
                    row_name = None
                    view_checked = False
                    while time.monotonic() < deadline:
                        row = find_by_text_containing(win, "locked.txt")
                        if row is not None:
                            if not view_checked:
                                # Round 6 (review 390): fail fast if this
                                # isn't an Explorer row at all (e.g. a
                                # future accidental Deep Compare launch),
                                # rather than polling the wrong view for
                                # the whole timeout and misreading its
                                # "Unreadable" text as a broken label.
                                try:
                                    aid = row.element_info.automation_id or ""
                                except Exception:  # noqa: BLE001
                                    aid = ""
                                if _f257_side_of_automation_id(aid) is None:
                                    print(
                                        f"FAIL: locked.txt's own row is not an Explorer row "
                                        f"(automation_id={aid!r}) - wrong view or wrong control",
                                        file=sys.stderr,
                                    )
                                    return 1
                                view_checked = True
                            try:
                                row_name = row.window_text()
                            except Exception:  # noqa: BLE001
                                row_name = None
                            if row_name and ", Comparison failed:" in row_name:
                                break
                        time.sleep(POLL_INTERVAL_S)

                    if row is None or not row_name:
                        print("FAIL: locked.txt's own row never appeared with a readable name", file=sys.stderr)
                        debug_dump(texts)
                        return 1

                    print(f"  row name: {row_name!r}", file=sys.stderr)

                    # The same assertion either way (review 388: no branch
                    # may pass only under --break) - under --break the
                    # lock was never taken, so this is expected to FAIL
                    # (the poll above ran out its own timeout rather than
                    # ever seeing the failed-comparison text).
                    if row_name != expected_name:
                        print(
                            f"FAIL: row name does not match the expected InUse/Left label.\n"
                            f"  expected: {expected_name!r}\n"
                            f"  actual:   {row_name!r}",
                            file=sys.stderr,
                        )
                        return 1

                    # Best-effort tooltip screenshot - corroborating
                    # evidence for a human reviewer, not an automated
                    # assertion (see docstring: the glyph is
                    # aria-hidden, so there is nothing here to read
                    # the tooltip's text from programmatically).
                    try:
                        from PIL import ImageGrab  # noqa: PLC0415
                        from pywinauto import mouse as pywinauto_mouse  # noqa: PLC0415

                        rect = row.rectangle()
                        hover_x = rect.right - 12
                        hover_y = (rect.top + rect.bottom) // 2
                        row.set_focus()
                        pywinauto_mouse.move(coords=(hover_x, hover_y))
                        time.sleep(1.0)
                        shot_path = Path(__file__).resolve().parent / "f259inuse_tooltip.png"
                        ImageGrab.grab().save(shot_path)
                        print(f"  tooltip screenshot (best-effort, not an automated assertion): {shot_path}", file=sys.stderr)
                    except Exception as exc:  # noqa: BLE001 - corroborating only, must not fail the case
                        print(f"  (tooltip screenshot not captured: {exc!r} - name assertion above still stands)", file=sys.stderr)
                except RuntimeError as exc:
                    print(f"FAIL: {exc}", file=sys.stderr)
                    return 1
                finally:
                    terminate(proc)
        finally:
            if helper_proc is not None:
                try:
                    helper_proc.terminate()
                    helper_proc.wait(timeout=5)
                except Exception:  # noqa: BLE001
                    try:
                        helper_proc.kill()
                    except Exception:  # noqa: BLE001
                        pass

    # Reached only in the normal run - under --break the assertion above
    # always returns 1 first, since the lock was never taken.
    print(f"OK: locked.txt's row name is exactly {expected_name!r}.")
    return 0


def f276inuse(binary, break_mode=False):
    """Handoff 159 (F276), round 2 item 2 / Part 4 item 2: the Windows
    counterpart to reply 245's Linux real-error observation (left/
    secret.txt chmod 000, via session.sh), for Deep Compare specifically
    - built from `f259inuse`'s own lock helper
    (`_F259INUSE_LOCK_HELPER_SRC`, `_f259inuse_fixture`,
    `_f259inuse_start_lock_helper`); `f259inuse` itself is untouched and
    stays on the Explorer.

    Launched WITH the two fixture folders as CLI arguments - the
    opposite of `f259inuse`'s own round-6 fix (which deliberately
    launches with none, to land on the Explorer). Two real directory
    arguments take `classify_startup_request`'s `CompareFolders` branch
    (`state/compare.rs`) straight into Deep Compare.

    Checks first that the window actually shows Deep Compare's own grid
    (`t(lang, "folder-comparison-results")`, "Folder comparison
    results") before looking for any row - fails fast with a clear
    message rather than polling the wrong view for the whole timeout if
    a future change ever stops two CLI directory arguments from opening
    Deep Compare.

    Asserts the row's own accessible name (UIA Name, `find_by_text_
    containing` - the same proven read `f259inuse`/`p07` already use) is
    exactly `"locked.txt, Comparison failed: another program has the
    left file locked"` - F259's own In-use/Left sentence, reused as-is
    by Deep Compare's `status_label` (handoff 159 Part 2) rather than
    new text.

    `--break`: the lock helper is never started - `locked.txt` resolves
    to a real verdict (`Different`, the two sides' content differs, same
    as `f259inuse`'s own fixture) instead of the failed-comparison label,
    so the one assertion this case ever makes never becomes true and the
    case fails for that reason (review 388's own rule: no branch may
    pass only under `--break`).
    """
    expected_name = "locked.txt, Comparison failed: another program has the left file locked"

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = long_path(Path(scratch))
        left_dir, right_dir = _f259inuse_fixture(scratch_path)
        target = left_dir / "locked.txt"

        helper_proc = None
        try:
            if not break_mode:
                helper_proc = _f259inuse_start_lock_helper(target, hold_s=60.0)

            with tempfile.TemporaryDirectory() as cwd:
                proc = launch(binary, [left_dir, right_dir], cwd)
                try:
                    app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)

                    ok, texts, missing = wait_for_tokens(
                        win, ["Folder comparison results"], timeout_s=READY_TIMEOUT_S
                    )
                    if not ok:
                        print(
                            f"FAIL: the window never showed Deep Compare's own grid "
                            f"(missing {missing}) - wrong view, or it never opened",
                            file=sys.stderr,
                        )
                        debug_dump(texts)
                        return 1

                    deadline = time.monotonic() + READY_TIMEOUT_S
                    row = None
                    row_name = None
                    while time.monotonic() < deadline:
                        row = find_by_text_containing(win, "locked.txt")
                        if row is not None:
                            try:
                                row_name = row.window_text()
                            except Exception:  # noqa: BLE001
                                row_name = None
                            if row_name and ", Comparison failed:" in row_name:
                                break
                        time.sleep(POLL_INTERVAL_S)

                    if row is None or not row_name:
                        print(
                            "FAIL: locked.txt's own row never appeared with a readable name",
                            file=sys.stderr,
                        )
                        debug_dump(collect_texts(win))
                        return 1

                    print(f"  row name: {row_name!r}", file=sys.stderr)

                    # The same assertion either way (review 388): under
                    # --break the lock was never taken, so this is
                    # expected to FAIL (the poll above ran out its own
                    # timeout rather than ever seeing the failed-
                    # comparison text).
                    if row_name != expected_name:
                        print(
                            f"FAIL: row name does not match the expected InUse/Left label.\n"
                            f"  expected: {expected_name!r}\n"
                            f"  actual:   {row_name!r}",
                            file=sys.stderr,
                        )
                        return 1
                except RuntimeError as exc:
                    print(f"FAIL: {exc}", file=sys.stderr)
                    return 1
                finally:
                    terminate(proc)
        finally:
            if helper_proc is not None:
                try:
                    helper_proc.terminate()
                    helper_proc.wait(timeout=5)
                except Exception:  # noqa: BLE001
                    try:
                        helper_proc.kill()
                    except Exception:  # noqa: BLE001
                        pass

    print(f"OK: Deep Compare's row for locked.txt read the InUse/Left label: {expected_name!r}")
    return 0


# ── P11 — Keyboard and modal safety (M5-C) ──────────────────────────────────


def p11(binary, break_mode=False):
    """Keyboard and modal safety. RFC-078 requires: (1) execute the
    maintained keyboard checklist; (2) modal focus starts on the safe/
    cancel action for destructive operations; (3) global shortcuts do not
    affect the background view while a modal is open; (4) Escape
    behaviour is consistent.

    **Decomposition (handoff §6), not a whole-case manual mark:**

    | Item | CI-verifiable here? |
    |---|---|
    | (1) Keyboard checklist | **No** - manual, owner-executed |
    | (2) Modal focus on safe/cancel | **Yes** - this function |
    | (3) Global shortcuts inert behind a modal | **No** - needs a real keystroke |
    | (4) Escape behaviour | **No** - needs a real keystroke |

    (1)/(3)/(4) all need a real keystroke dispatched at the OS/window
    level and observed to (not) do something - the exact structural gap
    M5-B §3 already established for P04's Enter-shortcut path and P06's
    double-reload: no accessibility API can invoke a global `onkeydown`
    listener bound to no UI element, on any platform. Recorded
    manual-outstanding here, the same shape as F45's Windows sub-case -
    not attempted, not silently folded into a "Pass".

    (2) is genuinely different and is what this function checks: focus
    *position* is a plain accessibility-tree property
    (`HasKeyboardFocus`, via `has_keyboard_focus()`), readable with
    nothing synthesized - and it is the one item with a real data-safety
    consequence (a destructive modal whose focus starts on the
    destructive action, not Cancel, is a hazard a screen-reader user
    hitting Enter/Space immediately after the modal announces itself
    would hit for real).

    Reuses P05's own conflict setup (apply a hunk, modify the target
    externally, Save) to reach `OverwriteModal` - a genuinely destructive
    modal already exercised elsewhere in this harness, not a new fixture
    invented for this case: confirming "Overwrite" discards the
    externally-written bytes on disk. `modal.rs`/`file.rs` put
    `autofocus: true` on every such modal's own Cancel-equivalent button
    (`OverwriteModal`, `BatchCopyModal`, `ConfirmDirOpModal`, `ReloadModal`,
    `SwapModal`, `ConfirmDiffOptionChangeModal`, `ConfirmSaveAsOverwriteModal`
    - confirmed by reading every one of them, not sampled), so this one
    modal's focus behaviour is representative of the pattern, not a
    special case picked to pass.

    **CANDIDATE DEFECT, CONFIRMED ON REAL CI, NOT FIXED:** on this
    Windows/WebView2 environment, `autofocus: true` does not move
    keyboard focus to the modal's Cancel button at all. Confirmed across
    two independent real CI runs (31938755692 normal mode, 31938879519
    `--break` mode - both fail identically): after polling the full
    `READY_TIMEOUT_S` budget, a whole-tree scan for any element
    reporting `CurrentHasKeyboardFocus` finds exactly two - the top-level
    OS window itself, and the toolbar's **"Save merge result"** button
    (the control that was focused *before* the modal opened, from
    clicking it to trigger the conflict) - focus never moved to either
    modal action button. `explorer/tree.rs`'s Linux/macOS counterparts
    for this same check are recorded elsewhere as CI-confirmed working
    both directions, so this looks like an engine-specific difference in
    how Chromium/WebView2 handles the HTML `autofocus` attribute on an
    element mounted *after* initial page load (a dynamically-inserted
    modal), not a harness defect - `has_keyboard_focus()` reads UIA's
    `HasKeyboardFocus` property directly and is corroborated by the
    whole-tree scan finding a real, different, specific element (Save)
    holding focus instead, not an absence of any signal at all. This is
    real data-safety-relevant behaviour, exactly the shape RFC-078's own
    text warns about, and is registered here, not fixed, per this
    slice's "no product behaviour changes" constraint. A direct
    consequence for `--break`, noted rather than hidden: because the real
    app's actual state is "neither button focused" (not "Cancel focused,
    correctly"), both normal and `--break` mode currently fail at the
    same earlier check (the "neither holds focus" branch) for the same
    underlying reason, before `--break`'s own "requires the impossible"
    branch is ever reached - so `--break` does not currently demonstrate
    this specific case's falsifiability in isolation while the defect
    persists. The check's liveness is still evidenced a different way:
    it reads real, specific, corroborated state (which exact control
    holds focus) and reports a real mismatch against what is required,
    not a tautological or unconditional failure.

    **Keyboard-coverage statement (handoff §6, stated plainly per its
    instruction):** across items (1)/(3)/(4) here and P04's Enter-apply
    path (M5-B), the documented keyboard interface has no automated
    runtime coverage on any platform this program has evidence for.
    Keyboard operability is a claim this project's README and
    accessibility RFCs make; this case's decomposition is what makes
    that gap explicit rather than leaving it implied by an unqualified
    "Pass".
    """
    left_src = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    external_content = "EXTERNALLY-MODIFIED-CONTENT-P11\nsecond line\n"

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left = scratch_path / "left.txt"
        right = scratch_path / "right.txt"
        left.write_text(left_src.read_text())
        right.write_text(right_src.read_text())

        proc = launch(binary, [left, right], scratch)
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            ok, texts, missing = wait_for_tokens(win, FIXTURE_TOKENS, timeout_s=READY_TIMEOUT_S)
            if not ok:
                print(f"FAIL: compare view never rendered expected tokens: {missing}", file=sys.stderr)
                debug_dump(texts)
                return 1

            apply_button = find_by_text_containing(win, "Use this change")
            if apply_button is None:
                print('FAIL: could not find a "Use this change" hunk-apply button', file=sys.stderr)
                return 1
            invoke(apply_button)
            if not wait_button_enabled(win, "Save merge result", True, timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL: Save button never became enabled after applying a hunk", file=sys.stderr)
                return 1

            right.write_text(external_content)
            save_button = find_by_text_containing(win, "Save merge result")
            invoke(save_button)
            if not wait_for_tokens(win, ["File changed on disk"], timeout_s=READY_TIMEOUT_S)[0]:
                print('FAIL: the "File changed on disk" conflict modal never appeared', file=sys.stderr)
                return 1

            if modal_action_button(win, "Cancel") is None or modal_action_button(win, "Overwrite") is None:
                print("FAIL: could not find both the Cancel and Overwrite buttons in the conflict modal", file=sys.stderr)
                return 1

            # Poll briefly, re-finding both buttons fresh each iteration
            # (not reusing the first lookup above) - the same
            # stale-UIA-reference precaution `wait_button_enabled`/
            # `wait_for_exact` already take elsewhere in this harness,
            # since autofocus lands the moment the modal mounts but the
            # modal's own appearance (already awaited above via
            # wait_for_tokens) and its focus assignment are not
            # necessarily the same React/Dioxus tick.
            deadline = time.monotonic() + READY_TIMEOUT_S
            cancel_focused = overwrite_focused = None
            while time.monotonic() < deadline:
                cancel_button = modal_action_button(win, "Cancel")
                overwrite_button = modal_action_button(win, "Overwrite")
                cancel_focused = has_keyboard_focus(cancel_button) if cancel_button else None
                overwrite_focused = has_keyboard_focus(overwrite_button) if overwrite_button else None
                required = overwrite_focused if break_mode else cancel_focused
                if required:
                    break
                time.sleep(POLL_INTERVAL_S)

            if not cancel_focused and not overwrite_focused:
                # Neither reports focus - find out what actually does,
                # rather than just reporting a bare "no".
                focused_elsewhere = []
                for d in win.descendants():
                    try:
                        if d.element_info.element.CurrentHasKeyboardFocus:
                            focused_elsewhere.append(
                                f"control_type={d.element_info.control_type!r} "
                                f"name={d.window_text()!r} class_name={d.element_info.class_name!r}"
                            )
                    except Exception:  # noqa: BLE001
                        continue
                print(
                    f"FAIL: neither 'Cancel' nor 'Overwrite' holds keyboard focus when the "
                    f"conflict modal opens. Elements that DO report HasKeyboardFocus: "
                    f"{focused_elsewhere!r}",
                    file=sys.stderr,
                )
                return 1

            if break_mode:
                if not overwrite_focused:
                    print(
                        "FAIL(--break): the destructive 'Overwrite' button never held focus "
                        "(Cancel does, correctly) - the impossible requirement was correctly "
                        "rejected, proving the focus check above is not vacuous",
                        file=sys.stderr,
                    )
                    return 1
                print("FAIL(--break): impossible focus requirement unexpectedly held.", file=sys.stderr)
                return 1

            if not cancel_focused:
                print(
                    f"FAIL: 'Cancel' does not hold keyboard focus when the conflict modal opens "
                    f"(cancel_focused={cancel_focused!r}, overwrite_focused={overwrite_focused!r}) "
                    f"- a destructive modal must start focus on the safe action",
                    file=sys.stderr,
                )
                return 1
            if overwrite_focused:
                print("FAIL: 'Overwrite' (the destructive action) also reports holding focus - ambiguous/wrong initial focus", file=sys.stderr)
                return 1

            cancel_button = modal_action_button(win, "Cancel")

            # Real consequence check, not just a focus-property reading:
            # Cancel actually being the safe default is only meaningful if
            # invoking it truly preserves the externally-written bytes.
            invoke(cancel_button)
            if not wait_gone(win, "File changed on disk", timeout_s=LAUNCH_TIMEOUT_S):
                print("FAIL: the conflict modal never dismissed after Cancel", file=sys.stderr)
                return 1
            if right.read_text() != external_content:
                print("FAIL: the target's bytes changed after Cancel - the externally-modified content must survive", file=sys.stderr)
                return 1
        except RuntimeError as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        "OK: modal focus starts on 'Cancel' (the safe action), not 'Overwrite' (the "
        "destructive one), when the file-conflict modal opens - and Cancel genuinely "
        "preserves the externally-modified bytes. Items (1) keyboard checklist, (3) global "
        "shortcuts behind a modal, and (4) Escape behaviour are manual-outstanding - see "
        "this function's docstring for why none of the three can be automated on any "
        "platform this program has evidence for."
    )
    return 0


# ── F109 — missing WebView2 Runtime (RFC-078 B4 stage B) ────────────────────


def webview2_missing(binary, break_mode=False):
    """`WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` pointed at a fresh empty
    directory simulates a missing WebView2 Runtime - proven against a real
    `windows-latest` runner by `windows-check.yml` (F109/review 111, run
    `35171995087`: the variable produces a "not found" line that an
    actually-installed runtime never does). A cold launch (no args) with
    that variable set must print `webview2.rs`'s exact stderr line, show
    `main.rs`'s exact dialog text (`check_webview2_or_exit`,
    `en.catalog` lines 143-144), and exit with code 3 -
    `claims-inventory.md`'s `installation.md:133-136` row.

    RFC-078 B4 stage B2 round 2 (review 300 items 1-2): the first version
    of this case gave `--break` its own separate pass/fail branch instead
    of letting one changed input drive the SAME assertions to their
    natural FAIL path, and only checked that *some* text was present
    rather than the documented message. Fixed: `--break` just leaves the
    variable unset (the runtime genuinely present), so `code == 3` and
    the stderr/dialog-text assertions below fail on their own, the same
    way every other case's `--break` does; no separate branch."""
    run_env = dict(os.environ)
    if not break_mode:
        empty_dir = tempfile.mkdtemp(prefix="webview2-empty-")
        run_env["WEBVIEW2_BROWSER_EXECUTABLE_FOLDER"] = empty_dir

    expected_stderr = "the Microsoft Edge WebView2 Runtime is not installed"
    expected_dialog = (
        "ForskScope needs the Microsoft Edge WebView2 Runtime, which is "
        "not installed on this computer. Open the download page?"
    )

    with tempfile.TemporaryDirectory() as cwd:
        proc = subprocess.Popen(
            [str(binary)], cwd=str(cwd), env=run_env, stderr=subprocess.PIPE, text=True
        )
        dialog_text = None
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            # Every text, title included: `window_text()` alone is the box's
            # title ("ForskScope"), never the message (review 301).
            dialog_text = "\n".join(collect_texts(win))
            no_button = wait_for_exact(win, "No", control_type="Button", timeout_s=READY_TIMEOUT_S)
            if no_button is not None:
                invoke(no_button)
        except RuntimeError:
            # No window ever appeared - expected in --break, where the
            # runtime is present and there is no dialog to connect to.
            pass

        try:
            code = proc.wait(timeout=LAUNCH_TIMEOUT_S)
        except subprocess.TimeoutExpired:
            # In `--break`, the runtime is genuinely present, so the
            # process runs normally and never exits on its own - the
            # same natural mismatch the assertions below need, not a
            # separate pass/fail branch: `code` becomes whatever
            # `terminate()` leaves it as (never 3), so `code != 3` below
            # fails this case on its own, same as a real regression
            # would.
            terminate(proc)
            try:
                code = proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                code = proc.returncode
        stderr_text = proc.stderr.read() if proc.stderr else ""

    if code != 3:
        print(f"FAIL: expected exit code 3, got {code}", file=sys.stderr)
        return 1
    if expected_stderr not in stderr_text:
        print(
            f"FAIL: expected {expected_stderr!r} in stderr, got {stderr_text!r}",
            file=sys.stderr,
        )
        return 1
    if not dialog_text or expected_dialog not in dialog_text:
        print(
            f"FAIL: expected {expected_dialog!r} in the message box text, got {dialog_text!r}",
            file=sys.stderr,
        )
        return 1
    print("OK: missing-WebView2 path exited 3; stderr and dialog text both matched.")
    return 0


# ── P13 — `forskscope compare`/`forskscope mcp` (scripts and agents) ───────


# review 309/310 (B4 stage B3 round 2): `_p13_write_fixture_pair`,
# `_p13_check_cli`, `_McpClient` and `_p13_generate_slow_pair` used to be
# defined here, near-identically duplicated in linux_harness.py and
# macos_harness.py too (~260 lines total) - now one shared module.
from _p13_common import (  # noqa: E402
    McpClient as _McpClient,
    p13_check_cli_core as _p13_check_cli,
    p13_check_concurrent_refusal,
    p13_check_show_to_person_gated,
    p13_generate_slow_pair as _p13_generate_slow_pair,
    p13_write_fixture_pair as _p13_write_fixture_pair,
)


def _powershell_env():
    """A copy of the environment with `PSModulePath` removed. Round 15
    (handoff 146, review 323): the workflow's own steps run in
    PowerShell 7 (`shell: pwsh`), which sets `PSModulePath` to its own
    module folders first; every `powershell.exe` call here (Windows
    PowerShell 5.1) inherited that verbatim, so 5.1 found PowerShell
    7's own `Microsoft.PowerShell.Security` first and could not load it
    - round 14's real dispatch's exact `CouldNotAutoloadMatchingModule`
    error. With `PSModulePath` unset, 5.1 builds its own default module
    path instead, the same as a person's plain PowerShell window -
    which is also what P13's own real-console check means to
    imitate."""
    env = dict(os.environ)
    env.pop("PSModulePath", None)
    return env


def _p13_run_in_real_console(script_lines, scratch, name, marker_file, timeout_s=30):
    """Runs `script_lines` as a `.ps1` file in a genuinely new,
    undecorated PowerShell console (`CREATE_NEW_CONSOLE`, no stdio
    redirection) - review 309/310 (B3 round 2): the previous shape here
    ran `powershell.exe` with `capture_output=True`, which redirects
    stdio and never allocates a real console window at all. This step's
    own docstring names a *console* behaviour
    (`scripts-and-agents.md:18-20`'s "a terminal does not wait"), not a
    redirected-pipe one, so the script writes its result to
    `marker_file` instead of stdout, which this process cannot read
    from a detached console anyway. Returns the marker file's text, or
    raises TimeoutError/FileNotFoundError if it never appeared."""
    script_path = Path(scratch) / f"{name}.ps1"
    script_path.write_text("\n".join(script_lines) + "\n", encoding="utf-8")
    marker_file.unlink(missing_ok=True)
    proc = subprocess.Popen(
        ["powershell.exe", "-NoProfile", "-File", str(script_path)],
        creationflags=subprocess.CREATE_NEW_CONSOLE,
        env=_powershell_env(),
    )
    proc.wait(timeout=timeout_s)
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline and not marker_file.exists():
        time.sleep(0.2)
    if not marker_file.exists():
        raise FileNotFoundError(f"{marker_file}: never appeared after the console exited")
    return marker_file.read_text(encoding="utf-8").strip()


def _p13_check_powershell(binary, break_mode=False):
    """Step 3, Windows-only (`scripts-and-agents.md:18-36`'s own named
    risk): a plain PowerShell terminal does not wait for this windowed
    program, so the prompt returns and `$LASTEXITCODE` is not updated to
    the comparison's exit code - then both documented workarounds
    (`-Wait -PassThru`, piping) do wait and do set it. Returns an error
    string, or None.

    `--break` (review 309/310/311: each sub-check gets its own
    falsifiable *input*): the undecorated run is piped instead of left
    bare, so `$LASTEXITCODE` becomes "1" and the fixed "must be empty"
    assertion fails for real; the second sub-check is given an
    identical pair instead of a differing one, so the real `ExitCode`
    genuinely becomes 0 (review 311: reading `$LASTEXITCODE` instead of
    `$p.ExitCode` changed what the check reads, not an input - fixed);
    the third sub-check's pipe is dropped, so `$LASTEXITCODE` stays
    unset instead of 1.
    """
    with tempfile.TemporaryDirectory() as scratch:
        left, right = _p13_write_fixture_pair(scratch)
        same_a = Path(scratch) / "same_a.txt"
        same_b = Path(scratch) / "same_b.txt"
        same_a.write_text("same\n")
        same_b.write_text("same\n")
        binary = str(Path(binary).resolve())

        # Undecorated: a fresh `-NoProfile` console's $LASTEXITCODE
        # starts as $null (no native command has run yet in this
        # session); the documented behaviour
        # (scripts-and-agents.md:20, "the exit code is not recorded")
        # means it stays $null - not just "is not 1", which would also
        # accept garbage or a stale value as a pass. $null interpolates
        # to an empty string, the exact documented value this checks.
        undecorated_marker = Path(scratch) / "undecorated.txt"
        undecorated_command = (
            f"& '{binary}' compare '{left}' '{right}' --format json | Select-String schema | Out-Null"
            if break_mode
            else f"& '{binary}' compare '{left}' '{right}'"
        )
        value = _p13_run_in_real_console(
            [
                undecorated_command,
                "Start-Sleep -Milliseconds 500",
                f"\"$LASTEXITCODE\" | Out-File -FilePath '{undecorated_marker}' -Encoding ascii -NoNewline",
            ],
            scratch,
            "undecorated",
            undecorated_marker,
        )
        if value != "":
            return (
                f"undecorated run: $LASTEXITCODE was {value!r}, not the documented "
                "empty/unset value - the 'console does not wait' behaviour did not hold"
            )

        wait_passthru_marker = Path(scratch) / "wait_passthru.txt"
        # --break: an identical pair instead of a differing one - the
        # real ExitCode genuinely becomes 0, not 1, so the fixed "must
        # be 1" assertion below fails for a real reason.
        wait_passthru_left, wait_passthru_right = (same_a, same_b) if break_mode else (left, right)
        value = _p13_run_in_real_console(
            [
                f"$p = Start-Process -FilePath '{binary}' "
                f"-ArgumentList 'compare','{wait_passthru_left}','{wait_passthru_right}' -NoNewWindow -Wait -PassThru",
                f"\"$($p.ExitCode)\" | Out-File -FilePath '{wait_passthru_marker}' -Encoding ascii -NoNewline",
            ],
            scratch,
            "wait_passthru",
            wait_passthru_marker,
        )
        if value != "1":
            return f"-Wait -PassThru: expected ExitCode 1, got {value!r}"

        piped_marker = Path(scratch) / "piped.txt"
        piped_command = (
            f"& '{binary}' compare '{left}' '{right}' --format json"
            if break_mode
            else f"& '{binary}' compare '{left}' '{right}' --format json | Select-String schema | Out-Null"
        )
        value = _p13_run_in_real_console(
            [
                piped_command,
                f"\"$LASTEXITCODE\" | Out-File -FilePath '{piped_marker}' -Encoding ascii -NoNewline",
            ],
            scratch,
            "piped",
            piped_marker,
        )
        if value != "1":
            return f"piped run: expected LASTEXITCODE 1, got {value!r}"
    return None


def _p13_check_mcp(binary, break_mode):
    """Step 5: the MCP server's own documented behaviour. Returns an
    error string, or None if everything matched."""
    with tempfile.TemporaryDirectory() as scratch:
        left, right = _p13_write_fixture_pair(scratch)
        slow_left, slow_right = _p13_generate_slow_pair(scratch)

        client = _McpClient(binary, [scratch], scratch=scratch)
        try:
            client.initialize()

            client.call(1, "compare", {"left": str(left), "right": str(right)})
            r = client.recv()
            result = r.get("result", {})
            if "structuredContent" not in result or "content" not in result:
                client.close()
                return f"compare tool call is missing structuredContent/content: {result!r}"
            if result["structuredContent"].get("schema") != "forskscope.comparison/1":
                client.close()
                return f"compare tool call's structuredContent has the wrong schema tag: {result!r}"

            err = p13_check_concurrent_refusal(client, left, right, slow_left, slow_right, break_mode)
            if err is not None:
                client.close()
                return err
        finally:
            client.close()

        err = p13_check_show_to_person_gated(binary, [scratch], break_mode)
        if err is not None:
            return err

    import psutil  # noqa: PLC0415 - Windows-only, lazily imported like pywinauto

    resolved_binary = str(Path(binary).resolve())
    with tempfile.TemporaryDirectory() as scratch:
        left, right = _p13_write_fixture_pair(scratch)
        before_pids = {
            p.pid for p in psutil.process_iter(["pid", "exe"]) if p.info.get("exe") == resolved_binary
        }
        client = _McpClient(binary, [scratch], allow_show=True, scratch=scratch)
        try:
            client.initialize()
            client.send({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})
            tools_resp = client.recv()
            tool_names = {t["name"] for t in tools_resp.get("result", {}).get("tools", [])}
            if "show_to_person" not in tool_names:
                return f"show_to_person is not offered even with --allow-show: {tool_names!r}"

            client.call(2, "show_to_person", {"left": str(left), "right": str(right)})
            r = client.recv()
            if r.get("result", {}).get("isError"):
                return f"show_to_person returned an error: {r!r}"

            new_pid = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and new_pid is None:
                after_pids = {
                    p.pid for p in psutil.process_iter(["pid", "exe"]) if p.info.get("exe") == resolved_binary
                }
                grown = after_pids - before_pids
                if grown:
                    new_pid = next(iter(grown))
                else:
                    time.sleep(POLL_INTERVAL_S)
            if new_pid is None:
                return "show_to_person: no new forskscope.exe process appeared"

            app, win = connect(new_pid, timeout_s=LAUNCH_TIMEOUT_S)
            rect = win.rectangle()
            width, height = rect.width(), rect.height()
            if width <= 0 or height <= 0:
                return f"show_to_person: window has non-positive extents ({width}x{height})"
            if psutil.pid_exists(new_pid):
                psutil.Process(new_pid).terminate()
        finally:
            client.close()
    return None


def p13(binary, break_mode=False):
    """RFC-078's P13, new this handoff (`claims-inventory.md`'s "Scripts
    and agents" row): `forskscope compare`/`forskscope mcp`.

    1. Plain-terminal exit codes (0 identical, 1 differs, 2 error/
       refusal) and `text` stdout structure.
    2. `--format json` validates against
       `docs/schemas/forskscope.comparison.v1.json`.
    3. The Windows console's own named risk: an undecorated run does not
       wait, so `$LASTEXITCODE` is not the real exit code; `-Wait
       -PassThru` and piping both do wait and do set it.
    4. The library-less-container check is Linux-only; not run here.
    5. `forskscope mcp --root <dir>`: a `compare` call returns the
       documented `structuredContent`; a second concurrent call is
       refused immediately, not queued; `show_to_person` (only with
       `--allow-show`) opens a real window.

    `--break`: asserts a second concurrent `compare` call is accepted
    while the first is still running - false under the real
    one-comparison-at-a-time behaviour, so this must fail.
    """
    err = _p13_check_cli(binary, break_mode)
    if err is not None:
        print(f"FAIL (steps 1-2): {err}", file=sys.stderr)
        return 1

    err = _p13_check_powershell(binary, break_mode)
    if err is not None:
        print(f"FAIL (step 3): {err}", file=sys.stderr)
        return 1

    err = _p13_check_mcp(binary, break_mode)
    if err is not None:
        print(f"FAIL (step 5): {err}", file=sys.stderr)
        return 1

    print(
        "OK: compare's exit codes/text output and --format json (schema-validated) match the "
        "docs; the PowerShell console-wait behaviour and both documented workarounds match; "
        "mcp's compare tool call, concurrent-call refusal, and show_to_person (--allow-show) "
        "all match the documented behaviour."
    )
    return 0


# ── P14 — Where data lives ──────────────────────────────────────────────────


def _p14_snapshot(roots):
    """{relpath-under-its-root: (size, mtime_ns)} for every file under
    each of `roots` that exists. Scoped to %APPDATA%/%LOCALAPPDATA%, not
    the whole user profile (Desktop/Documents/Downloads and the rest)
    - the only places any Windows app plausibly writes settings/cache
    to, and a bounded, fast scan unlike a full-profile walk on a CI
    runner's real (and not-small) default profile.

    Round 10 (review 318 §2): skips the resolved, long-path %TEMP%
    folder entirely - it sits under %LOCALAPPDATA% but is where
    `--private`'s own data legitimately lives by design, the same way
    `/tmp` does on Linux."""
    temp_env = os.environ.get("TEMP")
    exclude = Path(temp_env).resolve() if temp_env else None
    snap = {}
    for root in roots:
        if not root.exists():
            continue
        for p in root.rglob("*"):
            if p.is_file():
                if exclude is not None:
                    try:
                        p.resolve().relative_to(exclude)
                        continue
                    except ValueError:
                        pass
                try:
                    st = p.stat()
                    snap[(str(root), str(p.relative_to(root)))] = (st.st_size, st.st_mtime_ns)
                except OSError:
                    continue
    return snap


def _p14_changed(before, after):
    return [k for k, v in after.items() if before.get(k) != v]


def _p14_settings_path(appdata):
    return Path(appdata) / "forskscope" / "settings.json"


def _p14_find_and_click(win, name_substring, timeout=10):
    """Poll for a Button descendant whose text contains
    `name_substring`, invoke it once found. Returns True, or False if
    it never appeared - mirrors `linux_harness.py`'s own
    `_p14_find_and_click`, scoped to `control_type="Button"` for the
    same reason: a plain text search can match a container that also
    carries the same name (confirmed live on Linux for the Settings
    dialog's own scrim).

    Round 10 (review 318): this used to poll `find_by_text_containing`
    (first text match anywhere, then discard it if its own control type
    wasn't Button) and search again from scratch - but the *first*
    text match is deterministic, so if that first hit was never a
    Button, every poll iteration re-found the exact same non-Button
    element and discarded it, forever, regardless of whether a real
    Button with this text existed elsewhere in the tree. `wait_for_exact`
    (already proven at `p11`'s own site) searches *within* Button-typed
    descendants directly, so a non-Button element with the same text
    never shadows the real one."""
    elem = wait_for_exact(win, name_substring, control_type="Button", timeout_s=timeout)
    if elem is None:
        # Round 9's own first-ever real-CI dispatch of this code hit
        # exactly this failure (both normal and --break) with no prior
        # local Windows verification to explain it - diagnostic only,
        # not a fix: dump what buttons actually exist so the next round
        # has something to go on instead of re-running blind.
        try:
            names = []
            for d in win.descendants(control_type="Button"):
                try:
                    names.append(d.window_text())
                except Exception:  # noqa: BLE001
                    continue
            print(
                f"_p14_find_and_click: never found a Button containing {name_substring!r}; "
                f"{len(names)} Button(s) present: {names[:30]!r}"
            )
        except Exception as exc:  # noqa: BLE001
            print(f"_p14_find_and_click: never found a Button containing {name_substring!r}; dump failed: {exc!r}")
        return False
    invoke(elem)
    return True


def _p14_check_network_positive_control(win):
    """Clicking *Check for updates* (`installation.md`'s one documented
    exception) must be reachable: Settings -> the "ℹ" *About
    ForskScope* button -> *Check for updates*. Returns an error string,
    or `None`.

    Opens Settings first only if it is not already open - mirroring
    `linux_harness.py`'s own positive control, needed for the `--break`
    path (the checkbox step, and so the Settings-open step, never ran)
    and for the normal path once it also opens Settings itself for the
    checkbox (review 313/314)."""
    if find_exact(win, "About ForskScope", control_type="Button") is None:
        if not _p14_find_and_click(win, "Settings", timeout=LAUNCH_TIMEOUT_S):
            return "could not find the Settings button"
        time.sleep(0.3)
    if not _p14_find_and_click(win, "About ForskScope", timeout=LAUNCH_TIMEOUT_S):
        return "could not find the About ForskScope button"
    time.sleep(0.3)
    if not _p14_find_and_click(win, "Check for updates", timeout=LAUNCH_TIMEOUT_S):
        return "could not find the Check for updates button"
    return None


def _p14_toggle_hide_dotfiles_checkbox(win):
    """Settings -> *Advanced* (a disclosure toggle, closed by default -
    `modal.rs`'s `show_advanced`) -> the *Hide hidden files* checkbox,
    toggled through UIA's Toggle pattern rather than Invoke: a
    checkbox's own `ToggleState` (0 off/1 on/2 indeterminate) is polled
    until it actually changes (review 315/round 7: the web view's
    accessibility tree updates asynchronously, so one read right after
    `toggle()` can still report the old value), so this can tell a real
    toggle from a click that landed somewhere else, unlike `invoke()`
    alone. Review 314: this checkbox is not behind the same
    native-widget limitation `p12`'s drop-downs are - that excuse was
    never about this control. Returns `None` on success, or an error
    string."""
    if not _p14_find_and_click(win, "Settings", timeout=LAUNCH_TIMEOUT_S):
        return "could not find the Settings button"
    time.sleep(0.3)
    try:
        wait_and_invoke(win, "Advanced", timeout_s=LAUNCH_TIMEOUT_S)
    except RuntimeError as exc:
        return f"could not find/click the Advanced disclosure toggle: {exc}"
    time.sleep(0.3)
    checkbox = None
    deadline = time.monotonic() + LAUNCH_TIMEOUT_S
    while time.monotonic() < deadline and checkbox is None:
        checkbox = find_exact(win, "Hide hidden files", control_type="CheckBox")
        if checkbox is None:
            time.sleep(POLL_INTERVAL_S)
    if checkbox is None:
        return "could not find the 'Hide hidden files' checkbox"
    try:
        before_state = checkbox.get_toggle_state()
        checkbox.toggle()
    except Exception as exc:  # noqa: BLE001 - report, don't mask, a UIA/COM failure here
        return f"toggling the 'Hide hidden files' checkbox raised: {exc}"
    # Review 315/round 7: the web view's own accessibility tree updates
    # asynchronously, so a `get_toggle_state()` read immediately after
    # `toggle()` can still report the pre-toggle value even though the
    # click itself landed correctly - poll for it to actually change
    # instead of reading it exactly once.
    after_state = before_state
    deadline = time.monotonic() + LAUNCH_TIMEOUT_S
    while time.monotonic() < deadline and after_state == before_state:
        try:
            after_state = checkbox.get_toggle_state()
        except Exception as exc:  # noqa: BLE001
            return f"reading the checkbox's ToggleState after toggling raised: {exc}"
        if after_state == before_state:
            time.sleep(POLL_INTERVAL_S)
    if after_state == before_state:
        return f"toggling did not change the checkbox's reported ToggleState ({before_state}) within {LAUNCH_TIMEOUT_S}s"
    return None


def _p14_quit_app(win, proc, timeout_s=LAUNCH_TIMEOUT_S):
    """Closes the top-level window through pywinauto's own window-level
    `close()` (a real close request to the OS, the Windows analogue of
    clicking the title bar's native Close control - not a button found
    by name, since the Settings dialog's own *Close* button (already
    used elsewhere in this file) shares that exact name and is left
    open at this point, same as Linux leaves its Settings dialog open
    before quitting). A real close lets exit-time persistence run,
    unlike `terminate()`. Returns `True` once the process has actually
    exited (`psutil.pid_exists`, the same liveness check P08's Exit
    sub-case uses - not just that the window went away), `False`
    otherwise; the caller must not fall back to `terminate()` and call
    this success. Not independently confirmed - no Windows host here."""
    import psutil  # noqa: PLC0415

    try:
        win.close()
    except Exception:  # noqa: BLE001 - report via the liveness check below, not here
        pass
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if not psutil.pid_exists(proc.pid):
            return True
        time.sleep(POLL_INTERVAL_S)
    return False


def _p14_poll_temp_folder_removed(dir_path, timeout_s=35, poll_s=0.5):
    """Handoff 152 Part B (RFC-091's amendment): the watcher removes a
    temporary folder from a second process, started only after the app
    itself has already exited - so removal is no longer instant once
    `_p14_quit_app` returns, and the old immediate `dir_path.is_dir()`
    check (round 25-28's own shape) would now see the folder before the
    watcher gets to it even on a working build. Polls for up to 35 s
    (matching the watcher's own up-to-30 s retry budget, plus margin),
    every 500 ms. Returns `(removed, elapsed_seconds)`."""
    start = time.monotonic()
    deadline = start + timeout_s
    while time.monotonic() < deadline:
        if not dir_path.exists():
            return True, time.monotonic() - start
        time.sleep(poll_s)
    return not dir_path.exists(), time.monotonic() - start


def _p14_watcher_still_running(app_pid):
    """Handoff 152 Part B: the watcher re-uses `forskscope.exe` itself,
    started as the app's own child process - so a `forskscope.exe`
    whose reported parent was `app_pid`, still alive after the 35 s
    removal poll gives up, means the watcher itself did not finish (or
    never started). `psutil`'s own `ppid()` is a best-effort diagnostic
    here, not a proof: Windows can reuse a process ID, and the OS-
    reported parent field reflects the creating process at creation
    time, which is exactly why the watcher itself (not this check)
    verifies its parent through a process snapshot and creation-time
    comparison before it ever removes anything."""
    import psutil  # noqa: PLC0415

    lingering = []
    for p in psutil.process_iter(["pid", "name", "ppid"]):
        try:
            if p.info["ppid"] == app_pid and p.info["name"] and p.info["name"].lower() == "forskscope.exe":
                lingering.append(p.info["pid"])
        except psutil.Error:
            continue
    return lingering


def _p14_network_audit_enable():
    """Enables the "Filtering Platform Connection" audit subcategory
    (`auditpol`) - handoff 146 B3 round 3 §4's exact mechanism for
    Windows, attempt-level like Linux's `strace`/macOS's `tcpdump`
    rather than a point-in-time sample: every allowed (event 5156) and
    blocked (5157) connection is logged to the Security event log with
    its process path, independent of how briefly the connection itself
    was open. Requires an elevated runner (GitHub-hosted `windows-*`
    runners run as Administrator by default). Not independently
    confirmed to work on the CI runner from this machine - no Windows
    host is available here; the positive control below is exactly
    what the handoff asks to run before relying on it."""
    subprocess.run(
        [
            "auditpol",
            "/set",
            "/subcategory:Filtering Platform Connection",
            "/success:enable",
            "/failure:enable",
        ],
        capture_output=True,
        text=True,
        check=True,
    )


def _p14_network_audit_check(process_tree, since):
    """Queries the Security event log for 5156/5157 events (allowed/
    blocked connections) logged at or after `since`, matching each
    event's own `Process ID:` against `process_tree` (the same
    4688-built set `_p14_fs_audit_check` already trusts), and returns
    `(addrs, total, matched)`: the non-loopback destination addresses
    attributed to `process_tree`, how many 5156/5157 events were read
    in total, and how many of those matched the tree.

    Round 19 (review 327): this used to match `Application:\\s*(\\S+)`
    against `binary_path` - but 5156's own field is `Application
    Name:`, under an `Application Information:` header, not the bare
    `Application:` this looked for, and it holds a device path
    (`\\device\\harddiskvolumeN\\...`), which a `C:\\...` path never
    matches either way. Every event had been silently skipped since
    this was first written - the idle check's own "nothing happened"
    proved nothing, only the positive control's own zero `total`
    exposed it. `total` lets a caller tell that apart from a real
    "nothing non-loopback, but the instrument did see something"
    result - zero `total` is an instrument failure, not a network
    finding, to be judged at the call site, not here.

    Round 20: 4688/4663 print `Process ID:` in hex (`0x...`), but 5156
    prints it in decimal - the hex-only pattern here would have
    matched nothing. Accepts either form now.

    Round 22 (handoff 146, F268): logs each event matched to
    `process_tree` - its own executable (`Application Name`),
    `Protocol`, destination port, and direction, alongside the
    `Process ID` already matched - so a finding like F268 names which
    process made which connection, not just the destination address.
    Logging only; `addrs`/`total`/`matched` and what they mean to a
    caller are unchanged.

    Round 30 (handoff 146, F268): also returns `src_ports`, every
    matched event's own `Source Port:` (regardless of the loopback
    filter `addrs` applies) - a DNS query this process made shows up
    here as a 5156/5157 event the same way any other connection does,
    so its own source port is what `_p14_pktmon_dns_capture`'s parsed
    packets are cross-referenced against to say which parsed query was
    the web view's."""
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=5156,5157; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
$count = if ($null -eq $events) {{ 0 }} else {{ @($events).Count }}
Write-Output "---COUNT---"
Write-Output $count
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True,
        text=True,
        timeout=30,
        env=_powershell_env(),
    )
    count_m = re.search(r"---COUNT---\s*\r?\n\s*(\d+)", r.stdout)
    total = int(count_m.group(1)) if count_m else 0
    addrs = []
    src_ports = []
    matched = 0
    for block in r.stdout.split("---EVENT---")[1:]:
        pid_m = re.search(r"Process ID:\s*(0x[0-9a-fA-F]+|\d+)", block)
        addr_m = re.search(r"Destination Address:\s*(\S+)", block)
        if not pid_m or not addr_m:
            continue
        try:
            raw_pid = pid_m.group(1)
            pid = int(raw_pid, 16) if raw_pid.lower().startswith("0x") else int(raw_pid)
        except ValueError:
            continue
        if pid not in process_tree:
            continue
        matched += 1
        addr = addr_m.group(1)
        # Review 331 §2: `(\S+)` cut the path at its first space - a real
        # `Application Name:` value is a device path that can contain one
        # (e.g. "...\Program Files (x86)\..."), so this reads to end of
        # line instead, trimmed (the event text can trail `\r`/padding).
        app_m = re.search(r"Application Name:\s*(.+)", block)
        proto_m = re.search(r"Protocol:\s*(\S+)", block)
        dport_m = re.search(r"Destination Port:\s*(\S+)", block)
        dir_m = re.search(r"Direction:\s*(\S+)", block)
        sport_m = re.search(r"Source Port:\s*(\S+)", block)
        print(
            "_p14_network_audit_check: attributed event: "
            f"pid={pid} "
            f"application={app_m.group(1).strip() if app_m else '?'} "
            f"protocol={proto_m.group(1) if proto_m else '?'} "
            f"dest_addr={addr} "
            f"dest_port={dport_m.group(1) if dport_m else '?'} "
            f"direction={dir_m.group(1) if dir_m else '?'} "
            f"src_port={sport_m.group(1) if sport_m else '?'}"
        )
        if addr not in ("127.0.0.1", "::1", "-"):
            addrs.append(addr)
        if sport_m:
            try:
                src_ports.append(int(sport_m.group(1)))
            except ValueError:
                pass
    print(f"_p14_network_audit_check: {total} 5156/5157 event(s) read since {since_str}, {matched} matched the process tree")
    return addrs, total, matched, src_ports


def _p14_fs_audit_enable(roots):
    """Enables the "File System" (4663) and "Process Creation" (4688)
    audit subcategories, plus a *scoped*, inheritable audit rule on
    each of `roots` only - `auditpol /set /subcategory` alone only
    turns the category on; nothing fires for a path with no audit ACE
    covering it at all.

    Round 11 (handoff 146): the original `icacls <root> /setaudit ...`
    here failed outright - exit code 87 - because `/setaudit` is not a
    real `icacls` switch at all; `icacls` only ever documented DACL
    management. Round 11 replaced it with `auditpol /resourceSACL`, a
    *global* object-access audit policy (every file write by every
    process on the machine) - rejected at review (round 12): it can
    wrap the Security log, and a wrapped log loses events silently,
    hiding exactly what the non-writable `--data-dir` state is looking
    for.

    Round 12 (review 320): scoped instead - `Get-Acl -Audit` on each
    root, a `FileSystemAuditRule` (Everyone; write/append/create/
    delete; container+object inherit; success only - this harness
    never checks a *failed* write), `AddAuditRule`, `Set-Acl`. Needs
    `SeSecurityPrivilege`, which the runner's administrator account
    has. The Security log is also enlarged here (`wevtutil sl Security
    /ms:...`) before anything runs, and each state proves nothing was
    lost by checking the log's own oldest record predates its own
    `since` (`_p14_security_log_covers`) rather than assuming the
    larger size was enough.

    Requires an elevated runner (GitHub-hosted `windows-*` runners run
    as Administrator by default).

    Round 13-15: `Get-Acl`/`Set-Acl` (the cmdlets) failed real CI with
    `CouldNotAutoloadMatchingModule` on `Microsoft.PowerShell.Security`
    - round 15's `PSModulePath`-inheritance diagnosis (`_powershell_env`)
    didn't fix it, cause still unknown. Round 17: takes the module
    dependency away instead - `System.IO.DirectoryInfo`'s own
    `GetAccessControl`/`SetAccessControl` are .NET, not cmdlets, so
    nothing needs to autoload. Reads the audit section back and counts
    `Everyone`'s own rules; zero is reported as an instrument failure,
    not silently accepted."""
    subprocess.run(
        ["auditpol", "/set", "/subcategory:File System", "/success:enable", "/failure:enable"],
        capture_output=True, text=True, check=True,
    )
    subprocess.run(
        ["auditpol", "/set", "/subcategory:Process Creation", "/success:enable", "/failure:enable"],
        capture_output=True, text=True, check=True,
    )
    # Round 39 (handoff 146, F270, review 348): 4688 carries its own
    # `Process Command Line:` only when this policy value is set - it
    # is off by default, so `_p14_report_attributed_write_diagnostics`
    # had nothing to fall back to. A diagnostic aid only, not a check:
    # a failure to set it prints a line and doesn't stop the run. This
    # is the throwaway CI runner only.
    script = r"""
$ErrorActionPreference = 'Stop'
try {
    $path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System\Audit'
    New-Item -Path $path -Force | Out-Null
    New-ItemProperty -Path $path -Name 'ProcessCreationIncludeCmdLine_Enabled' -PropertyType DWord -Value 1 -Force | Out-Null
    $v = (Get-ItemProperty -Path $path -Name 'ProcessCreationIncludeCmdLine_Enabled').ProcessCreationIncludeCmdLine_Enabled
    Write-Output "VALUE: $v"
} catch {
    Write-Output "ERROR: $($_.Exception.Message)"
}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    for line in r.stdout.strip().splitlines():
        print(f"_p14_fs_audit_enable: ProcessCreationIncludeCmdLine_Enabled: {line.strip()}")
    subprocess.run(
        ["wevtutil", "sl", "Security", "/ms:1073741824"],
        capture_output=True, text=True, check=True,
    )
    for root in roots:
        # Round 17 (review 325): `Get-Acl`/`Set-Acl` failed to autoload
        # `Microsoft.PowerShell.Security` on real CI even with
        # `PSModulePath` stripped (round 15's own wrong diagnosis) - the
        # real cause is still unknown. Takes the module dependency away
        # instead: `System.IO.DirectoryInfo.GetAccessControl`/
        # `SetAccessControl` are .NET, not cmdlets, so no module needs
        # to load at all. Reads the audit section back afterward and
        # counts `Everyone`'s own rules - zero means this instrument
        # itself didn't take, not "nothing to report." On any failure,
        # also prints `$PSVersionTable.PSVersion`, `$env:PSModulePath`
        # and `Import-Module Microsoft.PowerShell.Security`'s own error,
        # so the old (still unexplained) cause stays on record even
        # though nothing here depends on that module any more.
        script = f"""
$ErrorActionPreference = 'Stop'
try {{
    $path = '{root}'
    $d = New-Object System.IO.DirectoryInfo($path)
    $acl = $d.GetAccessControl([System.Security.AccessControl.AccessControlSections]::Audit)
    $identity = New-Object System.Security.Principal.NTAccount('Everyone')
    $rights = [System.Security.AccessControl.FileSystemRights]'Write, AppendData, CreateFiles, CreateDirectories, Delete'
    $inheritance = [System.Security.AccessControl.InheritanceFlags]'ContainerInherit, ObjectInherit'
    $propagation = [System.Security.AccessControl.PropagationFlags]::None
    $auditFlags = [System.Security.AccessControl.AuditFlags]::Success
    $rule = New-Object System.Security.AccessControl.FileSystemAuditRule($identity, $rights, $inheritance, $propagation, $auditFlags)
    $acl.AddAuditRule($rule)
    $d.SetAccessControl($acl)
    $readBack = $d.GetAccessControl([System.Security.AccessControl.AccessControlSections]::Audit)
    $rules = $readBack.GetAuditRules($true, $true, [System.Security.Principal.NTAccount])
    $everyoneCount = ($rules | Where-Object {{ $_.IdentityReference.Value -eq 'Everyone' }} | Measure-Object).Count
    if ($everyoneCount -eq 0) {{
        throw "no audit rule for Everyone found on $path after SetAccessControl and a read-back - instrument failure"
    }}
    Write-Output "OK: $everyoneCount audit rule(s) for Everyone on $path"
}} catch {{
    Write-Output "PSVersion: $($PSVersionTable.PSVersion)"
    Write-Output "PSModulePath: $env:PSModulePath"
    try {{
        Import-Module Microsoft.PowerShell.Security -ErrorAction Stop
        Write-Output "Import-Module Microsoft.PowerShell.Security: succeeded"
    }} catch {{
        Write-Output "Import-Module Microsoft.PowerShell.Security failed: $($_.Exception.Message)"
    }}
    throw
}}
"""
        subprocess.run(
            ["powershell.exe", "-NoProfile", "-Command", script],
            capture_output=True, text=True, check=True, timeout=30,
            env=_powershell_env(),
        )


def _p14_security_log_covers(since):
    """`True` once the Security log's own oldest record predates
    `since` - proof that nothing from this state's own window could
    have already rolled off the log, rather than assuming `wevtutil
    sl /ms:...`'s larger size was enough. A state whose own events
    were silently dropped by a wrap is indistinguishable from one that
    genuinely made no writes unless this is checked every time."""
    script = (
        "(Get-WinEvent -LogName Security -Oldest -MaxEvents 1 -ErrorAction SilentlyContinue)."
        "TimeCreated.ToString('o')"
    )
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    oldest_str = r.stdout.strip()
    if not oldest_str:
        return False
    try:
        oldest = datetime.fromisoformat(oldest_str)
    except ValueError:
        return False
    return oldest <= since


def _p14_process_tree(root_pid, since):
    """The set of PIDs descending from `root_pid` (itself included),
    built from 4688 (process creation) events logged at or after
    `since` - `msedgewebview2.exe`'s processes are `forskscope.exe`'s
    own children, so a write attributed to one of them is still this
    process's own write, not some other program's. Parses `.Message`
    text (`New Process ID:`/`Creator Process ID:`, both hex) rather
    than indexing `.Properties` by position, matching
    `_p14_network_audit_check`'s own reasoning."""
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4688; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    children_of = {}
    for block in r.stdout.split("---EVENT---"):
        pid_m = re.search(r"New Process ID:\s*(0x[0-9a-fA-F]+)", block)
        ppid_m = re.search(r"Creator Process ID:\s*(0x[0-9a-fA-F]+)", block)
        if not pid_m or not ppid_m:
            continue
        try:
            pid = int(pid_m.group(1), 16)
            ppid = int(ppid_m.group(1), 16)
        except ValueError:
            continue
        children_of.setdefault(ppid, set()).add(pid)
    tree = {root_pid}
    frontier = [root_pid]
    while frontier:
        p = frontier.pop()
        for c in children_of.get(p, ()):
            if c not in tree:
                tree.add(c)
                frontier.append(c)
    return tree


def _p14_find_webview_by_cmdline(since):
    """Handoff 153 round 6 (F270): finds every `msedgewebview2.exe`
    process by its own command line, not only by walking 4688's own
    creator-pid chain from `forskscope.exe`'s own pid -
    `_p14_process_tree` does the latter, and round 5's own arm D found
    the web view's own writes going `foreign`: the 29-name experiment
    somehow changed how its processes are parented, so the chain from
    the root pid never reached them.

    Queries 4688 for events since `since` whose own `New Process Name:`
    ends in `msedgewebview2.exe` and whose own `Process Command Line:`
    contains `--webview-exe-name=forskscope.exe` - WebView2's own
    marker for "this is the web view belonging to an app named
    forskscope.exe", independent of its own actual parent pid. Returns
    `(matches, children_of, images, creator_of)`: `matches` is a list
    of `(pid, creator_pid, cmdline)` for each one found; the other
    three are 4688-wide maps (not scoped to the match), so a caller
    can walk descendants and the chain of creators back to an existing
    tree."""
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4688; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    children_of = {}
    images = {}
    creator_of = {}
    matches = []
    for block in r.stdout.split("---EVENT---"):
        pid_m = re.search(r"New Process ID:\s*(0x[0-9a-fA-F]+)", block)
        ppid_m = re.search(r"Creator Process ID:\s*(0x[0-9a-fA-F]+)", block)
        if not pid_m or not ppid_m:
            continue
        try:
            pid = int(pid_m.group(1), 16)
            ppid = int(ppid_m.group(1), 16)
        except ValueError:
            continue
        children_of.setdefault(ppid, set()).add(pid)
        creator_of[pid] = ppid
        name_m = re.search(r"New Process Name:\s*(.+)", block)
        name = name_m.group(1).strip() if name_m else ""
        if name:
            images[pid] = name
        cmdline_m = re.search(r"Process Command Line:\s*(.*)", block)
        cmdline = cmdline_m.group(1).strip() if cmdline_m else ""
        if name.lower().endswith("msedgewebview2.exe") and "--webview-exe-name=forskscope.exe" in cmdline:
            matches.append((pid, ppid, cmdline))
    return matches, children_of, images, creator_of


def _p14_extend_tree_with_webview(label, process_tree, since):
    """Handoff 153 round 6 (F270): extends `process_tree` with every
    web-view process `_p14_find_webview_by_cmdline` finds that the
    tree didn't already have, plus its own descendants - and the
    in-arm positive control review 355 asked for: fails as an
    instrument failure if no web-view process is found by command line
    at all, which round 5's own arm A/D asymmetry showed is possible.

    Prints one completeness line always (how many found, how many
    already in the tree), and, for each one missing, its own pid,
    creator pid, creator image, first 300 characters of its own
    command line, and the chain of creators back to the first pid
    already in `process_tree` or with no 4688 event of its own - so a
    reader can see why the original chain missed it."""
    matches, children_of, images, creator_of = _p14_find_webview_by_cmdline(since)
    already = sum(1 for pid, _, _ in matches if pid in process_tree)
    print(f"{label}: web-view completeness: {len(matches)} web-view process(es) found by command line, {already} already in this process's own tree")
    extended = set(process_tree)
    for pid, ppid, cmdline in matches:
        if pid in process_tree:
            continue
        chain = []
        cur = pid
        while True:
            creator = creator_of.get(cur)
            if creator is None:
                chain.append((cur, creator, "?"))
                break
            chain.append((cur, creator, images.get(creator, "?")))
            if creator in process_tree or creator not in creator_of:
                break
            cur = creator
        print(f"{label}: web-view not in tree: pid={pid} creator_pid={ppid} cmdline={cmdline[:300]!r} chain={chain!r}")
        frontier = [pid]
        extended.add(pid)
        while frontier:
            p = frontier.pop()
            for c in children_of.get(p, ()):
                if c not in extended:
                    extended.add(c)
                    frontier.append(c)
    if not matches:
        return extended, f"{label}: instrument: no web-view process found by command line at all - the in-arm positive control failed"
    return extended, None


def _p14_fs_audit_check(roots, since, process_tree):
    """Queries the Security event log for 4663 (file-system object
    access) events logged at or after `since`, under any of `roots`,
    and splits them by whether the event's own Process ID is in
    `process_tree`. Returns `(attributed, foreign)`. A `foreign` write
    is logged, never counted as this process's own.

    Round 10 (review 318 §2): excludes the resolved, long-path %TEMP%
    folder, the same way `_p14_snapshot`'s own `exclude` does - it sits
    under %LOCALAPPDATA% but is where `--private`'s own data
    legitimately lives by design, as `/tmp` does on Linux.

    Round 12 (handoff 153, F270): `attributed` is now a list of
    `(object, pid, image)` tuples, not bare object strings - the
    disclosed-exception filter (`_p14_tokenbroker_check`) needs each
    event's own `Process Name:` to tell WebView2's browser process
    apart from `forskscope.exe` itself, and 4663's own event message
    already carries it, the same field `_p14_report_attributed_write_
    diagnostics` reads separately today. Every caller updated; none of
    their pass conditions changed."""
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4663; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    root_strs = [str(root).rstrip("\\") for root in roots]
    temp_env = os.environ.get("TEMP")
    exclude_str = str(Path(temp_env).resolve()).rstrip("\\").lower() if temp_env else None
    attributed = []
    foreign = []
    for block in r.stdout.split("---EVENT---"):
        pid_m = re.search(r"Process ID:\s*(0x[0-9a-fA-F]+)", block)
        obj_m = re.search(r"Object Name:\s*(.+)", block)
        if not pid_m or not obj_m:
            continue
        obj = obj_m.group(1).strip()
        if not any(obj.lower().startswith(root.lower()) for root in root_strs):
            continue
        if exclude_str is not None and obj.lower().startswith(exclude_str):
            continue
        try:
            pid = int(pid_m.group(1), 16)
        except ValueError:
            continue
        if pid in process_tree:
            name_m = re.search(r"Process Name:\s*(.+)", block)
            image = name_m.group(1).strip() if name_m else "?"
            attributed.append((obj, pid, image))
        else:
            foreign.append((pid, obj))
    return attributed, foreign


def _p14_short_path_form(path):
    """Windows' own 8.3 short path form of `path`, via
    `GetShortPathNameW` (Windows-only, no extra library) - `None` if the
    path doesn't exist or the OS has nothing to offer (8.3 generation is
    often disabled). Round 34 (review 343): the runner's own home folder
    resolves through one (`RUNNER~1`), so a config-folder object-name
    filter has to match both forms, or it misses every event the log
    spells the short way."""
    try:
        import ctypes  # noqa: PLC0415 - Windows-only, lazily imported like psutil/pywinauto

        buf = ctypes.create_unicode_buffer(260)
        n = ctypes.windll.kernel32.GetShortPathNameW(str(path), buf, len(buf))
        return buf.value if n else None
    except (OSError, AttributeError):
        return None


def _p14_report_settings_audit_diagnostics(since, process_tree):
    """Round 33 (handoff 146, after F268/handoff 151 closed): `normal`'s
    last check (`settings.json`'s own write attributed via 4663/4688)
    failed on real CI for the first time (`50422104202`) - it was never
    reached before, because every earlier run stopped at the idle
    network check. "Instrument failure" is the harness's own label, not
    yet a confirmed cause. Diagnostics only, printed when that check
    fails - never changes its own pass condition.

    Round 34 (review 343): the original "settings" substring filter on
    `Object Name:` would miss the likeliest cause entirely.
    `settings.json` is saved via `forskscope_edit::save::atomic_replace`
    - a same-directory `tempfile::Builder` temp file (that crate's own
    default name, `.tmp` plus random characters, no "settings" in it)
    renamed onto the target. The write events most likely name that
    temp file, not `settings.json` itself, and the old filter would
    print nothing either way - indistinguishable from a SACL gap. Now
    filters by the config folder itself (long form and, if the OS
    offers one, the 8.3 short form), with no access-mask restriction,
    and queries 4656 (handle requested) alongside 4663 (object access)
    for that same folder, so a rename's own `DELETE` on the temp file
    shows even if the actual data write's own 4663 doesn't.

    - Every 4656/4663 event since `since` whose own `Object Name:` is
      inside the config folder (any process, not just this one's own
      tree) - its own event ID, `Process ID:`, `Process Name:`,
      `Object Name:`, and `Access Mask:`.
    - The process tree's own PIDs with their own image names, from
      4688's own `New Process Name:`.
    - The config folder's own SACL, read back the same way
      `_p14_fs_audit_enable` already reads one back after setting it."""
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    config_dir = resolve_config_dir()
    config_dir_str = str(config_dir).rstrip("\\").lower()
    config_dir_short = _p14_short_path_form(config_dir)
    config_dir_short_str = config_dir_short.rstrip("\\").lower() if config_dir_short else None

    def in_config_folder(obj):
        obj_lower = obj.lower()
        return obj_lower.startswith(config_dir_str) or (
            config_dir_short_str is not None and obj_lower.startswith(config_dir_short_str)
        )

    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4656,4663; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT=$($e.Id)---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    for chunk in r.stdout.split("---EVENT=")[1:]:
        event_id, _, block = chunk.partition("---")
        obj_m = re.search(r"Object Name:\s*(.+)", block)
        if not obj_m or not in_config_folder(obj_m.group(1).strip()):
            continue
        pid_m = re.search(r"Process ID:\s*(0x[0-9a-fA-F]+)", block)
        name_m = re.search(r"Process Name:\s*(.+)", block)
        mask_m = re.search(r"Access Mask:\s*(\S+)", block)
        print(
            f"_p14_settings_audit_diagnostics: {event_id.strip()} event: "
            f"pid={pid_m.group(1) if pid_m else '?'} "
            f"image={name_m.group(1).strip() if name_m else '?'} "
            f"object={obj_m.group(1).strip()} "
            f"access_mask={mask_m.group(1) if mask_m else '?'}"
        )

    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4688; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    images = {}
    for block in r.stdout.split("---EVENT---"):
        pid_m = re.search(r"New Process ID:\s*(0x[0-9a-fA-F]+)", block)
        name_m = re.search(r"New Process Name:\s*(.+)", block)
        if not pid_m:
            continue
        try:
            pid = int(pid_m.group(1), 16)
        except ValueError:
            continue
        if pid in process_tree:
            images[pid] = name_m.group(1).strip() if name_m else "?"
    for pid in sorted(process_tree):
        print(f"_p14_settings_audit_diagnostics: process tree: pid={pid} image={images.get(pid, '?')}")

    script = f"""
$ErrorActionPreference = 'Stop'
try {{
    $path = '{config_dir}'
    $d = New-Object System.IO.DirectoryInfo($path)
    $acl = $d.GetAccessControl([System.Security.AccessControl.AccessControlSections]::Audit)
    $rules = $acl.GetAuditRules($true, $true, [System.Security.Principal.NTAccount])
    foreach ($rule in $rules) {{
        Write-Output "RULE: $($rule.IdentityReference.Value) $($rule.FileSystemRights) $($rule.AuditFlags) $($rule.InheritanceFlags)"
    }}
    Write-Output "COUNT: $($rules.Count)"
}} catch {{
    Write-Output "ERROR: $($_.Exception.Message)"
}}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    for line in r.stdout.strip().splitlines():
        print(f"_p14_settings_audit_diagnostics: config folder SACL: {line.strip()}")


def _p14_report_attributed_write_diagnostics(since, process_tree, roots, root_pid):
    """Round 38 (handoff 146, F270): diagnostics only, shared by the
    four P14 states whose own check requires no write under
    %APPDATA%/%LOCALAPPDATA% at all (`forskscope-data folder`,
    `--data-dir (not-yet-existing)`, `--data-dir (non-writable)`,
    `--private`) - printed only when one of them fails because
    `_p14_fs_audit_check` found an attributed write, never changing any
    pass condition. That function's own `attributed` list carries
    object paths only, with no pid - this names the actual writer.

    - Every 4663 event since `since`, filtered the same way
      `_p14_fs_audit_check` filters its own (under `roots`, excluding
      the resolved %TEMP% folder), whose own `Process ID:` is in
      `process_tree`: its own pid, image (`Process Name:`), object and
      access mask.
    - For every distinct pid among those events: the chain of 4688
      `New Process Name:`/`Creator Process ID:` links from `root_pid`
      down to it - a broken link (a pid 4688 never names a creator for)
      shows as the chain stopping short, so a wrongly built tree shows
      too - and its own command line, from 4688's own `Process Command
      Line:` (`?` if the audit policy never recorded one).

    Round 39 (handoff 146, review 348): dropped a `psutil.pid_exists`/
    `psutil.Process.cmdline()` lookup by pid - every one of these four
    call sites runs after the app under test has already quit, so a
    live process holding that pid, if any, is a different program that
    reused the number; its command line would have been pinned on
    ForskScope, which is misleading evidence. `_p14_fs_audit_enable`
    now turns 4688's own command-line recording on, so the fallback
    has something real to read."""
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    root_strs = [str(root).rstrip("\\") for root in roots]
    temp_env = os.environ.get("TEMP")
    exclude_str = str(Path(temp_env).resolve()).rstrip("\\").lower() if temp_env else None

    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4663; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    writer_pids = set()
    for block in r.stdout.split("---EVENT---"):
        pid_m = re.search(r"Process ID:\s*(0x[0-9a-fA-F]+)", block)
        obj_m = re.search(r"Object Name:\s*(.+)", block)
        if not pid_m or not obj_m:
            continue
        obj = obj_m.group(1).strip()
        if not any(obj.lower().startswith(root.lower()) for root in root_strs):
            continue
        if exclude_str is not None and obj.lower().startswith(exclude_str):
            continue
        try:
            pid = int(pid_m.group(1), 16)
        except ValueError:
            continue
        if pid not in process_tree:
            continue
        name_m = re.search(r"Process Name:\s*(.+)", block)
        mask_m = re.search(r"Access Mask:\s*(\S+)", block)
        print(
            "_p14_attributed_write_diagnostics: 4663 event: "
            f"pid={pid_m.group(1)} "
            f"image={name_m.group(1).strip() if name_m else '?'} "
            f"object={obj} "
            f"access_mask={mask_m.group(1) if mask_m else '?'}"
        )
        writer_pids.add(pid)

    script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4688; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    images = {}
    parents = {}
    cmdlines = {}
    for block in r.stdout.split("---EVENT---"):
        pid_m = re.search(r"New Process ID:\s*(0x[0-9a-fA-F]+)", block)
        if not pid_m:
            continue
        try:
            pid = int(pid_m.group(1), 16)
        except ValueError:
            continue
        name_m = re.search(r"New Process Name:\s*(.+)", block)
        ppid_m = re.search(r"Creator Process ID:\s*(0x[0-9a-fA-F]+)", block)
        cmd_m = re.search(r"Process Command Line:\s*(.+)", block)
        images[pid] = name_m.group(1).strip() if name_m else "?"
        if ppid_m:
            try:
                parents[pid] = int(ppid_m.group(1), 16)
            except ValueError:
                pass
        if cmd_m:
            cmdlines[pid] = cmd_m.group(1).strip()

    for pid in sorted(writer_pids):
        chain = [pid]
        cur = pid
        guard = 0
        while cur != root_pid and cur in parents and guard < len(process_tree) + 2:
            cur = parents[cur]
            chain.append(cur)
            guard += 1
            if cur == root_pid:
                break
        chain.reverse()
        for link_pid in chain:
            print(
                "_p14_attributed_write_diagnostics: chain: "
                f"pid={link_pid} image={images.get(link_pid, '?')} "
                f"creator_pid={parents.get(link_pid, '?')}"
            )
        cmdline = cmdlines.get(pid, "?") or "?"
        print(f"_p14_attributed_write_diagnostics: pid={pid} cmdline={cmdline!r}")


def _p14_f268_commandline_check(process_tree):
    """Round 28 (handoff 146/151): a plain diagnostic now, not a
    pass/fail check - the F268 measurement arms (rounds 25-27) never
    got `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` past the app's own
    arguments (review 336, `49696310802`), so the fix moved into the
    app itself (handoff 151: `windows_browser_args`/
    `Config::with_windows_browser_args`). Prints every
    `msedgewebview2.exe` process's own command line in `process_tree`
    (`psutil.Process.cmdline()`) - handoff 151's own acceptance quotes
    these lines to show its three new switches arrived."""
    import psutil  # noqa: PLC0415 - Windows-only, lazily imported like pywinauto

    for pid in process_tree:
        if not psutil.pid_exists(pid):
            continue
        try:
            p = psutil.Process(pid)
            name = p.name()
            cmdline = p.cmdline()
        except psutil.Error:
            continue
        if name.lower() != "msedgewebview2.exe":
            continue
        print(f"_p14_f268_commandline_check: pid={pid} cmdline={' '.join(cmdline)!r}")


_P14_DNS_CONTROL_NAME = "p14-dns-control.example.com"
_P14_DNS_QTYPES = {1: "A", 2: "NS", 5: "CNAME", 15: "MX", 16: "TXT", 28: "AAAA", 33: "SRV", 65: "HTTPS"}


def _p14_pktmon_dns_capture_start(scratch):
    """Round 30 (handoff 146, F268): measures which names the web view
    looks up while idle, using Windows' own `pktmon` - a diagnostic
    only, no change to pass/fail either way. Returns the `.etl` path to
    pass to `_p14_pktmon_dns_capture_stop_and_parse`, or `None` if
    `pktmon` isn't available or either step here fails - the caller
    then skips the measurement and continues the state as before."""
    etl_path = scratch / "p14-dns.etl"
    try:
        subprocess.run(["pktmon", "filter", "remove"], capture_output=True, text=True, timeout=15)
        r = subprocess.run(["pktmon", "filter", "add", "-p", "53"], capture_output=True, text=True, timeout=15)
        if r.returncode != 0:
            print(f"_p14_dns_capture: pktmon filter add failed ({r.returncode}): {r.stderr!r} - pktmon not available, continuing without the DNS measurement")
            return None
        r = subprocess.run(
            ["pktmon", "start", "--capture", "--pkt-size", "0", "--file-name", str(etl_path)],
            capture_output=True, text=True, timeout=15,
        )
        if r.returncode != 0:
            print(f"_p14_dns_capture: pktmon start failed ({r.returncode}): {r.stderr!r} - pktmon not available, continuing without the DNS measurement")
            subprocess.run(["pktmon", "filter", "remove"], capture_output=True, text=True, timeout=15)
            return None
        return etl_path
    except (OSError, subprocess.SubprocessError) as exc:
        print(f"_p14_dns_capture: {exc!r} - pktmon not available, continuing without the DNS measurement")
        return None


def _p14_dns_positive_control():
    """Round 30: run inside the same `pktmon` capture window the idle
    check itself uses, confirming the capture instrument works the
    same way `_p14_check_network_positive_control` confirms the
    network audit - may fail to resolve (the name doesn't exist); only
    whether the query itself was made and captured matters."""
    try:
        subprocess.run(
            ["powershell.exe", "-NoProfile", "-Command",
             f"Resolve-DnsName {_P14_DNS_CONTROL_NAME} -Type A -DnsOnly"],
            capture_output=True, text=True, timeout=15, env=_powershell_env(),
        )
    except (OSError, subprocess.SubprocessError):
        pass


def _p14_pktmon_dns_capture_stop_and_parse(etl_path):
    """Stops the capture `_p14_pktmon_dns_capture_start` began,
    converts the `.etl` to pcapng, and parses every DNS query packet
    (QR=0) in it. Always removes the `pktmon` filter, even if a step
    here fails, so a failed measurement never leaves the filter
    running for the rest of this job. Returns a list of dicts: `time`
    (float, seconds), `src_port` (int), `name` (str), `qtype` (str) -
    empty if `etl_path` is `None` or any step fails."""
    if etl_path is None:
        return []
    try:
        subprocess.run(["pktmon", "stop"], capture_output=True, text=True, timeout=30)
        pcap_path = etl_path.with_suffix(".pcapng")
        r = subprocess.run(
            ["pktmon", "etl2pcap", str(etl_path), "-o", str(pcap_path)],
            capture_output=True, text=True, timeout=60,
        )
        if r.returncode != 0 or not pcap_path.exists():
            print(f"_p14_dns_capture: pktmon etl2pcap failed ({r.returncode}): {r.stderr!r} - this run measured nothing")
            return []
        return _p14_parse_dns_queries_from_pcapng(pcap_path)
    except (OSError, subprocess.SubprocessError) as exc:
        print(f"_p14_dns_capture: {exc!r} - this run measured nothing")
        return []
    finally:
        subprocess.run(["pktmon", "filter", "remove"], capture_output=True, text=True, timeout=15)


def _p14_parse_if_tsresol(options, endian):
    """pcapng Interface Description Block option 9 (`if_tsresol`): one
    byte: if its high bit is set, resolution is `2**-(byte & 0x7F)`
    seconds; otherwise `10**-byte`. Defaults to microseconds (`1e-6`)
    if the option is absent, pcapng's own documented default."""
    i = 0
    while i + 4 <= len(options):
        code = int.from_bytes(options[i : i + 2], endian)
        length = int.from_bytes(options[i + 2 : i + 4], endian)
        if code == 0:
            break
        value = options[i + 4 : i + 4 + length]
        if code == 9 and value:
            v = value[0]
            return 2.0 ** -(v & 0x7F) if v & 0x80 else 10.0**-v
        i += 4 + ((length + 3) & ~3)
    return 1e-6


def _p14_parse_dns_message(dns, src_port):
    """Parses a DNS message's header and first question - `None` if
    it's not a query (QR=1) or is too short to hold one. Only the
    first question's own name/type is reported - a real stub resolver
    query from WebView2's own Chromium network stack carries exactly
    one."""
    if len(dns) < 12:
        return None
    flags = int.from_bytes(dns[2:4], "big")
    if (flags >> 15) & 1:  # QR=1: a response, not a query
        return None
    if int.from_bytes(dns[4:6], "big") < 1:  # QDCOUNT
        return None
    pos = 12
    labels = []
    while pos < len(dns):
        length = dns[pos]
        if length == 0:
            pos += 1
            break
        if length & 0xC0:  # a compression pointer - not expected in a question name
            return None
        labels.append(dns[pos + 1 : pos + 1 + length].decode("ascii", errors="replace"))
        pos += 1 + length
    if pos + 4 > len(dns):
        return None
    qtype_num = int.from_bytes(dns[pos : pos + 2], "big")
    return {"src_port": src_port, "name": ".".join(labels), "qtype": _P14_DNS_QTYPES.get(qtype_num, str(qtype_num))}


def _p14_parse_dns_query_packet(packet):
    """Ethernet (an optional single VLAN tag), then IPv4 or IPv6, then
    UDP on port 53 either direction, then a DNS query - `None` if the
    packet isn't that shape at every layer."""
    if len(packet) < 14:
        return None
    eth_type = int.from_bytes(packet[12:14], "big")
    offset = 14
    if eth_type == 0x8100:
        if len(packet) < 18:
            return None
        eth_type = int.from_bytes(packet[16:18], "big")
        offset = 18
    if eth_type == 0x0800:  # IPv4
        if len(packet) < offset + 20:
            return None
        ihl = (packet[offset] & 0x0F) * 4
        proto = packet[offset + 9]
        if proto != 17:  # UDP
            return None
        udp_offset = offset + ihl
    elif eth_type == 0x86DD:  # IPv6
        if len(packet) < offset + 40:
            return None
        if packet[offset + 6] != 17:  # Next Header: UDP
            return None
        udp_offset = offset + 40
    else:
        return None
    if len(packet) < udp_offset + 8:
        return None
    src_port = int.from_bytes(packet[udp_offset : udp_offset + 2], "big")
    dst_port = int.from_bytes(packet[udp_offset + 2 : udp_offset + 4], "big")
    if 53 not in (src_port, dst_port):
        return None
    return _p14_parse_dns_message(packet[udp_offset + 8 :], src_port)


def _p14_parse_dns_queries_from_pcapng(pcap_path):
    """A minimal pcapng reader - Section Header and Interface
    Description blocks for byte order/timestamp resolution, Enhanced
    Packet Blocks for the captured frames themselves - no third-party
    package assumed to be on the runner. Stops at the first malformed
    block rather than looping forever on bad lengths."""
    data = pcap_path.read_bytes()
    results = []
    offset = 0
    endian = "little"
    tsresol = 1e-6
    while offset + 12 <= len(data):
        # 0x0A0D0D0A's own bytes are palindromic, so reading it with
        # last block's endianness (or the "little" default, before any
        # Section Header Block has been seen) always gives the same
        # value either way.
        block_type = int.from_bytes(data[offset : offset + 4], endian)
        if block_type == 0x0A0D0D0A:
            magic = data[offset + 8 : offset + 12]
            endian = "little" if magic == b"\x4d\x3c\x2b\x1a" else "big"
        block_len = int.from_bytes(data[offset + 4 : offset + 8], endian)
        if block_len < 12 or offset + block_len > len(data):
            break
        body = data[offset + 8 : offset + block_len - 4]
        if block_type == 0x00000001 and len(body) >= 8:  # Interface Description Block
            tsresol = _p14_parse_if_tsresol(body[8:], endian)
        elif block_type == 0x00000006 and len(body) >= 20:  # Enhanced Packet Block
            ts_high = int.from_bytes(body[4:8], endian)
            ts_low = int.from_bytes(body[8:12], endian)
            cap_len = int.from_bytes(body[12:16], endian)
            packet = body[20 : 20 + cap_len]
            query = _p14_parse_dns_query_packet(packet)
            if query is not None:
                query["time"] = ((ts_high << 32) | ts_low) * tsresol
                results.append(query)
        offset += block_len
    return results


_P14_IDENTITY_DNS_NAMES = {
    "login.live.com",
    "login.microsoftonline.com",
    "graph.microsoft.com",
    "substrate.office.com",
    "odc.officeapps.live.com",
}


def _p14_is_identity_dns_name(name):
    """Handoff 153/F270: names WebView2Feedback issue #5760 and this
    handoff's own finding point at - Microsoft account/sign-in
    (OneAuth/WAM) endpoints, looked up outside Chromium's own network
    stack, by Windows' own DNS Client service rather than any process
    this harness can attribute. Evidence only, not a check."""
    name = name.rstrip(".").lower()
    return name in _P14_IDENTITY_DNS_NAMES or name.endswith(".svc.cloud.microsoft")


def _p14_report_dns_queries(queries, attributed_src_ports, launch_time):
    """Prints each parsed query (seconds since `launch_time`, source
    port, name, type), marking one whose source port matches an
    attributed 5156/5157 event as the web view's own. Handoff 146 round
    30's own exact wording for an empty/uncontrolled capture: if the
    positive control's own name never shows up, this run measured
    nothing, whether that's because the capture is empty or because
    it's not.

    Round 41 (handoff 153, F270): the capture's own `time` is seconds
    since the pcapng's own epoch-based clock, not since this run's own
    launch - not useful on its own for lining a query up against how
    long the app had been idle. Printed relative to `launch_time`
    instead. Also marks a name `_p14_is_identity_dns_name` recognizes
    as `identity` - evidence only, since Windows' own DNS Client
    service sends these, not a process this harness can attribute."""
    control_seen = False
    for q in queries:
        marker = " web-view" if q["src_port"] in attributed_src_ports else ""
        identity_marker = " identity" if _p14_is_identity_dns_name(q["name"]) else ""
        print(
            "_p14_dns_capture: query "
            f"seconds_since_launch={q['time'] - launch_time:.6f} src_port={q['src_port']} "
            f"name={q['name']} type={q['qtype']}{marker}{identity_marker}"
        )
        if q["name"].rstrip(".").lower() == _P14_DNS_CONTROL_NAME:
            control_seen = True
    if not control_seen:
        print("_p14_dns_capture: the DNS capture saw nothing; this run measured nothing")


def _p14_security_log_barrier(localappdata):
    """Handoff 153 round 3 (F270): confirms the Security log has
    delivered everything up to "now" before any state's own single
    post-quit audit query runs. Round 2's own arm-A finding - a write
    genuinely there read as `0` by a dedicated query that ran right
    after quit, while a second query a moment later in the very same
    state found it - showed the log can be queried before it has
    delivered an event that already happened; the two queries'
    own code differed only in `roots`, so time, not logic, was the
    difference.

    Creates one marker file, named with a fresh UUID, under
    %LOCALAPPDATA% (one of the audited roots), then polls 4663 once a
    second, up to 30s, until an event names that marker - at that
    point every earlier event (the app's own writes, which all
    predate the marker) must already be delivered too, since events
    are never delivered out of creation order. Removes the marker
    either way, so it leaves nothing behind for a later run to trip
    over. Returns `(marker_name, error)`: `marker_name` to exclude by
    name from a `foreign` list afterward, so the barrier's own write
    adds no noise; `error`, naming the instrument failure, if the
    marker's own event never showed within 30s - `None` otherwise."""
    marker_name = f"p14-barrier-{uuid.uuid4().hex}.tmp"
    marker_path = Path(localappdata) / marker_name
    since = datetime.now(timezone.utc)
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    try:
        marker_path.write_text("p14 barrier")
        deadline = time.monotonic() + 30
        while True:
            script = f"""
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4663; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{ Write-Output "---EVENT---"; Write-Output $e.Message }}
"""
            r = subprocess.run(
                ["powershell.exe", "-NoProfile", "-Command", script],
                capture_output=True, text=True, timeout=30,
                env=_powershell_env(),
            )
            for block in r.stdout.split("---EVENT---"):
                obj_m = re.search(r"Object Name:\s*(.+)", block)
                if obj_m and obj_m.group(1).strip().lower().endswith(marker_name.lower()):
                    return marker_name, None
            if time.monotonic() >= deadline:
                return marker_name, "instrument: the Security log never showed the barrier write"
            time.sleep(1)
    finally:
        try:
            marker_path.unlink()
        except OSError:
            pass


def _p14_report_tokenbroker_event_timing(label, matched, since, launch_time, quit_time):
    """Handoff 153 round 3 (F270): diagnostic only, run once (after the
    barrier already proved the log is caught up, so this can't
    reintroduce round 2's own disagreement) when `_p14_tokenbroker_check`
    finds a non-empty `matched`. Re-queries 4663 for the same window,
    this time asking PowerShell itself for each event's own
    `TimeCreated` as seconds since the Unix epoch (UTC) - sidesteps any
    .NET/Python datetime-format mismatch - and prints each matching
    object's own time relative to `launch_time`, and whether that was
    before or after `quit_time`."""
    since_str = since.strftime("%Y-%m-%dT%H:%M:%S")
    script = f"""
$epoch = [DateTime]'1970-01-01Z'
$events = Get-WinEvent -FilterHashtable @{{LogName='Security'; Id=4663; StartTime='{since_str}'}} -ErrorAction SilentlyContinue
foreach ($e in $events) {{
    Write-Output "---EVENT---"
    Write-Output ($e.TimeCreated.ToUniversalTime() - $epoch).TotalSeconds
    Write-Output $e.Message
}}
"""
    r = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", script],
        capture_output=True, text=True, timeout=30,
        env=_powershell_env(),
    )
    matched_set = set(matched)
    for chunk in r.stdout.split("---EVENT---")[1:]:
        lines = chunk.strip("\n").split("\n", 1)
        if len(lines) < 2:
            continue
        epoch_str, block = lines[0].strip(), lines[1]
        obj_m = re.search(r"Object Name:\s*(.+)", block)
        if not obj_m or obj_m.group(1).strip() not in matched_set:
            continue
        try:
            event_epoch = float(epoch_str)
        except ValueError:
            continue
        relation = "before" if event_epoch < quit_time else "after"
        print(
            f"{label}: TokenBroker event timing: "
            f"seconds_since_launch={event_epoch - launch_time:.6f} ({relation} quit) "
            f"object={obj_m.group(1).strip()}"
        )


def _p14_tokenbroker_check(label, attributed, localappdata, since, launch_time, quit_time):
    """Handoff 153/F270: checked first in every P14 state, `normal`
    included, before that state's own other checks - `normal`'s own
    (round 36) is narrowed to the config folder alone and could never
    catch this on its own, so without a dedicated check here a
    TokenBroker write during `normal` would go completely undetected.
    The other four states' own existing attributed-write check is
    broad enough to already catch one (that's how F270 was first
    found), but unlabeled and not guaranteed to run first - an earlier
    check of theirs (the window-close timeout, the temporary-folder
    lifecycle, the English-label search) could return first and the
    finding would never be reported for that run. One shared function,
    not copied five times; prints the count either way, never fails
    silently.

    Round 3: a pure filter over `attributed` - the one
    barrier-gated `_p14_fs_audit_check` result each state now computes
    - not its own query. Round 2 found the two could disagree when
    each ran its own separate query (see `_p14_security_log_barrier`'s
    own docstring); filtering the same result removes the chance of
    that happening again.

    `%LOCALAPPDATA%\\Microsoft\\TokenBroker\\` is Windows' own
    account-token cache - nothing in forskscope's own code reads or
    writes it, or asks for any account/identity integration.

    Round 12 (handoff 153, F270, RFC-091 amendment 2026-12-20): the
    owner chose to disclose this rather than keep hunting for a
    switch. Excuses exactly the disclosed shape - an object under
    `TokenBroker\\Cache\\` ending in `.tbres`, written by
    `msedgewebview2.exe` - and prints it as `F270 (disclosed, ...)`,
    with the timing lines, same as before. Anything else under
    `TokenBroker\\`, or a `.tbres` write by any other image
    (`forskscope.exe` above all), still FAILs with the F270 message.
    Returns `(error, attributed)`: `attributed` has the disclosed
    writes removed (as bare object strings, like every caller already
    expects) so a state's own broader checks don't see, and fail on,
    the very write this function just excused."""
    tokenbroker_prefix = (str(Path(localappdata) / "Microsoft" / "TokenBroker").rstrip("\\") + "\\").lower()
    cache_prefix = tokenbroker_prefix + "cache\\"
    disclosed = []
    undisclosed = []
    remaining = []
    for obj, pid, image in attributed:
        obj_lower = obj.lower()
        if obj_lower.startswith(tokenbroker_prefix):
            if obj_lower.startswith(cache_prefix) and obj_lower.endswith(".tbres") and image.lower().endswith("msedgewebview2.exe"):
                disclosed.append(obj)
                continue
            undisclosed.append((obj, pid, image))
            continue
        remaining.append(obj)
    if disclosed:
        _p14_report_tokenbroker_event_timing(label, disclosed, since, launch_time, quit_time)
    print(f"{label}: F270 (disclosed, RFC-091 amendment 2026-12-20): {len(disclosed)} write(s)")
    if undisclosed:
        return (
            f"{label}: F270 - %LOCALAPPDATA%\\Microsoft\\TokenBroker\\ changed "
            f"(attributed to this process tree, not the disclosed exception - "
            f"object/pid/image): {undisclosed!r}"
        ), remaining
    return None, remaining


def _p14_state_normal(binary, scratch, break_mode, roots, localappdata):
    """Normal launch: a real Settings change (the *Hide hidden files*
    checkbox, via UIA's Toggle pattern) is made and quit through a real
    window close (not `terminate()`), then `settings.json`'s own saved
    value is checked - the Linux shape (review 313/314's own
    correction: `p12`'s "no reliably-driven native control" excuse was
    about its drop-downs, not this checkbox). The network idle check
    and its positive control (*Check for updates*) run here too.

    `--break` (an input, not the expected value): the checkbox is
    never clicked, so `hide_dotfiles` stays unset/false and the
    unconditional check below (it never reads `break_mode` - only the
    setup above does) fails for a real reason.

    Round 28 (handoff 146/151): the F268 measurement arms (rounds
    25-27) are gone - `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` never
    reached the browser process, so they measured nothing
    (`49696310802`). `_p14_f268_commandline_check` stays as a plain,
    always-on diagnostic print, no pass/fail - handoff 151's own
    acceptance quotes it to show its three new switches arrived.

    Round 30 (handoff 146, F268): a `pktmon` DNS capture spans the same
    idle window the network audit itself covers (started before
    `launch`, stopped and parsed right before the idle check reads the
    audit log) - which names the web view looks up while idle, not
    just which raw addresses. Measurement only, like the command-line
    check above - it never affects this state's own pass/fail.

    Round 31 (handoff 146, F268): that idle window used to span only
    launch-to-window-found - too short to see periodic traffic, when
    F268's own promise covers the whole time the app sits idle, not
    just its first moment. A 60s dwell, touching nothing, now sits
    between finding the window and reading either the network audit or
    the DNS capture; the positive control (both the existing network
    one and the DNS one) runs at the end of the dwell, inside the same
    window it measures, not before it.

    Round 33 (handoff 146, after F268/handoff 151 closed): with the
    idle traffic gone, this state's own last check (`settings.json`'s
    write attributed via 4663/4688) was reached and failed for the
    first time on real CI - never reached before, so "instrument
    failure" is this check's own label, not yet confirmed.
    `_p14_report_settings_audit_diagnostics` prints diagnostics only on
    that failure.

    Round 36 (review 345, on real CI, `50453100110`): the cause is
    settled, and it is the check, not the product. `settings.json`'s
    own save is a temporary file (`tempfile::Builder`'s own default
    name) plus a rename onto the target, and this runner's own 4663/
    4656 only ever recorded the rename against the temporary name -
    never once against `settings.json` itself. So the check no longer
    looks for that literal filename: it now passes once any file
    *inside* the config folder (not the folder itself) was written by
    this process's own tree, matching the folder's long path or, if
    the OS offers one, its 8.3 short form. The content check above
    this one is the real proof the save happened - `clear_config_dir`
    empties the folder before `launch`, so a later `hide_dotfiles ==
    True` read-back is non-vacuous.

    Round 41 (handoff 153, F270): `_p14_tokenbroker_check` now runs
    first, right after `process_tree` is available and before the
    content check above - this state's own attribution check just
    described is narrowed to the config folder, so without a dedicated
    check a TokenBroker write during `normal` would go undetected.

    Round 3 (handoff 153, F270): one barrier-gated `_p14_fs_audit_check`
    call now feeds both the TokenBroker filter and the config-folder
    match below it, instead of each running its own separate query.

    Round 4 (handoff 153, F270, review 353): `process_tree` is now
    built from 4688 only after the barrier succeeds, not before - it
    reads the same Security log the barrier just proved is caught up,
    and building it too early could drop a late-arriving child,
    turning a real TokenBroker write into a false `foreign` zero, the
    very thing the barrier exists to prevent.

    Round 12 (handoff 153, F270, RFC-091 amendment 2026-12-20): see
    `_p14_state_forskscope_data_folder`'s own docstring - the
    disclosed TokenBroker write no longer fails this state either,
    though it has never been observed here (`normal` never shut down
    a web-view session the way the other states did)."""
    clear_config_dir(resolve_config_dir())
    since = datetime.now(timezone.utc)
    before = _p14_snapshot(roots)
    dns_etl = _p14_pktmon_dns_capture_start(scratch)
    proc = launch(binary, [], scratch)
    launch_time = datetime.now(timezone.utc).timestamp()
    quit_ok = False
    try:
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
        except RuntimeError as exc:
            _p14_pktmon_dns_capture_stop_and_parse(dns_etl)
            return f"normal: {exc}"

        idle_tree = _p14_process_tree(proc.pid, since)
        _p14_f268_commandline_check(idle_tree)

        dwell_start = datetime.now(timezone.utc)
        print(f"_p14_state_normal: idle dwell starting at {dwell_start.isoformat()}")
        time.sleep(60)
        dwell_end = datetime.now(timezone.utc)
        print(f"_p14_state_normal: idle dwell ending at {dwell_end.isoformat()}")

        _p14_dns_positive_control()
        dns_queries = _p14_pktmon_dns_capture_stop_and_parse(dns_etl)
        idle_addrs, _idle_total, _idle_matched, idle_src_ports = _p14_network_audit_check(idle_tree, since)
        _p14_report_dns_queries(dns_queries, idle_src_ports, launch_time)
        if idle_addrs:
            return f"normal, network while idle: {idle_addrs!r}"

        if not break_mode:
            toggle_err = _p14_toggle_hide_dotfiles_checkbox(win)
            if toggle_err is not None:
                return f"normal: {toggle_err}"

        since_control = datetime.now(timezone.utc)
        control_err = _p14_check_network_positive_control(win)
        if control_err is not None:
            return f"normal, network positive control: {control_err}"
        deadline = time.monotonic() + 12
        control_addrs = []
        control_total_seen = 0
        while time.monotonic() < deadline and not control_addrs:
            control_tree = _p14_process_tree(proc.pid, since_control)
            control_addrs, control_total, _control_matched, _control_src_ports = _p14_network_audit_check(control_tree, since_control)
            control_total_seen = max(control_total_seen, control_total)
            if not control_addrs:
                time.sleep(0.5)
        if not control_addrs:
            if control_total_seen == 0:
                return (
                    "normal, network positive control: 0 5156/5157 events read in 12s - "
                    "the Filtering Platform Connection audit is not firing "
                    "(instrument failure, not a product finding)"
                )
            return (
                "normal, network positive control: clicking Check for updates produced "
                "no logged non-loopback connection attempt"
            )

        quit_ok = _p14_quit_app(win, proc)
        quit_time = datetime.now(timezone.utc).timestamp()
        if not quit_ok:
            return "normal: closing the window did not make the process exit within the timeout - not falling back to terminate() silently"
    finally:
        if not quit_ok:
            terminate(proc)
            quit_time = datetime.now(timezone.utc).timestamp()
    after = _p14_snapshot(roots)
    if not _p14_changed(before, after):
        return "normal: no writes observed at all - the capture itself may be broken"

    # Round 41 (handoff 153, F270): checked first, before this state's
    # own other checks below - this state's own attribution check
    # (further down) is narrowed to the config folder alone (round 36)
    # and could never catch a TokenBroker write on its own.
    if not _p14_security_log_covers(since):
        return "normal: the Security log's oldest record is newer than this state's own start - instrument failure (the log may have wrapped), not a product finding"
    marker_name, barrier_err = _p14_security_log_barrier(localappdata)
    if barrier_err is not None:
        return f"normal: {barrier_err}"
    # Round 4 (handoff 153, F270): built after the barrier, not before -
    # `_p14_process_tree` reads 4688 from the same Security log the
    # barrier just proved is caught up; built too early, a late 4688
    # could drop a child, turning its own TokenBroker write into a
    # false `foreign` zero, the very thing the barrier exists to stop.
    process_tree = _p14_process_tree(proc.pid, since)
    # Round 6 (handoff 153, F270, review 355): arm D's web view fell
    # outside the 4688 chain from the root pid - found by command line
    # instead, and its own descendants added, before the one query.
    process_tree, webview_err = _p14_extend_tree_with_webview("normal", process_tree, since)
    if webview_err is not None:
        return webview_err
    attributed, foreign = _p14_fs_audit_check(roots, since, process_tree)
    foreign = [f for f in foreign if not f[1].lower().endswith(marker_name.lower())]
    # Round 6: the in-arm positive control's other half - if any write
    # under the web view's own default folder is still unattributed
    # after extending the tree, the instrument, not the product, is
    # still missing it.
    ebwebview_foreign = [f for f in foreign if "\\forskscope\\ebwebview\\" in f[1].lower()]
    if ebwebview_foreign:
        return f"normal: instrument: {len(ebwebview_foreign)} write(s) under %LOCALAPPDATA%\\forskscope\\EBWebView\\ still unattributed after extending the tree: {ebwebview_foreign[:10]!r}"
    tokenbroker_err, attributed = _p14_tokenbroker_check("normal", attributed, localappdata, since, launch_time, quit_time)
    if tokenbroker_err is not None:
        return tokenbroker_err

    settings_path = resolve_config_dir() / "settings.json"
    saved_hide_dotfiles = None
    if settings_path.exists():
        try:
            saved_hide_dotfiles = json.loads(settings_path.read_text()).get("payload", {}).get("hide_dotfiles")
        except (json.JSONDecodeError, OSError):
            saved_hide_dotfiles = None
    if saved_hide_dotfiles is not True:
        return (
            f"normal: settings.json's saved hide_dotfiles is {saved_hide_dotfiles!r}, not True - "
            "the checkbox click (skipped under --break) was not correctly saved"
        )

    # Round 10 (review 318 §2): positive control for the attribution
    # mechanism itself - settings.json's own write (just confirmed
    # above by content) must show up attributed to this process's own
    # tree, or the 4663/4688 instrument is not actually working, which
    # is a different failure from "no writes happened".
    #
    # Round 36 (review 345): a *file inside* the config folder, not the
    # folder itself (the folder's own 0x2 "add file" event must not
    # count, and the prefix carries a trailing separator so a sibling
    # like `forskscope-data` can't match either) - settings.json's own
    # rename is recorded by this runner only against its temporary
    # name, never against settings.json itself (round 33-35, review
    # 343/345), so the literal filename can never appear here. The
    # content check above is the real proof the save happened. Round 3
    # (handoff 153): reuses the one barrier-gated query already made
    # above, rather than a second one of its own.
    if foreign:
        print(f"_p14_state_normal: {len(foreign)} write(s) under %APPDATA%/%LOCALAPPDATA% not attributed to this process tree, ignored: {foreign[:10]!r}")
    config_dir = resolve_config_dir()
    config_dir_prefix = (str(config_dir).rstrip("\\") + "\\").lower()
    config_dir_short = _p14_short_path_form(config_dir)
    config_dir_short_prefix = (config_dir_short.rstrip("\\") + "\\").lower() if config_dir_short else None
    matched = [
        obj
        for obj in attributed
        if obj.lower().startswith(config_dir_prefix)
        or (config_dir_short_prefix is not None and obj.lower().startswith(config_dir_short_prefix))
    ]
    if not matched:
        _p14_report_settings_audit_diagnostics(since, process_tree)
        return (
            "normal: no file inside the config folder was ever written by this process's own "
            "tree via 4663/4688 - instrument failure, not a product finding"
        )
    print(f"_p14_state_normal: matched object(s) inside the config folder: {matched[:10]!r}")
    return None


def _p14_state_forskscope_data_folder(binary, scratch, break_mode, roots, localappdata):
    """`forskscope-data` folder beside the program. `--break` (an
    input): the marker folder is never created - the unconditional
    check below (review 313/round 5: `check` never reads `break_mode`,
    only the setup above does) then fails for a real reason, because
    home receives the normal-launch write instead.

    Round 10 (handoff 153, F270, review 359): closes through the real
    window (`connect`/`_p14_quit_app`), not `terminate()` - round 9
    found every TokenBroker write in this state came 0.13-0.29s after
    a kill, never from a clean close. This state now tests the user's
    own path; a dedicated `F270 kill probe` state, run last, was the
    positive control for the kill hypothesis itself - removed in round
    12, its question answered (review 361: the hypothesis is false).

    Round 41 (handoff 153, F270): `_p14_tokenbroker_check` runs first,
    right after `process_tree` is available and before every other
    check below, including this state's own broad attribution check -
    that one already catches a TokenBroker write (unlabeled), but an
    earlier-returning check elsewhere in this run could otherwise hide
    it; this one can't be hidden.

    Round 3 (handoff 153, F270): one barrier-gated `_p14_fs_audit_check`
    call now feeds both the TokenBroker filter and the broad
    attribution check below it, instead of each running its own
    separate query - round 2 found the two could disagree when each
    queried on its own.

    Round 12 (handoff 153, F270, RFC-091 amendment 2026-12-20): the
    disclosed TokenBroker write - `Cache\\*.tbres` by
    `msedgewebview2.exe` - no longer fails this state; it comes out of
    `attributed` inside `_p14_tokenbroker_check` itself, so the broad
    attribution check below it never sees it either. Any other write
    still fails both checks, same as before."""
    program_dir = scratch / "program"
    program_dir.mkdir()
    program_binary = program_dir / Path(binary).name
    shutil.copy2(binary, program_binary)
    if not break_mode:
        (program_dir / "forskscope-data").mkdir()
    marker_dir = program_dir / "forskscope-data"

    proc = None
    quit_ok = False
    try:
        since = datetime.now(timezone.utc)
        proc = launch(program_binary, [], scratch)
        launch_time = datetime.now(timezone.utc).timestamp()
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
        except RuntimeError as exc:
            return f"forskscope-data folder: {exc}"
        time.sleep(6)
        quit_ok = _p14_quit_app(win, proc)
        quit_time = datetime.now(timezone.utc).timestamp()
        log_covered = _p14_security_log_covers(since)
        marker_name, barrier_err = _p14_security_log_barrier(localappdata)
        if barrier_err is not None:
            return f"forskscope-data folder: {barrier_err}"
        # Round 4 (handoff 153, F270): built after the barrier, not
        # before - see `_p14_state_normal`'s own docstring for why.
        process_tree = _p14_process_tree(proc.pid, since)
        # Round 6 (handoff 153, F270, review 355): see
        # `_p14_state_normal`'s own comment for why.
        process_tree, webview_err = _p14_extend_tree_with_webview("forskscope-data folder", process_tree, since)
        if webview_err is not None:
            return webview_err
        attributed, foreign = _p14_fs_audit_check(roots, since, process_tree)
        foreign = [f for f in foreign if not f[1].lower().endswith(marker_name.lower())]
        tokenbroker_err, attributed = _p14_tokenbroker_check("forskscope-data folder", attributed, localappdata, since, launch_time, quit_time)
    finally:
        if not quit_ok and proc is not None:
            terminate(proc)
    if tokenbroker_err is not None:
        return tokenbroker_err
    if not quit_ok:
        return "forskscope-data folder: closing the window did not make the process exit within the timeout - not falling back to terminate() silently"
    if not log_covered:
        return "forskscope-data folder: the Security log's oldest record is newer than this state's own start - instrument failure (the log may have wrapped), not a product finding"
    if foreign:
        print(f"forskscope-data folder: {len(foreign)} write(s) under %APPDATA%/%LOCALAPPDATA% not attributed to this process tree, ignored: {foreign[:10]!r}")

    if attributed:
        _p14_report_attributed_write_diagnostics(since, process_tree, roots, proc.pid)
        return f"forskscope-data folder: %APPDATA%/%LOCALAPPDATA% changed (attributed to this process tree): {attributed!r}"
    if not (marker_dir.is_dir() and any(marker_dir.rglob("*"))):
        return "forskscope-data folder: nothing was written inside the marker folder at all"
    return None


def _p14_state_data_dir_not_yet_existing(binary, scratch, break_mode, roots, localappdata):
    """`--data-dir` to a folder that does not exist yet. `--break` (an
    input, not a pre-created folder - review 311/312): the flag is
    omitted entirely, so home receives the normal-launch write and the
    unconditional check below fails for that real reason.

    Round 10 (handoff 153, F270, review 359): closes through the real
    window, not `terminate()` - see
    `_p14_state_forskscope_data_folder`'s own docstring for why.

    Round 41 (handoff 153, F270): `_p14_tokenbroker_check` runs first,
    right after `process_tree` is available and before every other
    check below - see `_p14_state_forskscope_data_folder`'s own
    docstring for why.

    Round 3 (handoff 153, F270): one barrier-gated `_p14_fs_audit_check`
    call now feeds both the TokenBroker filter and the broad
    attribution check below it - see
    `_p14_state_forskscope_data_folder`'s own docstring for why.

    Round 12 (handoff 153, F270, RFC-091 amendment 2026-12-20): see
    `_p14_state_forskscope_data_folder`'s own docstring - the
    disclosed TokenBroker write no longer fails this state either."""
    data_dir = scratch / "datadir-new" / "not-yet-existing"
    proc = None
    quit_ok = False
    try:
        since = datetime.now(timezone.utc)
        args = [] if break_mode else ["--data-dir", str(data_dir)]
        proc = launch(binary, args, scratch)
        launch_time = datetime.now(timezone.utc).timestamp()
        try:
            app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
        except RuntimeError as exc:
            return f"--data-dir (not-yet-existing): {exc}"
        time.sleep(6)
        quit_ok = _p14_quit_app(win, proc)
        quit_time = datetime.now(timezone.utc).timestamp()
        log_covered = _p14_security_log_covers(since)
        marker_name, barrier_err = _p14_security_log_barrier(localappdata)
        if barrier_err is not None:
            return f"--data-dir (not-yet-existing): {barrier_err}"
        # Round 4 (handoff 153, F270): built after the barrier, not
        # before - see `_p14_state_normal`'s own docstring for why.
        process_tree = _p14_process_tree(proc.pid, since)
        # Round 6 (handoff 153, F270, review 355): see
        # `_p14_state_normal`'s own comment for why.
        process_tree, webview_err = _p14_extend_tree_with_webview("--data-dir (not-yet-existing)", process_tree, since)
        if webview_err is not None:
            return webview_err
        attributed, foreign = _p14_fs_audit_check(roots, since, process_tree)
        foreign = [f for f in foreign if not f[1].lower().endswith(marker_name.lower())]
        tokenbroker_err, attributed = _p14_tokenbroker_check("--data-dir (not-yet-existing)", attributed, localappdata, since, launch_time, quit_time)
    finally:
        if not quit_ok and proc is not None:
            terminate(proc)
    if tokenbroker_err is not None:
        return tokenbroker_err
    if not quit_ok:
        return "--data-dir (not-yet-existing): closing the window did not make the process exit within the timeout - not falling back to terminate() silently"
    if not log_covered:
        return "--data-dir (not-yet-existing): the Security log's oldest record is newer than this state's own start - instrument failure (the log may have wrapped), not a product finding"
    if foreign:
        print(f"--data-dir (not-yet-existing): {len(foreign)} write(s) under %APPDATA%/%LOCALAPPDATA% not attributed to this process tree, ignored: {foreign[:10]!r}")

    if attributed:
        _p14_report_attributed_write_diagnostics(since, process_tree, roots, proc.pid)
        return f"--data-dir (not-yet-existing): %APPDATA%/%LOCALAPPDATA% changed (attributed to this process tree): {attributed!r}"
    if not data_dir.is_dir():
        return "--data-dir (not-yet-existing): the folder was never created at all"
    if not any(data_dir.rglob("*")):
        return "--data-dir (not-yet-existing): nothing was written inside the created folder at all"
    return None


def _p14_state_data_dir_not_writable(binary, scratch, break_mode, roots, localappdata):
    """`--data-dir` to a folder that exists but is not writable.
    `--break` (an input, not a writable folder - review 311/312): the
    flag is omitted entirely, so home receives the normal-launch write
    and the unconditional check below fails for that real reason.

    Round 41 (handoff 153, F270): `_p14_tokenbroker_check` runs inside
    the `try` block, right after `process_tree` is available, and its
    own result is checked first after the `try`/`finally`, before
    `quit_ok`/`log_covered`/`during_exists` - any of which could
    otherwise return first and hide a TokenBroker finding for this run
    (see `_p14_state_forskscope_data_folder`'s own docstring).

    Round 3 (handoff 153, F270): one barrier-gated `_p14_fs_audit_check`
    call now feeds both the TokenBroker filter and the broad
    attribution check below it - see
    `_p14_state_forskscope_data_folder`'s own docstring for why.

    Round 12 (handoff 153, F270, RFC-091 amendment 2026-12-20): see
    `_p14_state_forskscope_data_folder`'s own docstring - the
    disclosed TokenBroker write no longer fails this state either.

    Round 25 (handoff 146, F266, review 333): `_p14_fs_audit_check`
    excludes the resolved `%TEMP%` folder by design (review 318 §2) -
    it is where `--private`'s own data legitimately lives, the same as
    this fix's own `forskscope-webview-<pid>` folder
    (`startup_resolve.rs`), so neither could ever show up there. That
    folder is checked directly instead, not through the audit: it must
    exist and hold at least one file while the app runs (review 334
    finding 2: the first version checked `is_dir()` alone, which an
    empty, just-created folder also satisfies), and a real
    window-close (not `terminate()`, so exit-time cleanup actually
    runs) must remove it within 35 s (handoff 152 Part B: the watcher's
    own removal happens in a second process started only after this
    one has already exited, so it is polled for, not checked once
    immediately). `--break` never creates it at all (no `--data-dir` is
    given), so this is the first check to fail there.

    Review 334 finding 3: the app's own stderr is captured to a file,
    not a `subprocess.PIPE` - a pipe nobody drains while the process
    runs can fill its own OS buffer and block the app on a write,
    which a file never does."""
    data_dir = scratch / "datadir-ro"
    data_dir.mkdir()
    subprocess.run(["icacls", str(data_dir), "/deny", "Everyone:(W,WD)"], capture_output=True, text=True)
    proc = None
    quit_ok = False
    webview_dir = None
    during_exists = False
    during_names = []
    stderr_path = scratch / "stderr.log"
    try:
        since = datetime.now(timezone.utc)
        args = [] if break_mode else ["--data-dir", str(data_dir)]
        with open(stderr_path, "w", encoding="utf-8") as stderr_file:
            proc = subprocess.Popen(
                [str(binary), *[str(a) for a in args]],
                cwd=str(scratch), env=dict(os.environ),
                stderr=stderr_file,
            )
            launch_time = datetime.now(timezone.utc).timestamp()
            try:
                app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            except RuntimeError as exc:
                return f"--data-dir (non-writable): {exc}"
            webview_dir = Path(tempfile.gettempdir()) / f"forskscope-webview-{proc.pid}"
            time.sleep(3)
            during_exists = webview_dir.is_dir()
            if during_exists:
                during_names = sorted(p.name for p in webview_dir.iterdir())
            quit_ok = _p14_quit_app(win, proc)
            quit_time = datetime.now(timezone.utc).timestamp()
            log_covered = _p14_security_log_covers(since)
            marker_name, barrier_err = _p14_security_log_barrier(localappdata)
            if barrier_err is not None:
                return f"--data-dir (non-writable): {barrier_err}"
            # Round 4 (handoff 153, F270): built after the barrier, not
            # before - see `_p14_state_normal`'s own docstring for why.
            process_tree = _p14_process_tree(proc.pid, since)
            # Round 6 (handoff 153, F270, review 355): see
            # `_p14_state_normal`'s own comment for why.
            process_tree, webview_err = _p14_extend_tree_with_webview("--data-dir (non-writable)", process_tree, since)
            if webview_err is not None:
                return webview_err
            attributed, foreign = _p14_fs_audit_check(roots, since, process_tree)
            foreign = [f for f in foreign if not f[1].lower().endswith(marker_name.lower())]
            tokenbroker_err, attributed = _p14_tokenbroker_check("--data-dir (non-writable)", attributed, localappdata, since, launch_time, quit_time)
    finally:
        subprocess.run(["icacls", str(data_dir), "/reset"], capture_output=True, text=True)
        if not quit_ok and proc is not None:
            terminate(proc)
    if tokenbroker_err is not None:
        return tokenbroker_err
    if not quit_ok:
        return "--data-dir (non-writable): closing the window did not make the process exit within the timeout - not falling back to terminate() silently"
    if not log_covered:
        return "--data-dir (non-writable): the Security log's oldest record is newer than this state's own start - instrument failure (the log may have wrapped), not a product finding"
    if not during_exists or not during_names:
        return f"--data-dir (non-writable): {webview_dir} did not exist, or held nothing, while the app was running"
    print(f"--data-dir (non-writable): {webview_dir} existed while running, top-level: {during_names!r}")
    if foreign:
        print(f"--data-dir (non-writable): {len(foreign)} write(s) under %APPDATA%/%LOCALAPPDATA% not attributed to this process tree, ignored: {foreign[:10]!r}")
    # Round 10 (review 318 §2): the EdgeWebView2-default-folder write
    # round 9 found under %LOCALAPPDATA% here - attributed, it's a
    # real promise break (installation.md's "does not fall back to
    # writing your home folder"); unattributed, it's some other
    # process's own WebView2 runtime, not this one's.
    if attributed:
        _p14_report_attributed_write_diagnostics(since, process_tree, roots, proc.pid)
        return f"--data-dir (non-writable): %APPDATA%/%LOCALAPPDATA% changed (attributed to this process tree): {attributed!r}"
    removed, elapsed = _p14_poll_temp_folder_removed(webview_dir)
    if not removed:
        leftover = sorted(p.name for p in webview_dir.iterdir())
        try:
            stderr_tail = stderr_path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            stderr_tail = ""
        watcher_pids = _p14_watcher_still_running(proc.pid)
        return (
            f"--data-dir (non-writable): {webview_dir} still exists after {elapsed:.1f}s polling "
            f"since a clean quit, left: {leftover!r}; stderr: {stderr_tail!r}; forskscope.exe "
            f"pid(s) whose parent was this app, still running: {watcher_pids!r}"
        )
    print(f"--data-dir (non-writable): {webview_dir} removed {elapsed:.1f}s after a clean quit")
    return None


def _p14_state_private_ignores_existing_settings(binary, scratch, break_mode, roots, appdata, localappdata):
    """`--private` with a seeded settings file (`language: ja`).
    `--break` (an input): `--private` is omitted, so the seeded file
    *is* read and the english_found check below fails for that real
    reason - the English label is never found.

    Round 41 (handoff 153, F270): `_p14_tokenbroker_check` runs inside
    the `try` block, right after `process_tree` is available, and its
    own result is checked first after the `try`/`finally`, before any
    other check below (see `_p14_state_forskscope_data_folder`'s own
    docstring).

    Round 3 (handoff 153, F270): one barrier-gated `_p14_fs_audit_check`
    call now feeds both the TokenBroker filter and the broad
    attribution check below it - see
    `_p14_state_forskscope_data_folder`'s own docstring for why.

    Round 12 (handoff 153, F270, RFC-091 amendment 2026-12-20): see
    `_p14_state_forskscope_data_folder`'s own docstring - the
    disclosed TokenBroker write no longer fails this state either.

    Round 28 (handoff 146, F269) / handoff 152 Part B: the same
    lifecycle check as `--data-dir (non-writable)` -
    `forskscope-private-<pid>` must exist and hold at least one file
    while the app runs, and be gone within 35 s of a real window close
    (not `terminate()`, so exit-time cleanup actually runs) - the
    watcher's own removal happens in a second process started only
    after this one has already exited, so it is polled for, not
    checked once immediately. `--break` omits `--private` entirely, so
    the folder is never created at all - the during-run check fails
    there first, before the english_found check ever runs, the same
    way `--data-dir (non-writable)`'s own `--break` fails at its own
    during-run check first."""
    settings_path = _p14_settings_path(appdata)
    clear_config_dir(resolve_config_dir())
    settings_path.parent.mkdir(parents=True, exist_ok=True)
    settings_v2 = json.loads(SETTINGS_V2_FIXTURE.read_text())
    settings_v2["payload"]["language"] = "ja"
    settings_path.write_text(json.dumps(settings_v2))
    since = datetime.now(timezone.utc)
    args = [] if break_mode else ["--private"]
    proc = None
    quit_ok = False
    private_dir = None
    during_exists = False
    during_names = []
    english_found = False
    japanese_found = False
    stderr_path = scratch / "private-stderr.log"
    try:
        with open(stderr_path, "w", encoding="utf-8") as stderr_file:
            proc = subprocess.Popen(
                [str(binary), *args],
                cwd=str(scratch), env=dict(os.environ),
                stderr=stderr_file,
            )
            launch_time = datetime.now(timezone.utc).timestamp()
            try:
                app, win = connect(proc.pid, timeout_s=LAUNCH_TIMEOUT_S)
            except RuntimeError as exc:
                return f"--private: {exc}"
            private_dir = Path(tempfile.gettempdir()) / f"forskscope-private-{proc.pid}"
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                if find_by_text_containing(win, "Settings") is not None:
                    english_found = True
                    break
                if find_by_text_containing(win, "設定") is not None:
                    japanese_found = True
                    break
                time.sleep(POLL_INTERVAL_S)
            during_exists = private_dir.is_dir()
            if during_exists:
                during_names = sorted(p.name for p in private_dir.iterdir())
            quit_ok = _p14_quit_app(win, proc)
            quit_time = datetime.now(timezone.utc).timestamp()
            log_covered = _p14_security_log_covers(since)
            marker_name, barrier_err = _p14_security_log_barrier(localappdata)
            if barrier_err is not None:
                return f"--private: {barrier_err}"
            # Round 4 (handoff 153, F270): built after the barrier, not
            # before - see `_p14_state_normal`'s own docstring for why.
            process_tree = _p14_process_tree(proc.pid, since)
            # Round 6 (handoff 153, F270, review 355): see
            # `_p14_state_normal`'s own comment for why.
            process_tree, webview_err = _p14_extend_tree_with_webview("--private", process_tree, since)
            if webview_err is not None:
                return webview_err
            attributed, foreign = _p14_fs_audit_check(roots, since, process_tree)
            foreign = [f for f in foreign if not f[1].lower().endswith(marker_name.lower())]
            tokenbroker_err, attributed = _p14_tokenbroker_check("--private", attributed, localappdata, since, launch_time, quit_time)
    finally:
        if not quit_ok and proc is not None:
            terminate(proc)
    if tokenbroker_err is not None:
        return tokenbroker_err
    if not quit_ok:
        return "--private: closing the window did not make the process exit within the timeout - not falling back to terminate() silently"
    if not log_covered:
        return "--private: the Security log's oldest record is newer than this state's own start - instrument failure (the log may have wrapped), not a product finding"
    if foreign:
        print(f"--private: {len(foreign)} write(s) under %APPDATA%/%LOCALAPPDATA% not attributed to this process tree, ignored: {foreign[:10]!r}")

    if not during_exists or not during_names:
        return f"--private: {private_dir} did not exist, or held nothing, while the app was running"
    print(f"--private: {private_dir} existed while running, top-level: {during_names!r}")
    if attributed:
        _p14_report_attributed_write_diagnostics(since, process_tree, roots, proc.pid)
        return f"--private: %APPDATA%/%LOCALAPPDATA% changed (attributed to this process tree): {attributed!r}"
    if not english_found:
        return f"--private: expected the English 'Settings' label (seeded file ignored); japanese_found={japanese_found}"
    removed, elapsed = _p14_poll_temp_folder_removed(private_dir)
    if not removed:
        leftover = sorted(p.name for p in private_dir.iterdir())
        try:
            stderr_tail = stderr_path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            stderr_tail = ""
        watcher_pids = _p14_watcher_still_running(proc.pid)
        return (
            f"--private: {private_dir} still exists after {elapsed:.1f}s polling since a clean "
            f"quit, left: {leftover!r}; stderr: {stderr_tail!r}; forskscope.exe pid(s) whose "
            f"parent was this app, still running: {watcher_pids!r}"
        )
    print(f"--private: {private_dir} removed {elapsed:.1f}s after a clean quit")
    return None


def p14(binary, break_mode=False):
    """RFC-078's P14, rebuilt per review 311/312/handoff 146 B3 rounds
    3-5's approved method.

    - **Normal**, plus the network idle check and its positive control
      (*Check for updates* must produce exactly one logged connection).
    - **A `forskscope-data` folder beside the program** keeps data
      there instead of `%APPDATA%`/`%LOCALAPPDATA%`.
    - **`--data-dir` to a not-yet-existing folder:** it gets created;
      `%APPDATA%`/`%LOCALAPPDATA%` get nothing.
    - **`--data-dir` to a non-writable folder:** still starts;
      `%APPDATA%`/`%LOCALAPPDATA%` get nothing; WebView2's own
      `forskscope-webview-<pid>` temporary folder (F266, round 25) is
      used while running and gone within 35 s of a clean quit (handoff
      152 Part B: the watcher removes it from a second process, so
      removal is polled for rather than checked once immediately).
    - **`--private`:** nothing changes under `%APPDATA%`/
      `%LOCALAPPDATA%`; a settings file seeded there beforehand is
      never read (the English "Settings" label is found, not a
      seeded-in marker); round 28 (handoff 146, F269)/handoff 152 Part
      B add the same lifecycle check `--data-dir (non-writable)`
      already has for its own temporary folder: `forskscope-private-
      <pid>` must exist and hold something while the app runs, and be
      gone within 35 s of a clean quit.

    Review 313/round 5: each state's own `check` never reads
    `break_mode` - only the setup that builds its inputs does - and
    `p14()` runs every state regardless of an earlier failure, printing
    each one's own OK/FAIL line, so a `--break` run is evidence from
    all five states, not just the first.

    Round 28 (handoff 146/151): the F268 measurement arms (rounds
    25-27, `F268_ARM`/`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`) are
    gone - the variable never reached the browser process, so they
    measured nothing. The **normal** state still prints every
    `msedgewebview2.exe` process's own command line
    (`_p14_f268_commandline_check`), now as a plain diagnostic with no
    pass/fail, quoted by handoff 151's own acceptance instead.

    Round 30 (handoff 146, F268): the **normal** state also captures
    DNS packets during the same idle window, with Windows' own
    `pktmon` (`_p14_pktmon_dns_capture_start`/`_stop_and_parse`),
    printing every query's own time, source port, name and type
    (`_p14_report_dns_queries`) - a diagnostic only, like the
    command-line check, never affecting pass/fail. A query whose
    source port matches an attributed 5156/5157 event is marked as the
    web view's own. A positive control (a `Resolve-DnsName` lookup of a
    name that need not resolve) inside the same window confirms the
    capture itself works; if that name never appears in the parsed
    output, this run measured nothing, and says so. If `pktmon` itself
    isn't available or fails to start, the state continues exactly as
    it did before this round.

    Round 41 (handoff 153, F270): every state, `normal` included, now
    also runs `_p14_tokenbroker_check` first, before its own other
    checks - a direct child of the app's own process, with no
    `--type=` of its own, was found writing Windows' own account-token
    cache (`%LOCALAPPDATA%\\Microsoft\\TokenBroker\\Cache\\*.tbres`).
    `normal`'s own DNS capture also marks Microsoft
    account/sign-in-related lookups as `identity` and prints each
    query's own time relative to launch, not the capture's own clock.

    Round 10 (handoff 153, F270, review 359): `forskscope-data folder`
    and `--data-dir (not-yet-existing)` now close through the real
    window, like every other state - they used to be the only two that
    ended with `terminate()`, and every TokenBroker write ever found
    came moments after one. A sixth, `F270 kill probe`, ran last: the
    only state still ended with `terminate()`, as the in-run positive
    control for that hypothesis - never pass/fail, never affected this
    function's own exit status.

    Round 11 (review 361): the kill probe wrote nothing in three runs
    while `forskscope-data folder`, now closing cleanly, wrote in all
    three - the kill hypothesis is false. The write lands inside
    Microsoft's own runtime, not a mechanism ForskScope can switch
    off.

    Round 12 (handoff 153, F270, RFC-091 amendment 2026-12-20): the
    owner chose to disclose this rather than keep hunting for a
    switch. `_p14_tokenbroker_check` now excuses exactly the disclosed
    shape - `TokenBroker\\Cache\\*.tbres`, written by
    `msedgewebview2.exe` - printing it as a labeled, non-failing count
    instead of failing the state; anything else under `TokenBroker\\`,
    or that same file written by another image, still fails. The kill
    probe is removed - its question (round 11) is answered.
    """
    appdata = os.environ.get("APPDATA")
    localappdata = os.environ.get("LOCALAPPDATA")
    if not appdata or not localappdata:
        print("FAIL: APPDATA/LOCALAPPDATA are not set in this environment", file=sys.stderr)
        return 1
    roots = [Path(appdata), Path(localappdata)]

    try:
        _p14_network_audit_enable()
    except subprocess.CalledProcessError as exc:
        print(f"FAIL: could not enable the Filtering Platform Connection audit: {exc}", file=sys.stderr)
        return 1
    try:
        _p14_fs_audit_enable(roots)
    except subprocess.CalledProcessError as exc:
        print(
            f"FAIL: could not enable the File System/Process Creation audit: {exc}\n"
            f"stdout={exc.stdout!r}\nstderr={exc.stderr!r}",
            file=sys.stderr,
        )
        return 1

    states = [
        ("normal", lambda b, s: _p14_state_normal(b, s, break_mode, roots, localappdata)),
        ("forskscope-data folder", lambda b, s: _p14_state_forskscope_data_folder(b, s, break_mode, roots, localappdata)),
        ("--data-dir (not-yet-existing)", lambda b, s: _p14_state_data_dir_not_yet_existing(b, s, break_mode, roots, localappdata)),
        ("--data-dir (non-writable)", lambda b, s: _p14_state_data_dir_not_writable(b, s, break_mode, roots, localappdata)),
        (
            "--private (seeded settings ignored)",
            lambda b, s: _p14_state_private_ignores_existing_settings(b, s, break_mode, roots, appdata, localappdata),
        ),
    ]
    failed = False
    # Round 10 (review 318 §2): the default temp location is under
    # %LOCALAPPDATA%\Temp - inside the very root this case watches, so
    # this harness's own scratch writes could appear as a false
    # "home received writes" finding. RUNNER_TEMP (GitHub-hosted
    # runners only) is a separate location outside %LOCALAPPDATA%
    # entirely; falls back to the default elsewhere.
    runner_temp = os.environ.get("RUNNER_TEMP")
    with tempfile.TemporaryDirectory(dir=runner_temp) as scratch:
        scratch = Path(scratch)
        for label, fn in states:
            err = fn(binary, scratch)
            if err is not None:
                print(f"FAIL ({label}): {err}", file=sys.stderr)
                failed = True
            else:
                print(f"OK ({label})")

    if failed:
        return 1
    print(
        "OK: normal mode writes something and no non-loopback connection attempt was "
        "logged except the documented update check; a forskscope-data folder and both "
        "--data-dir states (not-yet-existing and non-writable) keep data out of "
        "%APPDATA%/%LOCALAPPDATA%; --private leaves them unchanged and never reads an "
        "existing settings file."
    )
    return 0


# ── P14M — the MSIX build's own watcher survival (handoff 146 B5, F269) ──────
#
# Handoff 152's round 2 left this honestly unsettled: "the packaged build's
# watcher survival must be measured, not assumed, when B4 runs the MSIX
# build." Handoff 146's B4, as written, covers only Flatpak, so nothing ever
# measured it - B5 (review 364) is that missing unit. The question: in the
# MSIX build, after a clean quit, does the `--internal-remove-temp-folders`
# watcher (handoff 152 Part A) survive and remove the folder? A packaged
# app runs in its own job and its own file-system view, and either could
# kill the watcher or hide the folder.
#
# A throwaway, evidence-only package is built and signed here - never
# `store-build.ps1`/`store-validate.ps1` themselves, so their own gates
# (F103's tag check, Partner Center's real identity check) stay exactly as
# they are, and this package is never uploaded or kept as an artifact. The
# sign/install steps mirror `store-validate.ps1`'s own check 4 (same cert
# subject, same `AllowAllTrustedApps` unlock, same `Add-AppxPackage`),
# factored out here rather than changing that script's behaviour.
#
# Launched through `IApplicationActivationManager::ActivateApplication`
# (AUMID `<PackageFamilyName>!App`, matching this manifest's own
# `Application Id="App"`) because that is the one path that can pass CLI
# arguments to a packaged full-trust app - the path a shortcut with
# arguments takes. Plain `explorer shell:appsFolder\...` cannot pass any.
# No built-in PowerShell cmdlet wraps this COM interface, so a short
# `Add-Type` C#/COM-interop snippet declares just the one method this
# needs, `ActivateApplication` - first in the interface's own vtable, so
# the later two methods (`ActivateForFile`/`ActivateForProtocol`) can be
# left undeclared without breaking the call. A standard, widely-used
# pattern for this exact interface, not invented for this case.
#
# None of this - packaging, signing, installing, COM activation - has run
# on a real Windows host from here. Every script is written to be exactly
# as explicit and inspectable as `store-build.ps1`/`store-validate.ps1`
# themselves, but it is unconfirmed until the real dispatch this case's
# own reply asks for.

_P14M_BUILD_PS1 = r"""
param(
    [Parameter(Mandatory = $true)][string]$BinaryPath,
    [Parameter(Mandatory = $true)][string]$RepoRoot,
    [Parameter(Mandatory = $true)][string]$StageDir,
    [Parameter(Mandatory = $true)][string]$OutMsixPath
)
$ErrorActionPreference = "Stop"

if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Path $StageDir | Out-Null

# Staged exactly as store-build.ps1 stages it - never calling that script,
# so its own tag gate (F103) stays untouched and this package is never
# uploaded or kept as an artifact. The manifest's own Version is used
# unmodified: this case tests an arbitrary commit, not a released tag, so
# there is nothing to compare it against.
Copy-Item $BinaryPath (Join-Path $StageDir "forskscope.exe")
Copy-Item (Join-Path $RepoRoot "packaging/windows/AppxManifest.xml") (Join-Path $StageDir "AppxManifest.xml")
Copy-Item (Join-Path $RepoRoot "packaging/windows/Assets") (Join-Path $StageDir "Assets") -Recurse
Copy-Item (Join-Path $RepoRoot "LICENSE") (Join-Path $StageDir "LICENSE")
Copy-Item (Join-Path $RepoRoot "NOTICE") (Join-Path $StageDir "NOTICE")
Copy-Item (Join-Path $RepoRoot "THIRD-PARTY-LICENSES.txt") (Join-Path $StageDir "THIRD-PARTY-LICENSES.txt")

$MakeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction Stop |
    Sort-Object FullName -Descending | Select-Object -First 1
if (-not $MakeAppx) {
    Write-Output "---ERROR---"
    Write-Output "makeappx.exe not found under the Windows Kits SDK path"
    exit 1
}
& $MakeAppx.FullName pack /d $StageDir /p $OutMsixPath /overwrite
if ($LASTEXITCODE -ne 0) {
    Write-Output "---ERROR---"
    Write-Output "makeappx pack failed"
    exit 1
}
Write-Output "---MSIX---"
Write-Output $OutMsixPath
"""

_P14M_INSTALL_PS1 = r"""
param(
    [Parameter(Mandatory = $true)][string]$MsixPath
)
$ErrorActionPreference = "Stop"

$MakeAppx = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe" -ErrorAction Stop |
    Sort-Object FullName -Descending | Select-Object -First 1
$UnpackDir = Join-Path ([System.IO.Path]::GetTempPath()) "forskscope-p14m-unpack"
if (Test-Path $UnpackDir) { Remove-Item -Recurse -Force $UnpackDir }
& $MakeAppx.FullName unpack /p $MsixPath /d $UnpackDir /overwrite
if ($LASTEXITCODE -ne 0) { throw "makeappx unpack failed" }

$Manifest = New-Object System.Xml.XmlDocument
$Manifest.Load((Join-Path $UnpackDir "AppxManifest.xml"))
$IdentityName = $Manifest.Package.Identity.Name
$Publisher = $Manifest.Package.Identity.Publisher

# From the certificate's own creation onward, anything that throws must
# undo what it already set before this script exits - review 367 round 2:
# a throw here used to leave the certificate imported and
# AllowAllTrustedApps changed with nothing to undo it, since Python's own
# _p14m_teardown never runs when _p14m_install_package itself raises (the
# install dict it returns never existed). store-validate.ps1 opens its
# own try right after the unlock - this mirrors that shape instead of
# changing that script.
try {
    # Same shape as store-validate.ps1's own check 4: a separate,
    # validation-only self-signed certificate: the throwaway package
    # built above is signed with it here, never the real release signing
    # identity.
    $Cert = New-SelfSignedCertificate -Type Custom -Subject $Publisher `
        -KeyUsage DigitalSignature -FriendlyName "ForskScope p14m validation-only cert (not for submission)" `
        -CertStoreLocation "Cert:\CurrentUser\My" `
        -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")

    $PfxPath = Join-Path ([System.IO.Path]::GetTempPath()) "forskscope-p14m.pfx"
    $PfxPasswordPlain = [guid]::NewGuid().ToString()
    $PfxPassword = ConvertTo-SecureString -String $PfxPasswordPlain -Force -AsPlainText
    Export-PfxCertificate -Cert $Cert -FilePath $PfxPath -Password $PfxPassword | Out-Null

    $SignTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction Stop |
        Sort-Object FullName -Descending | Select-Object -First 1
    & $SignTool.FullName sign /fd SHA256 /f $PfxPath /p $PfxPasswordPlain $MsixPath
    if ($LASTEXITCODE -ne 0) { throw "signtool sign failed" }

    $CertBytes = $Cert.Export("Cert")
    $DerPath = Join-Path ([System.IO.Path]::GetTempPath()) "forskscope-p14m.cer"
    [System.IO.File]::WriteAllBytes($DerPath, $CertBytes)
    Import-Certificate -FilePath $DerPath -CertStoreLocation "Cert:\LocalMachine\TrustedPeople" | Out-Null

    $UnlockKey = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock"
    $HadAllowAllTrustedApps = $false
    $PreviousAllowAllTrustedApps = $null
    if (Test-Path $UnlockKey) {
        $ExistingProp = Get-ItemProperty -Path $UnlockKey -Name "AllowAllTrustedApps" -ErrorAction SilentlyContinue
        if ($null -ne $ExistingProp) {
            $HadAllowAllTrustedApps = $true
            $PreviousAllowAllTrustedApps = $ExistingProp.AllowAllTrustedApps
        }
    }
    if (-not (Test-Path $UnlockKey)) { New-Item -Path $UnlockKey -Force | Out-Null }
    Set-ItemProperty -Path $UnlockKey -Name "AllowAllTrustedApps" -Value 1 -Type DWord

    Add-AppxPackage -Path $MsixPath -ErrorAction Stop

    $Pkg = Get-AppxPackage -Name $IdentityName
    if (-not $Pkg) { throw "Add-AppxPackage succeeded but Get-AppxPackage found nothing" }

    Remove-Item $PfxPath, $DerPath -ErrorAction SilentlyContinue

    Write-Output "---INSTALLED---"
    Write-Output "IdentityName=$IdentityName"
    Write-Output "PackageFamilyName=$($Pkg.PackageFamilyName)"
    Write-Output "InstallLocation=$($Pkg.InstallLocation)"
    Write-Output "CertThumbprint=$($Cert.Thumbprint)"
    Write-Output "HadAllowAllTrustedApps=$HadAllowAllTrustedApps"
    Write-Output "PreviousAllowAllTrustedApps=$PreviousAllowAllTrustedApps"
} catch {
    # Undo exactly what _P14M_TEARDOWN_PS1 would, then rethrow - this
    # script's own exit code/stderr still reports the real failure,
    # Python still raises, but the machine is left as this script found
    # it either way. $ErrorActionPreference is relaxed here only so one
    # cleanup step failing (e.g. nothing to remove) can't itself throw
    # and mask the others or the rethrow below.
    $ErrorActionPreference = "Continue"
    if ($IdentityName) {
        Get-AppxPackage -Name $IdentityName -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue
    }
    if ($Cert) {
        Remove-Item "Cert:\LocalMachine\TrustedPeople\$($Cert.Thumbprint)" -ErrorAction SilentlyContinue
        Remove-Item "Cert:\CurrentUser\My\$($Cert.Thumbprint)" -ErrorAction SilentlyContinue
    }
    if ($PfxPath) { Remove-Item $PfxPath -ErrorAction SilentlyContinue }
    if ($DerPath) { Remove-Item $DerPath -ErrorAction SilentlyContinue }
    if ($HadAllowAllTrustedApps) {
        Set-ItemProperty -Path $UnlockKey -Name "AllowAllTrustedApps" -Value $PreviousAllowAllTrustedApps -Type DWord -ErrorAction SilentlyContinue
    } elseif ($UnlockKey -and (Test-Path $UnlockKey)) {
        Remove-ItemProperty -Path $UnlockKey -Name "AllowAllTrustedApps" -ErrorAction SilentlyContinue
    }
    Write-Output "---ERROR---"
    Write-Output "install failed, undone: $_"
    throw
}
"""

_P14M_ACTIVATE_PS1 = r"""
param(
    [Parameter(Mandatory = $true)][string]$PackageFamilyName
)
$ErrorActionPreference = "Stop"

# No built-in cmdlet activates a packaged app with CLI arguments - this is
# the standard, widely-used Add-Type/COM-interop shape for
# IApplicationActivationManager (shobjidl.h), declaring only the one
# method this needs. ActivateApplication is first in the real interface's
# own vtable, so the two methods after it (ActivateForFile,
# ActivateForProtocol) can be left undeclared without breaking the call.
#
# Round 4 (review 369, after real CI found both of round 3's fixes
# unsound): the cast happens in C#, not PowerShell -
# ApplicationActivationManagerClass stays empty, with no base list (a
# [ComImport] class that lists the interface would have to declare every
# member `extern`, or CS0535; even compiling, PowerShell would look
# ActivateApplication up on the class, where it isn't). A C# cast on a COM
# object is a QueryInterface, which the static P14mActivator helper does
# once, inside Add-Type's own compiled code, never in PowerShell's type
# system at all.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

[ComImport, Guid("2E941141-7F97-4756-BA1D-9DECDE894A3D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IApplicationActivationManager
{
    void ActivateApplication([In] string appUserModelId, [In] string arguments, [In] uint options, [Out] out uint processId);
}

[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")]
public class ApplicationActivationManagerClass
{
}

public static class P14mActivator
{
    public static uint Activate(string aumid, string args)
    {
        var m = (IApplicationActivationManager)new ApplicationActivationManagerClass();
        uint pid;
        m.ActivateApplication(aumid, args, 0, out pid);
        return pid;
    }
}
'@

# Round 4: the arguments never go through a script parameter at all - a
# value starting with "-" (--data-dir "<path>") reached pwsh's own -File
# parameter binder as a second, unrecognized parameter name regardless of
# how it was passed on the command line, and the embedded quotes from
# Python's own command-line quoting made it worse. Reading it from the
# child's environment means no binder ever sees it.
$Arguments = $env:P14M_ACTIVATE_ARGS
if ($null -eq $Arguments) { $Arguments = "" }

$Aumid = "$PackageFamilyName!App"
[uint32]$ProcessId = [P14mActivator]::Activate($Aumid, $Arguments)

Write-Output "---ACTIVATED---"
Write-Output "ProcessId=$ProcessId"
Write-Output "Aumid=$Aumid"
Write-Output "Arguments=$Arguments"
"""

_P14M_TEARDOWN_PS1 = r"""
param(
    [Parameter(Mandatory = $true)][string]$IdentityName,
    [string]$CertThumbprint,
    [string]$HadAllowAllTrustedApps,
    [string]$PreviousAllowAllTrustedApps
)
$ErrorActionPreference = "Continue"

Get-AppxPackage -Name $IdentityName -ErrorAction SilentlyContinue | Remove-AppxPackage -ErrorAction SilentlyContinue

if ($CertThumbprint) {
    Remove-Item "Cert:\LocalMachine\TrustedPeople\$CertThumbprint" -ErrorAction SilentlyContinue
    Remove-Item "Cert:\CurrentUser\My\$CertThumbprint" -ErrorAction SilentlyContinue
}

$UnlockKey = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock"
if ($HadAllowAllTrustedApps -eq "True") {
    Set-ItemProperty -Path $UnlockKey -Name "AllowAllTrustedApps" -Value ([int]$PreviousAllowAllTrustedApps) -Type DWord -ErrorAction SilentlyContinue
} else {
    Remove-ItemProperty -Path $UnlockKey -Name "AllowAllTrustedApps" -ErrorAction SilentlyContinue
}

Write-Output "---TORNDOWN---"
"""


def _p14m_build_package(binary, scratch):
    """Builds a throwaway, evidence-only MSIX from `binary` (the exact
    commit-under-test build this case was given), staged exactly as
    `store-build.ps1` stages it - see this section's own header comment
    for why that script is never called. Raises `RuntimeError` (with the
    script's own stdout/stderr) on any failure; returns the built
    package's path otherwise."""
    stage_dir = scratch / "p14m-stage"
    msix_path = scratch / "p14m.msix"
    script_path = scratch / "p14m-build.ps1"
    script_path.write_text(_P14M_BUILD_PS1, encoding="utf-8")
    r = subprocess.run(
        [
            "pwsh", "-NoProfile", "-File", str(script_path),
            "-BinaryPath", str(binary),
            "-RepoRoot", str(REPO_ROOT),
            "-StageDir", str(stage_dir),
            "-OutMsixPath", str(msix_path),
        ],
        capture_output=True, text=True, timeout=120,
    )
    if r.returncode != 0 or "---MSIX---" not in r.stdout:
        raise RuntimeError(f"stdout={r.stdout!r} stderr={r.stderr!r}")
    return str(msix_path)


def _p14m_install_package(msix_path, scratch):
    """Signs a throwaway copy with a validation-only self-signed
    certificate and installs it - exactly `store-validate.ps1` check 4's
    own setup half (same cert subject/key usage, same
    `AllowAllTrustedApps` unlock, same `Add-AppxPackage`), factored out
    here rather than changing that script's own behaviour. Raises
    `RuntimeError` on any failure; returns a dict naming everything
    `_p14m_teardown` needs to undo.

    Round 2 (review 367): a failure partway through used to leave the
    certificate imported and `AllowAllTrustedApps` changed with nothing
    to undo it, since this function raising means `p14m()` never gets an
    `install` dict to hand `_p14m_teardown`. Chose the script's own
    `try`/`catch` (handoff 146 B5 round 2's first option, not the
    print-every-field-as-known alternative): `_P14M_INSTALL_PS1` now
    undoes the certificate, the package, the PFX/CER files and the
    registry value itself, in its own `catch`, before rethrowing - this
    function's own `RuntimeError` on a non-zero exit is then always safe,
    with nothing left for `_p14m_teardown` to find."""
    script_path = scratch / "p14m-install.ps1"
    script_path.write_text(_P14M_INSTALL_PS1, encoding="utf-8")
    r = subprocess.run(
        ["pwsh", "-NoProfile", "-File", str(script_path), "-MsixPath", str(msix_path)],
        capture_output=True, text=True, timeout=120,
    )
    if r.returncode != 0 or "---INSTALLED---" not in r.stdout:
        raise RuntimeError(f"stdout={r.stdout!r} stderr={r.stderr!r}")
    fields = {}
    for m in re.finditer(r"^(\w+)=(.*)$", r.stdout, re.MULTILINE):
        fields[m.group(1)] = m.group(2)
    print(f"p14m: installed {fields.get('IdentityName')!r} at {fields.get('InstallLocation')!r}, PackageFamilyName={fields.get('PackageFamilyName')!r}")
    return {
        "identity_name": fields.get("IdentityName"),
        "package_family_name": fields.get("PackageFamilyName"),
        "cert_thumbprint": fields.get("CertThumbprint"),
        "had_allow_all_trusted_apps": fields.get("HadAllowAllTrustedApps"),
        "previous_allow_all_trusted_apps": fields.get("PreviousAllowAllTrustedApps"),
    }


def _p14m_teardown(install, scratch):
    """Best-effort: `Remove-AppxPackage`, the validation-only
    certificate, and `AllowAllTrustedApps` restored to whatever this run
    found - never raises, the same spirit as `store-validate.ps1`'s own
    `finally` teardown, mirrored here rather than changing that script."""
    if not install.get("identity_name"):
        return
    script_path = scratch / "p14m-teardown.ps1"
    script_path.write_text(_P14M_TEARDOWN_PS1, encoding="utf-8")
    try:
        subprocess.run(
            [
                "pwsh", "-NoProfile", "-File", str(script_path),
                "-IdentityName", install["identity_name"],
                "-CertThumbprint", install.get("cert_thumbprint") or "",
                "-HadAllowAllTrustedApps", install.get("had_allow_all_trusted_apps") or "False",
                "-PreviousAllowAllTrustedApps", install.get("previous_allow_all_trusted_apps") or "0",
            ],
            capture_output=True, text=True, timeout=60,
        )
    except subprocess.SubprocessError:
        pass


def _p14m_activate(package_family_name, args, scratch):
    """Launches the installed package with CLI arguments through
    `IApplicationActivationManager::ActivateApplication` - see this
    section's own header comment for why. Returns `(pid, error)`.

    Round 4 (review 369, after real CI): `args`, for the `--data-dir`
    state, is itself `--data-dir "<path>"` - a value starting with `-`,
    with embedded quotes once Python's own command-line quoting touches
    it. Passed as a script parameter at all (any form - a separate argv
    element, or `-Arguments:value`), it still goes through pwsh's own
    `-File` parameter binder, which read the leading `--data-dir` as a
    second, unrecognized parameter name on real CI: "Missing an argument
    for parameter 'Arguments'". `P14M_ACTIVATE_ARGS` in the child's own
    environment never reaches any parameter binder at all - the script
    reads it directly and echoes it back (`Arguments=`), so the run's own
    output shows exactly what the app received."""
    script_path = scratch / "p14m-activate.ps1"
    script_path.write_text(_P14M_ACTIVATE_PS1, encoding="utf-8")
    env = dict(os.environ)
    env["P14M_ACTIVATE_ARGS"] = args
    r = subprocess.run(
        ["pwsh", "-NoProfile", "-File", str(script_path), "-PackageFamilyName", package_family_name],
        capture_output=True, text=True, timeout=30, env=env,
    )
    if r.returncode != 0:
        return None, f"activation failed: stdout={r.stdout!r} stderr={r.stderr!r}"
    print(f"p14m: activate stdout: {r.stdout!r}")
    m = re.search(r"ProcessId=(\d+)", r.stdout)
    if not m:
        return None, f"activation produced no ProcessId: stdout={r.stdout!r} stderr={r.stderr!r}"
    return int(m.group(1)), None


def _p14m_quit_app(win, pid, timeout_s=LAUNCH_TIMEOUT_S):
    """Same close-then-poll-liveness shape as `_p14_quit_app`, adapted
    for a COM-activated process this harness never held a
    `subprocess.Popen` handle for - only the `pid`
    `IApplicationActivationManager` returned."""
    import psutil  # noqa: PLC0415

    try:
        win.close()
    except Exception:  # noqa: BLE001 - report via the liveness check below, not here
        pass
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if not psutil.pid_exists(pid):
            return True
        time.sleep(POLL_INTERVAL_S)
    return False


def _p14m_terminate_pid(pid):
    """Error-path cleanup for a COM-activated process, where this harness
    has no `subprocess.Popen` handle to call `terminate()` on - best-
    effort, like `terminate()`'s own `.kill()` fallback."""
    import psutil  # noqa: PLC0415

    try:
        p = psutil.Process(pid)
        p.terminate()
        try:
            p.wait(timeout=5)
        except psutil.TimeoutExpired:
            p.kill()
    except psutil.Error:
        pass


def _p14m_candidate_temp_parents(localappdata, package_family_name):
    """The two places a packaged app's `forskscope-private-<pid>`/
    `forskscope-webview-<pid>` folder can land (handoff 146 B5 §4): plain
    `%TEMP%` (this harness's own, unpackaged view - the same path the app
    would use if the desktop-bridge redirection did not apply), and the
    package's own redirected location, which Windows' file-system
    virtualization maps `%TEMP%`/`%TMP%` to for a packaged process."""
    return [
        Path(tempfile.gettempdir()),
        Path(localappdata) / "Packages" / package_family_name / "LocalCache" / "Local" / "Temp",
    ]


def _p14m_find_folder(name, parents):
    """Returns every `parents/<name>` that actually exists as a
    directory - never assumes which one the packaged app really used."""
    return [p / name for p in parents if (p / name).is_dir()]


def _p14m_find_watcher(app_pid):
    """Handoff 146 B5 round 2 (review 367): finds `forskscope.exe`
    processes whose own command line is `--internal-remove-temp-folders
    <app_pid>` - not `ppid == app_pid` alone, which a reused pid or an
    unrelated `forskscope.exe` child could also satisfy without being the
    watcher at all. Falls back to the weaker ppid-only match, clearly
    labeled as such, only if `psutil` can't read a candidate's own
    command line (`AccessDenied`) - a packaged app's own child process
    may run under different privilege than this harness expects, not
    confirmed on real Windows yet. Returns a list of dicts: `pid`,
    `ppid`, `cmdline` (`None` under the ppid fallback), `matched_by`
    (`"cmdline"` or `"ppid (cmdline access denied)"`)."""
    import psutil  # noqa: PLC0415

    needle = str(app_pid)
    found = []
    for proc in psutil.process_iter(["pid", "ppid", "name"]):
        try:
            info = proc.info
            if not info["name"] or info["name"].lower() != "forskscope.exe":
                continue
            try:
                args = proc.cmdline()
            except psutil.AccessDenied:
                if info["ppid"] == app_pid:
                    found.append({"pid": info["pid"], "ppid": info["ppid"], "cmdline": None, "matched_by": "ppid (cmdline access denied)"})
                continue
            for i, a in enumerate(args):
                if a == "--internal-remove-temp-folders" and i + 1 < len(args) and args[i + 1] == needle:
                    found.append({"pid": info["pid"], "ppid": info["ppid"], "cmdline": args, "matched_by": "cmdline"})
                    break
        except psutil.Error:
            continue
    return found


def _p14m_poll_removal_and_watcher(folder_paths, app_pid, timeout_s=35, poll_s=1.0):
    """Handoff 146 B5 §4/round 2: after a clean quit, poll for up to 35 s
    (the watcher's own up-to-30 s retry budget, plus margin, matching
    `_p14_poll_temp_folder_removed`'s own timeout) for every path in
    `folder_paths` to disappear, and record every watcher
    `_p14m_find_watcher` finds during that poll - command-line matched,
    not parent-pid alone (review 367 round 2), the handoff's own "a
    process listing taken each second" alternative to 4688/4689, since
    nothing else here needs that audit subcategory enabled. Returns
    `(removed, elapsed_seconds, sightings)`, `sightings` keyed by pid
    with `ppid`/`matched_by`/`last_seen_s` (the last poll second it was
    still there - an approximation of its exit time to within `poll_s`,
    not a precise timestamp)."""
    start = time.monotonic()
    deadline = start + timeout_s
    sightings = {}
    while True:
        now = time.monotonic() - start
        for w in _p14m_find_watcher(app_pid):
            rec = sightings.setdefault(w["pid"], {"ppid": w["ppid"], "matched_by": w["matched_by"], "last_seen_s": now})
            rec["last_seen_s"] = now
        still_there = [p for p in folder_paths if p.exists()]
        if not still_there:
            return True, now, sightings
        if time.monotonic() >= deadline:
            return False, now, sightings
        time.sleep(poll_s)


def _p14m_describe_sightings(sightings, elapsed, poll_s=1.0):
    """Review 367 round 2's "whether it outlived the app": splits
    `sightings` (from `_p14m_poll_removal_and_watcher`) into watcher pids
    still seen up to the poll's own end (`elapsed`, within one `poll_s`)
    versus ones that stopped being seen earlier than that - the latter
    means the watcher itself exited before the folder was actually
    removed (or before the poll gave up), a finding worth printing in its
    own right either way."""
    outlived = [pid for pid, rec in sightings.items() if rec["last_seen_s"] >= elapsed - poll_s]
    exited_early = [pid for pid, rec in sightings.items() if rec["last_seen_s"] < elapsed - poll_s]
    return f"sighting(s): {sightings!r}; outlived the app: {outlived!r}; exited before the poll ended: {exited_early!r}"


def _p14m_state_private(binary, scratch, break_mode, install, localappdata):
    """`--private`, watching `forskscope-private-<pid>` - handoff 146 B5
    §4's first state. `--break` (an input, not the expected value): the
    flag is omitted from the activation arguments entirely, so the
    folder never gets created under that name and the unconditional
    "existed while running" check below fails for that real reason, and
    the positive control below it never runs (handoff B5 round 2: "no
    branch passes only under --break").

    Round 2 (review 367): before quitting, `_p14m_find_watcher` must find
    a `forskscope.exe --internal-remove-temp-folders <pid>` process while
    the app is still running - a distinct FAIL in the normal arm if it
    doesn't, since without it "folder left, no sightings" after the quit
    can't tell "the watcher never started" from "it was killed with the
    app"."""
    pfn = install["package_family_name"]
    args = "" if break_mode else "--private"
    proc_pid, err = _p14m_activate(pfn, args, scratch)
    if err is not None:
        return f"p14m --private: {err}"
    try:
        app, win = connect(proc_pid)
    except RuntimeError as exc:
        _p14m_terminate_pid(proc_pid)
        return f"p14m --private: {exc}"
    folder_name = f"forskscope-private-{proc_pid}"
    candidates = _p14m_candidate_temp_parents(localappdata, pfn)
    time.sleep(3)
    found = _p14m_find_folder(folder_name, candidates)
    during_names = {str(p): sorted(x.name for x in p.iterdir()) for p in found}
    watcher_before_quit = _p14m_find_watcher(proc_pid)
    quit_ok = _p14m_quit_app(win, proc_pid)
    if not quit_ok:
        _p14m_terminate_pid(proc_pid)
        return "p14m --private: closing the window did not make the process exit within the timeout - not falling back to terminate() silently"
    if not found or not any(during_names.values()):
        return f"p14m --private: {folder_name} did not exist, or held nothing, under either candidate ({[str(c) for c in candidates]!r}), while the app was running"
    print(f"p14m --private: {folder_name} existed while running, under: {during_names!r}")
    if not watcher_before_quit:
        return f"p14m --private: no watcher while running (no forskscope.exe --internal-remove-temp-folders {proc_pid} found before the quit)"
    print(f"p14m --private: watcher before quit: {watcher_before_quit!r}")
    removed, elapsed, sightings = _p14m_poll_removal_and_watcher(found, proc_pid)
    if not removed:
        still = [str(p) for p in found if p.exists()]
        return (
            f"p14m --private: {still!r} still exists after {elapsed:.1f}s polling since a clean quit; "
            f"forskscope.exe watcher {_p14m_describe_sightings(sightings, elapsed)}"
        )
    print(f"p14m --private: removed {elapsed:.1f}s after a clean quit; watcher {_p14m_describe_sightings(sightings, elapsed)}")
    return None


def _p14m_state_data_dir_not_writable(binary, scratch, break_mode, install, localappdata):
    """`--data-dir` to a non-writable folder, watching
    `forskscope-webview-<pid>` - handoff 146 B5 §4's second state, the
    same `icacls /deny` shape P14's own `_p14_state_data_dir_not_writable`
    uses. `--break` (an input): the folder is still created (it is an
    input, not the condition under test), but the flag is omitted from
    the activation arguments, so the app never points there, the
    unconditional "existed while running" check below fails for that real
    reason, and the positive control below it never runs (handoff B5
    round 2: "no branch passes only under --break").

    Round 2 (review 367): same pre-quit watcher positive control as
    `_p14m_state_private` - see its own docstring for why."""
    pfn = install["package_family_name"]
    data_dir = scratch / "p14m-datadir-ro"
    data_dir.mkdir()
    subprocess.run(["icacls", str(data_dir), "/deny", "Everyone:(W,WD)"], capture_output=True, text=True)
    try:
        args = "" if break_mode else f'--data-dir "{data_dir}"'
        proc_pid, err = _p14m_activate(pfn, args, scratch)
        if err is not None:
            return f"p14m --data-dir (non-writable): {err}"
        try:
            app, win = connect(proc_pid)
        except RuntimeError as exc:
            _p14m_terminate_pid(proc_pid)
            return f"p14m --data-dir (non-writable): {exc}"
        folder_name = f"forskscope-webview-{proc_pid}"
        candidates = _p14m_candidate_temp_parents(localappdata, pfn)
        time.sleep(3)
        found = _p14m_find_folder(folder_name, candidates)
        during_names = {str(p): sorted(x.name for x in p.iterdir()) for p in found}
        watcher_before_quit = _p14m_find_watcher(proc_pid)
        quit_ok = _p14m_quit_app(win, proc_pid)
        if not quit_ok:
            _p14m_terminate_pid(proc_pid)
            return "p14m --data-dir (non-writable): closing the window did not make the process exit within the timeout - not falling back to terminate() silently"
        if not found or not any(during_names.values()):
            return f"p14m --data-dir (non-writable): {folder_name} did not exist, or held nothing, under either candidate ({[str(c) for c in candidates]!r}), while the app was running"
        print(f"p14m --data-dir (non-writable): {folder_name} existed while running, under: {during_names!r}")
        if not watcher_before_quit:
            return f"p14m --data-dir (non-writable): no watcher while running (no forskscope.exe --internal-remove-temp-folders {proc_pid} found before the quit)"
        print(f"p14m --data-dir (non-writable): watcher before quit: {watcher_before_quit!r}")
        removed, elapsed, sightings = _p14m_poll_removal_and_watcher(found, proc_pid)
        if not removed:
            still = [str(p) for p in found if p.exists()]
            return (
                f"p14m --data-dir (non-writable): {still!r} still exists after {elapsed:.1f}s polling since a clean quit; "
                f"forskscope.exe watcher {_p14m_describe_sightings(sightings, elapsed)}"
            )
        print(f"p14m --data-dir (non-writable): removed {elapsed:.1f}s after a clean quit; watcher {_p14m_describe_sightings(sightings, elapsed)}")
        return None
    finally:
        subprocess.run(["icacls", str(data_dir), "/reset"], capture_output=True, text=True)


def p14m(binary, break_mode=False):
    """Handoff 146 B5 (F269, review 364): does the MSIX build's own
    `--internal-remove-temp-folders` watcher (handoff 152 Part A) survive
    a clean quit and still remove the folder, the same way the unpackaged
    build's P14 already measures? Builds and installs one throwaway
    package from `binary`, runs both states regardless of an earlier
    failure (the same P14 round-5/review-313 shape: a `--break` run is
    still evidence from every state, not just the first), then tears the
    package down in `finally` either way."""
    localappdata = os.environ.get("LOCALAPPDATA")
    if not localappdata:
        print("FAIL: LOCALAPPDATA is not set in this environment", file=sys.stderr)
        return 1

    runner_temp = os.environ.get("RUNNER_TEMP")
    with tempfile.TemporaryDirectory(dir=runner_temp) as scratch:
        scratch = Path(scratch)
        try:
            msix_path = _p14m_build_package(binary, scratch)
        except (RuntimeError, subprocess.SubprocessError) as exc:
            print(f"FAIL: could not build the throwaway MSIX package: {exc}", file=sys.stderr)
            return 1
        print(f"p14m: built {msix_path}")

        try:
            install = _p14m_install_package(msix_path, scratch)
        except (RuntimeError, subprocess.SubprocessError) as exc:
            print(f"FAIL: could not sign/install the throwaway MSIX package: {exc}", file=sys.stderr)
            return 1

        failed = False
        try:
            states = [
                ("p14m --private", lambda: _p14m_state_private(binary, scratch, break_mode, install, localappdata)),
                ("p14m --data-dir (non-writable)", lambda: _p14m_state_data_dir_not_writable(binary, scratch, break_mode, install, localappdata)),
            ]
            for label, fn in states:
                err = fn()
                if err is not None:
                    print(f"FAIL ({label}): {err}", file=sys.stderr)
                    failed = True
                else:
                    print(f"OK ({label})")
        finally:
            _p14m_teardown(install, scratch)

    if failed:
        return 1
    print(
        "OK: the MSIX build's own watcher removes forskscope-private-<pid> and "
        "forskscope-webview-<pid> within 35s of a clean quit, in both --private and a "
        "non-writable --data-dir."
    )
    return 0


CASES = {
    "p01": p01,
    "p02": p02,
    "p03": p03,
    "rowprobe": rowprobe,
    "scrollprobe": scrollprobe,
    "p04": p04,
    "p05": p05,
    "p06": p06,
    "p07": p07,
    "f257": f257,
    "f259inuse": f259inuse,
    "f276inuse": f276inuse,
    "p08": p08,
    "p09": p09,
    "p10": p10,
    "p11": p11,
    "p12": p12,
    "p13": p13,
    "p14": p14,
    "p14m": p14m,
    "webview2_missing": webview2_missing,
}


def _require_ci_environment():
    """Review 315/round 7: `clear_config_dir` (P08/P12/P14's own setup)
    `rmtree`s the real `%APPDATA%\\forskscope` from 14 call sites, and
    there is no Windows equivalent of `session.sh`'s own isolated
    `$HOME`/XDG set to run this against instead - the 2026-12-09 class
    of incident (a local run reaching the owner's own real app state),
    but with no sandboxed alternative to isolate into. So, unlike
    Linux's `_require_isolated_environment`, this refuses unconditionally
    off CI - there is no "run it locally this other way" to point to."""
    if os.environ.get("GITHUB_ACTIONS") == "true":
        return
    print(
        "windows_harness.py: every case here can delete the real "
        "%APPDATA%\\forskscope (clear_config_dir) - refusing to run outside CI, where "
        "GITHUB_ACTIONS=true is set automatically. There is no isolated-session "
        "equivalent to run this against locally on Windows.",
        file=sys.stderr,
    )
    sys.exit(2)


def main():
    args = sys.argv[1:]
    break_mode = "--break" in args
    args = [a for a in args if a != "--break"]
    if len(args) != 2 or args[0] not in CASES:
        print(
            f"usage: {sys.argv[0]} {{{'|'.join(CASES)}}} <path-to-forskscope-binary> [--break]",
            file=sys.stderr,
        )
        return 2
    _require_ci_environment()
    case, binary = args
    return CASES[case](str(Path(binary).resolve()), break_mode=break_mode)


if __name__ == "__main__":
    sys.exit(main())
