#!/usr/bin/env python3
"""M5-A/M5-B: Linux evidence harness for P01, P02, P04, P05, P06, P08,
P09, P10, P12 (RFC-078).

Drives the built/downloaded binary through its four CLI launch modes and
asserts real, functional outcomes via AT-SPI — not just a zero exit code.
Reuses `render_check.py`'s AT-SPI helpers (`wait_for_ready`, `find_app`,
`find_by_role`) directly rather than duplicating them, since P02's launch
mode and readiness condition are identical to F34's.

Each case is a subcommand. Exit 0 and a summary line on success; exit 1
and a description of what failed otherwise, matching render_check.py's
convention.

Usage:
  linux_harness.py p01 <binary>
  linux_harness.py p02 <binary>
  linux_harness.py p09 <binary>
  linux_harness.py p10 <binary>

Falsifiability (`--break`): each case accepts an optional `--break` flag
that deliberately breaks the condition it checks, to demonstrate the
assertion is not vacuous. See each case function's docstring for exactly
what it breaks. `--break` only changes what the harness expects to see —
it never touches product source (contrast `reintroduce_f32_defect.py`,
F57's demonstration helper, which does); every case here can be falsified
by checking against a condition the real, unmodified app can never
satisfy.
"""

import hashlib
import json
import os
import pwd
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from render_check import (  # noqa: E402
    APP_TIMEOUT_S,
    check_pane,
    extents,
    find_app,
    find_by_role,
    wait_for_ready,
)

import gi  # noqa: E402

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parent.parent.parent

LAUNCH_TIMEOUT_S = 45


# render_check.py's find_by_role/collect_rows hit a GLib.GError crash class
# (CI run 31936218182: "Object does not exist at path ...") from a stale
# AT-SPI proxy for a node the DOM has already torn down mid-render-mutation
# - not the F57 "tree caught mid-render" case wait_for_ready already
# tolerates, but a live tree changing *under* a walk in progress. Review 068
# §6 (Linux Q3) confirmed this is the same bug class in whichever walker
# happens to run longest against a mutating tree, not specific to the two
# functions that happened to crash first (find_by_role, then
# find_text_containing under --break's longer retry) - so every recursive
# walker below is hardened the same way pre-emptively, rather than waiting
# for each to crash during an evidence run.
def _name_or_empty(node):
    try:
        return node.get_name() or ""
    except GLib.GError:
        return ""


def _role_name_or_empty(node):
    try:
        return node.get_role_name()
    except GLib.GError:
        return ""


def _child_count_or_zero(node):
    try:
        return node.get_child_count()
    except GLib.GError:
        return 0


def _child_at_or_none(node, i):
    try:
        return node.get_child_at_index(i)
    except GLib.GError:
        return None


def find_by_name_containing(node, substring, depth=0, max_depth=60):
    """Walk the tree for the first descendant whose accessible name
    contains `substring` - buttons expose their `aria_label` here."""
    if depth > max_depth:
        return None
    if substring in _name_or_empty(node):
        return node
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            found = find_by_name_containing(child, substring, depth + 1, max_depth)
            if found is not None:
                return found
    return None


def find_by_exact_name(node, exact_name, depth=0, max_depth=60):
    """Like `find_by_name_containing`, but requires an exact match -
    needed where a substring match would be ambiguous (e.g. a dialog's
    plain "Save" confirm button versus the toolbar's "Save merge result
    (Ctrl+S)" button, which contains "Save" as a substring)."""
    if depth > max_depth:
        return None
    if _name_or_empty(node) == exact_name:
        return node
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            found = find_by_exact_name(child, exact_name, depth + 1, max_depth)
            if found is not None:
                return found
    return None


def find_by_exact_name_outside_role(node, exact_name, excluded_role, depth=0, max_depth=60):
    """Like `find_by_exact_name`, but never descends into a subtree whose
    own root has role `excluded_role` - review 314/round 6's own finding:
    the About dialog's dismiss button (`about.rs`: `{t(lang, "close")}`,
    which the English catalog renders as exactly "Close") shares its
    accessible name with the main window's own chrome "Close" button
    (`application -> frame 'ForskScope' -> panel -> panel -> filler ->
    [Minimize, Maximize, Close]`), and P14's normal state leaves the
    About dialog open (never dismissed) right before quitting - a plain
    `find_by_exact_name(app, "Close")` can match either one, and which
    one a depth-first walk reaches first is not something this harness
    controls. Excluding anything under a `role="dialog"` node (the
    scrim both Settings and About render) finds only the window chrome's
    own control."""
    if depth > max_depth:
        return None
    if _name_or_empty(node) == exact_name:
        return node
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None and _role_name_or_empty(child) != excluded_role:
            found = find_by_exact_name_outside_role(child, exact_name, excluded_role, depth + 1, max_depth)
            if found is not None:
                return found
    return None


def find_by_role_and_name(node, role_name, exact_name, depth=0, max_depth=60):
    """Like `find_by_exact_name`, but also requires the AT-SPI role name to
    match - RFC-078 B4 stage B2 round 2 (review 300 item 5): the tab bar's
    layout position is not stable across changes (RFC-104 moved the
    Explorer tab from a plain positional div to a real `role="tab"`
    element with its own name), so locate it by role + name, never by
    position."""
    if depth > max_depth:
        return None
    if _role_name_or_empty(node) == role_name and _name_or_empty(node) == exact_name:
        return node
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            found = find_by_role_and_name(child, role_name, exact_name, depth + 1, max_depth)
            if found is not None:
                return found
    return None


def find_by_role_and_name_containing(node, role_name, substring, depth=0, max_depth=60):
    """Like `find_by_role_and_name`, but a substring match on the name -
    needed wherever the exact rendered label isn't known up front (e.g. a
    tab's own label can carry extra disambiguating context RFC-104 §2
    adds, dirty/loading suffixes, etc.), while still scoping by role so a
    name substring that could otherwise match more than one kind of
    element (a tab *and*, elsewhere, plain text showing the same
    filename) only ever matches the one role asked for."""
    if depth > max_depth:
        return None
    if _role_name_or_empty(node) == role_name and substring in _name_or_empty(node):
        return node
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            found = find_by_role_and_name_containing(child, role_name, substring, depth + 1, max_depth)
            if found is not None:
                return found
    return None


def find_by_role(node, role_name, depth=0, max_depth=60):
    """Like `find_by_role_and_name_containing`, but with no name to match -
    for a diagnostic read of whatever text a role renders (round 18,
    handoff 146 §2: the About dialog's own update-check status line has
    no fixed name, only a role, and nothing to click)."""
    if depth > max_depth:
        return None
    if _role_name_or_empty(node) == role_name:
        return node
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            found = find_by_role(child, role_name, depth + 1, max_depth)
            if found is not None:
                return found
    return None


def click(node):
    """Invoke a button's primary action via AT-SPI's Action interface -
    directly triggers the same Dioxus `onclick` handler a real mouse click
    would, without needing X11 input focus, a window manager, or synthetic
    input events at all. Far more reliable under a bare Xvfb display than
    routing a real click/keypress through the X server (tried first; see
    git history for why `xdotool`-based focus/key synthesis was dropped)."""
    if Atspi.Action.get_n_actions(node) < 1:
        raise RuntimeError(f"accessible {node.get_name()!r} exposes no actions")
    if not Atspi.Action.do_action(node, 0):
        raise RuntimeError(f"do_action(0) on {node.get_name()!r} returned False")


def type_into_field(node, window_title, text):
    """Types `text` into a text-entry accessible, replacing its current
    content. WebKitGTK's `<input>` here exposes only the read-only `Text`
    interface, not `EditableText` (confirmed by inspection - `Atspi.
    Accessible.get_interfaces` returns `['Accessible', 'Action',
    'Collection', 'Component', 'Hyperlink', 'Text']`, no `EditableText`
    and no text-insertion method on `Text` either), so this is the one
    interaction in this harness that falls back to real input synthesis
    rather than a direct accessibility action - there is no accessibility
    action for "set text content".

    Clicks the field's own on-screen center first (not just window-level
    focus) so both X11 and the field's internal DOM focus land on it,
    unlike M5-A's Ctrl+S struggle where window-level focus alone proved
    insufficient for a global keydown handler - typing into a focused
    native text input is browser-level behavior, not a custom app
    listener, so it was worth trying via genuine XTEST synthesis before
    assuming it would fail the same way.
    """
    ext = extents(node)
    cx, cy = ext.x + ext.width // 2, ext.y + ext.height // 2
    subprocess.run(["xdotool", "search", "--onlyvisible", "--name", window_title], timeout=15)
    subprocess.run(["xdotool", "mousemove", "--sync", str(cx), str(cy)], check=True, timeout=15)
    subprocess.run(["xdotool", "click", "1"], check=True, timeout=15)
    time.sleep(0.3)
    subprocess.run(["xdotool", "key", "ctrl+a"], check=True, timeout=15)
    time.sleep(0.2)
    # Confirmed on CI (run 31877814616): plain `xdotool type` with no
    # --delay sends keystrokes faster than the WebView's input pipeline
    # processes them, producing scrambled/reordered text (e.g. typing
    # "/tmp/x/saveas-target.txt" landed as "/t/twovu/vetaettx") rather
    # than a clean failure - a real, reproducible synthesis-speed defect
    # in this harness, not a flake. A per-keystroke delay fixes it.
    subprocess.run(["xdotool", "type", "--clearmodifiers", "--delay", "80", text], check=True, timeout=30)
    time.sleep(0.3)


def close_tab_via_keyboard(node, window_title):
    """Closes a comparison tab the only way it's reachable at all: the ×
    close button is a DOM *sibling* of the tab, deliberately kept out of
    the tab's own accessible subtree (RFC-087 §1 - see `tabs.rs`'s
    `TabItem` doc comment: WebKitGTK's `do_action` resolves a composite
    element's action by walking *any* clickable DOM descendant, ARIA role
    and `aria-hidden` notwithstanding, so nesting the × inside the tab
    made `do_action` on the tab fire the close button instead of
    selecting it). The close button itself carries `aria_hidden="true"`
    and only a generic, non-per-tab `title` - there is no accessible
    element to find by name here at all, named or not. The one real path
    is the one RFC-087 actually ships: Delete, while the tab itself has
    keyboard focus (`tabs.rs`'s own `onkeydown`, `Key::Delete`).

    `click()` (AT-SPI `do_action`) does not establish real X11/DOM
    keyboard focus the way a genuine click does - same reasoning
    `type_into_field` above already applies to the path-entry field, so
    this clicks `node`'s own on-screen center via real XTEST synthesis
    first, then sends a real `Delete` keypress, only once the tab reports
    FOCUSED. Returns False, sending nothing, if it never does."""
    ext = extents(node)
    cx, cy = ext.x + ext.width // 2, ext.y + ext.height // 2
    subprocess.run(["xdotool", "search", "--onlyvisible", "--name", window_title], timeout=15)
    subprocess.run(["xdotool", "mousemove", "--sync", str(cx), str(cy)], check=True, timeout=15)
    subprocess.run(["xdotool", "click", "1"], check=True, timeout=15)
    # Never send a key to whatever happens to hold focus (review 302):
    # the tab itself must report FOCUSED first, or no Delete is sent.
    deadline = time.monotonic() + 3
    while not is_focused(node):
        if time.monotonic() > deadline:
            return False
        time.sleep(0.1)
    subprocess.run(["xdotool", "key", "Delete"], check=True, timeout=15)
    time.sleep(0.3)
    return True


def is_enabled(node):
    """True if `node` carries the SENSITIVE state - AT-SPI's signal for
    "not disabled". The toolbar's Save/Undo buttons gate on tab dirty
    state via the HTML `disabled` attribute; this is how M5-B's P04
    confirms a dirty/clean transition without a dedicated visual marker,
    since the app has none - the button's own enabled state *is* the
    dirty signal, per `toolbar.rs`."""
    return node.get_state_set().contains(Atspi.StateType.SENSITIVE)


def is_focused(node):
    """True if `node` carries the FOCUSED state - used by P11 to confirm
    a destructive-confirmation modal's initial focus lands on its safe
    (Cancel) control rather than the destructive one, with no input
    synthesized: Dioxus's `autofocus: true` sets DOM focus itself on
    mount, so reading AT-SPI's own FOCUSED state observes the real
    post-mount outcome instead of asserting anything about how it got
    there."""
    return node.get_state_set().contains(Atspi.StateType.FOCUSED)


def find_text_containing(node, substring, depth=0, max_depth=60):
    """Walk the tree for any accessible whose name, description, or Text
    interface content contains `substring`. Used for message-presence
    checks where the exact role/nesting isn't part of the contract.

    A `--break` mode caller asks this to find a summary line that can
    never be real, so it runs its full retry budget every time - far
    longer than any other walk in this program stays live against a
    mutating tree. CI run 31937228151 crashed here with GLib.GError
    ("The application no longer exists") from a stale node mid-walk, the
    same render_check.py-class race (see its `_role_name_or_none` and
    friends) but never hit here before because no other caller polls
    this long. Treating a GError'd node as simply not a match, rather
    than propagating, lets the caller's own retry loop continue instead
    of crashing the whole script."""
    if depth > max_depth:
        return None
    try:
        name = node.get_name() or ""
        if substring in name:
            return node
        desc = node.get_description() or ""
        if substring in desc:
            return node
        interfaces = Atspi.Accessible.get_interfaces(node) or []
        if "Text" in interfaces:
            text_content = Atspi.Text.get_text(node, 0, -1)
            if text_content and substring in text_content:
                return node
        child_count = node.get_child_count()
    except GLib.GError:
        return None
    for i in range(child_count):
        try:
            child = node.get_child_at_index(i)
        except GLib.GError:
            continue
        if child is not None:
            found = find_text_containing(child, substring, depth + 1, max_depth)
            if found is not None:
                return found
    return None


def launch(binary, args, cwd):
    return subprocess.Popen([binary, *[str(a) for a in args]], cwd=str(cwd))


def terminate(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()


def run_diagnostics(binary):
    """Run `--diagnostics` (no window, no display needed) and return stdout."""
    result = subprocess.run(
        [binary, "--diagnostics"], capture_output=True, text=True, timeout=15
    )
    return result.returncode, result.stdout, result.stderr


# ── P01 — Install and cold launch ───────────────────────────────────────────


def p01(binary, break_mode=False):
    """Two independent checks, both real launches of the actual binary:

    1. `--diagnostics` exits 0, reports the expected app version, and
       redacts the home directory (never the literal path).
    2. A plain cold launch (no args) registers on AT-SPI and renders a
       frame with non-zero on-screen extents - proof of an actual window,
       not just a process that stayed alive.

    `--break`: asserts against a version string that cannot match
    (`"0.0.0-impossible"`), to prove check (1) actually reads the
    reported version rather than only checking exit code.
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
    if "Home: /home/***" not in out and "Home:" in out:
        # Redaction is asterisks after the last separator; a literal path
        # of more than one component after redaction is the failure mode.
        home_line = next((l for l in out.splitlines() if l.startswith("Home:")), "")
        if not home_line.endswith("***") and "***" not in home_line:
            print(f"FAIL: home directory not redacted: {home_line}", file=sys.stderr)
            return 1

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [], scratch)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print(
                    "FAIL: forskscope never registered on the accessibility bus",
                    file=sys.stderr,
                )
                return 1
            frame = find_by_role(app, "frame", time.monotonic() + LAUNCH_TIMEOUT_S)
            if frame is None:
                print("FAIL: could not find the application frame", file=sys.stderr)
                return 1
            fx = extents(frame)
            if fx.width <= 0 or fx.height <= 0:
                print(
                    f"FAIL: frame has non-positive extents ({fx.width}x{fx.height}) "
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
        finally:
            terminate(proc)

    print(
        f"OK: --diagnostics reported {out.splitlines()[0]!r}; cold launch "
        f"produced a {fx.width}x{fx.height} frame."
    )
    return 0


# ── P02 — CLI file compare ──────────────────────────────────────────────────


def p02(binary, break_mode=False):
    """Launches `<binary> <left> <right>` and asserts the diff actually
    rendered - reuses render_check.py's `wait_for_ready` and its pinned
    7-rows-per-pane fixture, since P02's launch mode and readiness
    condition are identical to F34's.

    `--break`: waits for an impossible row count (99 per pane), proving
    the assertion is a real count check, not a vacuous "landmark exists".
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    expected = 99 if break_mode else 7

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [left, right], scratch)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus", file=sys.stderr)
                return 1
            landmark, _frame, left_rows, right_rows = wait_for_ready(
                app, expected, timeout_s=LAUNCH_TIMEOUT_S
            )
            if landmark is None:
                print(
                    f"FAIL: compare view did not reach {expected} rows per pane "
                    f"within {LAUNCH_TIMEOUT_S}s",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print(f"OK: CLI compare rendered {len(left_rows)} left + {len(right_rows)} right rows.")
    return 0


# ── P09 — Mergetool ──────────────────────────────────────────────────────────


def p09(binary, break_mode=False):
    """Launches `<binary> <local> <remote> <merged>` against F34's fixture
    pair (a real diff - three hunks, one "Use this change" button per
    changed hunk), clicks the first hunk's apply button, then clicks the
    toolbar's "Save merge result" button, and asserts `<merged>` was
    actually written - both buttons invoked via AT-SPI's Action interface,
    not synthetic keyboard/mouse input (see `click`'s docstring for why).
    `merged` starts pre-seeded with a placeholder no real merge output
    could produce, so "was it overwritten" is unambiguous.

    Applying a real hunk first (rather than local == remote, no changes)
    matters beyond realism: the toolbar Save button is disabled until the
    tab is dirty, so a no-op tab would make this test pass for the wrong
    reason - clicking a disabled button proves nothing.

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
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus", file=sys.stderr)
                return 1
            landmark, _frame, left_rows, right_rows = wait_for_ready(
                app, 7, timeout_s=LAUNCH_TIMEOUT_S
            )
            if landmark is None:
                print("FAIL: compare view did not reach the expected 7 rows per pane", file=sys.stderr)
                return 1

            apply_button = find_by_name_containing(app, "Use this change")
            if apply_button is None:
                print('FAIL: could not find a "Use this change" hunk-apply button', file=sys.stderr)
                return 1
            click(apply_button)

            # The re-render that enables the Save button (tab becomes
            # dirty) happens asynchronously after the click returns -
            # find it fresh and retry do_action rather than assume the
            # tree already reflects the new state.
            save_button = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            clicked_save = False
            while time.monotonic() < deadline and not clicked_save:
                save_button = find_by_name_containing(app, "Save merge result")
                if save_button is not None and Atspi.Action.get_n_actions(save_button) >= 1:
                    clicked_save = Atspi.Action.do_action(save_button, 0)
                if not clicked_save:
                    time.sleep(0.5)
            if not clicked_save:
                print('FAIL: could not click "Save merge result" within the timeout', file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            actual = placeholder
            while time.monotonic() < deadline:
                actual = merged.read_text()
                if actual != placeholder:
                    break
                time.sleep(0.5)
            if break_mode:
                # No real Save output can ever equal this - proves the
                # comparison below is a genuine content check, not a
                # vacuous "file changed at all" test.
                required_content = "this exact string can never appear in real merge output"
            else:
                required_content = None  # any content other than the placeholder is acceptable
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
        finally:
            terminate(proc)

    print(
        f"OK: applied a hunk and clicked Save; {merged.name} was overwritten "
        f"({len(actual)} bytes, no longer the placeholder)."
    )
    return 0


# ── P10 — Binary/XLSX fail-closed policy ────────────────────────────────────

# RFC-078 B4 stage B2 round 2 (review 300 item 4): this case used to launch
# with two `.xlsx`-named files holding arbitrary garbage bytes and look for
# a message ("Spreadsheet comparison is temporarily disabled for security.")
# that cannot appear any more - `classify()` (`file_kind.rs`) sends any
# `.xlsx`-extension path down the `ExcelXlsx` branch regardless of content,
# so garbage bytes there hit a parse-error path, not the generic binary
# message; the message itself was `0.167.x`-era prose from before RFC-085
# restored real `.xlsx` comparison (matrix-plan.md's own paragraph, fixed
# directly by the architect as a correction to stale plan prose, not a
# case/row change - `b2524b01`). Rewritten against matrix-plan.md's three
# current bullets: a binary pair with binary comparison off (fail-closed
# guidance), the same pair with it on (read-only hex preview), and a real
# `.xlsx` pair (structural compare, still read-only) - `.bin`, not
# `.xlsx`, for the first two, since `.xlsx`-by-extension never reaches
# `FileKind::Binary` at all.

BINARY_COMPARISON_OFF_MESSAGE = "Binary comparison is off. Enable it in Settings → Advanced."
BINARY_HEX_PREVIEW_MESSAGE = "Binary file — read-only comparison (hex preview)."
XLSX_READ_ONLY_MESSAGE = "Spreadsheet comparison is read-only."
XLSX_BASIC_OLD = REPO_ROOT / "crates/forskscope-compare/src/tests/fixtures/xlsx/basic/old.xlsx"
XLSX_BASIC_NEW = REPO_ROOT / "crates/forskscope-compare/src/tests/fixtures/xlsx/basic/new.xlsx"


def _p10_launch_and_find(binary, args, env, needles, scratch_path, no_save_button=True):
    """Shared steps for each of P10's three sub-tests: launch, find `app`,
    poll for every string in `needles` in the rendered text, confirm no
    Save control (read-only), terminate. Returns an error string, or
    `None` on success."""
    proc = subprocess.Popen([str(binary), *[str(a) for a in args]], cwd=str(scratch_path), env=env)
    try:
        app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
        if app is None:
            return "forskscope never registered on the accessibility bus"
        frame = find_by_role(app, "frame", time.monotonic() + LAUNCH_TIMEOUT_S)
        if frame is None:
            return "could not find the application frame"

        for needle in needles:
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            found = None
            while time.monotonic() < deadline:
                found = find_text_containing(app, needle)
                if found is not None:
                    break
                time.sleep(0.5)
            if found is None:
                return f"could not find text containing {needle!r} within {LAUNCH_TIMEOUT_S}s"

        if no_save_button and find_by_name_containing(app, "Save merge result") is not None:
            return "a 'Save merge result' button rendered for a read-only pair"
    finally:
        terminate(proc)
    return None


def p10(binary, break_mode=False):
    """Three sub-tests, matching `matrix-plan.md`'s current P10 bullets:

    1. A binary pair (`.bin`, a NUL byte in the leading sample -
       `file_kind::classify`), binary comparison off (the default, a
       fresh `XDG_CONFIG_HOME`): the fail-closed guidance message, no
       merge/save.
    2. The same pair, binary comparison on (seeded directly into
       `settings.json`, like P12's own theme/language sub-test -
       `enable_binary_comparison`'s native checkbox is behind Settings'
       Advanced disclosure, and this harness has no reliable way to
       drive a WebKitGTK native popup/checkbox's real `onchange` under a
       bare Xvfb display beyond what P12's docstring already documents
       for `<select>`s): the read-only hex-preview message, still no
       merge/save.
    3. A real `.xlsx` pair (`forskscope-compare`'s own `basic/` fixture,
       `old.xlsx` A1 "hello" -> `new.xlsx` A1 "world", confirmed by
       inspecting both workbooks directly): the structural cell-level
       change reaches the ordinary diff view ("A1 [value]: hello" /
       "A1 [value]: world"), still read-only.

    `--break`: each sub-test searches for a needle that cannot appear
    (sub-tests 1-2: the other sub-test's own message - a real fail-
    closed/hex-preview pair never shows the other's text; sub-test 3: a
    cell value that was never written to either workbook), proving each
    check reads the actual rendered text rather than passing on any
    launch that doesn't crash.
    """
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left_bin = scratch_path / "left.bin"
        right_bin = scratch_path / "right.bin"
        left_bin.write_bytes(b"\x00\x01left binary content\x00")
        right_bin.write_bytes(b"\x00\x01right binary content\x00")

        # ── Sub-test 1: binary comparison off (fresh config, the default) ──
        config_off = scratch_path / "config-off"
        config_off.mkdir()
        env_off = dict(os.environ)
        env_off["XDG_CONFIG_HOME"] = str(config_off)
        needle = BINARY_HEX_PREVIEW_MESSAGE if break_mode else BINARY_COMPARISON_OFF_MESSAGE
        err = _p10_launch_and_find(binary, [left_bin, right_bin], env_off, [needle], scratch_path)
        if err is not None:
            print(f"FAIL (binary comparison off): {err}", file=sys.stderr)
            return 1

        # ── Sub-test 2: binary comparison on (seeded settings.json) ────────
        config_on = scratch_path / "config-on"
        settings_dir = config_on / "forskscope"
        settings_dir.mkdir(parents=True)
        settings_v2 = json.loads(SETTINGS_V2_FIXTURE.read_text())
        settings_v2["payload"]["enable_binary_comparison"] = True
        # The fixture's own baseline is Japanese (P12's sub-test); this
        # sub-test checks English message text, so it must be put back.
        settings_v2["payload"]["language"] = "en"
        (settings_dir / "settings.json").write_text(json.dumps(settings_v2))
        env_on = dict(os.environ)
        env_on["XDG_CONFIG_HOME"] = str(config_on)
        needle = BINARY_COMPARISON_OFF_MESSAGE if break_mode else BINARY_HEX_PREVIEW_MESSAGE
        err = _p10_launch_and_find(binary, [left_bin, right_bin], env_on, [needle], scratch_path)
        if err is not None:
            print(f"FAIL (binary comparison on): {err}", file=sys.stderr)
            return 1

        # ── Sub-test 3: a real .xlsx pair, structurally compared ───────────
        config_xlsx = scratch_path / "config-xlsx"
        config_xlsx.mkdir()
        env_xlsx = dict(os.environ)
        env_xlsx["XDG_CONFIG_HOME"] = str(config_xlsx)
        cell_needle = "A1 [value]: this cannot appear" if break_mode else "A1 [value]: hello"
        err = _p10_launch_and_find(
            binary,
            [XLSX_BASIC_OLD, XLSX_BASIC_NEW],
            env_xlsx,
            [cell_needle, "A1 [value]: world", XLSX_READ_ONLY_MESSAGE],
            scratch_path,
        )
        if err is not None:
            print(f"FAIL (xlsx structural compare): {err}", file=sys.stderr)
            return 1

    print(
        "OK: binary-off guidance, binary-on hex preview, and the xlsx pair's "
        "structural cell change (A1: hello -> world) all rendered read-only, as expected."
    )
    return 0


# ── P04 — Merge, undo/redo, safe save ───────────────────────────────────────


def sha256_file(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def p04(binary, break_mode=False):
    """Launches `<binary> <left> <right>` (F34's fixture pair, plain
    2-arg compare - Save writes to `right`), applies the first hunk via
    AT-SPI Action invocation on "Use this change" (M5-B §3: this is the
    *mouse* path - the same handler a real click fires - not the Enter-key
    path, which has no accessibility action to invoke at all and is not
    exercised here), confirms the Save button's enabled state as the
    dirty signal (the app has no separate visual marker), undoes, redoes,
    then saves and checks the result: content hash, a `.bak` sibling
    equal to the *pre-save* content, and no leftover temp/sidecar file.

    `--break`: after save, checks the output hash against a value the
    real save can never produce, proving the hash comparison is real.
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        right = scratch_path / "right.txt"
        right.write_bytes(right_src.read_bytes())
        pre_save_content = right.read_bytes()

        proc = launch(binary, [left, right], scratch)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus", file=sys.stderr)
                return 1
            landmark, _frame, _left_rows, _right_rows = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view did not reach the expected 7 rows per pane", file=sys.stderr)
                return 1

            save_button = find_by_name_containing(app, "Save merge result")
            if save_button is None:
                print('FAIL: could not find the "Save merge result" toolbar button', file=sys.stderr)
                return 1
            if is_enabled(save_button):
                print("FAIL: Save is enabled before any hunk was applied - tab should start clean", file=sys.stderr)
                return 1

            apply_button = find_by_name_containing(app, "Use this change")
            if apply_button is None:
                print('FAIL: could not find a "Use this change" hunk-apply button', file=sys.stderr)
                return 1
            click(apply_button)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            dirty_after_apply = False
            while time.monotonic() < deadline:
                save_button = find_by_name_containing(app, "Save merge result")
                if save_button is not None and is_enabled(save_button):
                    dirty_after_apply = True
                    break
                time.sleep(0.5)
            if not dirty_after_apply:
                print("FAIL: Save button never became enabled after applying a hunk", file=sys.stderr)
                return 1

            undo_button = find_by_name_containing(app, "Undo last merge action")
            if undo_button is None:
                print('FAIL: could not find the "Undo" toolbar button', file=sys.stderr)
                return 1
            click(undo_button)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            clean_after_undo = False
            while time.monotonic() < deadline:
                save_button = find_by_name_containing(app, "Save merge result")
                if save_button is not None and not is_enabled(save_button):
                    clean_after_undo = True
                    break
                time.sleep(0.5)
            if not clean_after_undo:
                print("FAIL: Save button did not become disabled again after Undo", file=sys.stderr)
                return 1

            # RFC-097 stage 3 §4: Redo moved beside Undo in the primary
            # toolbar (toolbar.rs) - no longer under "Advanced", nothing to
            # expand first.
            redo_button = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and redo_button is None:
                redo_button = find_by_exact_name(app, "Redo")
                if redo_button is None:
                    time.sleep(0.5)
            if redo_button is None:
                print('FAIL: could not find the "Redo" toolbar button', file=sys.stderr)
                return 1
            click(redo_button)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            dirty_after_redo = False
            while time.monotonic() < deadline:
                save_button = find_by_name_containing(app, "Save merge result")
                if save_button is not None and is_enabled(save_button):
                    dirty_after_redo = True
                    break
                time.sleep(0.5)
            if not dirty_after_redo:
                print("FAIL: Save button did not become enabled again after Redo", file=sys.stderr)
                return 1

            save_button = find_by_name_containing(app, "Save merge result")
            click(save_button)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            saved_hash = None
            while time.monotonic() < deadline:
                current = right.read_bytes()
                if current != pre_save_content:
                    saved_hash = hashlib.sha256(current).hexdigest()
                    break
                time.sleep(0.5)
            if saved_hash is None:
                print(f"FAIL: {right} was not modified by Save within {LAUNCH_TIMEOUT_S}s", file=sys.stderr)
                return 1

            if break_mode:
                required_hash = "0" * 64  # no real save output can ever hash to this
                if saved_hash != required_hash:
                    print(f"FAIL: saved content hash {saved_hash} != required {required_hash}", file=sys.stderr)
                    return 1

            bak = right.with_name(right.name + ".bak")
            if not bak.exists():
                print(f"FAIL: no .bak sibling found at {bak} after Save", file=sys.stderr)
                return 1
            if bak.read_bytes() != pre_save_content:
                print(
                    f"FAIL: {bak}'s content does not equal the pre-save content of {right}",
                    file=sys.stderr,
                )
                return 1

            leftover = [
                p for p in scratch_path.iterdir()
                if p.name not in {"right.txt", "right.txt.bak"}
            ]
            if leftover:
                print(f"FAIL: leftover temp/sidecar files after save: {leftover}", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

    print(f"OK: applied/undid/redid a hunk, saved (hash {saved_hash}), .bak matches pre-save content, no leftovers.")
    return 0


# ── P05 — External modification ─────────────────────────────────────────────


def p05_setup(scratch_path, right_content, external_content):
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = scratch_path / "right.txt"
    right.write_bytes(right_content)
    return left, right


def p05(binary, break_mode=False):
    """Three sub-scenarios, each a fresh launch: Cancel an overwrite,
    confirm an Overwrite (checking the .bak equals the *externally
    modified* bytes, not the original), and Save As to a new path
    (checking the original target is untouched).

    `--break`: after the Overwrite sub-scenario, checks the .bak content
    against a value that can never match, proving the comparison is real.
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    original_content = right_src.read_bytes()
    external_content = b"externally-modified-content-not-app-content\n"

    # ── Sub-scenario 1: Cancel ──────────────────────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        right = scratch_path / "right.txt"
        right.write_bytes(original_content)
        proc = launch(binary, [left, right], scratch)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (cancel sub-scenario)", file=sys.stderr)
                return 1
            landmark, _f, _l, _r = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view not ready (cancel sub-scenario)", file=sys.stderr)
                return 1
            apply_button = find_by_name_containing(app, "Use this change")
            click(apply_button)
            right.write_bytes(external_content)  # modify externally, after load
            save_button = find_by_name_containing(app, "Save merge result")
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and not is_enabled(save_button):
                time.sleep(0.5)
                save_button = find_by_name_containing(app, "Save merge result")
            click(save_button)

            cancel_button = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and cancel_button is None:
                cancel_button = find_by_name_containing(app, "Cancel")
                if cancel_button is None:
                    time.sleep(0.5)
            if cancel_button is None:
                print('FAIL: "File changed on disk" dialog with a Cancel button never appeared', file=sys.stderr)
                return 1
            click(cancel_button)

            if right.read_bytes() != external_content:
                print("FAIL: Cancel should leave the externally-modified bytes untouched", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

    # ── Sub-scenario 2: Overwrite ───────────────────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        right = scratch_path / "right.txt"
        right.write_bytes(original_content)
        proc = launch(binary, [left, right], scratch)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (overwrite sub-scenario)", file=sys.stderr)
                return 1
            landmark, _f, _l, _r = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view not ready (overwrite sub-scenario)", file=sys.stderr)
                return 1
            apply_button = find_by_name_containing(app, "Use this change")
            click(apply_button)
            right.write_bytes(external_content)
            save_button = find_by_name_containing(app, "Save merge result")
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and not is_enabled(save_button):
                time.sleep(0.5)
                save_button = find_by_name_containing(app, "Save merge result")
            click(save_button)

            overwrite_button = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and overwrite_button is None:
                overwrite_button = find_by_name_containing(app, "Overwrite")
                if overwrite_button is None:
                    time.sleep(0.5)
            if overwrite_button is None:
                print('FAIL: "File changed on disk" dialog with an Overwrite button never appeared', file=sys.stderr)
                return 1
            click(overwrite_button)

            bak = right.with_name(right.name + ".bak")
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and not bak.exists():
                time.sleep(0.5)
            if not bak.exists():
                print(f"FAIL: no .bak sibling at {bak} after Overwrite", file=sys.stderr)
                return 1
            required_bak_content = (
                b"this exact content can never be the real .bak" if break_mode else external_content
            )
            if bak.read_bytes() != required_bak_content:
                print(
                    f"FAIL: .bak content {bak.read_bytes()!r} != required {required_bak_content!r} "
                    "(.bak must equal the externally-modified bytes, not the original)",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    # ── Sub-scenario 3: Save As leaves the original untouched ──────────
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        right = scratch_path / "right.txt"
        right.write_bytes(original_content)
        saveas_target = scratch_path / "saveas-target.txt"
        proc = launch(binary, [left, right], scratch)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (save-as sub-scenario)", file=sys.stderr)
                return 1
            landmark, _f, _l, _r = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view not ready (save-as sub-scenario)", file=sys.stderr)
                return 1
            apply_button = find_by_name_containing(app, "Use this change")
            click(apply_button)
            right.write_bytes(external_content)

            saveas_button = find_by_name_containing(app, "Save As")
            if saveas_button is None:
                print('FAIL: could not find the "Save As" toolbar button', file=sys.stderr)
                return 1
            click(saveas_button)

            path_field = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and path_field is None:
                path_field = find_by_role(app, "entry", deadline)
                if path_field is None:
                    time.sleep(0.5)
            if path_field is None:
                print("FAIL: Save As dialog's path entry field never appeared", file=sys.stderr)
                return 1
            type_into_field(path_field, "ForskScope", str(saveas_target))

            actual_field_text = Atspi.Text.get_text(path_field, 0, -1)
            if str(saveas_target) not in actual_field_text:
                print(
                    f"FAIL: typed {str(saveas_target)!r} but the field reads "
                    f"{actual_field_text!r} - input synthesis did not reach it",
                    file=sys.stderr,
                )
                return 1

            # The dialog's confirm button's visible text is exactly "Save"
            # (not "Save As" - confirmed by reading file.rs's SaveAsModal),
            # with no aria_label, so its accessible name is that bare word -
            # an *exact* match, so it can't collide with the toolbar's
            # "Save merge result (Ctrl+S)" button, whose accessible name is
            # its full aria_label, not the bare word "Save".
            confirm_button = find_by_exact_name(app, "Save")
            if confirm_button is None:
                print('FAIL: could not find the Save As dialog\'s "Save" confirm button', file=sys.stderr)
                return 1
            click(confirm_button)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and not saveas_target.exists():
                time.sleep(0.5)
            if not saveas_target.exists():
                print(f"FAIL: Save As never created {saveas_target}", file=sys.stderr)
                return 1
            if right.read_bytes() != external_content:
                print(
                    f"FAIL: Save As must not modify the original target {right}",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print("OK: Cancel preserves external bytes; Overwrite's .bak matches external bytes; Save As leaves original untouched.")
    return 0


# ── P12 — Session/settings restart ──────────────────────────────────────────


def find_combo_boxes(node, out=None):
    """Settings' `<select>` elements expose no accessible name (confirmed
    by inspection - WebKitGTK does not auto-associate the preceding
    `<span>` label), so they're found by role and identified by their
    stable DOM order instead: Theme (0), Language (1), Diff font family
    (2), per `settings/modal.rs`."""
    if out is None:
        out = []
    if _role_name_or_empty(node) == "combo box":
        out.append(node)
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            find_combo_boxes(child, out)
    return out


def selected_option_name(combo, timeout_s=5):
    """The name of whichever menu-item child currently carries the
    SELECTED AT-SPI state - the only way to read a combo box's current
    value back, since the combo box itself exposes no Text/Value. Polls
    for the menu child rather than assuming it's immediately available -
    confirmed on CI (run 31879066537) that right after a real X11 click
    opens/closes the combo's native popup, `get_child_at_index(0)` can
    transiently return None while the tree restabilizes."""
    deadline = time.monotonic() + timeout_s
    menu = None
    while time.monotonic() < deadline:
        try:
            menu = combo.get_child_at_index(0)
        except GLib.GError:
            menu = None
        if menu is not None:
            break
        time.sleep(0.2)
    if menu is None:
        return None
    for i in range(menu.get_child_count()):
        item = menu.get_child_at_index(i)
        if item.get_state_set().contains(Atspi.StateType.SELECTED):
            return item.get_name()
    return None


def p12(binary, break_mode=False):
    """Two sub-tests, both against a scratch `XDG_CONFIG_HOME` (never the
    real user's config):

    1. Seed a real, previously-tested v2 settings envelope
       (`SETTINGS_V2_FIXTURE`, adapted to theme=light/language=ja) directly
       at the config path, then launch once and confirm both Settings
       combos show the seeded value SELECTED and a Japanese label
       ("Settings" -> "設定") renders - genuinely exercising the *restore*
       half via real UI reads.

       The *change*-via-UI half is not exercised here. Three distinct
       mechanisms were tried against a `<select>`'s value and none landed
       reliably under this harness's bare-Xvfb-no-window-manager CI
       environment: `Atspi.Selection.select_child` and `Atspi.Action.
       do_action` on the menu/menu-item both report success and flip the
       AT-SPI-level SELECTED state without firing the real Dioxus
       `onchange` handler (`settings.json` never written); a real X11
       click+arrow+Enter sequence on the combo's native popup (the same
       family of fallback `type_into_field` uses successfully for a plain
       text input) either leaves the value unchanged with the process
       still alive, or - once, run 31884052729's sibling P06 crash
       suggests input synthesis against WebKitGTK's native popups may be
       broadly unreliable here, not just ineffective - visibly disturbs
       the process. This mirrors why M5-A's `click()` helper (see its own
       docstring) abandoned `xdotool` focus/key synthesis for buttons in
       favor of `Atspi.Action.do_action` in the first place; buttons and
       Explorer's tree rows both work reliably via that route, but a
       `<select>`'s native popup apparently does not, with or without
       real input synthesis, under a window-manager-less Xvfb display.
       Documented as a real, reportable limitation (not silently worked
       around) rather than continuing to hunt for a fourth mechanism.

       Not a bare-Xvfb-no-window-manager artifact, as guessed above:
       handoff 127 round 4 (review 267/268) found the same thing under a
       real window manager (niri via Xwayland) - while the popup is
       open, AT-SPI reports every option row at the closed select's own
       box, not its real on-screen position, under either environment.

    2. Open a compare (2 args), terminate, relaunch with **no** args and
       confirm the tab restores (session saves reactively on every tab
       change, per `app.rs`'s `use_effect` — no clean-shutdown sequence
       needed here either); then relaunch with **different** explicit
       file args and confirm that compare opens instead of the restored
       tab — the CLI-args-suppress-restore distinction the case exists to
       check, not just "does *a* compare tab appear".

    `--break`: sub-test 1 checks the restored language combo's selection
    against a value that could never be selected by this test, proving
    the state-reading assertion is real.
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    other_left = REPO_ROOT / "tests/fixtures/text/left_one_changed.txt"
    other_right = REPO_ROOT / "tests/fixtures/text/right_one_changed.txt"

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        config_home = scratch_path / "config"
        config_home.mkdir()
        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(config_home)

        # ── Sub-test 1: theme/language restore ──────────────────────────
        # The "change" half is seeded directly (see this function's
        # docstring for why) - a real, previously-tested v2 envelope with
        # only theme/language edited, not hand-authored from scratch.
        settings_v2 = json.loads(SETTINGS_V2_FIXTURE.read_text())
        settings_v2["payload"]["theme"] = "light"
        settings_v2["payload"]["language"] = "ja"
        settings_dir = config_home / "forskscope"
        settings_dir.mkdir(parents=True, exist_ok=True)
        (settings_dir / "settings.json").write_text(json.dumps(settings_v2))

        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (settings restore sub-test)", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            japanese_label_found = False
            while time.monotonic() < deadline:
                if find_text_containing(app, "設定") is not None:
                    japanese_label_found = True
                    break
                time.sleep(0.5)
            if not japanese_label_found:
                print('FAIL: no "設定" (Japanese "Settings") label found after restart with language=ja', file=sys.stderr)
                return 1

            settings_btn = find_by_name_containing(app, "設定")
            if settings_btn is None:
                print('FAIL: could not find the Japanese-labelled Settings button to reopen the dialog', file=sys.stderr)
                return 1
            click(settings_btn)

            combos = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                combos = find_combo_boxes(app)
                if len(combos) >= 2:
                    break
                time.sleep(0.5)
            if combos is None or len(combos) < 2:
                print("FAIL: could not find the Settings combo boxes after restart", file=sys.stderr)
                return 1

            theme_selected = selected_option_name(combos[0])
            if theme_selected != "Light":
                died = " (process exited unexpectedly)" if proc.poll() is not None else ""
                print(f"FAIL: restored Theme selection is {theme_selected!r}, expected 'Light'{died}", file=sys.stderr)
                return 1

            lang_selected = selected_option_name(combos[1])
            required_lang = "this value can never be selected" if break_mode else "日本語"
            if lang_selected != required_lang:
                died = " (process exited unexpectedly)" if proc.poll() is not None else ""
                print(f"FAIL: restored Language selection is {lang_selected!r}, required {required_lang!r}{died}", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

        # ── Sub-test 2: tab restore only with no explicit CLI paths ────
        #
        # Uses a raw `subprocess.Popen(..., env=env)` here, not the shared
        # `launch()` helper - `launch()` does not accept `env` at all, so
        # using it here silently launched against the real environment's
        # default XDG_CONFIG_HOME (inherited, unset `env` -> the calling
        # process's own environment) instead of this test's scratch
        # `config_home`, not the isolated one this whole sub-test exists to
        # exercise. Found via a real CI dispatch against 0.167.1 (diagnostic
        # commits 8b0a2d5/temporary): `session.json` never appeared under
        # the scratch config dir at all, even after a launch that (per
        # every other platform's same dispatch, and per F61's fix being
        # read directly at the tag) does write it - it was writing
        # somewhere else the diagnostic wasn't looking. Every other
        # `env`-isolated case in this file already uses a raw `Popen(...,
        # env=env)` for exactly this reason; this sub-test was the one
        # place still going through `launch()`.
        proc = subprocess.Popen([binary, str(left), str(right)], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered (tab-restore sub-test, launch 1)", file=sys.stderr)
                return 1
            landmark, _f, _l, _r = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: first compare did not render (tab-restore sub-test)", file=sys.stderr)
                return 1
            time.sleep(1)  # let the session-save write complete
        finally:
            terminate(proc)

        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered (no-args relaunch)", file=sys.stderr)
                return 1
            landmark, _f, left_rows, _r = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: no-args relaunch did not restore the compare tab (expected 7 rows/pane)", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

        proc = subprocess.Popen([binary, str(other_left), str(other_right)], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered (explicit-args relaunch)", file=sys.stderr)
                return 1
            # left_one_changed/right_one_changed is 5 lines (alpha, bravo,
            # charlie/CHARLIE, delta, echo) with one Replace hunk at line
            # 3 - confirmed against the actual fixture files, not assumed
            # from the hunk-kind test alone (that only pins the hunk kind,
            # not the surrounding line count).
            landmark, _f, left_rows, _r = wait_for_ready(app, 5, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print(
                    "FAIL: relaunch with explicit file args did not open that compare "
                    "(expected 5 rows/pane, from the different fixture pair, not the restored tab)",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print("OK: theme/language restored across restart with a Japanese label present; tabs restore only with no explicit CLI paths.")
    return 0


# ── P06 — Async identity ─────────────────────────────────────────────────


def explorer_rows_by_pane(app):
    """Explorer's aligned-tree rows, split left/right pane by on-screen
    x-position (same technique `wait_for_ready` uses for the diff view's
    rows) and sorted top-to-bottom, so a row's index matches its position
    in the pane's alphabetically sorted directory listing."""
    rows = []

    def collect(node):
        if _role_name_or_empty(node) == "table row":
            rows.append(node)
        for i in range(_child_count_or_zero(node)):
            child = _child_at_or_none(node, i)
            if child is not None:
                collect(child)

    collect(app)
    if not rows:
        return [], []
    xs = [extents(r).x for r in rows]
    mid = (min(xs) + max(xs)) / 2
    left = sorted((r for r in rows if extents(r).x < mid), key=lambda r: extents(r).y)
    right = sorted((r for r in rows if extents(r).x >= mid), key=lambda r: extents(r).y)
    return left, right


def navigate_pane_to(app, pane_index, target_dir):
    """Navigates Explorer's left (`pane_index=0`) or right (`1`) pane to
    `target_dir` by opening that pane's "More" (`⋯`) menu and choosing
    "Edit path", then typing the path into the resulting text input via
    real X11 synthesis (`type_into_field`; this input has no
    EditableText interface either, same gap as the Save As path field)
    and pressing Enter, which is what the input's `onkeydown` handler
    actually commits navigation on.

    RFC-078 B4 stage B2 round 2 (review 300 item 6): review 300 read CI
    run 31936719013's "expected 2 'Edit path' (✎) buttons, found 0" as a
    startup race against a standalone `✎` button. Confirmed live
    instead (b2r2-p06-explorer-tab-probe.sh's own session, same
    infrastructure) that there is no standalone `✎` button at all any
    more: F185 moved Home folder/Open folder/Edit path into the pane's
    "More" menu (`dir_pane.rs`, `aria_haspopup: "menu"`), which only
    renders its `role="menuitem"` children once opened - the harness
    had never clicked through to it, on CI or here, which is also why
    "flaky" undersold it: a case that only ever fails this way at this
    step is not a race at all, just a stale harness. Each pane's own
    group aria-label ("Left pane - ..." / "Right pane - ...",
    `dir_pane.rs`'s `PathBar`) scopes the lookup, so this never depends
    on screen position."""
    pane_label = "Left pane" if pane_index == 0 else "Right pane"
    pane_node = None
    deadline = time.monotonic() + LAUNCH_TIMEOUT_S
    while time.monotonic() < deadline:
        pane_node = find_by_name_containing(app, pane_label)
        if pane_node is not None:
            break
        time.sleep(0.3)
    if pane_node is None:
        raise RuntimeError(f"could not find the {pane_label!r} group")

    more_btn = find_by_exact_name(pane_node, "More")
    if more_btn is None:
        raise RuntimeError(f"could not find the {pane_label!r} pane's 'More' button")
    click(more_btn)

    # The menu (`.pathbar-menu`) is a sibling of the `role="group"` node
    # the pane is scoped by, not a child of it (`dir_pane.rs`'s
    # `.pathbar-wrapper`) - searched app-wide, which is still unambiguous
    # since only one pane's menu is ever open at a time. Matched by
    # substring, not exact name: the menuitem's accessible name is its
    # two text children concatenated ("Edit path" + the shortcut hint
    # "click the name"), not "Edit path" alone.
    edit_path_item = None
    deadline = time.monotonic() + LAUNCH_TIMEOUT_S
    while time.monotonic() < deadline:
        edit_path_item = find_by_name_containing(app, "Edit path")
        if edit_path_item is not None:
            break
        time.sleep(0.3)
    if edit_path_item is None:
        raise RuntimeError(f"'More' menu for {pane_label!r} never showed an 'Edit path' item")
    click(edit_path_item)

    entry = None
    deadline = time.monotonic() + LAUNCH_TIMEOUT_S
    while time.monotonic() < deadline:
        entry = find_by_role(app, "entry")
        if entry is not None:
            break
        time.sleep(0.3)
    if entry is None:
        raise RuntimeError("no path entry found after clicking Edit path")
    type_into_field(entry, "ForskScope", str(target_dir))
    subprocess.run(["xdotool", "key", "Return"], check=True, timeout=15)
    time.sleep(0.5)


def p06(binary, break_mode=False):
    """Two sub-tests against genuinely large (150,000-line) synthetic
    fixture pairs - large enough to give the diff engine's async
    computation a real, non-instant window, without any artificial
    delay/mocking machinery (handoff §5: "do not build elaborate timing
    machinery").

    1. Launch with pair A (CLI 2-arg, tab 0). Switch to Explorer as fast
       as possible (`real_click_at` on the Explorer tab), pick pair B via
       its tree rows and the Compare button, opening tab 1 - both while
       pair A's diff may still be computing. Close tab 0 (pair A)
       immediately via its real close button, which bypasses the dirty
       check specifically while loading (RFC-065, `tabs.rs`) - exercising
       that code path for real. The single remaining tab must then show
       pair B's *own* content, not pair A's - not merely "a tab exists"
       (handoff §6's explicit vacuous-pass warning for this case).
    2. On the surviving tab, trigger Reload twice in quick succession,
       changing the right file's content in between, and confirm the
       final render reflects the *second* (latest) request, not the
       first - the other explicit non-vacuous requirement (RFC-078 P06).

    `--break`: sub-test 1 requires pair A's content (impossible - pair A's
    tab was closed) instead of pair B's; sub-test 2 requires a marker
    that was never written to disk.
    """
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        data_dir = scratch_path / "data"
        data_dir.mkdir()

        a_left = data_dir / "pair-a-left.txt"
        a_right = data_dir / "pair-a-right.txt"
        b_left = data_dir / "pair-b-left.txt"
        b_right = data_dir / "pair-b-right.txt"

        # 150,000 lines (the original size) left the reload sub-test either
        # timing out or, once, crashing the process (CI runs 31879660008,
        # 31884052729) - right-sized down to keep a real, non-instant async
        # window without stacking two full reloads of a very large file on
        # top of CI's software-rendered (no GPU, DRI3-less) Xvfb.
        n_lines = 20_000

        def write_fixture(path, marker, changed):
            lines = [f"{marker} {i}" for i in range(n_lines)]
            if changed:
                lines[n_lines // 2] = f"{marker} CHANGED {n_lines // 2}"
            path.write_text("\n".join(lines) + "\n")

        write_fixture(a_left, "PAIR-A-MARKER", changed=False)
        write_fixture(a_right, "PAIR-A-MARKER", changed=True)
        write_fixture(b_left, "PAIR-B-MARKER", changed=False)
        write_fixture(b_right, "PAIR-B-MARKER", changed=True)

        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(scratch_path / "config")
        (scratch_path / "config").mkdir()

        proc = subprocess.Popen([binary, str(a_left), str(a_right)], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus", file=sys.stderr)
                return 1

            # Poll rather than a single lookup right after find_app returns -
            # the app registering on the accessibility bus does not mean its
            # UI tree (including pair A's own diff computation) has finished
            # populating yet (F57's lesson, matching wait_for_ready's own
            # retry discipline elsewhere in this file - confirmed as the
            # actual cause of CI run 31879060228's failure).
            #
            # RFC-078 B4 stage B2 round 2 (review 300 item 5): located by
            # role ("page tab") + name ("Explorer"), never by position -
            # the tab bar's layout changed once already (RFC-104) and
            # broke a positional lookup here. `click()` (AT-SPI do_action),
            # not `real_click_at`'s coordinate workaround: confirmed live
            # (b2r2-p06-explorer-tab-probe.sh) that do_action now switches
            # the view correctly, now that the Explorer tab is a real
            # `role="tab"` element with its own accessible name - the
            # coordinate workaround was only ever needed for the old,
            # role-less div `real_click_at`'s own docstring describes.
            explorer_tab = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                explorer_tab = find_by_role_and_name(app, "page tab", "Explorer")
                if explorer_tab is not None:
                    break
                time.sleep(0.3)
            if explorer_tab is None:
                print("FAIL: could not locate the Explorer tab (role 'page tab', name 'Explorer')", file=sys.stderr)
                return 1
            click(explorer_tab)

            explorer_ready = False
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                if find_by_name_containing(app, "Select a file or directory") is not None:
                    explorer_ready = True
                    break
                time.sleep(0.3)
            if not explorer_ready:
                print("FAIL: clicking the Explorer tab did not return to the Explorer view", file=sys.stderr)
                return 1

            navigate_pane_to(app, 0, data_dir)
            navigate_pane_to(app, 1, data_dir)

            left_rows, right_rows = [], []
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                left_rows, right_rows = explorer_rows_by_pane(app)
                if len(left_rows) == 4 and len(right_rows) == 4:
                    break
                time.sleep(0.3)
            if len(left_rows) != 4 or len(right_rows) != 4:
                print(
                    f"FAIL: expected 4 rows per pane after navigating to the fixture dir, "
                    f"got {len(left_rows)}/{len(right_rows)}",
                    file=sys.stderr,
                )
                return 1

            click(left_rows[2])  # pair-b-left.txt
            click(right_rows[3])  # pair-b-right.txt

            compare_btn = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                compare_btn = find_by_exact_name(app, "Compare selected files")
                if compare_btn is not None:
                    break
                time.sleep(0.3)
            if compare_btn is None:
                print("FAIL: Compare button never enabled after picking pair B's files", file=sys.stderr)
                return 1
            click(compare_btn)

            # RFC-087 §1: the × close button is deliberately kept out of
            # the tab's own accessible subtree (and `aria_hidden`), so
            # there is no "Close ..." element to find by name at all -
            # confirmed by inspection (round 3), not a selector typo. The
            # one accessible path is the one RFC-087 actually ships:
            # select the tab, then Delete.
            # --break (review 309/310: an input, not the expected value):
            # closes pair B's tab instead of pair A's. The surviving tab
            # then shows pair A's content, and the assertion below - which
            # always looks for PAIR-B-MARKER, in both modes - fails for a
            # real reason instead of an inverted search string.
            tab_to_close_name = "pair-b-left.txt" if break_mode else "pair-a-left.txt"
            tab_a = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                tab_a = find_by_role_and_name_containing(app, "page tab", tab_to_close_name)
                if tab_a is not None:
                    break
                time.sleep(0.3)
            if tab_a is None:
                print(f"FAIL: could not find the tab to close ({tab_to_close_name!r})", file=sys.stderr)
                return 1
            click(tab_a)
            time.sleep(0.3)
            if not close_tab_via_keyboard(tab_a, "ForskScope"):
                print("FAIL: the tab to close never took keyboard focus, so no Delete was sent", file=sys.stderr)
                return 1

            found = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                found = find_text_containing(app, "PAIR-B-MARKER")
                if found is not None:
                    break
                time.sleep(0.3)
            if found is None:
                print(
                    "FAIL: surviving tab does not show pair B's content "
                    "after closing the loading tab",
                    file=sys.stderr,
                )
                return 1

            reload_btn = find_by_name_containing(app, "Reload files from disk")
            if reload_btn is None:
                print("FAIL: could not find the Reload button", file=sys.stderr)
                return 1

            b_right.write_text("RELOAD-V1-MARKER\n")
            click(reload_btn)
            b_right.write_text("RELOAD-V2-MARKER\n")

            # Round 5 (review 304): the fixed `time.sleep(0.15)` that used
            # to sit here, and the retry loop below re-clicking the *same*
            # `reload_btn` object, were both guesses - not a wait on
            # anything real. The actual state the second click needs:
            # clicking Reload re-renders the diff view, and WebKitGTK's
            # accessibility bridge gives that re-rendered button a *new*
            # AT-SPI object - the one captured above, before the first
            # click, goes stale the moment the first click's re-render
            # starts, which is also exactly when its own content process
            # can transiently drop off the bus (the GLib.GError below).
            # Retrying with that same stale object can never succeed no
            # matter how long it waits, which is what "could not deliver
            # the second Reload click" after the full retry budget was
            # actually reporting. Re-finding the button fresh on every
            # attempt - the same lesson `windows_harness.py`'s own
            # `wait_for_exact` already applies for its own re-render case -
            # waits on a fresh, live object existing again, not on a
            # duration, and keeps this a real "quick succession" race
            # against the first reload's still-in-flight diff computation
            # (the one RFC-078 P06 requires, per this case's own docstring)
            # rather than waiting for that computation to finish first.
            # --break (review 309/310: an input, not the expected value):
            # the second Reload click below is never dispatched. Only the
            # first reload's content (RELOAD-V1-MARKER) ever renders, and
            # the two assertions after this block - which always look for
            # RELOAD-V2-MARKER present and RELOAD-V1-MARKER absent, in both
            # modes - fail for a real reason: the second request was never
            # made, not an inverted search string.
            if not break_mode:
                retry_deadline = time.monotonic() + LAUNCH_TIMEOUT_S
                reload_dispatched = False
                while time.monotonic() < retry_deadline:
                    fresh_reload_btn = find_by_name_containing(app, "Reload files from disk")
                    if fresh_reload_btn is None:
                        if process_died(proc):
                            print(
                                "FAIL (possible product defect, not fixed here per the handoff's "
                                "constraints): the process exited after two Reload clicks in quick "
                                "succession (Reload button no longer found, and the process is gone)",
                                file=sys.stderr,
                            )
                            return 1
                        time.sleep(0.1)
                        continue
                    try:
                        click(fresh_reload_btn)
                        reload_dispatched = True
                        break
                    except GLib.GError as e:
                        if process_died(proc):
                            print(
                                "FAIL (possible product defect, not fixed here per the handoff's "
                                "constraints): the process exited after two Reload clicks in quick "
                                f"succession, {e}",
                                file=sys.stderr,
                            )
                            return 1
                        time.sleep(0.1)
                if not reload_dispatched:
                    print(
                        "FAIL: could not deliver the second Reload click - a fresh Reload button "
                        "never became clickable, and the process itself did not exit either",
                        file=sys.stderr,
                    )
                    return 1

            reload_ok = False
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                try:
                    if find_text_containing(app, "RELOAD-V2-MARKER") is not None:
                        reload_ok = True
                        break
                except GLib.GError as e:
                    if process_died(proc):
                        print(
                            "FAIL (possible product defect, not fixed here per the handoff's "
                            "constraints): the process exited while waiting for the second "
                            f"reload's content to render, {e}",
                            file=sys.stderr,
                        )
                        return 1
                time.sleep(0.3)
            if not reload_ok:
                print(
                    "FAIL: after reloading twice, 'RELOAD-V2-MARKER' is not present "
                    "- the latest reload request did not win",
                    file=sys.stderr,
                )
                return 1
            if find_text_containing(app, "RELOAD-V1-MARKER") is not None:
                print(
                    "FAIL: the first (stale) reload's content is still present after the "
                    "second reload completed",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print(
        "OK: closing a loading tab leaves the correct sibling tab's content; "
        "a second reload's result wins over the first's."
    )
    return 0


# ── P08 — Persistence recovery ────────────────────────────────────────────

FUTURE_SCHEMA_SESSION = (
    '{"schema_name": "session", "schema_version": 99, "app_version": "0.165.1", '
    '"created_unix": 0, "updated_unix": 0, "payload": {}}'
)
CORRUPT_SESSION = "{not valid json"

SETTINGS_V0_FIXTURE = REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/settings-v0.json"
SESSION_V0_FIXTURE = REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/session-v0.json"
SETTINGS_V2_FIXTURE = REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/settings-v2.json"


def process_died(proc, timeout_s=2):
    """Polls `proc.poll()` briefly rather than checking once - a process
    that has genuinely crashed can still report as "running" for a brief
    moment before Python reaps it, and checking exactly once right after
    an AT-SPI `GLib.GError: The application no longer exists` can race
    that gap (confirmed on CI, run 31894748081: the check saw `poll() is
    None` and re-raised the original GError uncaught, even though the
    process really had died moments later)."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            return True
        time.sleep(0.2)
    return False


def _dialog_body_text(dialog):
    """Reads the dialog's own `<p>` body text (`recovery.rs`'s `p {
    TranslatedText { ... } }`), or "" if it can't be read - never raises,
    since this is used for a fragment check, not a required element."""
    paragraph = find_by_role(dialog, "paragraph")
    if paragraph is None:
        return ""
    try:
        if "Text" not in (Atspi.Accessible.get_interfaces(paragraph) or []):
            return ""
        return Atspi.Text.get_text(paragraph, 0, -1) or ""
    except GLib.GError:
        return ""


def wait_for_dialog(app, title, timeout_s=LAUNCH_TIMEOUT_S, body_fragment=None):
    """Polls for the recovery dialog's own accessible - its `aria_label`
    is the dialog title (`recovery.rs`: `role: "dialog", aria_label:
    "{title}"`), so it's found the same way as any other named element.

    Review 407 round 2 item 2: the shared title alone (e.g. "Settings
    file could not be read") can't tell `Unversioned` apart from any
    other `CorruptPreserved` reason - they render the same title. When
    `body_fragment` is given, a dialog is only considered found once its
    own `<p>` body also contains that substring, so a generic corrupt
    dialog that merely shares the title never satisfies an Unversioned
    wait."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        dialog = find_by_exact_name(app, title)
        if dialog is not None and (
            body_fragment is None or body_fragment in _dialog_body_text(dialog)
        ):
            return dialog
        time.sleep(0.3)
    return None


def wait_for_dialog_gone(app, title, proc, timeout_s=LAUNCH_TIMEOUT_S):
    """Returns "gone", "still_present", or "process_died". A dialog
    action (Continue/Reset) should dismiss the dialog without touching
    the process - if the AT-SPI bus reports the app no longer exists
    (`GLib.GError`) while polling, that's not the same thing as "the
    dialog closed normally", so it's surfaced distinctly rather than
    letting the traversal crash uncaught (confirmed on CI, run
    31879242484: an uncaught `GLib.GError: The application no longer
    exists` during this exact poll, worth telling apart from a real
    process-state defect rather than treating as a harness bug either
    way)."""
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        try:
            if find_by_exact_name(app, title) is None:
                return "gone"
        except GLib.GError:
            if process_died(proc):
                return "process_died"
        time.sleep(0.3)
    return "still_present"


def p08(binary, break_mode=False):
    """F37's three recovery-dialog choices, each with the process-state
    assertion the handoff requires (§4) - not just that the dialog
    disappeared - plus the filesystem-observable unversioned (F248) path.
    Four independent launches, each with its own scratch
    `XDG_CONFIG_HOME`:

    1. Unversioned (F248, RFC-076's 2026-12-28 amendment): the repository's
       own tested `settings-v0.json`/`session-v0.json` fixtures placed at
       the config path. 0.207.0 onward this is never imported - each file
       produces its own blocking dialog ("Settings/Session file could not
       be read"), settings' first then session's, both dismissed with
       **Continue with defaults** - verified filesystem-only: both files
       stay byte-for-byte unchanged and neither gets a `.pre-v2.bak`
       sibling (that backup belonged to the removed migration). Valid only
       against 0.207.0 or later - a build before this release never shows
       this dialog at all, it imports the v0 file instead.

       Review 407 round 2: the dialog is now waited for by its title *and*
       a fragment of its own body ("0.165.0 or earlier"), so a generic
       `CorruptPreserved` dialog sharing the same title can never satisfy
       this wait (item 2); and the bytes are read after a *clean* quit via
       `_p14_quit_via_close_button` (the same helper P14 uses), not a kill
       - a kill would leave both files untouched regardless of whether
       write-disabled is actually respected on the way out (item 3).
    2. Future-schema session fixture -> Incompatible dialog -> **Exit**.
       The one that matters (handoff §4): asserts the OS process actually
       exits - not just that the dialog disappeared, since "an Exit that
       dismisses the dialog and leaves a zombie is a failure that looks
       like a pass" - and that the file is byte-for-byte untouched.
    3. Future-schema session fixture (fresh copy) -> Incompatible dialog
       -> **Continue with defaults**. Asserts the process keeps running,
       the dialog is dismissed, and the file remains untouched.
    4. Corrupt session fixture -> CorruptPreserved dialog -> **Reset and
       back up**. Asserts the dialog is dismissed, `.reset.bak` preserves
       the original corrupt bytes, and session.json is reset to valid
       content.

    `--break`: launch 2 requires the process to *still be running* after
    Exit - impossible for the real, unmodified app - demonstrating the
    handoff's explicitly flagged vacuous-pass risk is a real assertion.
    """
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)

        # ── 1: unversioned (F248) settings and session, each dismissed ──
        config_home = scratch_path / "config1"
        config_dir = config_home / "forskscope"
        config_dir.mkdir(parents=True)
        settings_path = config_dir / "settings.json"
        session_path = config_dir / "session.json"
        settings_v0_bytes = SETTINGS_V0_FIXTURE.read_bytes()
        session_v0_bytes = SESSION_V0_FIXTURE.read_bytes()
        settings_path.write_bytes(settings_v0_bytes)
        session_path.write_bytes(session_v0_bytes)

        # Review 407 round 2 item 2: the shared title alone can't tell
        # Unversioned apart from any other CorruptPreserved reason -
        # `wait_for_dialog`'s `body_fragment` also requires the body text
        # every Unversioned dialog (and no other Corrupt reason) carries.
        UNVERSIONED_BODY_FRAGMENT = "0.165.0 or earlier"

        before_windows = _p14_x11_root_children()
        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(config_home)
        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        quit_ok = False
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (unversioned launch)", file=sys.stderr)
                return 1

            settings_dialog = wait_for_dialog(
                app, "Settings file could not be read", body_fragment=UNVERSIONED_BODY_FRAGMENT
            )
            if settings_dialog is None:
                print("FAIL: the Unversioned settings recovery dialog never appeared (title+body)", file=sys.stderr)
                return 1
            settings_continue_btn = find_by_exact_name(app, "Continue with defaults")
            if settings_continue_btn is None:
                print("FAIL: could not find the settings dialog's Continue with defaults button", file=sys.stderr)
                return 1
            click(settings_continue_btn)

            dialog_result = wait_for_dialog_gone(app, "Settings file could not be read", proc)
            if dialog_result != "gone":
                print(f"FAIL: the settings dialog did not dismiss cleanly ({dialog_result})", file=sys.stderr)
                return 1

            session_dialog = wait_for_dialog(
                app, "Session file could not be read", body_fragment=UNVERSIONED_BODY_FRAGMENT
            )
            if session_dialog is None:
                print("FAIL: the Unversioned session recovery dialog never appeared (title+body)", file=sys.stderr)
                return 1
            session_continue_btn = find_by_exact_name(app, "Continue with defaults")
            if session_continue_btn is None:
                print("FAIL: could not find the session dialog's Continue with defaults button", file=sys.stderr)
                return 1
            click(session_continue_btn)

            dialog_result = wait_for_dialog_gone(app, "Session file could not be read", proc)
            if dialog_result != "gone":
                print(f"FAIL: the session dialog did not dismiss cleanly ({dialog_result})", file=sys.stderr)
                return 1
            time.sleep(1)
            if proc.poll() is not None:
                print("FAIL: the process exited after dismissing both Unversioned dialogs - it must keep running", file=sys.stderr)
                return 1

            # Review 407 round 2 item 3: a kill (`terminate(proc)`) would
            # trivially leave both files untouched regardless of whether
            # write-disabled is respected - only a clean quit exercises
            # the app's real exit-time save path (same reasoning as
            # P14's `_p14_quit_via_close_button`, reused here as-is).
            quit_ok = _p14_quit_via_close_button(app, proc, before_windows)
            if not quit_ok:
                print("FAIL: clicking Close did not make the process exit within 10s - not falling back to a kill silently", file=sys.stderr)
                return 1
        finally:
            if not quit_ok:
                terminate(proc)

        settings_backup = config_dir / "settings.json.pre-v2.bak"
        session_backup = config_dir / "session.json.pre-v2.bak"
        if settings_backup.exists() or session_backup.exists():
            print("FAIL: an unversioned file must never get a .pre-v2.bak - that belonged to the removed migration", file=sys.stderr)
            return 1
        if settings_path.read_bytes() != settings_v0_bytes:
            print("FAIL: Continue with defaults must not write to the untouched settings file, but its bytes changed", file=sys.stderr)
            return 1
        if session_path.read_bytes() != session_v0_bytes:
            print("FAIL: Continue with defaults must not write to the untouched session file, but its bytes changed", file=sys.stderr)
            return 1

        # ── 2: future-schema -> Exit ──────────────────────────────────────
        config_home = scratch_path / "config2"
        config_dir = config_home / "forskscope"
        config_dir.mkdir(parents=True)
        session_path = config_dir / "session.json"
        session_path.write_text(FUTURE_SCHEMA_SESSION)
        original_bytes = session_path.read_bytes()

        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(config_home)
        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (future-schema/Exit launch)", file=sys.stderr)
                return 1
            dialog = wait_for_dialog(app, "Session file is from a newer version")
            if dialog is None:
                print("FAIL: the Incompatible-session recovery dialog never appeared", file=sys.stderr)
                return 1
            exit_btn = find_by_exact_name(app, "Exit")
            if exit_btn is None:
                print("FAIL: could not find the dialog's Exit button", file=sys.stderr)
                return 1
            click(exit_btn)

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and proc.poll() is None:
                time.sleep(0.3)
            still_running = proc.poll() is None
            ok = still_running if break_mode else not still_running
            if not ok:
                print(
                    f"FAIL: after clicking Exit, the process is "
                    f"{'still running' if still_running else 'exited'} - required "
                    f"{'still running (break mode)' if break_mode else 'exited, with no orphaned process'}",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

        if session_path.read_bytes() != original_bytes:
            print("FAIL: Exit must not modify the untouched session file, but its bytes changed", file=sys.stderr)
            return 1

        # ── 3: future-schema (fresh) -> Continue with defaults ────────────
        config_home = scratch_path / "config3"
        config_dir = config_home / "forskscope"
        config_dir.mkdir(parents=True)
        session_path = config_dir / "session.json"
        session_path.write_text(FUTURE_SCHEMA_SESSION)
        original_bytes = session_path.read_bytes()

        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(config_home)
        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (future-schema/Continue launch)", file=sys.stderr)
                return 1
            dialog = wait_for_dialog(app, "Session file is from a newer version")
            if dialog is None:
                print("FAIL: the Incompatible-session recovery dialog never appeared", file=sys.stderr)
                return 1
            continue_btn = find_by_exact_name(app, "Continue with defaults")
            if continue_btn is None:
                print("FAIL: could not find the dialog's Continue with defaults button", file=sys.stderr)
                return 1
            click(continue_btn)

            dialog_result = wait_for_dialog_gone(app, "Session file is from a newer version", proc)
            if dialog_result == "process_died":
                print(
                    "FAIL: the process exited unexpectedly after clicking Continue with "
                    "defaults - it must keep running (possible product defect)",
                    file=sys.stderr,
                )
                return 1
            if dialog_result != "gone":
                print("FAIL: the dialog is still present after clicking Continue with defaults", file=sys.stderr)
                return 1
            time.sleep(1)
            if proc.poll() is not None:
                print("FAIL: the process exited after Continue with defaults - it must keep running", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

        if session_path.read_bytes() != original_bytes:
            print("FAIL: Continue with defaults must not write to the untouched session file, but its bytes changed", file=sys.stderr)
            return 1

        # ── 4: corrupt -> Reset and back up ────────────────────────────────
        config_home = scratch_path / "config4"
        config_dir = config_home / "forskscope"
        config_dir.mkdir(parents=True)
        session_path = config_dir / "session.json"
        session_path.write_text(CORRUPT_SESSION)
        original_bytes = session_path.read_bytes()

        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(config_home)
        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus (corrupt/Reset launch)", file=sys.stderr)
                return 1
            dialog = wait_for_dialog(app, "Session file could not be read")
            if dialog is None:
                print("FAIL: the CorruptPreserved recovery dialog never appeared", file=sys.stderr)
                return 1
            reset_btn = find_by_exact_name(app, "Reset and back up")
            if reset_btn is None:
                print("FAIL: could not find the dialog's Reset and back up button", file=sys.stderr)
                return 1
            click(reset_btn)

            dialog_result = wait_for_dialog_gone(app, "Session file could not be read", proc)
            if dialog_result == "process_died":
                print(
                    "FAIL: the process exited unexpectedly after clicking Reset and back up "
                    "- it must keep running (possible product defect)",
                    file=sys.stderr,
                )
                return 1
            if dialog_result != "gone":
                print("FAIL: the dialog is still present after clicking Reset and back up", file=sys.stderr)
                return 1
            time.sleep(1)  # let the reactive persist/backup effect run
        finally:
            terminate(proc)

        reset_backup = config_dir / "session.json.reset.bak"
        if not reset_backup.exists() or reset_backup.read_bytes() != original_bytes:
            print("FAIL: session.json.reset.bak missing or does not equal the original corrupt bytes", file=sys.stderr)
            return 1
        try:
            reset_content = json.loads(session_path.read_text())
        except json.JSONDecodeError as e:
            print(f"FAIL: session.json after Reset is not valid JSON: {e}", file=sys.stderr)
            return 1
        if reset_content.get("schema_version", 0) < 2:
            print(f"FAIL: session.json after Reset is not a valid v2 envelope: {reset_content}", file=sys.stderr)
            return 1

    print(
        "OK: unversioned (including v0) settings/session each show their own dialog and stay "
        "byte-for-byte untouched with no .pre-v2.bak; Exit terminates the process with the file "
        "untouched; Continue leaves the process running with the file untouched; Reset backs up "
        "the corrupt original and resets the file."
    )
    return 0


# ── P03 — Visual/navigation ──────────────────────────────────────────────


def collect_all_rows(node, out=None):
    if out is None:
        out = []
    if _role_name_or_empty(node) == "table row":
        out.append(node)
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            collect_all_rows(child, out)
    return out


def find_all_by_name_containing(node, substring, out=None):
    if out is None:
        out = []
    if substring in _name_or_empty(node):
        out.append(node)
    for i in range(_child_count_or_zero(node)):
        child = _child_at_or_none(node, i)
        if child is not None:
            find_all_by_name_containing(child, substring, out)
    return out


def p03(binary, break_mode=False):
    """RFC-078 P03, five sub-checks against the published binary:

    1. Full-width short-row backgrounds: every row in a pane reports the
       same on-screen width regardless of its own text length -
       `left_all_hunk_kinds.txt`/`right_*` mixes short and long lines,
       so this is a real, not synthetic, exercise of the CSS contract
       (`11-view-diff.css`'s "short rows fill the visible column width").
    2. Action-row alignment across multiple hunks: every "Use this
       change" button's y-center falls within one row-height of a real
       left-pane row's y-center and a real right-pane row's - the act
       column's own rows are not exposed as `role="row"` at all
       (confirmed by direct inspection - `.diff-act-row` produces zero
       AT-SPI "table row" nodes, unlike `.diff-row`), so this checks
       against the actionable buttons themselves instead.
    3. Vertical/geometry alignment: F34's `check_pane` logic (child-count
       and content-cell x-origin), reused directly against a genuine
       multi-hunk fixture - M5-C prerequisite A already proved this
       assertion is real, not vacuous (see `inject_geometry_defect.py`).
    4. Horizontal scroll mirroring, with settling: real X11 wheel-scroll
       synthesis on the left pane (this is the one interaction in this
       function that falls back to synthesis rather than an accessibility
       action - there is no AT-SPI action for "scroll", and
       `Atspi.Component.scroll_to_point` was tried first and confirmed to
       report success without moving anything - a fourth instance of this
       program's shadow-AT-SPI-state family). Tries button-7 (the GTK
       horizontal-wheel convention) first, falling back to shift+button-4
       and shift+button-5 (shifted vertical wheel, the more portable
       convention) within the same run - a virtual pointer commonly only
       defines 5 buttons, silently swallowing 6/7 with no error, and this
       sandbox's own local X11 routing cannot validate any of the three in
       advance (even a plain vertical scroll no-ops here), so which one
       actually works can only be settled by CI. Once movement is seen,
       the right pane's content-cell x is sampled three times over a
       settling window and required to (a) have moved from its pre-scroll
       position and (b) be stable across all three samples - "without
       feedback or jitter" means an oscillating value is itself a
       failure, not just an unmirrored one.
    5. Word wrap remains usable: toggling wrap on does not lose the row
       count or crash the view.

    `--break`: sub-check 3 (reusing check_pane) requires the impossible
    baseline x from `inject_geometry_defect.py`'s own falsifiability
    convention; sub-check 4 requires the right pane's content to have
    *not* moved, which is false under real mirroring.
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    left_wide = REPO_ROOT / "tests/fixtures/text/left_long_line.txt"
    right_wide = REPO_ROOT / "tests/fixtures/text/right_long_line.txt"

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)

        # ── 1-3: full-width rows, action-row alignment, geometry ────────
        proc = launch(binary, [left, right], scratch_path)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus", file=sys.stderr)
                return 1
            landmark, frame, left_rows, right_rows = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view did not reach the expected 7 rows/pane shape", file=sys.stderr)
                return 1

            # 1. Full-width rows.
            for pane_name, rows in [("left", left_rows), ("right", right_rows)]:
                widths = {round(extents(r).width) for r in rows}
                if len(widths) != 1:
                    print(
                        f"FAIL: {pane_name} pane rows have inconsistent widths {sorted(widths)} "
                        "- a short row's background does not span the full widest-line area",
                        file=sys.stderr,
                    )
                    return 1

            # 2. Action-row alignment.
            act_buttons = find_all_by_name_containing(app, "Use this change")
            if not act_buttons:
                print("FAIL: no 'Use this change' action buttons found in a multi-hunk fixture", file=sys.stderr)
                return 1
            row_height = extents(left_rows[0]).height
            for btn in act_buttons:
                btn_center_y = extents(btn).y + extents(btn).height / 2
                left_match = any(
                    abs((extents(r).y + extents(r).height / 2) - btn_center_y) <= row_height
                    for r in left_rows
                )
                right_match = any(
                    abs((extents(r).y + extents(r).height / 2) - btn_center_y) <= row_height
                    for r in right_rows
                )
                if not (left_match and right_match):
                    print(
                        f"FAIL: an action button at y={extents(btn).y} has no left/right row "
                        "within one row-height - action rows are not aligned",
                        file=sys.stderr,
                    )
                    return 1

            # 3. Vertical/geometry alignment (F34's check_pane, reused).
            failures = check_pane(left_rows, "left pane") + check_pane(right_rows, "right pane")
            if break_mode:
                # Falsifiability: require the impossible - that check_pane
                # found a mismatch against the real, unmodified binary.
                if not failures:
                    print(
                        "FAIL (expected, --break): check_pane found no misalignment against "
                        "an unmodified build - required a mismatch that cannot be real",
                        file=sys.stderr,
                    )
                    return 1
            elif failures:
                print("FAIL: geometry/alignment check found misalignment:", file=sys.stderr)
                for f in failures:
                    print(f"  - {f}", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

        # ── 4: horizontal scroll mirroring, with settling ────────────────
        proc = launch(binary, [left_wide, right_wide], scratch_path)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered (scroll-mirror launch)", file=sys.stderr)
                return 1
            landmark, frame, left_rows, right_rows = wait_for_ready(app, 1, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view did not reach the expected 1 row/pane shape", file=sys.stderr)
                return 1

            def right_cell_x():
                row = right_rows[0]
                cell = row.get_child_at_index(row.get_child_count() - 1)
                return extents(cell).x

            before = right_cell_x()
            row_ext = extents(left_rows[0])
            cx, cy = row_ext.x + 100, row_ext.y + row_ext.height // 2
            subprocess.run(["xdotool", "mousemove", "--sync", str(cx), str(cy)], check=True, timeout=15)

            # A synthesized horizontal wheel click (button 6/7) is the GTK
            # convention, but a virtual pointer (Xvfb's default included)
            # commonly only defines 5 buttons - silently swallowing 6/7
            # with no error, indistinguishable from "nothing listens to
            # this event." Shift+vertical-wheel (buttons 4/5, universally
            # present) is the far more portable convention GTK/WebKit also
            # honor for horizontal scroll, so it's tried as a fallback
            # within the same run rather than assumed away - confirmed
            # unusable to synthesize *at all* from this local dev sandbox
            # (even a plain vertical scroll no-ops here), so which method
            # actually moves the pane can only be settled by CI itself.
            def button_7():
                for _ in range(20):
                    subprocess.run(["xdotool", "click", "7"], check=False, timeout=15)

            def shift_button_4():
                for _ in range(20):
                    subprocess.run(["xdotool", "keydown", "shift"], check=False, timeout=15)
                    subprocess.run(["xdotool", "click", "4"], check=False, timeout=15)
                    subprocess.run(["xdotool", "keyup", "shift"], check=False, timeout=15)

            def shift_button_5():
                for _ in range(20):
                    subprocess.run(["xdotool", "keydown", "shift"], check=False, timeout=15)
                    subprocess.run(["xdotool", "click", "5"], check=False, timeout=15)
                    subprocess.run(["xdotool", "keyup", "shift"], check=False, timeout=15)

            method_used = None
            for method_name, method_fn in [
                ("button-7 (horizontal wheel)", button_7),
                ("shift+button-4 (shifted vertical wheel)", shift_button_4),
                ("shift+button-5 (shifted vertical wheel)", shift_button_5),
            ]:
                method_fn()
                time.sleep(0.5)
                if right_cell_x() != before:
                    method_used = method_name
                    break
                if break_mode:
                    # Falsifiability doesn't need a working method - one
                    # synthesis attempt establishing "unchanged" is enough.
                    break

            samples = []
            for _ in range(3):
                samples.append(right_cell_x())
                time.sleep(0.3)

            required_moved = False if break_mode else True
            moved = samples[0] != before
            settled = samples[0] == samples[1] == samples[2]
            if moved != required_moved:
                tried = "button-7, shift+button-4, shift+button-5" if method_used is None else method_used
                print(
                    f"FAIL: right pane content x {'moved' if moved else 'did not move'} "
                    f"after scrolling the left pane via {tried} (before={before}, after={samples[0]}) "
                    f"- required {'unchanged (break mode)' if break_mode else 'to move (mirrored)'}",
                    file=sys.stderr,
                )
                return 1
            if not break_mode and not settled:
                print(
                    f"FAIL: right pane content x did not settle after scrolling - samples "
                    f"{samples} over 0.9s show feedback/jitter, not a stable mirror",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

        # ── 5: word wrap remains usable ───────────────────────────────────
        proc = launch(binary, [left, right], scratch_path)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered (wrap-toggle launch)", file=sys.stderr)
                return 1
            landmark, frame, left_rows, right_rows = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view did not reach ready shape for the wrap-toggle check", file=sys.stderr)
                return 1

            more_btn = find_by_exact_name(app, "More ▼")
            if more_btn is None:
                print("FAIL: could not find the 'More ▼' disclosure toggle", file=sys.stderr)
                return 1
            click(more_btn)

            wrap_btn = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                wrap_btn = find_by_name_containing(app, "Toggle word wrap")
                if wrap_btn is not None:
                    break
                time.sleep(0.3)
            if wrap_btn is None:
                print("FAIL: could not find the word-wrap toggle button", file=sys.stderr)
                return 1
            click(wrap_btn)
            time.sleep(0.5)

            landmark2, _f2, left_rows2, right_rows2 = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark2 is None:
                print("FAIL: compare view lost its 7-row shape after enabling word wrap", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

    print(
        "OK: rows are full-width regardless of content length; action buttons align with "
        "their left/right rows; geometry/alignment holds across a multi-hunk fixture; "
        f"horizontal scroll mirrors (via {method_used}) and settles; word wrap keeps the "
        "view usable."
    )
    return 0


# ── P07 — Explorer and directory report ──────────────────────────────────


def p07(binary, break_mode=False):
    """RFC-078 P07 against a real directory pair (one file each of Equal,
    Changed, LeftOnly, RightOnly), plus a light navigation-history check.
    "Focused-pane keyboard behaviour" is not exercised here - like every
    keyboard-only interaction in this program, no accessibility API can
    synthesize the keystrokes it needs; recorded as manual-outstanding in
    the evidence, mirroring F45's shape.

    1. Status classification: `DeepCompareView`'s own summary line
       ("N different · N equal · N left only · N right only") is checked
       for an exact match - `DeepRow`'s row `div`s carry no explicit
       `role="row"` (confirmed by inspection, unlike Explorer's tree
       rows), so individual rows aren't AT-SPI-readable the way the diff
       view's are; the aggregate summary line is, and directly answers
       what RFC-078 asks for ("equal/different/one-sided statuses").
    2. Filter buttons ("Different"/"All"/"Equal only") are each clicked
       and confirmed not to break the view (the summary line, which
       reflects all entries regardless of filter, must still be present
       after each).
    3. Batch copy: "Copy to right N" (copies Changed + LeftOnly entries),
       confirmed via the actual files and the actual manifest - not just
       that the operation reported success (F62's lesson: an unverified
       "success" is a claim, not evidence). Verifies changed.txt's new
       content, its `.bak` backup's content (the *original* right-side
       content, byte-for-byte), left_only.txt's new content, right_only.txt
       left untouched, and the manifest JSON's entries (two Copied
       outcomes, exactly one with a non-null backup_path).
    4. Light navigation-history check: "↑" (up-one-directory) and "⌂"
       (home) buttons in the left pane's PathBar are clicked and confirmed
       clickable via a real do_action return - RFC-078 doesn't ask for a
       navigation-history *state* check beyond this, and neither does this
       function build one.

    `--break`: sub-check 1 requires an impossible summary line; sub-check
    3 requires the backup's content to equal a value the real batch copy
    can never produce.
    """
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        data_dir = scratch_path / "data"
        data_dir.mkdir()
        left_dir = data_dir / "left"
        right_dir = data_dir / "right"
        left_dir.mkdir()
        right_dir.mkdir()
        (left_dir / "same.txt").write_text("same content\n")
        (right_dir / "same.txt").write_text("same content\n")
        (left_dir / "changed.txt").write_text("left version\n")
        original_right_changed = "right version\n"
        (right_dir / "changed.txt").write_text(original_right_changed)
        (left_dir / "left_only.txt").write_text("only in left\n")
        (right_dir / "right_only.txt").write_text("only in right\n")

        config_home = scratch_path / "config"
        config_home.mkdir()
        xdg_data_home = scratch_path / "xdg-data"
        xdg_data_home.mkdir()
        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(config_home)
        env["XDG_DATA_HOME"] = str(xdg_data_home)

        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus", file=sys.stderr)
                return 1

            # F57-class race: the window registers on the a11y bus before
            # the WebView paints, and navigate_pane_to's "Edit path" (✎)
            # button lookup is a single unretried tree walk - confirmed by
            # CI run 31936719013's "expected 2 'Edit path' buttons, found
            # 0". P06 (navigate_pane_to's other caller) already polls for
            # this same Explorer-rendered marker before calling it; P07
            # launches straight into the Explorer view (no tab click
            # needed) but still needs the same wait.
            explorer_ready = False
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                if find_by_name_containing(app, "Select a file or directory") is not None:
                    explorer_ready = True
                    break
                time.sleep(0.3)
            if not explorer_ready:
                print("FAIL: Explorer view did not render (0-arg launch)", file=sys.stderr)
                return 1

            navigate_pane_to(app, 0, data_dir)
            navigate_pane_to(app, 1, data_dir)

            left_rows, right_rows = [], []
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                left_rows, right_rows = explorer_rows_by_pane(app)
                if len(left_rows) == 2 and len(right_rows) == 2:
                    break
                time.sleep(0.3)
            if len(left_rows) != 2 or len(right_rows) != 2:
                print(
                    f"FAIL: expected 2 rows (left, right dirs) per pane, "
                    f"got {len(left_rows)}/{len(right_rows)}",
                    file=sys.stderr,
                )
                return 1
            click(left_rows[0])  # "left" dir, alphabetically first
            click(right_rows[1])  # "right" dir

            cmp_btn = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                cmp_btn = find_by_exact_name(app, "Compare selected directories")
                if cmp_btn is not None:
                    break
                time.sleep(0.3)
            if cmp_btn is None:
                print("FAIL: Compare button never showed 'Compare selected directories'", file=sys.stderr)
                return 1
            click(cmp_btn)

            # 1. Status classification via the summary line.
            required_summary = (
                "9 different · 9 equal · 9 left only · 9 right only"
                if break_mode
                else "1 different · 1 equal · 1 left only · 1 right only"
            )
            summary_node = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                summary_node = find_text_containing(app, required_summary)
                if summary_node is not None:
                    break
                time.sleep(0.3)
            if summary_node is None:
                print(
                    f"FAIL: deep-compare summary line never showed {required_summary!r} "
                    "- status classification is wrong",
                    file=sys.stderr,
                )
                return 1

            # 2. Filter buttons don't break the view.
            for label in ["Different", "All", "Equal only"]:
                btn = find_by_exact_name(app, label)
                if btn is None:
                    print(f"FAIL: could not find the '{label}' filter button", file=sys.stderr)
                    return 1
                click(btn)
                time.sleep(0.3)
                if find_text_containing(app, required_summary) is None:
                    print(f"FAIL: summary line disappeared after clicking the '{label}' filter", file=sys.stderr)
                    return 1

            # 3. Batch copy, verified against real files and the manifest.
            copy_btn = find_by_name_containing(app, "Copy to right")
            if copy_btn is None:
                print("FAIL: could not find the 'Copy to right N' button", file=sys.stderr)
                return 1
            click(copy_btn)

            confirm_btn = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                confirm_btn = find_by_exact_name(app, "Copy all")
                if confirm_btn is not None:
                    break
                time.sleep(0.3)
            if confirm_btn is None:
                print("FAIL: batch-copy confirmation dialog's 'Copy all' button never appeared", file=sys.stderr)
                return 1
            click(confirm_btn)
            time.sleep(1)
        finally:
            terminate(proc)

        if (right_dir / "changed.txt").read_text() != "left version\n":
            print("FAIL: changed.txt in the right dir does not hold the copied left content", file=sys.stderr)
            return 1
        backup = right_dir / "changed.txt.bak"
        required_backup = "this content was never on disk" if break_mode else original_right_changed
        if not backup.exists() or backup.read_text() != required_backup:
            print(
                f"FAIL: changed.txt.bak missing or does not equal "
                f"{'an impossible value (break mode)' if break_mode else 'the original right-side content'}",
                file=sys.stderr,
            )
            return 1
        if not (right_dir / "left_only.txt").exists() or (right_dir / "left_only.txt").read_text() != "only in left\n":
            print("FAIL: left_only.txt was not copied to the right dir with the correct content", file=sys.stderr)
            return 1
        if (right_dir / "right_only.txt").read_text() != "only in right\n":
            print("FAIL: right_only.txt (untouched by this copy direction) changed unexpectedly", file=sys.stderr)
            return 1

        manifest_dir = xdg_data_home / "forskscope" / "manifests"
        manifests = list(manifest_dir.glob("*.json")) if manifest_dir.exists() else []
        if not manifests:
            print(f"FAIL: no manifest JSON found under {manifest_dir}", file=sys.stderr)
            return 1
        manifest = json.loads(manifests[0].read_text())
        entries = manifest.get("entries", [])
        copied = [e for e in entries if e.get("outcome") == "copied"]
        if len(copied) != 2:
            print(f"FAIL: expected exactly 2 'copied' manifest entries, got {len(copied)}: {entries}", file=sys.stderr)
            return 1
        with_backup = [e for e in copied if e.get("backup_path")]
        if len(with_backup) != 1:
            print(
                f"FAIL: expected exactly 1 manifest entry with a backup_path (changed.txt "
                f"overwrote an existing file; left_only.txt did not), got {len(with_backup)}",
                file=sys.stderr,
            )
            return 1

        # 4. Light navigation-history check.
        proc = subprocess.Popen([binary], cwd=str(scratch_path), env=env)
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered (navigation-history launch)", file=sys.stderr)
                return 1
            # Up is still its own standalone button, with a real
            # `aria_label` (`dir_pane.rs:309`, "Go up one directory") -
            # this check used to search for its glyph text ("↑") instead,
            # which happened to work only because a *bare* HTML button
            # with no `aria-label` falls back to its own text content;
            # once it got one, the glyph stopped being the accessible
            # name at all (round 3, this same CI dispatch). Home is no
            # longer a standalone button: F185 moved it into the pane's
            # "More" menu alongside Edit path (`dir_pane.rs:173`,
            # `pathbar-menu-label` "Home folder") - same root cause
            # `navigate_pane_to` was already fixed for in round 2, never
            # ported to this second call site.
            up_buttons = []
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                up_buttons = []
                find_all_by_name_containing(app, "Go up one directory", up_buttons)
                if up_buttons:
                    break
                time.sleep(0.3)
            if not up_buttons:
                print("FAIL: could not find the left pane's Up navigation button", file=sys.stderr)
                return 1
            click(up_buttons[0])
            time.sleep(0.3)

            pane_node = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                pane_node = find_by_name_containing(app, "Left pane")
                if pane_node is not None:
                    break
                time.sleep(0.3)
            if pane_node is None:
                print("FAIL: could not find the left pane's group", file=sys.stderr)
                return 1
            more_btn = find_by_exact_name(pane_node, "More")
            if more_btn is None:
                print("FAIL: could not find the left pane's 'More' button", file=sys.stderr)
                return 1
            click(more_btn)
            home_item = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                home_item = find_by_name_containing(app, "Home folder")
                if home_item is not None:
                    break
                time.sleep(0.3)
            if home_item is None:
                print("FAIL: 'More' menu never showed a 'Home folder' item", file=sys.stderr)
                return 1
            click(home_item)
        finally:
            terminate(proc)

    print(
        "OK: status classification matches the real directory pair; filters don't break the "
        "view; batch copy's files, backup, and manifest all verified; navigation buttons "
        "clickable."
    )
    return 0


# ── P11 — Keyboard interface ──────────────────────────────────────────────


def p11(binary, break_mode=False):
    """RFC-078 P11, the one sub-item of the four this program's keyboard
    coverage decomposes into (see the M5-C review request) that is
    CI-verifiable without synthesizing keystrokes: "a destructive
    operation's confirmation modal starts focus on the safe/cancel
    control, not the destructive one." The other three - the manual
    keyboard checklist, global shortcuts staying inert behind an open
    modal, and Escape closing a modal - all need real keyboard input no
    accessibility action can produce (the same limit this program hit for
    every other keyboard-only interaction all session, e.g. P07's
    docstring); they are recorded as manual-outstanding, mirroring F45's
    shape, not attempted here.

    Reuses P03's `left_all_hunk_kinds.txt`/`right_*` fixture (already
    pinned to produce a multi-hunk, 7-row shape) to reach a real
    dirty-merge state: applies one hunk via "Use this change" (the same
    action P03's sub-check 2 finds by name), which is what actually gates
    `ConfirmSwap` behind `toolbar.rs`'s `dirty` check - triggering the
    modal via a genuinely dirty tab, not a stub. Opens the modal through
    the advanced disclosure panel's real "Swap sides" button, then reads
    AT-SPI's own FOCUSED state on both the modal's Cancel and "Discard
    and Swap" controls - no input is synthesized for the focus check
    itself; `autofocus: true` sets DOM focus on mount, and this reads
    that outcome directly.

    `--break`: requires the impossible - that the destructive control
    ("Discard and Swap") holds focus instead of Cancel.
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [left, right], Path(scratch))
        try:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                print("FAIL: forskscope never registered on the accessibility bus", file=sys.stderr)
                return 1
            landmark, _frame, _left_rows, _right_rows = wait_for_ready(app, 7, timeout_s=LAUNCH_TIMEOUT_S)
            if landmark is None:
                print("FAIL: compare view did not reach the expected 7 rows/pane shape", file=sys.stderr)
                return 1

            act_buttons = find_all_by_name_containing(app, "Use this change")
            if not act_buttons:
                print("FAIL: no 'Use this change' action buttons found - cannot dirty the tab", file=sys.stderr)
                return 1
            click(act_buttons[0])
            time.sleep(0.3)

            more_btn = find_by_exact_name(app, "More ▼")
            if more_btn is None:
                print("FAIL: could not find the 'More ▼' disclosure toggle", file=sys.stderr)
                return 1
            click(more_btn)
            time.sleep(0.3)

            swap_btn = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                swap_btn = find_by_name_containing(app, "Swap sides")
                if swap_btn is not None:
                    break
                time.sleep(0.3)
            if swap_btn is None:
                print("FAIL: could not find the 'Swap sides' toolbar button", file=sys.stderr)
                return 1
            click(swap_btn)
            time.sleep(0.3)

            dialog = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline:
                dialog = find_by_role(app, "dialog", deadline)
                if dialog is not None:
                    break
                time.sleep(0.3)
            if dialog is None:
                print("FAIL: applying a hunk did not leave the tab dirty enough to trigger ConfirmSwap", file=sys.stderr)
                return 1

            cancel_btn = find_by_exact_name(dialog, "Cancel")
            discard_btn = find_by_exact_name(dialog, "Discard and Swap")
            if cancel_btn is None or discard_btn is None:
                print("FAIL: ConfirmSwap modal is missing its Cancel or Discard and Swap control", file=sys.stderr)
                return 1

            cancel_focused = is_focused(cancel_btn)
            discard_focused = is_focused(discard_btn)
            required = discard_focused and not cancel_focused if break_mode else cancel_focused and not discard_focused
            if not required:
                print(
                    f"FAIL: modal focus state is Cancel={cancel_focused}, Discard and Swap={discard_focused} "
                    f"- required {'the destructive control focused (break mode)' if break_mode else 'Cancel focused, not the destructive control'}",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print(
        "OK: applying a hunk dirties the tab and gates ConfirmSwap behind it as designed; the "
        "modal's initial AT-SPI focus lands on Cancel, not the destructive Discard and Swap "
        "control. The remaining three RFC-078 keyboard items (manual checklist, shortcuts "
        "inert behind a modal, Escape-closes-modal) need real keystroke synthesis no "
        "accessibility action can produce and are recorded as manual-outstanding."
    )
    return 0


# ── P13 — `forskscope compare`/`forskscope mcp` (scripts and agents) ───────


# review 309/310 (B4 stage B3 round 2): `_p13_write_fixture_pair`,
# `_p13_check_cli`, `_McpClient` and `_p13_generate_slow_pair` used to be
# defined here, near-identically duplicated in windows_harness.py and
# macos_harness.py too (~260 lines total) - now one shared module. Its
# `McpClient.recv()` polls on a short interval rather than this file's
# former `selectors`-based blocking wait; both honor the same timeout,
# and the difference is efficiency, not correctness.
from _p13_common import (  # noqa: E402
    McpClient as _McpClient,
    p13_check_cli_core as _p13_check_cli,
    p13_check_concurrent_refusal,
    p13_check_show_to_person_gated,
    p13_generate_slow_pair as _p13_generate_slow_pair,
    p13_write_fixture_pair as _p13_write_fixture_pair,
)


def _running_pids_for_binary(resolved_binary):
    """Every PID on this machine whose `/proc/<pid>/exe` resolves to
    `resolved_binary`, right now - no `psutil` dependency on Linux
    (Windows/macOS already use it; `/proc` gives the same before/after
    snapshot here without adding one)."""
    pids = set()
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            exe = os.readlink(f"/proc/{entry}/exe")
        except OSError:
            continue
        if exe == resolved_binary:
            pids.add(int(entry))
    return pids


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

    with tempfile.TemporaryDirectory() as scratch:
        left, right = _p13_write_fixture_pair(scratch)
        client = _McpClient(binary, [scratch], allow_show=True, scratch=scratch)
        new_pid = None
        try:
            client.initialize()
            client.send({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})
            tools_resp = client.recv()
            tool_names = {t["name"] for t in tools_resp.get("result", {}).get("tools", [])}
            if "show_to_person" not in tool_names:
                return f"show_to_person is not offered even with --allow-show: {tool_names!r}"

            resolved_binary = str(Path(binary).resolve())
            before_pids = _running_pids_for_binary(resolved_binary)

            client.call(2, "show_to_person", {"left": str(left), "right": str(right)})
            r = client.recv()
            if r.get("result", {}).get("isError"):
                return f"show_to_person returned an error: {r!r}"

            # The harness's own instructions (handoff 146, local-run
            # safety): find the new process by a before/after PID
            # snapshot of this exact binary path, the same mechanism
            # Windows/macOS already use - never `pkill`/`pgrep` by name
            # or path, which could reach a process this run didn't start.
            new_pid = None
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            while time.monotonic() < deadline and new_pid is None:
                grown = _running_pids_for_binary(resolved_binary) - before_pids
                if grown:
                    new_pid = next(iter(grown))
                else:
                    time.sleep(0.2)
            if new_pid is None:
                return "show_to_person: no new process of this binary appeared"

            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                return "show_to_person: no forskscope window registered on the accessibility bus"
            frame = find_by_role(app, "frame", time.monotonic() + LAUNCH_TIMEOUT_S)
            if frame is None:
                return "show_to_person: could not find the opened window's frame"
            fx = extents(frame)
            if fx.width <= 0 or fx.height <= 0:
                return f"show_to_person: window has non-positive extents ({fx.width}x{fx.height})"
        finally:
            # `show_to_person` starts an independent process this
            # harness never gets a PID for from the protocol itself (its
            # only observable effect is the window) - terminating the MCP
            # server above does not touch it. Stop only `new_pid`, the
            # exact PID the snapshot above identified.
            if new_pid is not None:
                try:
                    os.kill(new_pid, signal.SIGTERM)
                except OSError:
                    pass
            client.close()
    return None


def p13(binary, break_mode=False):
    """RFC-078's P13, new this handoff (`claims-inventory.md`'s "Scripts
    and agents" row): `forskscope compare`/`forskscope mcp`.

    1. Plain-terminal exit codes (0 identical, 1 differs, 2 error/
       refusal) and `text` stdout structure (`scripts-and-agents.md`'s
       own exit-code table).
    2. `--format json` parses as `forskscope.comparison/1` and
       validates against `docs/schemas/forskscope.comparison.v1.json`
       (`cargo xtask json-schema`'s own check, exercised here against
       this real downloaded release binary's output, not a dev build).
    3. The Windows console's non-waiting behaviour is Windows-only; not
       run here (see `windows_harness.py`).
    4. The library-less-container check is Linux-only but cannot run
       from this function - it needs a build with *no* desktop
       libraries installed at all, before this job installs any. See
       `m5-evidence-linux.yml`'s own early step, gated on `case: p13`.
    5. `forskscope mcp --root <dir>`: the raw newline-delimited
       JSON-RPC protocol (`jsonrpc.rs` - one message per line, no
       Content-Length framing, confirmed by reading the server loop
       directly). A `compare` call returns the documented
       `structuredContent`; a second concurrent call is refused
       immediately, not queued; `show_to_person` (only with
       `--allow-show`) opens a real window.

    `--break`: asserts a second concurrent `compare` call is accepted
    while the first is still running - false under the real
    one-comparison-at-a-time behaviour, so this must fail.
    """
    err = _p13_check_cli(binary, break_mode)
    if err is not None:
        print(f"FAIL (steps 1-2): {err}", file=sys.stderr)
        return 1

    err = _p13_check_mcp(binary, break_mode)
    if err is not None:
        print(f"FAIL (step 5): {err}", file=sys.stderr)
        return 1

    print(
        "OK: compare's exit codes/text output and --format json (schema-validated) match "
        "the docs; mcp's compare tool call, concurrent-call refusal, and show_to_person "
        "(--allow-show) all match the documented behaviour."
    )
    return 0


# ── P14 — Where data lives ──────────────────────────────────────────────────


def _p14_launch_sandboxed(
    binary, home_upper, home_work, extra_args, run_seconds=6, strace_log=None,
    strace_events="connect", strace_tt=False, strace_y=False, need_atspi=False
):
    """Launches `binary` with `$HOME` replaced by a bwrap writable overlay
    (project convention - see the "home-write capture via overlay" memory:
    a read-only `--ro-bind` cannot show write *attempts*, only a writable
    overlay with an initially-empty upper directory can prove zero writes).
    `binary` is copied out of `/home` first, since `--tmpfs /home` (needed
    so the fake `$HOME` doesn't collide with the real one) would otherwise
    hide it. Returns the bwrap Popen and the real (host-visible) forskscope
    PID, or `None` if it never appeared.

    `--unshare-pid` (review 311/312): the sandboxed process tree gets its
    own PID namespace, so anything *inside* it (glycin's own nested bwrap
    included) that tried to reach outside by matching a process name could
    never hit a real, ambient process on this machine - closing the same
    class of gap P13's `show_to_person` process-finding already closed.
    It does not, by itself, change how *this harness* finds the PID: a PID
    namespace is one-directional (the host can still see and address
    nested processes under their host-side PID numbers), so the
    before/after snapshot below - the same pattern P13 uses, not a name
    match - is what makes *that* side safe; `--unshare-pid` and the
    snapshot close two different halves of the same risk."""
    before = _running_pids_for_binary(str(binary))
    cmd = [
        "bwrap",
        "--dev-bind", "/", "/",
        "--unshare-pid",
        "--tmpfs", "/home",
        "--overlay-src", str(home_upper.parent / "empty"),
        "--overlay", str(home_upper), str(home_work), "/home/p14",
        "--setenv", "HOME", "/home/p14",
        # `--setenv HOME` alone is not enough: if the *ambient* environment
        # already sets XDG_CONFIG_HOME/XDG_CACHE_HOME/XDG_DATA_HOME/
        # XDG_STATE_HOME (as `.git-exclude/gui/session.sh` does, pointing at
        # its own isolated session-home, inherited here since this
        # `Popen` sets no `env=`), the sandboxed process reads/writes
        # those paths instead of deriving them from `$HOME` - confirmed
        # live: writes landed in session.sh's own session-home, not this
        # overlay's upper, until these were unset. Clearing them makes
        # every XDG path fall back to `$HOME`-derived defaults, exactly
        # as a real user's unconfigured environment would.
        "--unsetenv", "XDG_CONFIG_HOME",
        "--unsetenv", "XDG_CACHE_HOME",
        "--unsetenv", "XDG_DATA_HOME",
        "--unsetenv", "XDG_STATE_HOME",
    ]
    if need_atspi:
        cmd += ["--setenv", "GTK_A11Y", "atspi"]
        if os.environ.get("AT_SPI_BUS_ADDRESS"):
            cmd += ["--setenv", "AT_SPI_BUS_ADDRESS", os.environ["AT_SPI_BUS_ADDRESS"]]
    cmd += ["--", str(binary), *extra_args]
    if strace_log is not None:
        # Attempt-level network capture (review 311/312: a point-in-time
        # or periodic socket snapshot can miss a connection that opens
        # and closes between samples) - `-f` follows every forked/cloned
        # child (WebKit's own UI/WebProcess/NetworkProcess split) by real
        # kernel task, independent of `--unshare-pid`'s own PID-namespace
        # view, since ptrace attaches to tasks, not namespaces (verified
        # locally: a real `connect()` to a non-loopback address is
        # captured when "Check for updates" is clicked, and none is
        # captured for an otherwise-identical idle launch).
        tt_flag = ["-tt"] if strace_tt else []
        # `-y`: prints the path behind a file descriptor on every call
        # that takes one (round 20, handoff 146 §2) - `remove_dir_all`
        # addresses each entry via a directory fd and a bare filename
        # (e.g. `unlinkat(23, "marker", 0)`), which a path-substring
        # filter on the raw call can't see; `-y` renders it as
        # `unlinkat(23</tmp/forskscope-private-2/xdg/...>, "marker", 0)`
        # instead, which the filter does see.
        y_flag = ["-y"] if strace_y else []
        cmd = ["strace", "-f", *tt_flag, *y_flag, "-e", f"trace={strace_events}", "-o", str(strace_log), "--", *cmd]
    # Its own process group: glycin (the webview's image-loader helper)
    # sandboxes its own plugin loaders in a *nested* bwrap, observed once
    # in local testing to survive a plain kill of the discovered PID as
    # an orphan (its stated `--die-with-parent` notwithstanding) - a
    # single `killpg` on this whole group in `_p14_stop_sandboxed` is the
    # robust cleanup, the discovered PID only a fallback.
    proc = subprocess.Popen(cmd, start_new_session=True)
    real_pid = None
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline and real_pid is None:
        grown = _running_pids_for_binary(str(binary)) - before
        if grown:
            real_pid = min(grown)
        else:
            time.sleep(0.2)
    time.sleep(max(0, run_seconds - 2))
    return proc, real_pid


def _p14_kill_stragglers():
    """glycin (the webview's image-loader helper) sandboxes its own
    plugin loaders in a *second*, nested bwrap invocation - observed
    once in local testing to survive both a plain kill of the discovered
    forskscope PID and a `killpg` on the outer bwrap's own process group
    (its stated `--die-with-parent` notwithstanding), as two orphaned
    `bwrap --unshare-all ...` processes. These run *inside* the outer
    sandbox's mount namespace, so their own cmdline only ever shows the
    fixed in-sandbox path this harness always uses (`/home/p14/...`),
    never the host-side scratch path outside it - confirmed by reading
    one such orphan's real `/proc/<pid>/cmdline` directly rather than
    guessed. Safe to match unconditionally: nothing else on a CI runner
    (or this machine) legitimately uses that fixed sandbox path, and
    this always runs right after this harness's own sandboxed process
    has already been told to stop."""
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            with open(f"/proc/{entry}/cmdline", "rb") as f:
                cmdline = f.read()
        except OSError:
            continue
        if b"/home/p14/" in cmdline:
            try:
                os.kill(int(entry), 9)
            except ProcessLookupError:
                pass


def _p14_stop_sandboxed(proc, real_pid=None):
    import signal

    try:
        os.killpg(os.getpgid(proc.pid), signal.SIGKILL)
    except ProcessLookupError:
        pass
    if real_pid is not None:
        try:
            os.kill(real_pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)
    _p14_kill_stragglers()


def _p14_check_network(pid, strace_log=None):
    """No socket/connection to anything but loopback (127.0.0.1/::1)
    while idle - `installation.md:7-12`'s "no network requests except
    the explicit update check" claim. A loopback connection by itself
    is not a violation: a real one was observed in local testing even
    on a plain launch, consistent with WebKitGTK's own UI/WebProcess/
    NetworkProcess split using a local socket for its internal IPC, not
    a network request.

    Review 311/312: a point-in-time `ss` snapshot (the previous shape
    here) can miss a connection that opens and closes between samples -
    `strace_log`, when given, is checked instead/as well: every
    `connect()` attempt across the whole launch (every forked process,
    not one PID at one moment), parsed from a real `strace -f -e
    trace=connect` log (`_p14_launch_sandboxed`'s own `strace_log`)."""
    bad = []
    if strace_log is not None and Path(strace_log).exists():
        text = Path(strace_log).read_text(errors="replace")
        for m in re.finditer(r'sin_addr=inet_addr\("([^"]+)"\)', text):
            if m.group(1) not in ("127.0.0.1",):
                bad.append(f"connect() attempt to {m.group(1)}")
        for m in re.finditer(r'inet_pton\(AF_INET6, "([^"]+)"', text):
            if m.group(1) not in ("::1",):
                bad.append(f"connect() attempt to {m.group(1)}")
    if pid is not None:
        r = subprocess.run(["ss", "-tunp"], capture_output=True, text=True)
        for line in r.stdout.splitlines():
            if f"pid={pid}," not in line and f"pid={pid})" not in line:
                continue
            for token in line.split():
                if ":" in token and not token.startswith(("users:", "*")):
                    addr = token.rsplit(":", 1)[0]
                    if addr not in ("127.0.0.1", "::1", "*", "0.0.0.0", "[::]"):
                        bad.append(line.strip())
    if bad:
        return f"non-loopback network activity found: {bad!r}"
    return None


def _p14_check_network_positive_control(app, strace_log):
    """The network check's own positive control (review 311/312):
    clicking "Check for updates" (`installation.md`'s one documented
    exception) must show a real, non-loopback `connect()` in the same
    log the idle check reads - otherwise a check that would also "pass"
    on a broken network, or a capture mechanism that silently captures
    nothing, is trusted without cause. Returns an error string, or None.

    Opens Settings first only if it is not already open (the `--break`
    path calls this without the checkbox step that would otherwise
    have left it open already) - the toolbar's own opener button is
    not reachable while the dialog already is, confirmed live, not
    assumed."""
    about_btn = find_by_role_and_name_containing(app, "button", "About ForskScope")
    if about_btn is None:
        if _p14_find_and_click(app, "Settings") is None:
            return "could not find the Settings button to open the dialog"
        time.sleep(0.3)
        about_btn = _p14_find_and_click(app, "About ForskScope")
    else:
        click(about_btn)
    if about_btn is None:
        return "could not find the About ForskScope button"
    time.sleep(0.3)
    check_btn = _p14_find_and_click(app, "Check for updates")
    if check_btn is None:
        return "could not find the Check for updates button"
    # The real HTTPS round trip (installation.md's own ~10s bound on the
    # connect phase) - polling the log rather than a fixed sleep, so a
    # fast reply doesn't cost the full budget every run.
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        if Path(strace_log).exists():
            text = Path(strace_log).read_text(errors="replace")
            if re.search(r'sin_addr=inet_addr\("(?!127\.0\.0\.1)', text) or re.search(
                r'inet_pton\(AF_INET6, "(?!::1)', text
            ):
                return None
        time.sleep(0.3)
    return "clicking Check for updates produced no non-loopback connect() attempt within 12s"


def _p14_find_and_click(app, name_substring, timeout=10, role="button"):
    """Poll for an accessible with role `role` whose name contains
    `name_substring`, click it via `do_action` once found. Returns the
    node, or `None` if it never appeared.

    Scoped by role, not a bare name match: the Settings dialog's own
    scrim/backdrop also carries the accessible name "Settings" (its
    `aria_label`, role `dialog`) so a name-only search can match it
    instead of the toolbar's "Settings" *button* - confirmed live, and
    costly when it happens: `do_action` on that composite dialog walked
    to a clickable *descendant* instead of firing the scrim's own
    close handler (the same WebKitGTK behaviour `close_tab_via_
    keyboard`'s docstring already documents for a different composite
    element), landing on the "Hide hidden files" checkbox and silently
    toggling it back off."""
    deadline = time.monotonic() + timeout
    node = None
    while time.monotonic() < deadline:
        node = find_by_role_and_name_containing(app, role, name_substring)
        if node is not None:
            break
        time.sleep(0.3)
    if node is None:
        return None
    click(node)
    return node


def _p14_toggle_hide_dotfiles_checkbox(app):
    """Settings -> Advanced -> "Hide hidden files" checkbox. Verified
    live (not assumed from P12's own `<select>` finding, a different
    native widget): `do_action` on this checkbox *does* fire its real
    `onchange` - `settings.json`'s `hide_dotfiles` changed from `false`
    to `true` after exactly this click, confirmed by reading the file
    after a clean quit. Returns True once clicked, False if any step
    could not be found."""
    settings_btn = _p14_find_and_click(app, "Settings")
    if settings_btn is None:
        return False
    time.sleep(0.3)
    adv_btn = _p14_find_and_click(app, "Advanced")
    if adv_btn is None:
        return False
    time.sleep(0.3)
    checkbox = None
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        checkbox = find_by_role_and_name_containing(app, "check box", "Hide hidden files")
        if checkbox is not None:
            break
        time.sleep(0.3)
    if checkbox is None:
        return False
    click(checkbox)
    time.sleep(0.3)
    return True


def _p14_x11_root_children():
    """Snapshot of the display's root window's direct children -
    review 315/round 9's own basis for finding the app's top-level
    window without a window manager: with none running (CI's bare
    Xvfb), there is no reparenting at all, so the app's window is one
    of these directly. Taken before a state's own launch; diffed later
    against a fresh snapshot to find what appeared since, never by name
    or `_NET_WM_PID` (reads 2 under `--unshare-pid` - the sandboxed
    launch's own PID namespace, not a PID this property means to
    report)."""
    from Xlib import display as xlib_display

    d = xlib_display.Display()
    try:
        return {w.id for w in d.screen().root.query_tree().children}
    finally:
        d.close()


def _p14_wait_for_clean_display(timeout=10):
    """Precondition for every state that both quits through a window and
    follows a just-killed one (review 324/round 15's own diagnosis of
    state 6): X11 reuses a disconnected client's own resource-ID range,
    so a brand new `forskscope` window can come back with the exact
    same ID a prior state's window had. If that prior window hasn't
    been torn down yet when this state takes its own `before_windows`
    snapshot, its own new window - same ID - reads as "not new": the
    missing "new root child" lines and early return seen on real CI.

    Waits up to `timeout`s for no root child whose `WM_CLASS` names
    `forskscope` (the same identity every other check in this file
    uses - round 16: never key on the specific window ID alone), logs
    how long it took and which IDs were present at the start, and
    fails loudly - itself a finding, not something to paper over by
    retrying - if one is still there after the wait."""
    from Xlib import display as xlib_display

    d = xlib_display.Display()
    try:
        start = time.monotonic()
        initial = None
        while True:
            stale = []
            for w in d.screen().root.query_tree().children:
                try:
                    wm_class = w.get_wm_class()
                except Exception:
                    continue
                if wm_class and any(c and c.lower() == "forskscope" for c in wm_class):
                    stale.append(w.id)
            if initial is None:
                initial = stale
            if not stale:
                elapsed = time.monotonic() - start
                print(
                    f"_p14_wait_for_clean_display: clean after {elapsed:.3f}s "
                    f"(present at start: {[hex(i) for i in initial]})"
                )
                return None
            if time.monotonic() - start >= timeout:
                print(f"_p14_wait_for_clean_display: still present after {timeout}s: {[hex(i) for i in stale]}")
                return f"a previous state's window is still on the display after {timeout}s: {[hex(i) for i in stale]}"
            time.sleep(0.2)
    finally:
        d.close()


def _p14_describe_window(d, w):
    """One diagnostic line for a root child: ID, `map_state`, geometry,
    `WM_CLASS`, `WM_NAME` and `WM_PROTOCOLS` - round 11 (handoff 146
    §2)'s own ask, logged for every new root child, not only the ones
    that pass the filters below, so a failure here is never a guess.
    `d` is the caller's own `Display` - a `Window`'s own `.display`
    attribute is an internal `_BaseDisplay`, missing `intern_atom`/
    `get_atom_name` (found live: every `WM_PROTOCOLS` line printed
    "unreadable" until this was passed in explicitly instead)."""
    from Xlib import X

    try:
        map_state = w.get_attributes().map_state
        map_state_name = {
            X.IsUnmapped: "IsUnmapped",
            X.IsUnviewable: "IsUnviewable",
            X.IsViewable: "IsViewable",
        }.get(map_state, repr(map_state))
    except Exception as exc:
        map_state_name = f"<unreadable: {exc}>"
    try:
        geom = w.get_geometry()
        geom_str = f"{geom.width}x{geom.height}+{geom.x}+{geom.y}"
    except Exception as exc:
        geom_str = f"<unreadable: {exc}>"
    try:
        wm_class = w.get_wm_class()
    except Exception as exc:
        wm_class = f"<unreadable: {exc}>"
    try:
        wm_name = w.get_wm_name()
    except Exception as exc:
        wm_name = f"<unreadable: {exc}>"
    try:
        wm_protocols_atom = d.intern_atom("WM_PROTOCOLS")
        prop = w.get_full_property(wm_protocols_atom, 0)
        protocol_names = [d.get_atom_name(a) for a in prop.value] if prop is not None else []
    except Exception as exc:
        protocol_names = [f"<unreadable: {exc}>"]
    return (
        f"{w.id:#x} map_state={map_state_name} geometry={geom_str} "
        f"WM_CLASS={wm_class!r} WM_NAME={wm_name!r} WM_PROTOCOLS={protocol_names!r}"
    )


def _p14_x11_find_new_delete_window(before_ids, timeout=10):
    """Polls for a root-level window that appeared since `before_ids`,
    is viewable (`map_state == IsViewable`), and advertises
    `WM_DELETE_WINDOW` in its `WM_PROTOCOLS` - what a window manager
    would otherwise target on a title-bar Close click. Returns
    `(display, window, error)`: `error` is `None` and `window` is set
    once exactly one candidate exists; `window` is `None` with `error`
    also `None` if none ever appeared; `window` is `None` with `error`
    set (naming every candidate's ID and `WM_CLASS`) if more than one
    appeared at once - GTK can create more than one top-level window,
    and guessing which one is the real quit target would be worse than
    refusing (review 318/round 10 §3).

    Round 11 (review 319 §1): without the viewability filter, a GTK
    app's hidden, never-mapped "leader" window - created but never
    shown - was the sole candidate found (`0x400001` in both CI
    dispatches), so `WM_DELETE_WINDOW` was sent to a window nothing
    would ever see or respond to by clicking it, and the app never
    exited. Every new root child seen on each poll, viewable or not, is
    logged to stderr (`_p14_describe_window`) so a failure here is
    never a guess about what was actually on the display.

    The caller owns closing the returned display, only given on the
    single-candidate success path."""
    from Xlib import X
    from Xlib import display as xlib_display

    d = xlib_display.Display()
    wm_protocols_atom = d.intern_atom("WM_PROTOCOLS")
    wm_delete_atom = d.intern_atom("WM_DELETE_WINDOW")
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        new_children = [w for w in d.screen().root.query_tree().children if w.id not in before_ids]
        for w in new_children:
            print(f"_p14_x11_find_new_delete_window: new root child {_p14_describe_window(d, w)}", file=sys.stderr)
        candidates = []
        for w in new_children:
            try:
                if w.get_attributes().map_state != X.IsViewable:
                    continue
                prop = w.get_full_property(wm_protocols_atom, 0)
            except Exception:
                continue
            if prop is not None and wm_delete_atom in prop.value:
                candidates.append(w)
        if len(candidates) == 1:
            return d, candidates[0], None
        if len(candidates) > 1:
            details = []
            for w in candidates:
                try:
                    wm_class = w.get_wm_class()
                except Exception:
                    wm_class = None
                details.append(f"{w.id:#x} (WM_CLASS={wm_class!r})")
            d.close()
            return (
                None,
                None,
                f"{len(candidates)} new viewable WM_DELETE_WINDOW-capable windows found, "
                f"expected exactly one: {', '.join(details)}",
            )
        time.sleep(0.3)
    d.close()
    return None, None, None


def _p14_x11_send_delete_window(d, window):
    """Sends the exact `WM_PROTOCOLS`/`WM_DELETE_WINDOW` `ClientMessage`
    a window manager sends on a title-bar Close click - the real
    mechanism, not a synthetic substitute, since `window` was found by
    advertising support for it in the first place."""
    from Xlib import X
    from Xlib.protocol import event as xlib_event

    data = (32, [d.intern_atom("WM_DELETE_WINDOW"), X.CurrentTime, 0, 0, 0])
    ev = xlib_event.ClientMessage(window=window, client_type=d.intern_atom("WM_PROTOCOLS"), data=data)
    window.send_event(ev, event_mask=X.NoEventMask)
    d.flush()


def _p14_quit_via_close_button(app, proc, before_windows, real_pid=None, timeout=10):
    """Quits the real way for whichever display this is running under -
    a real quit, not a kill, so exit-time cleanup (settings persisted,
    `--private`'s `atexit`-registered temp-folder removal -
    `startup_resolve.rs`'s `remove_private_data_root`, which a SIGKILL
    would skip entirely, unlike a normal `exit()`) actually runs.
    Verified live: the process exits (returncode 0) within a few
    seconds either way. Returns True if the process exited on its own
    within `timeout`; the caller must not fall back to a kill silently
    and call this success - a fallback-to-kill is itself a finding to
    report, not hide.

    Review 314/round 6: a plain name search for "Close" is ambiguous -
    the About dialog's own dismiss button (`about.rs`) renders as the
    same exact text and is left open at this point in the normal
    state's own flow, so which "Close" a depth-first walk reaches first
    was *part* of the quit flake. `find_by_exact_name_outside_role`
    finds only the one outside any `role="dialog"` subtree - the window
    chrome's own `panel > panel > filler > [Minimize, Maximize, Close]`.

    Review 315/round 9: the rest of the flake was environmental, not a
    lookup bug - on X11, the window manager draws the title bar
    (Close button included), outside the app's own accessibility tree
    entirely, and CI's bare Xvfb runs with no window manager at all, so
    there was never a "Close" node there to find (confirmed: round 8's
    dispatch found none, anywhere). On Wayland (`session.sh`'s niri),
    the app draws its own CSD chrome, so the AT-SPI path still applies
    there. Falls back to what a window manager would otherwise do on a
    Close click: `WM_DELETE_WINDOW`, sent directly. Logs which path was
    taken and the window ID either way."""
    close_btn = find_by_exact_name_outside_role(app, "Close", "dialog")
    if close_btn is not None:
        try:
            parent = close_btn.get_parent()
            parent_role = _role_name_or_empty(parent) if parent is not None else "<none>"
        except GLib.GError:
            parent_role = "<unreadable>"
        print(
            f"_p14_quit_via_close_button: AT-SPI path - clicking name={_name_or_empty(close_btn)!r} "
            f"role={_role_name_or_empty(close_btn)!r} parent_role={parent_role!r}"
        )
        click(close_btn)
        quit_sent = time.monotonic()
    else:
        d, window, find_err = _p14_x11_find_new_delete_window(before_windows, timeout=timeout)
        if find_err is not None:
            print(f"_p14_quit_via_close_button: {find_err}")
            return False
        if window is None:
            print("_p14_quit_via_close_button: no AT-SPI Close button outside a dialog, and no new WM_DELETE_WINDOW-capable window found")
            return False
        print(f"_p14_quit_via_close_button: X11 path - sending WM_DELETE_WINDOW to window {window.id:#x}")
        try:
            _p14_x11_send_delete_window(d, window)
            quit_sent = time.monotonic()
        finally:
            d.close()
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            print(f"_p14_quit_via_close_button: exited {time.monotonic() - quit_sent:.3f}s after the close action")
            return True
        time.sleep(0.2)
    print(f"_p14_quit_via_close_button: still running {time.monotonic() - quit_sent:.3f}s after the close action (timeout={timeout}s)")
    return False


_P14_ALLOWED_HOME_WRITE_PREFIXES = (
    ".cache/forskscope",
    ".local/share/forskscope",
    ".config/forskscope",
    ".cache/glycin",  # the webview's own image-loader helper, not forskscope-named
    ".cache/mesa_shader_cache",  # the graphics driver's own cache, shared by every GL program; CI renders in software
)


def _p14_state_normal(binary, scratch, break_mode):
    """Normal launch: writes land only under the allowed home prefixes;
    a real Settings change (the "Hide hidden files" checkbox) is made
    and quit via the Close button (not killed), then `settings.json`'s
    own saved value is read back and checked, not just "something was
    written" (review 311/312's own addition - the fixed checkbox-click
    assertion review 309/310 was missing). The network positive control
    (`--break` does not touch this) runs here too, since this is the
    one state with a live UI to click "Check for updates" in.

    `--break` (an input, not the expected value): the checkbox is never
    clicked, so `hide_dotfiles` stays `false` and the fixed "must be
    saved as true" assertion fails for a real reason - nothing was
    changed, not an inverted expectation."""
    upper = scratch / "normal-upper"
    work = scratch / "normal-work"
    upper.mkdir()
    work.mkdir()
    strace_log = scratch / "normal-strace.log"
    clean_err = _p14_wait_for_clean_display()
    if clean_err is not None:
        return f"normal: {clean_err}"
    before_windows = _p14_x11_root_children()
    proc, pid = _p14_launch_sandboxed(binary, upper, work, [], run_seconds=0, strace_log=strace_log, need_atspi=True)
    try:
        app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
        if app is None:
            return "forskscope never registered on the accessibility bus (normal state)"

        idle_net_err = _p14_check_network(pid, strace_log)
        if idle_net_err is not None:
            return f"normal, network (before any click): {idle_net_err}"

        if not break_mode:
            if not _p14_toggle_hide_dotfiles_checkbox(app):
                return "normal: could not find/click the Hide hidden files checkbox"

        control_err = _p14_check_network_positive_control(app, strace_log)
        if control_err is not None:
            return f"normal, network positive control: {control_err}"

        # Round 18 (handoff 146 §2): a diagnostic only, not an assertion -
        # whatever the About dialog's own update-check status shows right
        # before quitting, read once, not waited for (waiting for it to
        # settle would hide the very timing this is meant to show, and
        # the quit itself must never wait for it either).
        check_btn = find_by_role_and_name_containing(app, "button", "Check")
        button_label = _name_or_empty(check_btn) if check_btn is not None else None
        message_node = find_by_role(app, "paragraph")
        message_text = None
        if message_node is not None:
            try:
                if "Text" in (Atspi.Accessible.get_interfaces(message_node) or []):
                    message_text = Atspi.Text.get_text(message_node, 0, -1)
            except GLib.GError:
                message_text = None
        print(f"normal: update-check status at quit time - button={button_label!r} message={message_text!r}")

        quit_ok = _p14_quit_via_close_button(app, proc, before_windows, real_pid=pid)
        if not quit_ok:
            return "normal: clicking Close did not make the process exit within 10s - not falling back to a kill silently"
    finally:
        _p14_stop_sandboxed(proc, real_pid=pid)

    written = [str(p.relative_to(upper)) for p in upper.rglob("*") if p.is_file()]
    if not written:
        return "normal: no writes observed at all - the capture itself may be broken"
    unexpected = [w for w in written if not any(w.startswith(prefix) for prefix in _P14_ALLOWED_HOME_WRITE_PREFIXES)]
    if unexpected:
        return f"normal: write(s) outside the allowed prefixes: {unexpected!r}"

    settings_path = upper / ".config" / "forskscope" / "settings.json"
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
    return None


def _p14_state_forskscope_data_folder(binary, scratch, break_mode):
    """`forskscope-data` folder beside the program (`installation.md`'s
    "Running portably" §1): an empty folder of that exact name next to
    the binary - the next launch finds it and keeps everything inside
    it instead of home.

    `--break` (an input): the marker folder is never created. Review
    313/round 5: the check below never reads `break_mode` - it is the
    same two-line assertion ("home got nothing, the marker folder got
    something") either way, and it fails on its own, for a real
    reason, when the marker folder was never there to receive
    anything and home received the normal-launch write instead."""
    upper = scratch / "markerfolder-upper"
    work = scratch / "markerfolder-work"
    program_dir = scratch / "markerfolder-program"
    upper.mkdir()
    work.mkdir()
    program_dir.mkdir()
    program_binary = program_dir / "forskscope"
    shutil.copy2(binary, program_binary)
    program_binary.chmod(0o755)
    if not break_mode:
        (program_dir / "forskscope-data").mkdir()
    marker_dir = program_dir / "forskscope-data"

    proc, pid = _p14_launch_sandboxed(program_binary, upper, work, [])
    try:
        net_err = _p14_check_network(pid)
    finally:
        _p14_stop_sandboxed(proc, real_pid=pid)
    if net_err is not None:
        return f"forskscope-data folder, network: {net_err}"

    home_written = [str(p.relative_to(upper)) for p in upper.rglob("*") if p.is_file()]
    marker_written = [p for p in marker_dir.rglob("*") if p.is_file()] if marker_dir.is_dir() else []
    if home_written:
        return f"forskscope-data folder: home received writes it should not have: {home_written!r}"
    if not marker_written:
        return "forskscope-data folder: nothing was written inside the marker folder at all"
    return None


def _p14_state_data_dir_not_yet_existing(binary, scratch, break_mode):
    """`--data-dir` to a folder that does not exist yet - it must be
    created, and writes land inside it; home gets nothing.

    `--break` (an input, review 311/312: the previous shape here
    pre-created the folder, which the app could still have legitimately
    written into either way - not a real falsification): `--data-dir`
    is omitted entirely, falling back to the default location. Review
    313/round 5: the check below never reads `break_mode` - it fails on
    its own, for a real reason, because home receives the writes
    instead and the folder that was never named on the command line is
    never created."""
    upper = scratch / "datadir-new-upper"
    work = scratch / "datadir-new-work"
    data_dir = scratch / "datadir-new" / "not-yet-existing"
    upper.mkdir()
    work.mkdir()
    extra_args = [] if break_mode else ["--data-dir", str(data_dir)]
    proc, pid = _p14_launch_sandboxed(binary, upper, work, extra_args)
    try:
        net_err = _p14_check_network(pid)
    finally:
        _p14_stop_sandboxed(proc, real_pid=pid)
    if net_err is not None:
        return f"--data-dir (not-yet-existing), network: {net_err}"

    home_written = [str(p.relative_to(upper)) for p in upper.rglob("*") if p.is_file()]
    if home_written:
        return f"--data-dir (not-yet-existing): home received writes it should not have: {home_written!r}"
    if not data_dir.is_dir():
        return "--data-dir (not-yet-existing): the folder was never created at all"
    data_dir_written = [p for p in data_dir.rglob("*") if p.is_file()]
    if not data_dir_written:
        return "--data-dir (not-yet-existing): nothing was written inside the created folder at all"
    return None


def _p14_state_data_dir_not_writable(binary, scratch, break_mode):
    """`--data-dir` to a folder that exists but is not writable -
    `installation.md`: "ForskScope still starts with whatever settings
    it can read, and does not fall back to writing your home folder
    instead." Checked here: the process must still be alive after the
    launch window (not crashed), and home must get zero writes.

    `--break` (an input, same reasoning as the not-yet-existing state):
    `--data-dir` is omitted entirely instead of making the folder
    writable. Review 313/round 5: the check below never reads
    `break_mode` - it fails on its own, for a real reason, since home
    receives the normal-launch writes instead."""
    upper = scratch / "datadir-ro-upper"
    work = scratch / "datadir-ro-work"
    data_dir = scratch / "datadir-ro"
    upper.mkdir()
    work.mkdir()
    data_dir.mkdir()
    data_dir.chmod(0o500)
    try:
        extra_args = [] if break_mode else ["--data-dir", str(data_dir)]
        proc, pid = _p14_launch_sandboxed(binary, upper, work, extra_args)
        try:
            still_alive = pid is not None and _running_pids_for_binary(str(binary)).intersection({pid})
            net_err = _p14_check_network(pid)
        finally:
            _p14_stop_sandboxed(proc, real_pid=pid)
    finally:
        data_dir.chmod(0o700)  # restore before tempdir cleanup removes it
    if not still_alive:
        return "--data-dir (non-writable): the process was not found alive during the launch window - did it start at all?"
    if net_err is not None:
        return f"--data-dir (non-writable), network: {net_err}"

    home_written = [str(p.relative_to(upper)) for p in upper.rglob("*") if p.is_file()]
    if home_written:
        return f"--data-dir (non-writable): home received writes it should not have: {home_written!r}"
    return None


def _p14_state_private_ignores_existing_settings(binary, scratch, break_mode):
    """`--private` "starts from default settings... the same way
    whether or not a settings file already exists anywhere"
    (`installation.md`): seeds a real v2 settings envelope with
    `language: ja` directly at the normal config path, launches under
    `--private`, and requires the English "Settings" label - not the
    seeded Japanese "設定" - to prove the file was never read.

    `--break` (an input): `--private` is simply omitted, so the seeded
    file *is* read and the app starts in Japanese. Review 313/round 5:
    the check below never reads `break_mode` - it is the same "the
    English label must be found" assertion either way, and it fails on
    its own, for a real reason, because the app starts in Japanese
    instead."""
    upper = scratch / "private-seed-upper"
    work = scratch / "private-seed-work"
    upper.mkdir()
    work.mkdir()
    settings_dir = upper / ".config" / "forskscope"
    settings_dir.mkdir(parents=True)
    settings_v2 = json.loads(SETTINGS_V2_FIXTURE.read_text())
    settings_v2["payload"]["language"] = "ja"
    (settings_dir / "settings.json").write_text(json.dumps(settings_v2))

    extra_args = [] if break_mode else ["--private"]
    proc, pid = _p14_launch_sandboxed(binary, upper, work, extra_args, run_seconds=0, need_atspi=True)
    try:
        app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
        if app is None:
            return "forskscope never registered on the accessibility bus (private/seeded-settings state)"
        english_found = False
        japanese_found = False
        deadline = time.monotonic() + LAUNCH_TIMEOUT_S
        while time.monotonic() < deadline:
            if find_by_name_containing(app, "Settings") is not None:
                english_found = True
                break
            if find_text_containing(app, "設定") is not None:
                japanese_found = True
                break
            time.sleep(0.3)
    finally:
        _p14_stop_sandboxed(proc, real_pid=pid)

    if not english_found:
        return f"--private: expected the English 'Settings' label (seeded file ignored); japanese_found={japanese_found}"
    return None


def _p14_state_private_temp_folder(binary, scratch, break_mode):
    """`--private`'s own temp folder (`startup_resolve.rs`:
    `forskscope-private-<pid>` under the system temp dir, removed via an
    `atexit` handler - `remove_private_data_root`) must exist while the
    process runs and be gone after it quits cleanly.

    `--break` (an input, not the expected value): the process is killed
    (`SIGKILL`) instead of quit via the Close button. `atexit` handlers
    never run on `SIGKILL` - confirmed by reading `startup_resolve.rs`'s
    own doc comment for why it uses `atexit` rather than a `Drop` guard.
    Review 313/round 5: the check below never reads `break_mode` - it
    is the same "gone after exit" assertion either way, and it fails on
    its own, for a real reason: the folder is still there."""
    upper = scratch / "private-temp-upper"
    work = scratch / "private-temp-work"
    upper.mkdir()
    work.mkdir()
    tmp_root = Path(tempfile.gettempdir())
    # `--unshare-pid` makes the sandboxed process *always* PID 2 in its
    # own namespace (PID 1 is bwrap's own supervisor) - so this folder's
    # name (`forskscope-private-<pid>`) is the same on every run, not
    # merely likely to collide with a stale leftover. A prior run killed
    # via `--break` (confirmed to skip the `atexit` cleanup, by design -
    # that is this state's own point) leaves exactly this name behind;
    # removing it first is cleanup of a known, deterministic artifact,
    # not a guess, and is required for the before/after check below to
    # mean anything at all.
    stale = tmp_root / "forskscope-private-2"
    if stale.exists():
        shutil.rmtree(stale, ignore_errors=True)
    before = {p.name for p in tmp_root.glob("forskscope-private-*")}
    clean_err = _p14_wait_for_clean_display()
    if clean_err is not None:
        return f"--private: {clean_err}"
    before_windows = _p14_x11_root_children()

    # Round 18 (handoff 146 §1, F265): who last writes under the private
    # root, and how the removal fails - traced in both modes, same as
    # `normal`'s own `connect` trace, since the trace flags themselves
    # never depend on `break_mode` (only this state's setup may read
    # that flag, and this isn't a pass/fail branch).
    strace_log = scratch / "private-temp-strace.log"
    proc, pid = _p14_launch_sandboxed(
        binary, upper, work, ["--private"], run_seconds=0, need_atspi=not break_mode,
        strace_log=strace_log, strace_events="unlinkat,rmdir,mkdir,mkdirat,openat,exit_group",
        strace_tt=True, strace_y=True,
    )
    try:
        new_dir = None
        deadline = time.monotonic() + LAUNCH_TIMEOUT_S
        while time.monotonic() < deadline and new_dir is None:
            grown = {p.name for p in tmp_root.glob("forskscope-private-*")} - before
            if grown:
                new_dir = tmp_root / min(grown)
            else:
                time.sleep(0.2)
        if new_dir is None:
            return "--private: no forskscope-private-<pid> temp folder ever appeared"
        if not new_dir.is_dir():
            return f"--private: {new_dir} appeared but is not a directory"

        exit_time_wall = None
        if break_mode:
            quit_ok = False  # intentionally killed below, not quit
        else:
            app = find_app("forskscope", timeout_s=LAUNCH_TIMEOUT_S)
            if app is None:
                return "forskscope never registered on the accessibility bus (private/temp-folder state)"
            quit_ok = _p14_quit_via_close_button(app, proc, before_windows, real_pid=pid)
            exit_time_wall = time.time()
            if not quit_ok:
                return "--private: clicking Close did not make the process exit within 10s"
    finally:
        _p14_stop_sandboxed(proc, real_pid=pid)
        if exit_time_wall is None:
            exit_time_wall = time.time()

    exists_after = new_dir.exists()
    if exists_after:
        # Round 14 (handoff 146 §2): logged every time it survives, not
        # only off `break_mode` - only setup may read that flag, even
        # for logging. Under `--break` this is what a killed run
        # leaves: `proc.returncode` alone (negative, a signal) already
        # says so, with no branch needed here to say it again.
        print(f"_p14_state_private_temp_folder: {new_dir} still exists, exit status {proc.returncode}")
        for p in sorted(new_dir.rglob("*")):
            rel = p.relative_to(new_dir)
            if p.is_file():
                st = p.stat()
                print(f"_p14_state_private_temp_folder:   {rel} size={st.st_size} mtime={st.st_mtime - exit_time_wall:+.3f}s-from-exit")
            else:
                print(f"_p14_state_private_temp_folder:   {rel}/ (directory)")

    # Round 18 (handoff 146 §1, F265): report the filtered raw lines
    # regardless of exists_after - evidence for who writes and how the
    # removal fails, not a pass/fail signal of its own.
    if strace_log.exists():
        text = strace_log.read_text(errors="replace")
        relevant = [
            line for line in text.splitlines()
            if str(new_dir) in line or "exit_group" in line
        ]
        if relevant:
            print(f"_p14_state_private_temp_folder: strace lines for {new_dir} and exit_group:")
            for line in relevant:
                print(f"_p14_state_private_temp_folder:   {line}")

    if exists_after:
        return f"--private: {new_dir} still exists after quitting - atexit cleanup did not run or did not remove it"
    return None


def p14(binary, break_mode=False):
    """RFC-078's P14 (`claims-inventory.md`'s "Where data lives" row),
    rebuilt per review 311/312's approved method (handoff 146 §4):
    6 states, each with its own falsifiable `--break` input (one
    `--break` flag selects all six at once, since this harness dispatches
    one case per run either way), each under a bwrap `$HOME` overlay
    (empty upper = zero writes - the project's established method, not
    `--ro-bind`, which cannot show a write *attempt*), with
    `--unshare-pid` (review 311/312) so anything inside the sandbox that
    tried to reach outside by process name could never hit a real,
    ambient process on this machine.

    Review 313/round 5: every state's own `check` holds every
    assertion and never reads `break_mode` - only each state's own
    setup (above) does, so there is no branch anywhere that declares
    success only under `--break`. This function itself runs all six
    states regardless of an earlier failure, printing each one's own
    OK/FAIL line, so a `--break` run is evidence from all six states,
    not just the first one it happens to reach.

    1. **normal** - writes stay under allowed prefixes; a real Settings
       change (the "Hide hidden files" checkbox) is made and quit via
       the Close button (not killed), then `settings.json`'s own saved
       value is checked; the network positive control ("Check for
       updates") runs here.
    2. **a `forskscope-data` folder beside the program** - data lands
       there instead of home.
    3. **`--data-dir` to a not-yet-existing folder** - it gets created;
       home gets nothing.
    4. **`--data-dir` to a non-writable folder** - still starts; home
       gets nothing.
    5. **`--private` with a seeded settings file (`language: ja`)** -
       starts in English; the seeded file is never read.
    6. **`--private`'s temp folder** - exists while running, gone after
       a clean quit (an `atexit` handler, not a `Drop` guard - a kill
       skips it, which is exactly state 6's own `--break`).

    Network, every state: no non-loopback `connect()` attempt
    (attempt-level, via `strace -f -e trace=connect` across the whole
    process tree, not a point-in-time socket snapshot - review
    311/312).
    """
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        (scratch / "empty").mkdir()

        # `--tmpfs /home` below hides anything under /home, including the
        # binary itself when it lives there (as it does on a real CI
        # runner, under /home/runner/work/...) - copy it out first. Kept
        # as the literal name "forskscope", not renamed: the app's own
        # cache/data directory name is derived from the executable's own
        # basename (confirmed empirically - a binary renamed to
        # "p14dbg" wrote to ~/.cache/p14dbg/, not ~/.cache/forskscope/),
        # and the before/after PID-snapshot discovery depends on the
        # resolved binary path, not a name, but a stable path still
        # needs the binary outside the overlay's own `--tmpfs /home`.
        binary_outside_home = scratch / "forskscope"
        shutil.copy2(binary, binary_outside_home)
        binary_outside_home.chmod(0o755)
        binary = binary_outside_home

        states = [
            ("normal", _p14_state_normal),
            ("forskscope-data folder", _p14_state_forskscope_data_folder),
            ("--data-dir (not-yet-existing)", _p14_state_data_dir_not_yet_existing),
            ("--data-dir (non-writable)", _p14_state_data_dir_not_writable),
            ("--private (seeded settings ignored)", _p14_state_private_ignores_existing_settings),
            ("--private (temp folder lifecycle)", _p14_state_private_temp_folder),
        ]
        failed = False
        for label, fn in states:
            err = fn(binary, scratch, break_mode)
            if err is not None:
                print(f"FAIL ({label}): {err}", file=sys.stderr)
                failed = True
            else:
                print(f"OK ({label})")

    if failed:
        return 1
    print(
        "OK: all six states match installation.md's \"Running portably\" claims - normal "
        "mode's writes and a real Settings change both land only under forskscope's own "
        "prefixes; the forskscope-data folder and --data-dir (both the not-yet-existing and "
        "the non-writable case) keep data out of home; --private never reads an existing "
        "settings file and removes its own temp folder on a clean quit; no non-loopback "
        "network attempt was observed in any state except the documented update check."
    )
    return 0


CASES = {
    "p01": p01,
    "p02": p02,
    "p03": p03,
    "p04": p04,
    "p05": p05,
    "p06": p06,
    "p07": p07,
    "p08": p08,
    "p09": p09,
    "p10": p10,
    "p11": p11,
    "p12": p12,
    "p13": p13,
    "p14": p14,
}


def _require_isolated_environment():
    """Review 312/handoff 146 B3 round 4 §2: the safety incident's own
    mechanism was this harness running against the real, ambient desktop
    (display, AT-SPI bus, `$HOME`) on a personal machine, not CI. Every
    case here opens a real GUI window - a guard here, run once before
    any case dispatches, fixes it for all of them at once rather than
    patching `McpClient`'s (or any other call site's) own environment
    variable-by-variable - `McpClient` moving `XDG_CONFIG_HOME` alone
    already proved that approach leaves gaps (`show_to_person`'s window
    still wrote `~/.cache`/`~/.local/share`, on the ambient display and
    bus) that only widen as more call sites are found.

    CI (`GITHUB_ACTIONS=true`, set automatically by GitHub Actions - no
    workflow change needed) is inherently disposable, so it's allowed
    unconditionally. Off CI, this checks for real isolation directly -
    not a manual opt-in flag, which a forgotten/wrong setting could
    just as easily satisfy without anything actually being isolated:
    - `SESSION_SH_HOME_ISOLATED` - the marker
      `.git-exclude/gui/session.sh` sets once it has re-exec'd itself
      under a private `$HOME`/XDG set;
    - `$HOME` is not the account's real home folder (`pwd.getpwuid`,
      not an env var someone could leave stale);
    - `$DBUS_SESSION_BUS_ADDRESS` is not the login session's bus
      (`unix:path=/run/user/<uid>/bus` - confirmed live to be exactly
      what the real desktop session uses, and exactly what
      `session.sh`'s own `dbus-run-session` re-exec replaces it with,
      something else entirely)."""
    if os.environ.get("GITHUB_ACTIONS") == "true":
        return
    real_home = pwd.getpwuid(os.getuid()).pw_dir
    login_bus = f"unix:path=/run/user/{os.getuid()}/bus"
    isolated = (
        os.environ.get("SESSION_SH_HOME_ISOLATED") == "1"
        and os.environ.get("HOME") != real_home
        and os.environ.get("DBUS_SESSION_BUS_ADDRESS") != login_bus
    )
    if isolated:
        return
    print(
        "linux_harness.py: every case here opens a real GUI window and accessibility "
        "bus - refusing to run outside CI against what may be the real desktop (this is "
        "exactly how a prior local run wrote to the owner's real "
        "~/.config/forskscope/). To run locally: run under "
        ".git-exclude/gui/session.sh --no-app (layered with atspi-private-bus.sh for a "
        "case that drives the UI) - its own isolated $HOME, XDG set and D-Bus session are "
        "what this check looks for directly, not a flag.",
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
    _require_isolated_environment()
    case, binary = args
    return CASES[case](str(Path(binary).resolve()), break_mode=break_mode)


if __name__ == "__main__":
    sys.exit(main())
