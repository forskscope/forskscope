#!/usr/bin/env python3
"""M5-A: macOS evidence harness for P01, P02, P09, P10 (RFC-078).

Drives the mounted, published `.dmg`'s `.app` bundle through its four CLI
launch modes and asserts real, functional outcomes via macOS's
Accessibility API - not just a zero exit code. The tree-walk/action logic
lives in the companion `macos_ui.applescript`, invoked here through
`osascript`; see that file's header comment for why AppleScript + System
Events was chosen over pyobjc or synthetic input events, mirroring the
reasoning that led `linux_harness.py` to AT-SPI's `Action.do_action`
instead of X11 input synthesis.

Each case is a subcommand. Exit 0 and a summary line on success; exit 1
and a description of what failed otherwise, matching `linux_harness.py`'s
convention (and, transitively, `render_check.py`'s).

Usage:
  macos_harness.py p01 <path-to-forskscope-binary>
  macos_harness.py p02 <path-to-forskscope-binary>
  macos_harness.py p09 <path-to-forskscope-binary>
  macos_harness.py p10 <path-to-forskscope-binary>

The binary is the one *inside* the mounted `.app` bundle
(`ForskScope.app/Contents/MacOS/forskscope`) - mounting the `.dmg` and
locating it is the caller's job (see `m5-evidence-macos.yml`), matching
P01's "launch the binary directly" requirement in the handoff.

Falsifiability (`--break`): each case accepts an optional `--break` flag
that deliberately breaks the condition it checks, to demonstrate the
assertion is not vacuous - see each case function's docstring for exactly
what it breaks. `--break` only changes what the harness expects to see;
it never touches product source.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
APPLESCRIPT = Path(__file__).resolve().parent / "macos_ui.applescript"

LAUNCH_TIMEOUT_S = 45
PROC_NAME = "forskscope"


class PermissionWall(RuntimeError):
    """System Events refused the query/action outright (no assistive
    access granted to the automation process) - a distinct, reportable
    failure mode from "element not found", per the handoff's instruction
    not to force past it insecurely."""


def pid_target(pid):
    """A process identifier for `ui()`'s `proc_name` override that
    addresses a process by PID instead of by name - see
    macos_ui.applescript's `runOnce` comment on why: two same-named
    "forskscope" processes briefly coexisting (P06's two-process variant)
    can make plain name-based `process procName` addressing resolve to
    whichever one the window server enumerates first, observed to
    sometimes be the dying one even after `proc.poll()` confirms the OS
    process was already reaped."""
    return f"pid:{pid}"


def ui(cmd, *args, timeout=15, proc_name=None):
    """Run one `macos_ui.applescript` command and return its stdout,
    stripped. Raises PermissionWall if System Events itself refused the
    request (assistive access not granted), rather than folding that into
    an ordinary NOT_FOUND result. `proc_name` overrides the default
    PROC_NAME target - see `pid_target`."""
    proc = subprocess.run(
        ["osascript", str(APPLESCRIPT), cmd, proc_name or PROC_NAME, *args],
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if proc.returncode != 0:
        stderr = proc.stderr.strip()
        if "assistive access" in stderr.lower() or "not allowed" in stderr.lower():
            raise PermissionWall(
                f"System Events denied UI scripting access: {stderr}"
            )
        raise RuntimeError(f"osascript {cmd} failed (exit {proc.returncode}): {stderr}")
    return proc.stdout.strip()


def launch(binary, args, cwd, home=None):
    """`home`, if given, overrides `$HOME` for the launched process - both
    to isolate `dirs_next::config_dir()` (P08/P12: never touch the real
    runner's `~/Library/Application Support`) and, independently, to keep
    the Explorer workspace's default directory listing small. The latter
    matters beyond tidiness: `entire contents of w` against a still-async-
    scanning Explorer view (`tree.rs`'s `scans_l`/`scans_r`) can race the
    scan and fail with "AppleEvent handler failed (-10000)" - a real
    failure hit during this slice's own recon runs against the runner's
    unmodified (and much larger) real home directory. A small, controlled
    `$HOME` keeps the scan short-lived and the tree small.
    """
    env = None
    if home is not None:
        env = dict(os.environ)
        env["HOME"] = str(home)
    return subprocess.Popen(
        [str(binary), *[str(a) for a in args]], cwd=str(cwd), env=env
    )


def terminate(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)


def run_diagnostics(binary):
    """Run `--diagnostics` (no window, no display needed) and return stdout."""
    result = subprocess.run(
        [str(binary), "--diagnostics"], capture_output=True, text=True, timeout=15
    )
    return result.returncode, result.stdout, result.stderr


def wait_for_window(deadline, proc_name=None):
    """Poll until `forskscope` registers a window with positive extents.
    Returns (width, height) or raises on timeout/permission wall.
    `proc_name` overrides the default PROC_NAME target - see `pid_target`."""
    last = None
    while time.monotonic() < deadline:
        last = ui("window_size", timeout=20, proc_name=proc_name)
        if last not in ("NO_PROCESS", "NO_WINDOW"):
            try:
                w_str, h_str = last.split("x")
                w, h = int(w_str), int(h_str)
            except ValueError:
                raise RuntimeError(f"unexpected window_size output: {last!r}")
            if w > 0 and h > 0:
                return w, h
        time.sleep(0.5)
    raise TimeoutError(f"no non-empty window within the timeout (last: {last!r})")


# ── M5-B shared polling helpers ─────────────────────────────────────────────
#
# P01/P02/P09/P10 above each inline their own poll loop (M5-A's style, left
# untouched). P04/P05/P06/P08/P12 below share the same small set of poll
# shapes often enough (wait for a row count, click a button once it's
# actionable, wait for text to appear/disappear) that factoring them out
# here is more honest than copy-pasting five more inline loops.


def poll_ui(cmd, *args, predicate, timeout, interval=0.5, call_timeout=20, proc_name=None):
    """Poll `ui(cmd, *args)` until `predicate(result)` is true or the
    timeout elapses; returns the last result either way (callers decide
    what "never satisfied" means for their case). `call_timeout` is the
    per-`ui()`-call subprocess timeout, not the overall poll budget -
    raise it for a command that can each legitimately take a while (e.g.
    a query against a view backing a large diff). `proc_name` overrides
    the default PROC_NAME target - see `pid_target`."""
    deadline = time.monotonic() + timeout
    result = ""
    while time.monotonic() < deadline:
        try:
            result = ui(cmd, *args, timeout=call_timeout, proc_name=proc_name)
        except subprocess.TimeoutExpired:
            # A single slow call (e.g. right after launch, or while
            # another process/window briefly coexists) shouldn't crash
            # the whole poll loop the way an uncaught exception would -
            # treat it as "not satisfied yet" and keep polling within the
            # overall budget. `result` keeps its last real value so a
            # caller inspecting the return after the deadline still sees
            # something informative rather than a Python traceback.
            time.sleep(interval)
            continue
        if predicate(result):
            return result
        time.sleep(interval)
    return result


def wait_rows(expected, timeout=LAUNCH_TIMEOUT_S):
    def pred(r):
        try:
            return int(r) == expected
        except ValueError:
            return False

    return poll_ui("count_rows", predicate=pred, timeout=timeout)


def click_wait(needle, timeout=LAUNCH_TIMEOUT_S, exact=False, proc_name=None):
    cmd = "click_button_exact" if exact else "click_button"
    return poll_ui(
        cmd,
        needle,
        predicate=lambda r: r.startswith("CLICKED"),
        timeout=timeout,
        proc_name=proc_name,
    )


def find_wait(needle, timeout=LAUNCH_TIMEOUT_S, want_found=True, proc_name=None):
    def pred(r):
        return r.startswith("FOUND") == want_found

    return poll_ui("find_text", needle, predicate=pred, timeout=timeout, proc_name=proc_name)


# ── P01 — Install and cold launch ───────────────────────────────────────────


def p01(binary, break_mode=False):
    """Two independent checks, both real launches of the actual binary
    inside the mounted `.app` bundle:

    1. `--diagnostics` exits 0, reports the expected app version, and
       redacts the home directory (never the literal path).
    2. A plain cold launch (no args) registers a real window via macOS's
       Accessibility API with non-zero on-screen extents - proof of an
       actual window, not just a process that stayed alive.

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
    os_line = next((l for l in out.splitlines() if l.startswith("OS:")), "")
    if "macos" not in os_line:
        print(f"FAIL: --diagnostics OS line does not report macos: {os_line!r}", file=sys.stderr)
        return 1
    home_line = next((l for l in out.splitlines() if l.startswith("Home:")), "")
    if home_line and not home_line.endswith("***") and "***" not in home_line:
        print(f"FAIL: home directory not redacted: {home_line}", file=sys.stderr)
        return 1

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [], scratch)
        try:
            try:
                width, height = wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except PermissionWall as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1
            except TimeoutError as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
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
        f"produced a {width}x{height} window."
    )
    return 0


# ── P02 — CLI file compare ──────────────────────────────────────────────────


def p02(binary, break_mode=False):
    """Launches `<binary> <left> <right>` and asserts the diff actually
    rendered by counting `AXRow` accessible elements - `hunk.rs`'s
    `RowLeft`/`RowRight` each emit `role: "row"` independently per pane, so
    the pinned 7-rows-per-pane fixture (F34/F57's
    `left_all_hunk_kinds.txt`/`right_all_hunk_kinds.txt`, 7 per pane per
    `all_hunk_kinds_fixture_produces_exactly_seven_visual_rows`) produces
    14 total rows once both panes have rendered.

    `--break`: waits for an impossible row count (99), proving the
    assertion is a real count check, not a vacuous "window exists".
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    expected = 99 if break_mode else 14

    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [left, right], scratch)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            count = -1
            while time.monotonic() < deadline:
                try:
                    raw = ui("count_rows", timeout=20)
                    count = int(raw)
                except PermissionWall as exc:
                    print(f"FAIL: {exc}", file=sys.stderr)
                    return 1
                except ValueError:
                    count = -1
                if count == expected:
                    break
                time.sleep(0.5)
            if count != expected:
                print(
                    f"FAIL: compare view showed {count} AXRow elements, "
                    f"expected {expected}, within {LAUNCH_TIMEOUT_S}s",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print(f"OK: CLI compare rendered {count} AXRow elements (7 per pane).")
    return 0


# ── P09 — Mergetool ──────────────────────────────────────────────────────────


def p09(binary, break_mode=False):
    """Launches `<binary> <local> <remote> <merged>` against F34's fixture
    pair (a real diff), clicks the first hunk's "Use this change" button,
    then clicks the toolbar's "Save merge result" button, and asserts
    `<merged>` was actually written - both buttons invoked via System
    Events' `click`/`AXPress` action, not synthetic keyboard/mouse input
    (see `macos_ui.applescript`'s header for why). `merged` starts
    pre-seeded with a placeholder no real merge output could produce, so
    "was it overwritten" is unambiguous.

    Applying a real hunk first matters beyond realism: the toolbar Save
    button is disabled until the tab is dirty (`disabled: !snap.is_dirty`
    in `toolbar.rs`), so a no-op tab would make this test pass for the
    wrong reason.

    `--break`: checks for a placeholder string that can never be
    replaced, proving the assertion reads the file's real content rather
    than only checking existence.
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
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            # Wait for the compare view's rows too, not just a window -
            # the apply button doesn't exist until the diff has rendered.
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            ready = False
            while time.monotonic() < deadline:
                try:
                    if int(ui("count_rows", timeout=20)) >= 14:
                        ready = True
                        break
                except (PermissionWall, ValueError) as exc:
                    if isinstance(exc, PermissionWall):
                        print(f"FAIL: {exc}", file=sys.stderr)
                        return 1
                time.sleep(0.5)
            if not ready:
                print("FAIL: compare view never reached its expected row count", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            applied = False
            while time.monotonic() < deadline and not applied:
                try:
                    result = ui("click_button", "Use this change", timeout=20)
                except PermissionWall as exc:
                    print(f"FAIL: {exc}", file=sys.stderr)
                    return 1
                if result.startswith("CLICKED"):
                    applied = True
                elif result == "NOT_FOUND":
                    time.sleep(0.5)
                else:
                    # DISABLED - shouldn't happen for an apply button, but
                    # retry rather than assume it can never become enabled.
                    time.sleep(0.5)
            if not applied:
                print('FAIL: could not click "Use this change" within the timeout', file=sys.stderr)
                return 1

            # The re-render that enables Save (tab becomes dirty) happens
            # asynchronously after the click returns - poll/retry rather
            # than assume the tree already reflects the new state (same
            # lesson as linux_harness.py's Save-button retry loop).
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            clicked_save = False
            while time.monotonic() < deadline and not clicked_save:
                try:
                    result = ui("click_button", "Save merge result", timeout=20)
                except PermissionWall as exc:
                    print(f"FAIL: {exc}", file=sys.stderr)
                    return 1
                if result.startswith("CLICKED"):
                    clicked_save = True
                else:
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
        finally:
            terminate(proc)

    print(
        f"OK: applied a hunk and clicked Save; {merged.name} was overwritten "
        f"({len(actual)} bytes, no longer the placeholder)."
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


def _p10_launch_and_find(binary, args, scratch_path, home, needles):
    """Shared steps for each of P10's three sub-tests: launch under an
    isolated `$HOME`, wait for the window, poll for every string in
    `needles`, confirm no Save control (read-only), terminate. Returns
    an error string, or `None` on success."""
    proc = launch(binary, args, scratch_path, home=home)
    try:
        try:
            wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
        except (PermissionWall, TimeoutError) as exc:
            return str(exc)

        for needle in needles:
            try:
                result = find_wait(needle, timeout=LAUNCH_TIMEOUT_S)
            except PermissionWall as exc:
                return str(exc)
            if not result.startswith("FOUND"):
                return f"could not find text containing {needle!r} within {LAUNCH_TIMEOUT_S}s"

        try:
            result = find_wait("Save merge result", timeout=5, want_found=False)
        except PermissionWall as exc:
            return str(exc)
        if result.startswith("FOUND"):
            return "a 'Save merge result' button rendered for a read-only pair"
    finally:
        terminate(proc)
    return None


def p10(binary, break_mode=False):
    """Three sub-tests, matching `matrix-plan.md`'s current P10 bullets:

    1. A binary pair (`.bin`, a NUL byte in the leading sample -
       `file_kind::classify`), binary comparison off (the default, a
       fresh `$HOME`): the fail-closed guidance message, no merge/save.
    2. The same pair, binary comparison on (seeded directly into
       `settings.json`, like P12's own theme/language sub-test -
       Settings' Advanced checkbox is behind a native-widget path this
       harness has no reliably-driven way to exercise beyond what the
       Linux/Windows harnesses' own P12/P10 docstrings already
       document): the read-only hex-preview message, still no
       merge/save.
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
    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        left_bin = scratch_path / "left.bin"
        right_bin = scratch_path / "right.bin"
        left_bin.write_bytes(b"\x00\x01left binary content\x00")
        right_bin.write_bytes(b"\x00\x01right binary content\x00")

        # ── Sub-test 1: binary comparison off (fresh $HOME, the default) ──
        home_off = scratch_path / "home-off"
        home_off.mkdir()
        needle = BINARY_HEX_PREVIEW_MESSAGE if break_mode else BINARY_COMPARISON_OFF_MESSAGE
        err = _p10_launch_and_find(binary, [left_bin, right_bin], scratch_path, home_off, [needle])
        if err is not None:
            print(f"FAIL (binary comparison off): {err}", file=sys.stderr)
            return 1

        # ── Sub-test 2: binary comparison on (seeded settings.json) ────────
        home_on = scratch_path / "home-on"
        home_on.mkdir()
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
        _seed_config(home_on, settings_text=json.dumps(settings_v2))
        needle = BINARY_COMPARISON_OFF_MESSAGE if break_mode else BINARY_HEX_PREVIEW_MESSAGE
        err = _p10_launch_and_find(binary, [left_bin, right_bin], scratch_path, home_on, [needle])
        if err is not None:
            print(f"FAIL (binary comparison on): {err}", file=sys.stderr)
            return 1

        # ── Sub-test 3: a real .xlsx pair, structurally compared ───────────
        home_xlsx = scratch_path / "home-xlsx"
        home_xlsx.mkdir()
        cell_needle = "A1 [value]: this cannot appear" if break_mode else "A1 [value]: hello"
        err = _p10_launch_and_find(
            binary,
            [XLSX_BASIC_OLD, XLSX_BASIC_NEW],
            scratch_path,
            home_xlsx,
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


# ── P04 — Merge, undo/redo, safe save ───────────────────────────────────────


def p04(binary, break_mode=False):
    """Launches `<binary> <left> <right>` (plain 2-arg compare, not
    mergetool - RFC-078's own text, so Save writes to `<right>`, per
    `compare.rs`'s `SaveDestination::RightInput` for this launch mode).

    Per the handoff's §3 resolution (mouse-only reading of "keyboard and
    mouse"): applies the focused hunk via the "Use this change" button's
    `AXPress` (System Events `click`, same technique as M5-A's P09 Save
    button) - the keyboard path (`Key::Enter` in `app.rs`'s global
    `onkeydown`) is a raw keydown listener bound to no actionable UI
    element, structurally unreachable by any accessibility action on any
    platform, and is recorded here as explicitly NOT executed (manual-
    outstanding, mirroring F45's shape) rather than silently skipped.

    Sequence: apply hunk -> dirty marker ("unsaved", statusbar.rs) appears
    -> Undo -> dirty marker disappears -> Redo (RFC-097 stage 3 §4: beside
    Undo in the primary toolbar now, no "More ▼" panel to open first) ->
    dirty marker reappears -> Save -> dirty marker disappears again, `<right>`'s saved
    content differs from its pre-edit content, a `.bak` sibling exists
    whose bytes equal the *pre-save* content (the original `right` fixture
    - RFC-077's `SiblingBak` copies the target before overwriting), and no
    leftover `.{name}.fsk-tmp` sidecar remains (`save.rs`'s
    `temp_path_for`).

    `--break`: asserts the saved content equals a string that can never be
    real merge output, proving the check reads real content, not just
    "changed from before" (same shape as P09's break mode).
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    original_right = right_src.read_bytes()

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        right = scratch_path / "right.txt"
        right.write_bytes(original_right)

        proc = launch(binary, [left, right], scratch)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            rows = wait_rows(14)
            if rows != "14":
                print(
                    f"FAIL: compare view never reached 14 AXRow elements (last: {rows!r})",
                    file=sys.stderr,
                )
                return 1

            pre = find_wait("unsaved", timeout=5, want_found=False)
            if pre.startswith("FOUND"):
                print(f"FAIL: dirty marker present before any edit: {pre}", file=sys.stderr)
                return 1

            r = click_wait("Use this change")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click 'Use this change': {r}", file=sys.stderr)
                return 1

            r = find_wait("unsaved", want_found=True)
            if not r.startswith("FOUND"):
                print(
                    f"FAIL: dirty marker ('unsaved') never appeared after applying a hunk: {r}",
                    file=sys.stderr,
                )
                return 1

            r = click_wait("Undo last merge action")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Undo: {r}", file=sys.stderr)
                return 1
            r = find_wait("unsaved", want_found=False)
            if r.startswith("FOUND"):
                print(f"FAIL: dirty marker still present after Undo: {r}", file=sys.stderr)
                return 1

            r = click_wait("Redo")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Redo: {r}", file=sys.stderr)
                return 1
            r = find_wait("unsaved", want_found=True)
            if not r.startswith("FOUND"):
                print(f"FAIL: dirty marker never reappeared after Redo: {r}", file=sys.stderr)
                return 1

            r = click_wait("Save merge result")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Save: {r}", file=sys.stderr)
                return 1
            r = find_wait("unsaved", want_found=False)
            if r.startswith("FOUND"):
                print(f"FAIL: dirty marker still present after Save: {r}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            saved_bytes = original_right
            while time.monotonic() < deadline:
                saved_bytes = right.read_bytes()
                if saved_bytes != original_right:
                    break
                time.sleep(0.5)

            impossible = b"this exact string can never appear in real merge output"
            if break_mode:
                if saved_bytes != impossible:
                    print(
                        f"FAIL: saved content {saved_bytes!r} != impossible expected {impossible!r}",
                        file=sys.stderr,
                    )
                    return 1
            else:
                if saved_bytes == original_right:
                    print(
                        f"FAIL: {right} still holds its pre-edit content after Save",
                        file=sys.stderr,
                    )
                    return 1

            bak = scratch_path / "right.txt.bak"
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            bak_bytes = None
            while time.monotonic() < deadline:
                if bak.exists():
                    bak_bytes = bak.read_bytes()
                    break
                time.sleep(0.5)
            if bak_bytes is None:
                print(f"FAIL: no .bak sibling found at {bak}", file=sys.stderr)
                return 1
            if bak_bytes != original_right:
                print(
                    f"FAIL: .bak content ({len(bak_bytes)} bytes) does not equal the "
                    f"pre-save content ({len(original_right)} bytes)",
                    file=sys.stderr,
                )
                return 1

            leftover = scratch_path / ".right.txt.fsk-tmp"
            if leftover.exists():
                print(f"FAIL: leftover temp/sidecar file remains: {leftover}", file=sys.stderr)
                return 1
        finally:
            terminate(proc)

    print(
        "OK: apply (mouse/AXPress) -> dirty marker -> Undo -> Redo -> Save cycle "
        f"verified; saved content differs ({len(saved_bytes)} bytes), .bak matches "
        "pre-save content, no leftover temp file. Keyboard-Enter apply path NOT "
        "executed (structurally unreachable via accessibility - see handoff §3)."
    )
    return 0


# ── P05 — External modification ─────────────────────────────────────────────


def _p05_open_dirty(binary, scratch):
    """Copies F34's fixture pair into `scratch`, opens `<left> <right>`,
    and applies the first hunk (mouse/AXPress, same as P04) so the tab is
    dirty - `toolbar.rs`'s Save button is `disabled: !snap.is_dirty`, so a
    clean tab's Save click would be a no-op that never reaches the
    conflict path this case tests. Returns `(proc, left, right)`."""
    left_src = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right_src = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    left = Path(scratch) / "left.txt"
    right = Path(scratch) / "right.txt"
    left.write_bytes(left_src.read_bytes())
    right.write_bytes(right_src.read_bytes())

    proc = launch(binary, [left, right], scratch)
    wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
    rows = wait_rows(14)
    if rows != "14":
        raise RuntimeError(f"compare view never reached 14 AXRow elements (last: {rows!r})")
    r = click_wait("Use this change")
    if not r.startswith("CLICKED"):
        raise RuntimeError(f"could not click 'Use this change': {r}")
    r = find_wait("unsaved", want_found=True)
    if not r.startswith("FOUND"):
        raise RuntimeError(f"dirty marker never appeared: {r}")
    return proc, left, right


def p05(binary, break_mode=False):
    """Three fresh launches (each starting from F34's fixture pair, made
    dirty via P04's technique), covering RFC-078's external-modification
    sub-cases:

    1. Cancel: while the app has `<right>` open, overwrite it *outside the
       app* with different bytes, then click Save. `save.rs`'s
       `TargetPrecondition::MustMatch` fingerprint check must reject the
       write - `OverwriteModal` ("File changed on disk") appears, and
       `<right>` still holds the externally-written bytes (Save did not
       silently win the race). Clicking Cancel closes the dialog without
       touching the file.
    2. Overwrite: same setup, this time click "Overwrite". The write
       proceeds, and the `.bak` sibling `save.rs`'s `SiblingBak` policy
       creates must hold the bytes that were *just overwritten* - the
       externally-modified content, not the original pre-edit fixture
       content (the detail that makes this check meaningful rather than
       "a .bak exists").
    3. Save As: same setup, this time "Save As" to a different path
       (`type_into`'s click-to-focus + keystroke, per recon - `set_value`
       is a confirmed no-op for this control). The original `<right>`
       target must be untouched (still the externally-modified bytes) and
       the new path must hold the app's own merge output.

    `--break`: sub-case 2's `.bak`-content check is flipped to expect
    bytes that can never be real - proves the check reads real bytes, not
    just "a .bak file exists" (per the handoff's explicit warning that
    ".bak exists" alone is the vacuous version of this check).
    """
    external_bytes = b"EXTERNALLY MODIFIED WHILE APP WAS OPEN\nsecond line\n"

    # ── Sub-case 1: blocked, then Cancel ────────────────────────────────
    with tempfile.TemporaryDirectory() as scratch:
        proc = None
        try:
            proc, left, right = _p05_open_dirty(binary, scratch)
            time.sleep(0.3)
            right.write_bytes(external_bytes)

            r = click_wait("Save merge result")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Save: {r}", file=sys.stderr)
                return 1
            r = find_wait("File changed on disk", want_found=True)
            if not r.startswith("FOUND"):
                print(
                    f"FAIL: 'File changed on disk' modal never appeared after an "
                    f"external modification + Save: {r}",
                    file=sys.stderr,
                )
                return 1
            if right.read_bytes() != external_bytes:
                print(
                    "FAIL: Save silently overwrote the externally-modified file "
                    "instead of being blocked",
                    file=sys.stderr,
                )
                return 1

            r = ui("click_button_exact", "Cancel", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Cancel: {r}", file=sys.stderr)
                return 1
            time.sleep(0.5)
            if right.read_bytes() != external_bytes:
                print(
                    "FAIL: file content changed after clicking Cancel (should be untouched)",
                    file=sys.stderr,
                )
                return 1
        except (PermissionWall, TimeoutError, RuntimeError) as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            if proc is not None:
                terminate(proc)

    # ── Sub-case 2: Overwrite, .bak matches the externally-modified bytes ──
    with tempfile.TemporaryDirectory() as scratch:
        proc = None
        try:
            proc, left, right = _p05_open_dirty(binary, scratch)
            time.sleep(0.3)
            right.write_bytes(external_bytes)

            r = click_wait("Save merge result")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Save: {r}", file=sys.stderr)
                return 1
            r = find_wait("File changed on disk", want_found=True)
            if not r.startswith("FOUND"):
                print(f"FAIL: modal never appeared: {r}", file=sys.stderr)
                return 1

            r = ui("click_button_exact", "Overwrite", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Overwrite: {r}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            after = external_bytes
            while time.monotonic() < deadline:
                after = right.read_bytes()
                if after != external_bytes:
                    break
                time.sleep(0.5)
            if after == external_bytes:
                print(
                    f"FAIL: {right} still holds the externally-modified bytes "
                    f"after Overwrite within {LAUNCH_TIMEOUT_S}s",
                    file=sys.stderr,
                )
                return 1

            bak = Path(scratch) / "right.txt.bak"
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            bak_bytes = None
            while time.monotonic() < deadline:
                if bak.exists():
                    bak_bytes = bak.read_bytes()
                    break
                time.sleep(0.5)
            if bak_bytes is None:
                print(f"FAIL: no .bak sibling found at {bak}", file=sys.stderr)
                return 1

            if break_mode:
                impossible = b"this exact string can never be the pre-overwrite content"
                if bak_bytes != impossible:
                    print(
                        f"FAIL: .bak content {bak_bytes!r} != impossible expected "
                        f"{impossible!r}",
                        file=sys.stderr,
                    )
                    return 1
            else:
                if bak_bytes != external_bytes:
                    print(
                        f"FAIL: .bak content ({len(bak_bytes)} bytes) does not equal the "
                        f"externally-modified content that was just overwritten "
                        f"({len(external_bytes)} bytes) - it must reflect what was on "
                        f"disk immediately before Overwrite, not the original fixture",
                        file=sys.stderr,
                    )
                    return 1
        except (PermissionWall, TimeoutError, RuntimeError) as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            if proc is not None:
                terminate(proc)

    # ── Sub-case 3: Save As leaves the original target untouched ───────────
    with tempfile.TemporaryDirectory() as scratch:
        proc = None
        try:
            proc, left, right = _p05_open_dirty(binary, scratch)
            time.sleep(0.3)
            right.write_bytes(external_bytes)

            other_path = Path(scratch) / "saved-as-elsewhere.txt"
            r = click_wait("Save As")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Save As: {r}", file=sys.stderr)
                return 1
            r = find_wait("Path", want_found=True)
            if not r.startswith("FOUND"):
                print(f"FAIL: Save As dialog's Path field never appeared: {r}", file=sys.stderr)
                return 1

            # `set_value` was a confirmed no-op against the Settings font-
            # size <input type="number"> spinner during recon, but that
            # control was never tested - this is a plain <input
            # type="text"> (SaveAsModal's path field), a materially
            # different control WebKit may support direct AXValue writes
            # for even where it doesn't for a number spinner. Try it first;
            # fall back to type_into's click+keystroke if it no-ops.
            r = ui("set_value", "AXTextField", "1", str(other_path), timeout=20)
            wrote_value = r.startswith("SET:") and r == f"SET: {right} -> {other_path}"
            if not wrote_value:
                r2 = ui("get_value", "AXTextField", "1", timeout=20)
                wrote_value = r2 == f"VALUE: {other_path}"
            if not wrote_value:
                r = ui("type_into", "AXTextField", "1", str(other_path), timeout=20)
                wrote_value = r == f"TYPED: {other_path}"
            if not wrote_value:
                print(
                    f"FAIL: could not get the Save As path field to read back "
                    f"{str(other_path)!r} via set_value or type_into (last result: {r})",
                    file=sys.stderr,
                )
                return 1

            r = ui("click_button_exact", "Save", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click the Save As dialog's Save button: {r}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            new_bytes = None
            while time.monotonic() < deadline:
                if other_path.exists():
                    new_bytes = other_path.read_bytes()
                    break
                time.sleep(0.5)
            if new_bytes is None:
                print(f"FAIL: Save As never created {other_path}", file=sys.stderr)
                return 1
            if not new_bytes or new_bytes == external_bytes:
                print(
                    f"FAIL: {other_path}'s content is not the app's own merge output "
                    f"(empty or equal to the externally-written bytes)",
                    file=sys.stderr,
                )
                return 1

            if right.read_bytes() != external_bytes:
                print(
                    f"FAIL: the original target {right} was modified by Save As - "
                    "it must stay untouched",
                    file=sys.stderr,
                )
                return 1
        except (PermissionWall, TimeoutError, RuntimeError) as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            if proc is not None:
                terminate(proc)

    print(
        "OK: external modification blocked Save with 'File changed on disk' and "
        "Cancel left the file untouched; Overwrite wrote through and its .bak "
        "matched the externally-modified (not original) content; Save As to a "
        "different path left the original target untouched and wrote the app's "
        "own content to the new path."
    )
    return 0


# ── P08 — Persistence migration / recovery dialogs ──────────────────────────
#
# Split into four independently-dispatchable cases (matching the handoff's
# "three separate launches" plus the filesystem-only checks) rather than one
# p08 that internally launches four times - a failure in one sub-case's
# dialog interaction shouldn't obscure whether the other three passed, and
# each needs its own fresh, isolated config directory anyway.
#
# `dirs_next::config_dir()` on macOS is `$HOME/Library/Application Support`
# (confirmed in `dirs-next-2.0.0/src/lib.rs`); `state.rs`'s `config_file_path`
# joins `forskscope/<file_name>` onto that - see `launch()`'s `home` param.

FUTURE_SESSION_JSON = (
    '{"schema_name": "session", "schema_version": 99, '
    '"app_version": "0.165.1", "created_unix": 0, "updated_unix": 0, '
    '"payload": {}}'
)
CORRUPT_SESSION_BYTES = b"{not valid json"


def _config_dir(home):
    return Path(home) / "Library" / "Application Support" / "forskscope"


def _seed_config(home, settings_text=None, session_text=None):
    cfg = _config_dir(home)
    cfg.mkdir(parents=True, exist_ok=True)
    if settings_text is not None:
        (cfg / "settings.json").write_text(settings_text)
    if session_text is not None:
        (cfg / "session.json").write_text(session_text)
    return cfg


def _pid_alive(pid):
    """`kill -0`-equivalent: True if `pid` still names a live process.
    Used only as corroborating evidence alongside `proc.poll()` (the
    direct, non-racy child-reap check) - see p08_exit's docstring."""
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def p08_exit(binary, break_mode=False):
    """The single most important assertion in this slice (handoff §4): a
    future-schema session fixture triggers the "Session file is from a
    newer version" recovery dialog (`session/persistence_recovery.rs`'s
    `Incompatible` outcome, actions Exit/Continue with defaults - no Reset,
    since a future file may be valid to a newer build). Clicking Exit
    (`recovery.rs`: `dioxus_desktop::window().close()`) must actually
    terminate the OS process, not just dismiss the dialog/window - "An Exit
    that dismisses the dialog and leaves a zombie is a failure that looks
    like a pass" (handoff §4).

    Process-state evidence: `proc.poll()` is the direct, non-racy check -
    it reads this exact child's wait status via this process's own
    waitpid, so there is no PID-reuse ambiguity. `os.kill(pid, 0)`
    (`_pid_alive`) is recorded alongside it as the independent `kill -0`-
    style corroboration the handoff suggested, checked immediately so a
    reused PID cannot yet exist.

    `--break`: asserts the process is still running after clicking Exit -
    false under real (correct) behaviour, so this must fail; a harness
    that only checked "the dialog is gone" would pass here regardless,
    which is exactly the vacuous check the handoff calls out by name.
    """
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        _seed_config(home, session_text=FUTURE_SESSION_JSON)
        proc = launch(binary, [], scratch, home=home)
        pid = proc.pid
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            r = find_wait("Session file is from a newer version", timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("FOUND"):
                print(f"FAIL: recovery dialog never appeared: {r}", file=sys.stderr)
                return 1

            r = ui("click_button_exact", "Exit", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Exit: {r}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + 20
            exited = False
            while time.monotonic() < deadline:
                if proc.poll() is not None:
                    exited = True
                    break
                time.sleep(0.3)
            alive_via_kill0 = _pid_alive(pid)

            if break_mode:
                if exited:
                    print(
                        f"FAIL (expected, --break): process (pid {pid}) exited with "
                        f"returncode {proc.returncode} within 20s of clicking Exit - "
                        "the real behaviour --break's impossible expectation "
                        "('still running') was checked against.",
                        file=sys.stderr,
                    )
                    return 1
                print(
                    f"WARNING: --break's impossible condition ('process still "
                    f"running after Exit') was NOT falsified - pid {pid} is still "
                    f"alive (kill(pid,0) alive={alive_via_kill0}). This does not "
                    "mean the harness is broken; it would mean Exit really does "
                    "leave the process running, which is the real defect this "
                    "assertion exists to catch. Investigate before trusting "
                    "the normal-mode run's pass.",
                    file=sys.stderr,
                )
                return 1
            else:
                if not exited:
                    print(
                        f"FAIL: process (pid {pid}) still running 20s after clicking "
                        f"Exit (proc.poll()=None, kill(pid,0) alive={alive_via_kill0}) "
                        "- Exit dismissed the dialog without terminating the process",
                        file=sys.stderr,
                    )
                    return 1
        finally:
            if proc.poll() is None:
                terminate(proc)

    print(
        f"OK: Exit terminated the process - proc.poll() returncode="
        f"{proc.returncode}, corroborated by kill(pid={pid}, 0) reporting no "
        "such process."
    )
    return 0


def p08_continue(binary, break_mode=False):
    """Same future-schema session fixture as p08_exit, this time "Continue
    with defaults". Asserts the app is running normally afterward (window
    still present, dialog dismissed) and, critically, that `session.json`'s
    bytes are byte-for-byte unchanged - `SessionRuntimeResolution.
    write_disabled` for an `Incompatible` outcome (confirmed by
    `session_resolve_future_version_disables_writes_and_preserves_bytes`)
    means this run must never write to it, no matter what the user does
    afterward.

    `--break`: asserts the file's bytes differ from the seeded fixture -
    false under real (write-disabled) behaviour, so this must fail.
    """
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        cfg = _seed_config(home, session_text=FUTURE_SESSION_JSON)
        session_path = cfg / "session.json"
        proc = launch(binary, [], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            r = find_wait("Session file is from a newer version", timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("FOUND"):
                print(f"FAIL: recovery dialog never appeared: {r}", file=sys.stderr)
                return 1

            r = ui("click_button_exact", "Continue with defaults", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click 'Continue with defaults': {r}", file=sys.stderr)
                return 1

            time.sleep(1.0)
            if proc.poll() is not None:
                print(
                    f"FAIL: process exited (rc={proc.returncode}) after "
                    "'Continue with defaults' - expected it to keep running",
                    file=sys.stderr,
                )
                return 1
            try:
                wait_for_window(time.monotonic() + 10)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: no window after continuing: {exc}", file=sys.stderr)
                return 1

            time.sleep(1.0)  # give any (wrongly) pending write a chance to land
            after = session_path.read_text()
            if break_mode:
                if after == FUTURE_SESSION_JSON:
                    print(
                        "FAIL (expected, --break): session.json is unchanged, "
                        "matching write-disabled behaviour - --break's impossible "
                        "expectation ('bytes changed') was correctly not satisfied",
                        file=sys.stderr,
                    )
                    return 1
            else:
                if after != FUTURE_SESSION_JSON:
                    print(
                        "FAIL: session.json was modified despite the future-schema "
                        f"write-disabled state.\nbefore: {FUTURE_SESSION_JSON!r}\n"
                        f"after:  {after!r}",
                        file=sys.stderr,
                    )
                    return 1
        finally:
            terminate(proc)

    print(
        "OK: 'Continue with defaults' dismissed the dialog, the app kept running, "
        "and session.json's bytes were confirmed unchanged (write-disabled)."
    )
    return 0


def p08_reset(binary, break_mode=False):
    """A corrupt session fixture (literally invalid JSON) triggers the
    "Session file could not be read" dialog (`CorruptPreserved`, actions
    Continue with defaults/Reset and back up - no Exit, per
    `corrupt_shows_continue_and_reset_but_not_exit`). Clicking "Reset and
    back up" must dismiss the dialog, reset the session file to a fresh
    default, and back up the original corrupt bytes to `session.json.
    reset.bak` (`ensure_reset_backup` in `persist/schema/repository.rs`).

    `--break`: asserts the backup's bytes differ from the original corrupt
    bytes - false under real behaviour, so this must fail; catches a
    harness that only checked "a .reset.bak file exists" without reading
    it.
    """
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        cfg = _seed_config(home, session_text=None)
        cfg.mkdir(parents=True, exist_ok=True)
        session_path = cfg / "session.json"
        session_path.write_bytes(CORRUPT_SESSION_BYTES)
        proc = launch(binary, [], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            r = find_wait("Session file could not be read", timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("FOUND"):
                print(f"FAIL: recovery dialog never appeared: {r}", file=sys.stderr)
                return 1

            r = ui("click_button_exact", "Reset and back up", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click 'Reset and back up': {r}", file=sys.stderr)
                return 1

            r = find_wait("Session file could not be read", timeout=10, want_found=False)
            if r.startswith("FOUND"):
                print(f"FAIL: dialog still present after Reset and back up: {r}", file=sys.stderr)
                return 1

            backup = cfg / "session.json.reset.bak"
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            backup_bytes = None
            while time.monotonic() < deadline:
                if backup.exists():
                    backup_bytes = backup.read_bytes()
                    break
                time.sleep(0.5)
            if backup_bytes is None:
                print(f"FAIL: no reset backup found at {backup}", file=sys.stderr)
                return 1

            if break_mode:
                impossible = b"this exact string can never be the original corrupt bytes"
                if backup_bytes != impossible:
                    print(
                        f"FAIL: backup content {backup_bytes!r} != impossible expected "
                        f"{impossible!r}",
                        file=sys.stderr,
                    )
                    return 1
            else:
                if backup_bytes != CORRUPT_SESSION_BYTES:
                    print(
                        f"FAIL: backup content {backup_bytes!r} != original corrupt "
                        f"bytes {CORRUPT_SESSION_BYTES!r}",
                        file=sys.stderr,
                    )
                    return 1

            after = session_path.read_bytes()
            if after == CORRUPT_SESSION_BYTES:
                print(
                    "FAIL: session.json still holds the corrupt bytes after reset",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print(
        "OK: 'Reset and back up' dismissed the dialog, session.json was reset "
        f"(no longer the corrupt bytes), and {backup.name} matches the original "
        "corrupt bytes exactly."
    )
    return 0


def p08_fs(binary, break_mode=False):
    """Filesystem-only checks needing no dialog interaction: a legacy v0
    settings/session pair (F34/M5-A's own fixture format, reused verbatim
    from `crates/forskscope-desktop/src/tests/fixtures/persistence/
    settings-v0.json`/`session-v0.json` - already sanitized, `/tmp/
    fixtures/...` paths, per RFC-078's schema) migrates without loss to a
    versioned envelope, with a `.pre-v2.bak` backup of the original bytes
    (`ensure_pre_v2_backup`).

    `--break`: asserts the migrated settings' language is a value the v0
    fixture never had - false under real (loss-free) migration, so this
    must fail.
    """
    v0_settings = (
        REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/settings-v0.json"
    ).read_text()
    v0_session = (
        REPO_ROOT / "crates/forskscope-desktop/src/tests/fixtures/persistence/session-v0.json"
    ).read_text()

    # The v0 session fixture's tab paths are literal `/tmp/fixtures/...`
    # (RFC-078's sanitized-fixture convention) - app.rs's startup sequence
    # migrates the session file *before* restore_tabs runs, but
    # restore_tabs itself only reopens a pair if at least one side
    # `.exists()`, and the tabs-changed `use_effect` immediately re-saves
    # session.json to match whatever actually got restored. Left as
    # nonexistent paths, restore keeps 0 of the 2 pairs and that same-
    # launch re-save clobbers the migration's own output before this
    # harness ever reads it - not a migration defect, a test setup gap.
    # Create empty placeholder files at those exact paths so restore keeps
    # both pairs and the round-trip save preserves them.
    fixture_paths = [
        Path("/tmp/fixtures/left-a.txt"),
        Path("/tmp/fixtures/right-a.txt"),
        Path("/tmp/fixtures/left-b.txt"),
        Path("/tmp/fixtures/right-b.txt"),
    ]
    Path("/tmp/fixtures").mkdir(parents=True, exist_ok=True)
    for p in fixture_paths:
        if not p.exists():
            p.write_text("placeholder\n")

    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        cfg = _seed_config(home, settings_text=v0_settings, session_text=v0_session)
        settings_path = cfg / "settings.json"
        session_path = cfg / "session.json"
        proc = launch(binary, [], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            # A committed migration produces a toast, not a blocking dialog
            # (SessionRecoveryView::from_resolution's Migrated(Committed)
            # arm) - just give the async resolve-and-commit time to land.
            time.sleep(2.0)

            settings_bak = cfg / "settings.json.pre-v2.bak"
            session_bak = cfg / "session.json.pre-v2.bak"
            for label, bak, original in (
                ("settings", settings_bak, v0_settings),
                ("session", session_bak, v0_session),
            ):
                deadline = time.monotonic() + LAUNCH_TIMEOUT_S
                bak_text = None
                while time.monotonic() < deadline:
                    if bak.exists():
                        bak_text = bak.read_text()
                        break
                    time.sleep(0.5)
                if bak_text is None:
                    print(f"FAIL: no {label} pre-v2 backup found at {bak}", file=sys.stderr)
                    return 1
                if bak_text != original:
                    print(
                        f"FAIL: {label} pre-v2 backup does not match the original v0 fixture",
                        file=sys.stderr,
                    )
                    return 1

            settings_after = json.loads(settings_path.read_text())
            session_after = json.loads(session_path.read_text())

            if "schema_version" not in settings_after or "payload" not in settings_after:
                print(
                    f"FAIL: migrated settings.json is not a versioned envelope: "
                    f"{settings_after!r}",
                    file=sys.stderr,
                )
                return 1
            if "schema_version" not in session_after or "payload" not in session_after:
                print(
                    f"FAIL: migrated session.json is not a versioned envelope: "
                    f"{session_after!r}",
                    file=sys.stderr,
                )
                return 1

            payload = settings_after["payload"]
            expected_language = "impossible-language" if break_mode else "ja"
            if payload.get("language") != expected_language:
                print(
                    f"FAIL: migrated settings payload language "
                    f"{payload.get('language')!r} != expected {expected_language!r}",
                    file=sys.stderr,
                )
                return 1
            if payload.get("theme") != "light":
                print(
                    f"FAIL: migrated settings payload theme {payload.get('theme')!r} "
                    "!= expected 'light' (lost during migration?)",
                    file=sys.stderr,
                )
                return 1
            if payload.get("diff_font_size") != 16:
                print(
                    f"FAIL: migrated settings payload diff_font_size "
                    f"{payload.get('diff_font_size')!r} != expected 16",
                    file=sys.stderr,
                )
                return 1

            session_payload = session_after["payload"]
            tabs = session_payload.get("tabs")
            # PersistedComparePair serializes as {"left": ..., "right": ...}
            # objects, not 2-element arrays like the v0 DTO's (String, String)
            # tuples - confirmed by the first real dispatch's FAIL output.
            if tabs != [
                {"left": "/tmp/fixtures/left-a.txt", "right": "/tmp/fixtures/right-a.txt"},
                {"left": "/tmp/fixtures/left-b.txt", "right": "/tmp/fixtures/right-b.txt"},
            ]:
                print(
                    f"FAIL: migrated session payload tabs {tabs!r} do not match "
                    "the v0 fixture's tab pairs",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)
            for p in fixture_paths:
                try:
                    p.unlink(missing_ok=True)
                except OSError:
                    pass

    print(
        "OK: legacy v0 settings/session migrated without loss (theme/language/"
        "font size/tabs all preserved in the payload); both got a versioned "
        "envelope and a .pre-v2.bak matching the original v0 bytes exactly."
    )
    return 0


# ── P12 — Session/settings restart ──────────────────────────────────────────


def p12(binary, break_mode=False):
    """Three launches sharing one isolated `$HOME`:

    A. CLI-opens F34's fixture pair (a real tab to restore later). Changes
       Theme and Language via the Settings dialog's `AXPopUpButton`s, found
       by accessible name now (`select_popup_item_by_name`/
       `get_value_by_name` - F261, handoff 147, gave each one a real
       `label for`/`aria_label`; round 4's `select_popup_item` found them
       positionally instead, the only option before that - `get_value`/
       `set_value`/`perform_action "AXIncrement"`/keystroke-after-focus/
       keystroke-after-a-real-coordinate-click were all confirmed no-ops
       for these controls during this slice's recon; AXPress-on-the-
       opened-dropdown's-AXMenuItem is the one that actually works - see
       macos_ui.applescript's history). Closes via the window's own close
       button (`close_window`), not a signal, so the app has a real chance
       to flush - though `super::persist(store)` already runs synchronously
       on every settings change, so this mostly matters for matching the
       handoff's letter ("not kill -9").
    B. Relaunches with no CLI args: the fixture tab must restore (RFC-035,
       `restore_tabs` - only reached when no explicit startup pair, per
       `app.rs`), and Theme/Language must read back as set. A Japanese
       label (the header's own "Settings"/"設定" button) must render in
       Japanese - a practical-workflow check, not a translation audit.
    C. Relaunches with explicit CLI args (a different, distinct pair):
       `StartupRequest::Compare` takes the `into_compare_request()` branch,
       which never calls `restore_tabs` (`app.rs`) - the F34 tab must NOT
       reappear alongside the explicitly-requested one.

    Font size is NOT changed via the UI in this case: every accessibility
    technique tried against the font-size `AXTextField` spinner during this
    slice's recon failed to actually change its value (direct AXValue
    write, `AXIncrement`, keystroke after `set focused`, keystroke after a
    UI-element `click`, keystroke after a real coordinate `click at {x,y}`
    with the process made frontmost first) - five independent attempts,
    all silent no-ops on readback. This is recorded here as explicitly NOT
    executed / manual-outstanding (mirroring F45's shape and the handoff
    §3 treatment of P04's keyboard path), not silently skipped or claimed
    covered - see the case's OK/report output.

    `--break`: asserts the restored Theme reads back as "Light" (the
    default, never what this case actually sets it to) - false under real
    (persisted-and-restored) behaviour, so this must fail.

    KNOWN RESULT: this case's normal-mode run genuinely FAILS on the
    tab-restore assertion, not because of a harness bug - see the PRODUCT
    DEFECT comment right after `tempfile.TemporaryDirectory()` below for
    the full root-cause writeup (confirmed via `recon_session_save`):
    session.json is never written for a CLI-opened tab that's never closed
    again before quitting, because the tabs-changed `use_effect` meant to
    auto-persist it doesn't actually write, while direct save call sites
    (`close_tab`, settings' `persist`) do. Settings restoration (Theme/
    Language) is checked and passes; tab restoration is checked and fails,
    honestly, per the handoff's "do not weaken a case to make it pass."
    """
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        # PRODUCT DEFECT, confirmed via real CI dispatches, registered here
        # and reported in the M5-B report - NOT fixed:
        #
        # session.json is never written for a tab opened via CLI startup
        # that is never closed again before the app quits. Root cause,
        # isolated across several dispatches (chased two wrong hypotheses
        # first - missing config directory, then App Sandbox entitlements;
        # both ruled out: pre-creating the directory below didn't fix it,
        # and `codesign -d --entitlements` came back empty/unsigned, no
        # sandbox): app.rs registers a `use_effect` that's supposed to
        # auto-persist the session on every `store.tabs` mutation -
        #   use_effect(move || { let _tabs = store.tabs.read(); save_session(&store); });
        # `recon_session_save` proved this effect does not actually write
        # session.json when the tab is pushed via `open_compare_request`
        # during startup's `use_hook` (file still missing 1.5s after the
        # tab renders), while `close_tab`'s *direct*, non-reactive call to
        # `save_session` (state/session.rs) - triggered from a real onclick
        # handler, not a reactive effect - writes correctly in the exact
        # same environment moments later. settings.json's independent,
        # synchronous `persist(store)` (ui/view/settings.rs, also a direct
        # onclick/onchange call, never reactive) also writes correctly -
        # this narrows the defect specifically to the reactive tabs-changed
        # effect, not to persistence, the config directory, or sandboxing.
        # Practical impact: a session opened via `forskscope <left> <right>`
        # and closed without any other tab-list-mutating action in between
        # (e.g. quit immediately, or close via the window's own close
        # button as this case does) never gets recorded - restart loses it
        # silently. Separately, both `persist_session` and `persist_settings`
        # discard their `repo.save(...)` Result with `let _ =`, so this (or
        # any other write failure) would never surface to the user either
        # way.
        #
        # This case is left to genuinely fail at the tab-restore assertion
        # below because of this real defect - not worked around. Settings
        # restoration (Theme/Language, via the working settings.json path)
        # is still checked and reported, so a run's FAIL output shows
        # exactly what did and didn't survive the restart.
        _config_dir(home).mkdir(parents=True, exist_ok=True)

        left1 = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
        right1 = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"

        # ── Launch A: open a tab, change Theme/Language, close normally ──
        proc = launch(binary, [left1, right1], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1
            rows = wait_rows(14)
            if rows != "14":
                print(f"FAIL: compare view never reached 14 rows (last: {rows!r})", file=sys.stderr)
                return 1

            session_debug_path = _config_dir(home) / "session.json"
            time.sleep(1.0)
            print(
                f"DEBUG: session.json right after the tab opened (config dir "
                f"exists={_config_dir(home).exists()}): "
                f"{session_debug_path.read_text() if session_debug_path.exists() else '<missing>'}",
                flush=True,
            )

            r = click_wait("Settings")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not open Settings: {r}", file=sys.stderr)
                return 1
            time.sleep(0.3)

            r = ui("select_popup_item_by_name", "Theme", "Night", timeout=20)
            if not r.startswith("SELECTED"):
                print(f"FAIL: could not select Theme=Night: {r}", file=sys.stderr)
                return 1
            time.sleep(0.5)
            r = poll_ui(
                "get_value_by_name",
                "AXPopUpButton",
                "Theme",
                predicate=lambda r: r == "VALUE: Night",
                timeout=10,
            )
            if r != "VALUE: Night":
                print(f"FAIL: Theme popup does not read back Night: {r}", file=sys.stderr)
                return 1

            settings_debug_path = _config_dir(home) / "settings.json"
            print(
                f"DEBUG: settings.json right after selecting Theme=Night: "
                f"{settings_debug_path.read_text() if settings_debug_path.exists() else '<missing>'}",
                flush=True,
            )

            r = ui("select_popup_item_by_name", "Language", "日本語", timeout=20)
            if not r.startswith("SELECTED"):
                print(f"FAIL: could not select Language=日本語: {r}", file=sys.stderr)
                return 1
            time.sleep(0.5)
            r = poll_ui(
                "get_value_by_name",
                "AXPopUpButton",
                "Language",
                predicate=lambda r: r == "VALUE: 日本語",
                timeout=10,
            )
            if r != "VALUE: 日本語":
                print(f"FAIL: Language popup does not read back 日本語: {r}", file=sys.stderr)
                return 1

            # Settings' own Close button is now rendered in Japanese.
            r = click_wait("閉じる")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not close Settings ('閉じる'): {r}", file=sys.stderr)
                return 1

            r = ui("close_window", timeout=20)
            if not r.startswith("CLOSED"):
                print(f"FAIL: could not close the window: {r}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + 20
            while time.monotonic() < deadline and proc.poll() is None:
                time.sleep(0.3)
            if proc.poll() is None:
                print("FAIL: process still running 20s after closing the window", file=sys.stderr)
                terminate(proc)
                return 1
        finally:
            if proc.poll() is None:
                terminate(proc)

        session_debug_path = _config_dir(home) / "session.json"
        print(
            f"DEBUG: session.json after Launch A close: "
            f"{session_debug_path.read_text() if session_debug_path.exists() else '<missing>'}",
            flush=True,
        )

        # ── Launch B: relaunch with no CLI args - restore ────────────────
        #
        # Order matters here: settings restoration (Theme/Language, via
        # settings.json) and tab restoration (via session.json) go through
        # completely different persistence paths and this slice found they
        # do NOT behave the same way - see the PRODUCT DEFECT note above
        # `_config_dir(home).mkdir(...)`. Checking settings first means a
        # tab-restore failure's FAIL message still reports whether settings
        # genuinely did restore, rather than the case aborting before ever
        # finding out.
        proc = launch(binary, [], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            r = find_wait("設定", timeout=10)
            if not r.startswith("FOUND"):
                print(f"FAIL: no Japanese label ('設定') found after restart: {r}", file=sys.stderr)
                return 1

            r = click_wait("設定")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not reopen Settings ('設定'): {r}", file=sys.stderr)
                return 1
            time.sleep(0.3)

            # The persisted language is Japanese now, so these two popup
            # buttons' own accessible names read back in Japanese too
            # (F261: the name is the same label text a sighted user reads
            # - "テーマ"/"言語" - not a fixed English string).
            expected_theme = "Light" if break_mode else "Night"
            r = poll_ui(
                "get_value_by_name",
                "AXPopUpButton",
                "テーマ",
                predicate=lambda r: r == f"VALUE: {expected_theme}",
                timeout=10,
            )
            if r != f"VALUE: {expected_theme}":
                print(
                    f"FAIL: restored Theme {r!r} != expected 'VALUE: {expected_theme}'",
                    file=sys.stderr,
                )
                return 1
            r = poll_ui(
                "get_value_by_name",
                "AXPopUpButton",
                "言語",
                predicate=lambda r: r == "VALUE: 日本語",
                timeout=10,
            )
            if r != "VALUE: 日本語":
                print(f"FAIL: restored Language {r!r} != 'VALUE: 日本語'", file=sys.stderr)
                return 1

            r = click_wait("閉じる")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not close Settings ('閉じる'): {r}", file=sys.stderr)
                return 1

            rows = wait_rows(14)
            if rows != "14":
                print(
                    f"FAIL: fixture tab did not restore (rows: {rows!r}, expected 14). "
                    "Settings DID restore correctly (Theme/Language confirmed above) - "
                    "this is the PRODUCT DEFECT registered at the top of this case: "
                    "session.json is never written for a tab opened via CLI startup "
                    "that is never closed before quitting (the tabs-changed use_effect "
                    "in app.rs does not persist it; only direct save_session call "
                    "sites like close_tab do, confirmed via recon_session_save). This "
                    "is the case's real, expected result given that defect, not a "
                    "harness bug - do not weaken this assertion to hide it.",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

        # ── Launch C: relaunch with explicit CLI args - no restore ───────
        pair_dir = Path(scratch) / "explicit-pair"
        pair_dir.mkdir()
        left2 = pair_dir / "left" / "explicit.txt"
        right2 = pair_dir / "right" / "explicit.txt"
        left2.parent.mkdir()
        right2.parent.mkdir()
        left2.write_text("alpha\nbeta\ngamma\n")
        right2.write_text("alpha\nBETA\ngamma\n")

        proc = launch(binary, [left2, right2], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            r = find_wait("explicit.txt", timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("FOUND"):
                print(
                    f"FAIL: the explicitly-requested pair's tab never appeared: {r}",
                    file=sys.stderr,
                )
                return 1
            r = ui("find_text", "left_all_hunk_kinds.txt", timeout=20)
            if r.startswith("FOUND"):
                print(
                    "FAIL: the old (restored-in-B) fixture tab reappeared alongside "
                    "the explicit CLI compare - explicit args must not restore the "
                    "previous session",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print(
        "OK: Theme (Night) and Language (日本語) survived a normal close+restart "
        "and a Japanese label rendered post-restart; a CLI-opened tab restored "
        "automatically on a no-args relaunch but was NOT restored when the "
        "relaunch gave explicit file args. Font size was NOT changed via the UI "
        "in this run - every accessibility technique tried against the font-size "
        "spinner (AXValue write, AXIncrement, keystroke after focus/click/real-"
        "coordinate-click) was a confirmed no-op; recorded here as manual-"
        "outstanding, not covered."
    )
    return 0


# ── P06 — Async identity ────────────────────────────────────────────────────


def _generate_large_pair(dir_, left_name, right_name, n_lines, sentinel):
    """Two genuinely large text files (`n_lines` lines each) - real work
    for `compute_diff`, not a synthetic delay hook - with the sentinel
    line placed *near the top* (line 5), not the middle or the end.
    `recon_generated_pair_alone` proved this the hard way: a sentinel at
    the last line, then at the midpoint, was never findable even in a
    single isolated process with no other complication whatsoever
    (count_rows stayed 0; only the file's first line was ever findable,
    even after 60s+ of polling) - consistent with the diff view
    virtualizing/lazily rendering rows outside the initial viewport, so
    accessibility queries only ever see what's visible without scrolling.
    Content that must be accessibility-findable belongs near the top;
    everything after it is just bulk padding for `compute_diff`'s
    benefit, not expected to ever be queried. RFC-078: "Deterministic
    automated tests remain the primary proof; this case confirms runtime
    integration" - a large file is the light, real way to get a loading
    window, not elaborate timing machinery."""
    left_path = Path(dir_) / left_name
    right_path = Path(dir_) / right_name
    left_lines = []
    right_lines = []
    sentinel_index = 5
    for i in range(n_lines):
        base = f"line {i:07d} padding text to make the diff heavier xxxxxxxxxxxxxxxxxxxx\n"
        left_lines.append(base)
        if i == sentinel_index:
            right_lines.append(f"{sentinel}\n")
        elif i % 20 == 10:
            right_lines.append(f"line {i:07d} CHANGED padding text yyyyyyyyyyyyyyyyyyyyyyyyyy\n")
        else:
            right_lines.append(base)
    left_path.write_text("".join(left_lines))
    right_path.write_text("".join(right_lines))
    return left_path, right_path


def _click_any_wait(needle, timeout=LAUNCH_TIMEOUT_S):
    """Like `click_wait`, but via `click_any` (no AXButton role filter) -
    for tabs, which WebKit maps to `AXRadioButton`, not `AXButton`
    (confirmed by `recon_tab_plus_explorer`'s own use of `click_any` for
    the Explorer tab, not `click_button`)."""
    return poll_ui("click_any", needle, predicate=lambda r: r.startswith("CLICKED"), timeout=timeout)


def _p06_click_first_wait(needle, role_wanted, skip, timeout=LAUNCH_TIMEOUT_S):
    """`p06`-only (review 315/round 9): `click_first` walks depth-first
    via `UI elements of`, one node at a time, stopping at the first
    match - not `click_any`/`click_row_side`'s whole-window
    `safeContents` walk, exactly the bulk-query class this case's own
    rebuild was meant to avoid while another tab is still loading.
    Polled, since the Explorer tab/pair B's rows may not exist yet.
    `skip` is `click_row_side`'s own left=0/right=1 convention: how many
    matches to pass over before clicking the next one."""
    return poll_ui(
        "click_first", needle, role_wanted, str(skip),
        predicate=lambda r: r.startswith("CLICKED"),
        timeout=timeout,
    )


def p06(binary, break_mode=False):
    """RFC-078's async-identity case, rebuilt (review 309/310, B4 stage
    B3 round 2) to the same single-process, two-sub-test shape
    `linux_harness.py`'s `p06` uses, after two earlier false starts:

    1. **(Historical, pre-this-round) In-app, as RFC-078 literally
       describes**: switch to Explorer while tab 0 loads, pick a second
       pair there, open it as tab 1, close tab 0 mid-load. Hung 45s+ in
       accessibility queries against Explorer while another tab's load
       was in progress.
    2. **(Historical) Two concurrent processes**, the handoff's own
       pre-approved fallback at the time. Still unreliable even with
       unambiguous PID-based addressing.
    3. **(Until this round) Two sequential, never-overlapping
       launches** - materially weaker than RFC-078's description (see
       `0.167.0/macos-aarch64.md`'s P06 section for that version's full
       account); kept after (1) and (2)'s real root cause turned out to
       be unrelated to concurrency at all: a generated pair's sentinel
       line never reaching the accessibility tree past a ~30-100-line
       size threshold (`recon_generated_pair_alone`), not a process or
       UI-interaction problem.

    **This function goes back to shape (1)**, now that
    `recon_tab_plus_explorer` narrowed (1)'s own hang to a *query*
    problem, not a file-size or fundamental-concurrency one: a *bulk*
    query against Explorer (`count_rows`, `dump_roles`) is what stalls
    while another tab is still loading, not a *targeted* one. Every
    query below while pair A's tab may still be loading is therefore
    targeted (`click_any`/`click_button`/`find_text`/`click_row_side`),
    never a bulk one - and pair B, the only pair whose *content* is ever
    queried, stays at the confirmed-safe <=30-line size
    (`_generate_large_pair`'s own size-investigation docstring); pair A's
    size is unconstrained by that limit since this case only waits for
    its tab to exist and closes it, never queries its rendered content.

    **Honesty note, not a confidence claim**: this specific rebuild is
    untested beyond `recon_tab_plus_explorer`'s own narrower probe - this
    exact in-app design was abandoned once before in real CI, and closing
    a tab via a keyboard Delete (RFC-087's documented mechanism, used
    successfully on Linux) has no prior attempt on macOS in this file at
    all. The architect's own "two normal and one `--break`" dispatch
    budget for this rebuild is its real verification, not this reasoning.
    If it still hangs or fails unreliably, reverting to the sequential
    two-launch shape above (kept in history, not deleted silently were
    this to fail) is the fallback, not further loosening this check.

    1. Launch with pair A (CLI 2-arg, tab 0). Switch to Explorer as fast
       as possible, pick pair B via its tree rows (placed directly under
       `$HOME` so no path navigation is needed - `recon_explorer`'s own
       trick) and the Compare button, opening tab 1 - both while pair A's
       diff may still be computing. Close tab 0 (pair A) via the same
       "select the tab, then Delete" mechanism RFC-087/`tabs.rs` document,
       which bypasses the dirty check specifically while loading. The
       single remaining tab must then show pair B's *own* content, not
       pair A's.
    2. On the surviving tab, trigger Reload twice in quick succession,
       changing the right file's content in between, and confirm the
       final render reflects the *second* (latest) request, not the
       first.

    `--break`: asserts the first (stale) reload's sentinel is what's
    displayed instead of the second's - false under real (last-reload-
    wins) behaviour, so this must fail; per handoff §6, a vacuous version
    of this check would pass on "some reload happened" alone.
    """
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()

        sentinel_b_v1 = "ASYNC-IDENTITY-SENTINEL-PAIR-B-RELOAD-V1"
        sentinel_b_v2 = "ASYNC-IDENTITY-SENTINEL-PAIR-B-RELOAD-V2"

        def _rewrite_right_b_with_sentinel(right_path, left_path, new_sentinel):
            # Keep the same 30-line shape as the original pair - a reload
            # that suddenly shrinks the file to 2 lines makes for a much
            # bigger structural diff than the ones already confirmed to
            # render reliably (see _generate_large_pair's docstring for
            # the size investigation this is built on).
            n = len(left_path.read_text().splitlines())
            lines = []
            for i in range(n):
                if i == 5:
                    lines.append(f"{new_sentinel}\n")
                elif i % 20 == 10:
                    lines.append(f"line {i:07d} CHANGED padding text yyyyyyyyyyyyyyyyyyyyyyyyyy\n")
                else:
                    lines.append(
                        f"line {i:07d} padding text to make the diff heavier xxxxxxxxxxxxxxxxxxxx\n"
                    )
            right_path.write_text("".join(lines))

        # Pair A: large enough for a real, non-instant load window - its
        # own rendered content is never queried here, only that its tab
        # exists and can be closed, so F63's ~30-100-line rendering limit
        # does not apply to it (unlike pair B below).
        left_a, right_a = _generate_large_pair(
            scratch, "pair-a-left.txt", "pair-a-right.txt", 20_000, "PAIR-A-UNUSED-SENTINEL"
        )
        # Pair B: placed directly under $HOME (recon_explorer's trick -
        # both Explorer panes default to $HOME, so no navigation is
        # needed to see these two rows) at the confirmed-safe <=30-line
        # size, since its content (the sentinels below) IS queried.
        left_b, right_b = _generate_large_pair(home, "pair-b-left.txt", "pair-b-right.txt", 30, sentinel_b_v1)

        proc = launch(binary, [left_a, right_a], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: never registered a window: {exc}", file=sys.stderr)
                return 1

            # Switch to Explorer without waiting for pair A's tab to
            # finish loading - targeted click, not a bulk query.
            # Review 315/round 9: `click_first`, not `click_any` - see
            # `_p06_click_first_wait`.
            r = _p06_click_first_wait("Explorer", "", 0, timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click the Explorer tab: {r}", file=sys.stderr)
                return 1

            r = _p06_click_first_wait("pair-b-left.txt", "AXRow", 0, timeout=45)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not pick pair B's left file in Explorer: {r}", file=sys.stderr)
                return 1
            r = _p06_click_first_wait("pair-b-right.txt", "AXRow", 1, timeout=45)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not pick pair B's right file in Explorer: {r}", file=sys.stderr)
                return 1

            r = click_wait("Compare", timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Compare for pair B: {r}", file=sys.stderr)
                return 1

            # RFC-087 §1 / tabs.rs: select the tab, then Delete - the one
            # accessible path that bypasses the dirty check while loading
            # (no separate "Close ..." element exists in the accessible
            # tree at all, by design; review 311's "use the close button"
            # names this same select-then-Delete mechanism, which is what
            # the Linux harness's own `close_tab_via_keyboard` does too -
            # there is no separate close *button* in either tree).
            #
            # review 311: previously sent Delete right after the click,
            # with no check that the tab actually took keyboard focus
            # first (Linux's own `close_tab_via_keyboard` never sends its
            # key without that check either - `do_action`/AT-SPI `click`
            # doesn't reliably establish real keyboard focus the way a
            # genuine click does). Poll `find_focused` for this specific
            # tab before sending anything; send nothing if it never does.
            r = _click_any_wait("pair-a-left.txt", timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not select pair A's tab: {r}", file=sys.stderr)
                return 1
            r = poll_ui(
                "find_focused", "AXRadioButton",
                predicate=lambda r: r.startswith("FOCUSED:") and "pair-a-left.txt" in r,
                timeout=5,
            )
            if not (r.startswith("FOCUSED:") and "pair-a-left.txt" in r):
                print(f"FAIL: pair A's tab never reported AXFocused=true, so no Delete was sent: {r}", file=sys.stderr)
                return 1
            r = ui("send_key", "117", "1", timeout=15)  # 117 = Forward Delete
            if r != "DONE":
                print(f"FAIL: could not send Delete to close pair A's tab: {r}", file=sys.stderr)
                return 1

            r = find_wait(sentinel_b_v1, timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("FOUND"):
                print(
                    f"FAIL: surviving tab does not show pair B's content after closing "
                    f"the loading tab: {r}",
                    file=sys.stderr,
                )
                return 1

            # ── Reload twice in quick succession ────────────────────────
            # --break (review 311: an input, not the expected value - the
            # previous shape here swapped which sentinel was expected
            # instead): the second Reload click below is never dispatched
            # under `--break`. The two assertions after this block always
            # look for sentinel_b_v2 present and sentinel_b_v1 absent, in
            # both modes - under `--break` they fail for a real reason
            # (the second request was never made), not an inverted
            # expectation.
            _rewrite_right_b_with_sentinel(right_b, left_b, sentinel_b_v1)
            r = click_wait("Reload files from disk")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Reload (first): {r}", file=sys.stderr)
                return 1
            # A small gap (not zero) between the two clicks - still well
            # within "quick succession" (both fire long before either
            # reload could plausibly finish), but gives the first click's
            # event handling a moment to actually register before the
            # second fires.
            time.sleep(0.3)
            _rewrite_right_b_with_sentinel(right_b, left_b, sentinel_b_v2)
            if not break_mode:
                try:
                    r = ui("click_button", "Reload files from disk", timeout=30)
                except subprocess.TimeoutExpired:
                    r = ""
                if not r.startswith("CLICKED"):
                    print(f"FAIL: could not click Reload (second): {r}", file=sys.stderr)
                    return 1

            r = find_wait(sentinel_b_v2, timeout=LAUNCH_TIMEOUT_S)
            if not r.startswith("FOUND"):
                print(
                    f"FAIL: after reloading twice, {sentinel_b_v2!r} is not present - the "
                    f"latest reload request did not win: {r}",
                    file=sys.stderr,
                )
                return 1
            # Unconditional in both modes, matching the fix above and
            # `linux_harness.py`'s own equivalent check (review 309/310):
            # this was previously skipped entirely under `--break`, which
            # this round's fix elsewhere no longer relies on - the first
            # assertion above already fails for real under `--break`
            # (only the first reload ever ran), and this one is just as
            # true either way (v1's sentinel is genuinely still present
            # when only the first reload ran).
            try:
                r = ui("find_text", sentinel_b_v1, timeout=45)
            except subprocess.TimeoutExpired:
                r = "NOT_FOUND"
            if r.startswith("FOUND"):
                print(
                    "FAIL: the first (stale) reload's sentinel is still visible - "
                    "the second reload should have won",
                    file=sys.stderr,
                )
                return 1
        finally:
            terminate(proc)

    print(
        "OK: closing a loading tab (pair A) leaves the correct sibling tab's content "
        "(pair B, selected via Explorer while pair A was still loading); a second "
        "reload's result wins over the first's."
    )
    return 0


# ── P07 — Explorer and directory report ─────────────────────────────────────


def _manifests_dir(home):
    """Batch copy's manifest directory: `dirs_next::data_dir()` on macOS
    resolves to the same base as `_config_dir`'s `dirs_next::config_dir()`
    (`$HOME/Library/Application Support` - macOS does not distinguish
    config vs. data the way XDG does), joined with `forskscope/manifests`
    per `ui/overlay/modals/copy.rs`'s `manifest_dir` construction."""
    return _config_dir(home) / "manifests"


def p07(binary, break_mode=False):
    """RFC-078's P07: navigation/history/focused-pane keyboard behaviour,
    equal/different/one-sided statuses, deep comparison progress and
    filters, and per-file/batch copy with confirmation, backup, manifest,
    and result summary.

    **"Focused-pane keyboard behaviour" is NOT executed** - it hits the
    same structurally-not-CI-verifiable limitation as P04's keyboard-Enter
    path and P11's items 1/3/4 (handoff M5-C §6): F6 pane-toggle and the
    aligned tree's arrow-key navigation are raw `onkeydown` handling with
    no accessible action to invoke. Recorded here, not silently skipped -
    see this case's OK output.

    **F72, FIXED (verified against 0.167.1, review 070; found via this
    case and registered here against 0.167.0).** Back correctly returns to
    the previous directory, and Forward now correctly stays available
    rather than the permanent-disable defect this case originally found:
    `explorer.rs`'s `on_back` handler used to call both `NavHistory::back()`
    (which only moves an index) and then `navigate_to()`, whose
    *unconditional* re-push onto the same history truncated the forward
    entry `back()` never touched. Fixed by routing Back/Forward through a
    non-pushing `navigate_to_from_history` instead. Not macOS-specific -
    shared `dir_pane.rs`/`explorer.rs` code; Linux and Windows confirm the
    same fix independently.

    Navigation/history *is* executed, via
    `PathBar`'s "↑" (Go up one directory) plus the Back/Forward toolbar
    buttons - all three ordinary, single `AXPress` clicks, the same
    rock-solid technique every other button in this harness relies on -
    but only on the LEFT pane. Directory-descent via a directory row
    (double-click, or typing a path into `PathBar`'s edit mode and
    submitting via Return/blur) was tried first and real dispatches ruled
    out every variant; separately, three more real dispatches (two
    occurrence indices, both click orderings) established that the RIGHT
    pane's own PathBar buttons do not respond to this harness's `click`
    technique the way the left pane's do - a genuine, evidenced HARNESS/
    TECHNIQUE LIMITATION, not a product defect, recorded here and in
    `click_button_nth`'s own header comment rather than silently dropped,
    since it rules out an entire technique family for any future work on
    the right-hand pane specifically. Only the left pane's button clicks
    and plain row picks (`click_row_side`, both sides) proved reliable.

    **F73/F68, FIXED (verified against 0.167.1, review 070; found via this
    case and registered here against 0.167.0).** `DeepRow`'s PER-ROW copy
    buttons (deep_compare.rs) used to compute their src/dst paths from
    `store.settings.read().last_left_dir`/`last_right_dir` (Explorer's own
    "remembered pane directory" setting) instead of the deep-compare view's
    own `left_root`/`right_root` props (the actual roots being compared).
    `BatchCopyButtons` never shared this defect - a real dispatch confirmed
    its manifest entries' `src` genuinely came from `right_root` (`root-b`),
    not `last_right_dir` - so only the per-row path needed the fix. `DeepRow`
    now takes `left_root`/`right_root` as props directly, the same as
    `BatchCopyButtons` always did; `last_left_dir`/`last_right_dir` no
    longer have any influence on where a per-row copy lands. Concretely
    verified in the case body: even with `last_right_dir` still seeded to
    `$HOME` rather than `root-b` (the harness/technique limitation below
    means the right pane can never be navigated there to correct it), a
    per-row copy now lands at `root-b/aaa-changed.txt` - verified via a real
    backup and overwrite - while the old wrong location, `$HOME/aaa-
    changed.txt`, is verified untouched.

    Fixture: `$HOME` contains two sibling directories, `root-a` and
    `root-b`, plus a placeholder `aaa-changed.txt` at `$HOME`'s own top
    level - the old wrong-location write's target before F73's fix, kept
    seeded so its continued absence of any change is itself part of what
    this case verifies. `last_left_dir` is seeded to `root-a` directly;
    `last_right_dir` is seeded to (and stays at) `$HOME` itself, never
    `root-b` - Explorer opens with the left pane already inside `root-a`,
    the right pane at `$HOME`. Both `root-a` and `root-b` are picked as
    deep-compare targets by going "↑" once on the LEFT pane only (revealing
    `$HOME`'s listing, which the right pane already shows) and using the
    same `click_row_side` technique M5-B's P06 recon established for each
    side, then "←" on the left pane back into `root-a` - which, now that
    F72 is fixed, also leaves Forward correctly available and restores
    `last_left_dir` to `root-a` exactly:

    - `aaa-changed.txt` - differs on both sides (Changed). Named to sort
      alphabetically first (`recursive_diff`'s `BTreeMap<PathBuf, _>` is
      key-sorted) so its per-row "Copy to right" button is the first exact
      match in document order - the per-file copy test's target.
    - `equal.txt` - identical on both sides (Equal) - the default
      "Different" filter's negative case.
    - `left-only.txt` - only in `root-a` (LeftOnly).
    - `right-only-1.txt`, `right-only-2.txt` - only in `root-b`
      (RightOnly x2) - the "Copy to left" batch's real, multi-item content.
      Batch copy was never affected by F73 (it reads `right_root`, not
      `last_right_dir` - see above), so both succeed genuinely.
      `aaa-changed.txt` also lands in this batch (Changed contributes to
      both directions, and the per-file copy above doesn't refresh the
      view's own `entries` snapshot) - not worked around, since it is
      exactly what gives the batch a real *existing*-destination, real-
      backup entry to verify alongside the two entries that genuinely
      fail.

    Batch-copy assertion, per the handoff's explicit instruction (and F62's
    lesson): the manifest JSON's actual entries and the backup file's
    actual bytes are read and checked, not just "the operation reported
    success".

    `--break`: the batch manifest's backup-bytes check is flipped to expect
    a string real backup content can never be - false under real (correct
    backup) behaviour, so this must fail.
    """
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        # Pre-create the config directory, matching P08/P12's own
        # established caution (M5-B) - a real dispatch found settings.json
        # never getting written at all on a truly fresh $HOME. This is
        # F61: `build_envelope_json`'s own doc comment (persist/schema/
        # repository.rs) confirms a fresh install's first write has nowhere
        # to go without its parent directory existing first - a known,
        # already-tracked, out-of-scope-here defect (the fix is real but
        # not in 0.167.0, per the handoff's constraint against testing a
        # rebuilt binary), not a new finding. Pre-creating it is the
        # correct test-setup accommodation, same as P08/P12 already do.
        _config_dir(home).mkdir(parents=True, exist_ok=True)

        root_a = home / "root-a"
        root_b = home / "root-b"
        root_a.mkdir()
        root_b.mkdir()
        (root_a / "aaa-changed.txt").write_text("left per-file version\n")
        (root_b / "aaa-changed.txt").write_text("right per-file version - PRE-EXISTING\n")
        (root_a / "equal.txt").write_text("same content\n")
        (root_b / "equal.txt").write_text("same content\n")
        (root_a / "left-only.txt").write_text("only in left\n")
        (root_b / "right-only-1.txt").write_text("only in right one\n")
        (root_b / "right-only-2.txt").write_text("only in right two\n")
        # Placeholder at $HOME's own top level, same name as the per-file
        # copy target below - the old wrong-location write's target before
        # F73's fix (see the case docstring). `last_right_dir` is seeded to
        # (and stays at) $HOME itself, not `root-b`, for the entire case -
        # deliberately never corrected to `root-b`, since the RIGHT
        # Explorer pane's PathBar controls don't respond to this harness's
        # click technique the way the left pane's do (a harness/technique
        # limitation, not a product defect - see the docstring). This is
        # what proves F73's fix actually holds rather than merely not being
        # exercised: `last_right_dir` staying wrong is exactly the
        # condition that produced the original defect, and the per-row
        # copy below must still land correctly despite it.
        (home / "aaa-changed.txt").write_text("stale content at the WRONG location - PRE-EXISTING\n")
        now_ts = int(time.time())
        settings_envelope = {
            "schema_name": "settings",
            "schema_version": 2,
            "app_version": "0.167.0",
            "created_unix": now_ts,
            "updated_unix": now_ts,
            "payload": {
                "active_profile": 0,
                "appearance_font_family": "system-mono",
                "appearance_font_size": 14,
                "context_lines": 3,
                "density": "comfortable",
                "diff_font_family": "system-mono",
                "diff_font_size": 14,
                "enable_binary_comparison": False,
                "explorer_compact": False,
                "ignore_dirs": "",
                "ignore_extensions": "",
                "language": "en",
                "last_left_dir": str(root_a),
                "last_right_dir": str(home),
                "newline_policy": "preserve",
                "performance": {
                    "large_text_threshold_bytes": 67108864,
                    "max_directory_entries_eager": 500,
                    "max_eager_lines": 50000,
                    "max_eager_text_bytes": 524288,
                    "max_inline_diff_chars_per_hunk": 2000,
                    "medium_text_threshold_bytes": 4194304,
                },
                "profiles": [
                    {"algorithm": "myers", "built_in": True, "case": "sensitive",
                     "inline_mode": "lazy", "name": "Exact (default)",
                     "newlines": "significant", "whitespace": "significant"},
                    {"algorithm": "myers", "built_in": True, "case": "sensitive",
                     "inline_mode": "lazy", "name": "Ignore whitespace",
                     "newlines": "significant", "whitespace": "ignore-all"},
                    {"algorithm": "myers", "built_in": True, "case": "insensitive",
                     "inline_mode": "lazy", "name": "Ignore case",
                     "newlines": "significant", "whitespace": "significant"},
                    {"algorithm": "histogram", "built_in": True, "case": "sensitive",
                     "inline_mode": "lazy", "name": "Histogram",
                     "newlines": "significant", "whitespace": "significant"},
                ],
                "recent_limit": 20,
                "remember_explorer_dirs": True,
                "restore_session": True,
                "show_line_numbers": True,
                "theme": "dark",
                "wrap_long_lines": False,
            },
        }
        (_config_dir(home) / "settings.json").write_text(json.dumps(settings_envelope))

        proc = launch(binary, [], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            r = poll_ui(
                "count_rows", predicate=lambda r: r not in ("0", ""), timeout=LAUNCH_TIMEOUT_S
            )
            if r in ("0", ""):
                print(f"FAIL: Explorer never showed any rows at root-a (last: {r!r})", file=sys.stderr)
                return 1

            # ── Navigation/history, AND picking root-a/root-b as deep-
            # compare targets (mouse-driven; the keyboard sub-part is NOT
            # executed - see this case's OK output) ─────────────────────
            #
            # Real, extensive iteration preceded this final design and is
            # recorded here rather than silently dropped, since it rules
            # out entire technique families for any future work on this
            # same control family: `double_click_row_side` (two positioned
            # `click at {x,y}` events at a directory row) did not trigger
            # `tree.rs`'s `ondoubleclick` at all; `PathBar`'s edit-path
            # mode (`type_into`'s Cmd+A/keystroke, `set_value`'s direct
            # AXValue write, `key code 36` Return, `click_title_bar`'s
            # blur) never produced real navigation either, despite
            # `find_focused` confirming the field genuinely had focus -
            # unlike Save As's identical-looking field in P05, where the
            # same techniques demonstrably worked. Only plain, single
            # `AXPress` clicks on `PathBar`'s own "↑"/"←"/"→" buttons and
            # `click_row_side` picks - the same rock-solid mechanism every
            # other case in this harness relies on - proved reliable.
            #
            # Since Explorer starts with the left pane AT `root-a` and the
            # right AT `$HOME` itself (the seeded `last_left_dir`/
            # `last_right_dir` above - see the fixture-setup comment for
            # why the right pane is seeded to `$HOME`, not `root-b`, and
            # stays there for this entire case), going "↑" once on the
            # left pane reveals `$HOME` (listing `root-a`/`root-b`/
            # `Library`) - real, single-click navigation, not a
            # workaround. The right pane needs no navigation at all: it
            # already shows `$HOME`'s own listing from launch. Three real
            # dispatches (two occurrence indices, both click orderings)
            # conclusively found the right pane's own PathBar buttons do
            # not respond to this harness's `click` technique the way the
            # left pane's do - kept here as `click_button_nth`'s own
            # header comment documents, since it rules out this entire
            # technique for any future work on the right-hand pane.
            # B2 closed (handoff 146, review 308): this searched for the
            # bare glyph "↑" and failed identically in both modes against
            # 0.205.0 (round 1) - `dir_pane.rs:309` gives the button a
            # real `aria_label`/`title` now ("Go up one directory"),
            # which AX exposes in place of the glyph, same as Linux/
            # Windows p07's `0a02f660` fix. The click mechanism itself
            # (plain `AXPress`) is unchanged; only the search string is.
            r = click_wait("Go up one directory", exact=True, timeout=10)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click 'Go up one directory' on the left: {r}", file=sys.stderr)
                return 1
            r = find_wait("left-only.txt", timeout=10, want_found=False)
            if r.startswith("FOUND"):
                print(f"FAIL: left pane's 'Go up' did not leave root-a: {r}", file=sys.stderr)
                return 1

            # Both panes now show $HOME (root-a/root-b/Library each) -
            # pick root-a via the left pane's own copy, root-b via the
            # right's, the same occurrence disambiguation P06's recon
            # established for a shared-parent aligned view.
            r = ui("click_row_side", "root-a", "left", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not pick root-a on the left: {r}", file=sys.stderr)
                return 1
            r = ui("click_row_side", "root-b", "right", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not pick root-b on the right: {r}", file=sys.stderr)
                return 1

            # Same fix as "Go up one directory" above: real aria_label
            # now ("Back"), not the bare glyph "←".
            r = click_wait("Back", exact=True, timeout=10)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Back on the left: {r}", file=sys.stderr)
                return 1
            r = find_wait("left-only.txt", timeout=10)
            if not r.startswith("FOUND"):
                print(f"FAIL: Back did not return the left pane to root-a: {r}", file=sys.stderr)
                return 1

            # F72, FIXED (verified against 0.167.1, review 070 - previously
            # a registered product defect against 0.167.0, not fixed at
            # that time). Back correctly returns to the previous directory;
            # Forward now correctly stays enabled, not permanently disabled
            # the way `explorer.rs`'s `on_back` handler used to leave it -
            # `on_back` called both `history.write().back()` (moves `idx`
            # only, per `NavHistory`) and then `navigate_to(p, ...)`, whose
            # unconditional `history.write().push(path)` truncated and
            # destroyed the still-live forward entry `back()` never touched.
            # Fixed by routing Back/Forward through a non-pushing
            # `navigate_to_from_history` instead. Shared `dir_pane.rs`/
            # `explorer.rs` code, not macOS-specific - Linux/Windows confirm
            # the same fix independently.
            # Same fix: real aria_label now ("Forward"), not "→".
            r = poll_ui(
                "click_button", "Forward",
                predicate=lambda r: r.startswith("CLICKED") or r.startswith("DISABLED"),
                timeout=10,
            )
            forward_is_enabled = r.startswith("CLICKED")
            if break_mode:
                # The impossible expectation: Forward disabled after Back,
                # which the real (fixed) behaviour never satisfies.
                if not forward_is_enabled:
                    print(
                        "WARNING: --break's impossible condition (Forward disabled "
                        "after Back) was satisfied - either F72 has regressed, or "
                        "this check is not exercising what it claims to. "
                        "Investigate before trusting the normal-mode run's pass.",
                        file=sys.stderr,
                    )
                    return 1
                print(
                    f"FAIL (expected, --break): Forward is enabled after Back "
                    f"({r!r}) - the real (fixed) behaviour --break's impossible "
                    "expectation ('disabled') was checked against.",
                    file=sys.stderr,
                )
                return 1
            if not forward_is_enabled:
                print(
                    f"FAIL: Forward is disabled after Back ({r!r}) - F72 has "
                    "regressed: this run's state does not match the fix "
                    "confirmed against 0.167.1.",
                    file=sys.stderr,
                )
                return 1

            # Both picks (root-a/root-b) were made earlier, right after
            # going "↑" to $HOME - open the deep compare now.
            r = click_wait("Compare", timeout=10)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Compare: {r}", file=sys.stderr)
                return 1

            # ── Equal/different/one-sided statuses, deep-compare stats ────
            # `equal.txt` is deliberately NOT checked here - the default
            # filter is DeepFilter::Different, which excludes Equal
            # entries by design (checked below, under the "All" filter,
            # where it belongs).
            for needle in ("aaa-changed.txt", "left-only.txt", "right-only-1.txt", "right-only-2.txt"):
                r = find_wait(needle, timeout=LAUNCH_TIMEOUT_S)
                if not r.startswith("FOUND"):
                    print(f"FAIL: deep-compare row for {needle!r} never appeared: {r}", file=sys.stderr)
                    return 1
            r = find_wait("different", timeout=10)
            if not r.startswith("FOUND"):
                print(f"FAIL: deep-compare summary stats never appeared: {r}", file=sys.stderr)
                return 1

            # ── Filters ────────────────────────────────────────────────────
            r = find_wait("equal.txt", timeout=5, want_found=False)
            if r.startswith("FOUND"):
                print(
                    f"FAIL: 'equal.txt' visible under the default 'Different' filter: {r}",
                    file=sys.stderr,
                )
                return 1
            r = ui("click_button_exact", "All", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click the 'All' filter: {r}", file=sys.stderr)
                return 1
            r = find_wait("equal.txt", timeout=10)
            if not r.startswith("FOUND"):
                print(f"FAIL: 'equal.txt' not visible under the 'All' filter: {r}", file=sys.stderr)
                return 1
            r = click_wait("Equal only", timeout=10)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click the 'Equal only' filter: {r}", file=sys.stderr)
                return 1
            r = find_wait("left-only.txt", timeout=5, want_found=False)
            if r.startswith("FOUND"):
                print(
                    f"FAIL: 'left-only.txt' visible under the 'Equal only' filter: {r}",
                    file=sys.stderr,
                )
                return 1
            r = ui("click_button_exact", "Different", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not restore the 'Different' filter: {r}", file=sys.stderr)
                return 1

            # ── Per-file copy: confirmation modal, backup - and F73's fix
            # verified by its concrete, on-disk consequence ─────────────────
            #
            # F73, FIXED (verified against 0.167.1, review 070). Before the
            # fix, `last_right_dir` being `$HOME` (not `root-b`) made this
            # button's real destination `$HOME/aaa-changed.txt`, not
            # `root-b/aaa-changed.txt` - the file the deep-compare view is
            # actually showing as "Changed". `DeepRow` now takes `left_root`/
            # `right_root` as props instead of reading `last_left_dir`/
            # `last_right_dir` at all, so the seeded (and deliberately
            # never-updated) `last_right_dir` can no longer influence this -
            # both are checked: the correct destination (`root-b`) gets a
            # genuine, verified backup and overwrite, and the old wrong
            # location (`$HOME`) is confirmed UNTOUCHED - the concrete,
            # on-disk proof the fix holds, not just an inference from the
            # confirmation modal's displayed path.
            r = click_wait("Copy to right", exact=True, timeout=10)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click the per-file 'Copy to right' button: {r}", file=sys.stderr)
                return 1
            r = find_wait("Copy this file?", timeout=10)
            if not r.startswith("FOUND"):
                print(f"FAIL: per-file copy confirmation modal never appeared: {r}", file=sys.stderr)
                return 1
            r = ui("click_button_exact", "Copy file", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not confirm the per-file copy: {r}", file=sys.stderr)
                return 1

            per_file_bak = root_b / "aaa-changed.txt.bak"
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            per_file_bak_bytes = None
            while time.monotonic() < deadline:
                if per_file_bak.exists():
                    per_file_bak_bytes = per_file_bak.read_bytes()
                    break
                time.sleep(0.5)
            if per_file_bak_bytes is None:
                print(
                    f"FAIL: per-file copy did not create a .bak backup at {per_file_bak} "
                    "- F73 has regressed: the copy did not land at the compare root",
                    file=sys.stderr,
                )
                return 1
            if per_file_bak_bytes != b"right per-file version - PRE-EXISTING\n":
                print(
                    f"FAIL: per-file .bak content {per_file_bak_bytes!r} != the "
                    "pre-copy destination content",
                    file=sys.stderr,
                )
                return 1
            # Polled, not a single read - a real dispatch caught this file
            # empty once, right after the .bak's own poll succeeded,
            # consistent with the backup and the overwrite being two
            # separate steps (backup first, then write) that this harness
            # can race if it only waits for the first to land.
            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            after_per_file = b""
            while time.monotonic() < deadline:
                after_per_file = (root_b / "aaa-changed.txt").read_bytes()
                if after_per_file == b"left per-file version\n":
                    break
                time.sleep(0.5)
            if after_per_file != b"left per-file version\n":
                print(
                    f"FAIL: destination not overwritten with the source content: {after_per_file!r}",
                    file=sys.stderr,
                )
                return 1
            # F73's fix, concretely: the old wrong location ($HOME, from the
            # still-seeded but now-irrelevant last_right_dir) is untouched.
            if (home / "aaa-changed.txt.bak").exists():
                print(
                    "FAIL: home/aaa-changed.txt.bak unexpectedly exists - the copy "
                    "landed at the old wrong (last_right_dir) location; F73 has "
                    "regressed",
                    file=sys.stderr,
                )
                return 1
            if (home / "aaa-changed.txt").read_bytes() != b"stale content at the WRONG location - PRE-EXISTING\n":
                print(
                    "FAIL: home/aaa-changed.txt changed - the copy landed at the old "
                    "wrong (last_right_dir) location; F73 has regressed",
                    file=sys.stderr,
                )
                return 1

            # ── Batch copy: manifest CONTENTS and backup BYTES, not just
            # "it reported success" (handoff §5 / F62's lesson) ───────────
            manifests_dir = _manifests_dir(home)
            # The per-file copy above already wrote one manifest into this
            # same directory - a real dispatch showed picking "the first
            # *.json found" (glob order is not chronological) can silently
            # re-read THAT one instead of the batch's own, new manifest.
            # Records what's already there first, then waits for a file
            # that is genuinely new.
            existing_manifests = set(manifests_dir.glob("*.json")) if manifests_dir.exists() else set()

            r = click_wait("Copy to left", timeout=10)  # toolbar batch button (has a count), first in doc order
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click the batch 'Copy to left' button: {r}", file=sys.stderr)
                return 1
            r = find_wait("files?", timeout=10)
            if not r.startswith("FOUND"):
                print(f"FAIL: batch copy confirmation modal never appeared: {r}", file=sys.stderr)
                return 1
            r = ui("click_button_exact", "Copy all", timeout=20)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not confirm the batch copy: {r}", file=sys.stderr)
                return 1

            deadline = time.monotonic() + LAUNCH_TIMEOUT_S
            manifest_json = None
            while time.monotonic() < deadline:
                if manifests_dir.exists():
                    new_jsons = set(manifests_dir.glob("*.json")) - existing_manifests
                    if new_jsons:
                        manifest_json = json.loads(sorted(new_jsons)[0].read_text())
                        break
                time.sleep(0.5)
            if manifest_json is None:
                print(f"FAIL: no NEW batch-copy manifest JSON found under {manifests_dir}", file=sys.stderr)
                return 1

            # A real dispatch corrected an earlier hypothesis here:
            # `BatchCopyButtons` (deep_compare.rs) builds its `to_right`/
            # `to_left` paths from the `left_root`/`right_root` PROPS the
            # deep-compare view was actually opened with - never from
            # `store.settings.last_left_dir`/`last_right_dir` the way
            # `DeepRow`'s PER-ROW buttons used to (F73, fixed - see the case
            # docstring). Batch copy was never affected by that defect and
            # genuinely operates on `root-a`/`root-b` - confirmed by the
            # manifest's own `src` field. All 3 entries succeed for real.
            entries = manifest_json.get("entries", [])
            if len(entries) != 3:
                print(
                    f"FAIL: batch manifest has {len(entries)} entries, expected 3 "
                    f"(aaa-changed.txt, right-only-1.txt, right-only-2.txt): {entries!r}",
                    file=sys.stderr,
                )
                return 1
            by_name = {Path(e["dst"]).name: e for e in entries}
            for name in ("aaa-changed.txt", "right-only-1.txt", "right-only-2.txt"):
                if name not in by_name:
                    print(f"FAIL: batch manifest is missing an entry for {name!r}: {entries!r}", file=sys.stderr)
                    return 1
                if by_name[name].get("outcome") != "copied":
                    print(
                        f"FAIL: batch manifest entry for {name!r} outcome "
                        f"{by_name[name].get('outcome')!r} != 'copied': {by_name[name]!r}",
                        file=sys.stderr,
                    )
                    return 1

            # aaa-changed.txt: this batch is "Copy to left" (root-b → root-a),
            # so its destination is root-a/aaa-changed.txt - a real,
            # pre-existing file (never touched by the per-file copy above,
            # which wrote to root-b) gets a real backup. Its source, root-b's
            # copy, was itself just overwritten by the per-file "Copy to
            # right" above (F73's fix landing it at the compare root); the
            # batch reads whatever is on disk at copy time, so this remains a
            # real, currently-existing-destination backup either way.
            changed_entry = by_name["aaa-changed.txt"]
            backup_path = changed_entry.get("backup_path")
            if not backup_path:
                print(
                    f"FAIL: batch manifest's aaa-changed.txt entry has no backup_path "
                    f"(destination pre-existed, a backup was required): {changed_entry!r}",
                    file=sys.stderr,
                )
                return 1
            backup_bytes = Path(backup_path).read_bytes()
            impossible = b"this exact string can never be the pre-batch destination content"
            expected_backup = impossible if break_mode else b"left per-file version\n"
            if backup_bytes != expected_backup:
                print(
                    f"FAIL: batch backup content {backup_bytes!r} != expected {expected_backup!r}",
                    file=sys.stderr,
                )
                return 1

            for name in ("right-only-1.txt", "right-only-2.txt"):
                if by_name[name].get("backup_path"):
                    print(
                        f"FAIL: batch manifest entry for {name!r} has a backup_path "
                        f"for what should be a brand-new destination: {by_name[name]!r}",
                        file=sys.stderr,
                    )
                    return 1
                dst_bytes = (root_a / name).read_bytes()
                expected_src = b"only in right one\n" if name == "right-only-1.txt" else b"only in right two\n"
                if dst_bytes != expected_src:
                    print(
                        f"FAIL: {name} copied to root-a with wrong content: {dst_bytes!r}",
                        file=sys.stderr,
                    )
                    return 1

            r = find_wait("Copied", timeout=10)
            if not r.startswith("FOUND"):
                print(f"FAIL: batch result summary never appeared: {r}", file=sys.stderr)
                return 1
        except (PermissionWall, TimeoutError, RuntimeError) as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        "OK: Explorer navigation ('Go up' then Back on the left pane, ordinary "
        "AXPress clicks) picked root-a/root-b and Compare functioned. TWO fixes "
        "confirmed against 0.167.1, ONE limitation still recorded: (1) F72, "
        "FIXED - Forward correctly stays available after Back (previously "
        "permanently disabled - explorer.rs's on_back handler used to call both "
        "NavHistory::back() (index-only) and navigate_to() (which unconditionally "
        "re-pushed, truncating the forward entry back() never touched); now "
        "routed through a non-pushing navigate_to_from_history instead); (2) "
        "F73/F68, FIXED - DeepRow's PER-ROW copy buttons (not BatchCopyButtons, "
        "confirmed via real dispatch - its manifest src genuinely came from "
        "right_root, unaffected either before or after) now take left_root/"
        "right_root as props instead of reading Explorer's own "
        "last_left_dir/last_right_dir - concretely verified here: even with "
        "last_right_dir still seeded to $HOME (never corrected to root-b, see "
        "(3) below), a per-row copy correctly landed at root-b/aaa-changed.txt "
        "(verified via a real backup and overwrite) while the old wrong "
        "location, $HOME/aaa-changed.txt, was verified untouched; (3) "
        "HARNESS/TECHNIQUE LIMITATION, still open - the right Explorer pane's "
        "PathBar buttons do not respond to this harness's established `click` "
        "(AXPress) technique the way the left pane's do, confirmed via three "
        "real dispatches (two occurrence indices, both click orderings); only "
        "the left pane's navigation and plain row picks (click_row_side, both "
        "sides) proved reliable. See the case docstring for all three "
        "mechanisms. Deep-compare showed all five fixture entries with correct "
        "Equal/Changed/LeftOnly/RightOnly statuses and summary stats; the "
        "Different/All/Equal-only filters each showed the expected subset; a "
        "per-row copy's real (correct-location) backup/overwrite was verified, "
        "and a genuinely correct 3-item batch copy (never affected by F73) "
        "had its manifest JSON read from disk and all 3 entries verified by "
        "name, outcome, and real backup/content bytes; a result summary "
        "appeared. "
        "'Focused-pane keyboard behaviour' was NOT executed - structurally not "
        "CI-verifiable (F6 pane-toggle / arrow-key tree navigation are raw "
        "onkeydown handling with no accessible action to invoke), recorded here "
        "as owner-executed/manual-outstanding, mirroring F45's shape."
    )
    return 0


# ── P11 — Keyboard and modal safety (the CI-verifiable sub-case only) ──────


def p11_modal_focus(binary, break_mode=False):
    """RFC-078's P11 has four sub-items (handoff M5-C §6). Three require a
    real keystroke and are structurally not CI-verifiable on any platform -
    the same finding M5-B's P04 already established for the keyboard-Enter
    apply path (no accessibility mechanism exists to exercise a raw global
    `onkeydown` handler bound to no actionable UI element):

    1. Execute the maintained keyboard checklist - **NOT executed, manual**.
    2. Modal focus starts on the safe/cancel action for destructive
       operations - **executed here; the only CI-verifiable sub-item.**
    3. Global shortcuts do not affect the background view while a modal is
       open - **NOT executed, manual** (needs a real keystroke to test).
    4. Escape behaviour is consistent - **NOT executed, manual** (same).

    Item 2 is checkable with NO input synthesized at all: focus position is
    exposed through the accessibility tree the instant a modal's
    `autofocus` element mounts - a real, load-bearing product
    behaviour (`ui/overlay/modals/file.rs`'s `OverwriteModal`: `button {
    autofocus: true, ... "Cancel" }` on the safe action, no autofocus on
    "Overwrite"), not a harness convenience. Uses P05's technique (external
    modification + Save) to open `OverwriteModal` - a genuinely
    destructive-operation-adjacent modal, since confirming it discards the
    externally-changed file's content.

    `--break`: asserts focus is on the destructive "Overwrite" action
    instead of "Cancel" - false under real (safe-default-focus) behaviour,
    so this must fail.
    """
    with tempfile.TemporaryDirectory() as scratch:
        proc = None
        try:
            proc, left, right = _p05_open_dirty(binary, scratch)
            time.sleep(0.3)
            right.write_bytes(b"EXTERNALLY MODIFIED WHILE APP WAS OPEN\nsecond line\n")

            r = click_wait("Save merge result")
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click Save: {r}", file=sys.stderr)
                return 1
            r = find_wait("File changed on disk", want_found=True)
            if not r.startswith("FOUND"):
                print(
                    f"FAIL: 'File changed on disk' modal never appeared: {r}",
                    file=sys.stderr,
                )
                return 1

            # A brief settle: autofocus fires on mount, but the
            # accessibility tree reflecting it can lag the DOM slightly
            # (same lesson as M5-B's "Settings button lagged the DOM right
            # after mount" finding) - poll, don't sample once.
            #
            # `focused_element` (the aggregate AXFocusedUIElement pointer)
            # was tried first - two real dispatches showed it resolves to
            # `missing value` at the process level and errors outright at
            # the window level for this WKWebView-hosted content. Falls
            # back to `find_focused`'s per-element AXFocused boolean walk,
            # which does not depend on any aggregate pointer.
            r = poll_ui(
                "find_focused", "AXButton",
                predicate=lambda r: r.startswith("FOCUSED:"),
                timeout=10,
            )
            if not r.startswith("FOCUSED:"):
                print(f"FAIL: no AXButton reported AXFocused=true in the modal: {r}", file=sys.stderr)
                return 1

            expected = "Overwrite" if break_mode else "Cancel"
            unexpected = "Cancel" if break_mode else "Overwrite"
            if expected not in r:
                print(
                    f"FAIL: focused element {r!r} does not name the expected "
                    f"safe/cancel action {expected!r}",
                    file=sys.stderr,
                )
                return 1
            if unexpected in r:
                print(
                    f"FAIL: focused element {r!r} unexpectedly also names "
                    f"the destructive action {unexpected!r}",
                    file=sys.stderr,
                )
                return 1
        except (PermissionWall, TimeoutError, RuntimeError) as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            if proc is not None:
                terminate(proc)

    print(
        "OK: destructive-operation modal ('File changed on disk') opened with "
        "keyboard focus on the safe/cancel action ('Cancel'), not the "
        "destructive one ('Overwrite'), confirmed via a per-element AXFocused "
        "boolean walk with no input synthesized. Items 1/3/4 of P11 (keyboard checklist, global-"
        "shortcut inertness behind a modal, Escape consistency) all require a "
        "real keystroke and are NOT executed here - structurally not CI-"
        "verifiable on any platform, recorded as owner-executed/manual-"
        "outstanding (mirroring F45's shape), not silently skipped. "
        "Consequence: the documented keyboard interface has no automated "
        "runtime coverage on any platform."
    )
    return 0


# ── P03 — Compare layout and scrolling (basic layout observation) ──────────


def p03(binary, break_mode=False):
    """RFC-078's P03 is mandatory in full on WebKitGTK; macOS WebKit gets
    "a basic layout observation" per RFC-078's own text and
    `matrix-plan.md`'s Spot-check depth for this row.

    **Horizontal-scroll-mirror investigation (handoff M5-C §3 - the item
    with no precedent anywhere in this program).** `recon_p03_scroll` (two
    real dispatches) established that macOS's WKWebView accessibility
    mapping exposes NO scroll-position information at all for `.diff-
    scroll`/`.diff-col-left`/`.diff-col-right`'s CSS-based scroll regions,
    via either technique tried:

    1. A plain child-tree walk (`list_roles`, the same `safeContents` walk
       `count_rows`/`find_text` already rely on) found `AXScrollArea=1` but
       `AXScrollBar=0` - no ordinary AXScrollBar children at all, and only
       ONE AXScrollArea total (not two - so even distinguishing per-pane
       scroll state structurally is unclear from this alone).
    2. The standard NSAccessibility fallback - a scroll area's bars exposed
       as ATTRIBUTE-valued references (`AXHorizontalScrollBar`/
       `AXVerticalScrollBar`), not ordinary children - resolved to
       `missing value` for BOTH orientations on the one AXScrollArea that
       does exist (`scroll_area_bars`).

    **This is a genuine platform/technique limitation, not a weakened
    check**: no accessibility-exposed scroll-position property was found
    for this content on macOS, via any technique this harness's
    established AppleScript/System Events approach can reach, after two
    dedicated recon rounds. Consistent with the handoff's own framing
    ("Linux and Windows may or may not have solved it yet - don't
    assume"), this is recorded as attempted-and-unresolved on this
    platform, not silently skipped - **the horizontal-scroll-mirror
    assertion itself is NOT executed on macOS.**

    What IS executed, matching RFC-078's "basic layout observation" for
    this row:

    1. A multi-hunk fixture (F34's `all_hunk_kinds` pair - the same one
       P02/P04/P05/P09 already rely on) renders the expected row count
       across multiple hunks.
    2. Word wrap toggles (`aria_label: "Toggle word wrap"`, `diff/
       toolbar.rs`) without the view breaking - rows remain present and
       correctly counted after the toggle, and after toggling back off.
    3. A narrow window (480x500, well below the fixture's natural content
       width) still renders the same row count - the view remains usable,
       not blank, at a narrow width.

    `--break`: asserts an impossible row count (99) immediately after the
    word-wrap toggle, proving the check reads the real post-toggle row
    count, not a vacuous "the toggle button exists and was clickable".
    """
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    with tempfile.TemporaryDirectory() as scratch:
        proc = launch(binary, [left, right], scratch)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"FAIL: {exc}", file=sys.stderr)
                return 1

            rows = wait_rows(14)
            if rows != "14":
                print(
                    f"FAIL: compare view never reached 14 AXRow elements across "
                    f"multiple hunks (last: {rows!r})",
                    file=sys.stderr,
                )
                return 1

            # The word-wrap toggle lives in the toolbar's "advanced" panel
            # (`diff-toolbar advanced` in toolbar.rs), hidden until "More ▼"
            # is clicked - same prerequisite M5-B's P04 already established
            # for reaching Redo.
            r = click_wait("More ▼", timeout=10)
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not open the advanced panel ('More ▼'): {r}", file=sys.stderr)
                return 1

            # A real dispatch found this button NOT_FOUND via click_button
            # (role "AXButton" only) searching either its aria_label
            # ("Toggle word wrap") or its inner text ("Wrap") - this button
            # (unlike Redo, which has neither aria-pressed nor aria-label)
            # also carries `aria_pressed`, which WebKit's accessibility
            # mapping plausibly maps to a toggle-specific role distinct
            # from plain "AXButton" (the same class of ARIA-state-changes-
            # the-mapped-role behaviour already seen elsewhere in this
            # program, e.g. `<select>` mapping to AXPopUpButton, not
            # AXComboBox). `click_any` has no role filter at all - reused
            # here via `poll_ui` directly since `click_wait` is hardcoded
            # to the button-only commands.
            r = poll_ui(
                "click_any", "Wrap",
                predicate=lambda r: r.startswith("CLICKED"),
                timeout=10,
            )
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not click the word-wrap toggle ('Wrap: ...'): {r}", file=sys.stderr)
                return 1

            expected_after_wrap = 99 if break_mode else 14
            rows_after_wrap = wait_rows(expected_after_wrap, timeout=15)
            if rows_after_wrap != str(expected_after_wrap):
                print(
                    f"FAIL: after toggling word wrap, row count is {rows_after_wrap!r}, "
                    f"expected {expected_after_wrap}",
                    file=sys.stderr,
                )
                return 1

            if break_mode:
                # The --break assertion above already failed as required;
                # nothing further to check.
                return 1

            r = poll_ui(
                "click_any", "Wrap",
                predicate=lambda r: r.startswith("CLICKED"),
                timeout=10,
            )
            if not r.startswith("CLICKED"):
                print(f"FAIL: could not toggle word wrap back off: {r}", file=sys.stderr)
                return 1
            rows_unwrapped = wait_rows(14, timeout=15)
            if rows_unwrapped != "14":
                print(
                    f"FAIL: after toggling word wrap back off, row count is "
                    f"{rows_unwrapped!r}, expected 14",
                    file=sys.stderr,
                )
                return 1

            r = ui("resize_window", "480", "500", timeout=20)
            if not r.startswith("RESIZED"):
                print(f"FAIL: could not resize the window narrow: {r}", file=sys.stderr)
                return 1
            rows_narrow = wait_rows(14, timeout=15)
            if rows_narrow != "14":
                print(
                    f"FAIL: after narrowing the window, row count is {rows_narrow!r}, "
                    "expected 14 (view should remain usable, not blank)",
                    file=sys.stderr,
                )
                return 1
        except (PermissionWall, TimeoutError, RuntimeError) as exc:
            print(f"FAIL: {exc}", file=sys.stderr)
            return 1
        finally:
            terminate(proc)

    print(
        "OK: multi-hunk fixture rendered 14 AXRow elements; word wrap toggled on "
        "(rows remained present, correctly counted) and off again; a narrow "
        "(480x500) window still rendered all 14 rows, not blank. Horizontal-"
        "scroll-mirror was NOT executed on macOS - two dedicated recon rounds "
        "(list_roles/scroll_area_bars) found no accessibility-exposed scroll-"
        "position property for this content on this platform via any technique "
        "this harness's AppleScript/System Events approach can reach (a real, "
        "evidenced platform/technique limitation, not a skipped or weakened "
        "check - see this case's docstring)."
    )
    return 0


# ── recon — not an RFC-078 case ─────────────────────────────────────────────


def _probe(label, cmd, *args):
    """Run one `ui()` probe, print PROBE/PERM-WALL/ERROR and return the
    result (or None on failure) - never raises, so one bad probe doesn't
    abort the rest of the batch."""
    try:
        result = ui(cmd, *args, timeout=20)
        print(f"PROBE {label}: {cmd} {args!r} -> {result!r}", flush=True)
        return result
    except PermissionWall as exc:
        print(f"PROBE {label}: PERM-WALL: {exc}", flush=True)
        return None
    except Exception as exc:  # noqa: BLE001 - recon must never crash mid-batch
        print(f"PROBE {label}: ERROR: {exc}", flush=True)
        return None


def recon_settings(binary, break_mode=False):
    """Not a scored case. `dump_roles`'s bulk tree dump turned out to be
    unreliable for reasons this investigation never fully pinned down (see
    macos_ui.applescript's dump_roles comment and the commit history around
    it - every isolated variant, including one with `entire contents`
    identical to the already-proven count_rows/find_text/click_button and a
    tiny 8-element cap, still failed "AppleEvent handler failed (-10000)"
    on the same view those three commands already handle fine). Dropped in
    favour of this: a batch of targeted find_text/click_button probes using
    only the primitives M5-A already proved reliable, to answer the actual
    open questions (does the header's "Settings" button's accessible name
    really contain "Settings"? what roles do the Theme/Language/font-family
    selects and the font-size spinner expose?) without needing a full-tree
    dump at all."""
    # Round 4 isolation: rounds 1-3 ran every probe in one launch, in
    # sequence - round 4's select_popup_item (AXMenuItem tree-walk click)
    # succeeded structurally ("SELECTED: Night") but the readback still
    # showed "Dark", AND the following type_into probe returned NOT_FOUND
    # for a field that unquestionably exists, suggesting the popup
    # interactions left the modal/tree in a state the later probes didn't
    # expect. Round 5 isolates each technique in its own fresh launch.
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        proc = launch(binary, [], scratch, home=home)
        try:
            wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            click_wait("Settings", timeout=10)
            time.sleep(0.5)
            _probe("get-value-popup-1-theme", "get_value", "AXPopUpButton", "1")
            _probe("probe-popup-1", "probe_popup", "1")
            time.sleep(0.5)
            _probe("select-popup-1-night", "select_popup_item", "1", "Night")
            time.sleep(0.5)
            _probe("get-value-popup-1-after-select", "get_value", "AXPopUpButton", "1")
        finally:
            terminate(proc)

    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        proc = launch(binary, [], scratch, home=home)
        try:
            wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            click_wait("Settings", timeout=10)
            time.sleep(0.5)
            _probe("get-value-textfield-1-fontsize", "get_value", "AXTextField", "1")
            _probe("type-into-textfield-1-20", "type_into", "AXTextField", "1", "20")
            time.sleep(0.5)
            _probe(
                "get-value-textfield-1-after-type", "get_value", "AXTextField", "1"
            )
        finally:
            terminate(proc)
    return 0


def recon_session_save(binary, break_mode=False):
    """Not a scored case. P12 found settings.json writes succeed (a direct
    onchange handler's synchronous `persist(store)`) but session.json never
    appears even moments after a CLI-opened tab renders (the tabs-changed
    `use_effect` in app.rs, a *reactive* trigger, not a direct handler call).
    Isolates whether ANY session write ever lands in this environment:
    `close_tab` (state/session.rs) also calls `save_session` directly, from
    a real onclick handler, not an effect. If session.json appears only
    after closing the tab (not after it merely opens), the bug is
    specifically that the reactive auto-save effect doesn't take effect on
    the very first tab-open, not that session persistence is broken
    outright."""
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        _config_dir(home).mkdir(parents=True, exist_ok=True)
        session_path = _config_dir(home) / "session.json"

        proc = launch(binary, [left, right], scratch, home=home)
        try:
            wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            rows = wait_rows(14)
            print(f"PROBE rows: {rows!r}", flush=True)
            time.sleep(1.5)
            print(
                f"PROBE session.json right after tab opens: "
                f"{session_path.read_text() if session_path.exists() else '<missing>'}",
                flush=True,
            )
            r = click_wait("Close left_all_hunk_kinds.txt")
            print(f"PROBE close tab: {r!r}", flush=True)
            time.sleep(1.0)
            print(
                f"PROBE session.json right after closing the tab: "
                f"{session_path.read_text() if session_path.exists() else '<missing>'}",
                flush=True,
            )
        finally:
            terminate(proc)
    return 0


def recon_generated_pair_alone(binary, break_mode=False):
    """Not a scored case. P06's sentinel is never found even in the fully
    sequential variant (process A launched+terminated, only THEN process B
    launched alone, single-process pattern identical to every other
    passing case). Strips away every other variable: launches ONE process
    with ONE `_generate_large_pair` fixture, nothing else, to test whether
    the generation function/fixture shape itself is the problem, or
    whether it's really about process A's prior (brief) existence."""
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        sentinel = "ISOLATED-SENTINEL-9f2c"
        left, right = _generate_large_pair(scratch, "solo-left.txt", "solo-right.txt", 30, sentinel)
        proc = launch(binary, [left, right], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"PROBE: never registered a window: {exc}", flush=True)
                return 0
            print(f"PROBE count_rows: {ui('count_rows', timeout=20)!r}", flush=True)
            print(f"PROBE find_text 'line': {ui('find_text', 'line', timeout=20)!r}", flush=True)
            r = find_wait(sentinel, timeout=LAUNCH_TIMEOUT_S)
            print(f"PROBE find_text sentinel (after poll): {r!r}", flush=True)
        finally:
            terminate(proc)
    return 0


def recon_tab_plus_explorer(binary, break_mode=False):
    """Not a scored case. P06's click_row_side hangs 45s+ against its own
    fixtures no matter how small they get (tried 20,000/4,000/1,500 lines,
    and confirmed the hang persists even well after tab 0 finishes
    loading), while the identical command against recon_explorer's
    trivial 1-2 line files runs in ~2s. The one remaining structural
    difference: P06 always has a *second* tab open (even once finished
    loading) while viewing Explorer; recon_explorer never opens any tab
    at all. Isolates whether merely having another tab exist - regardless
    of its size - is what slows Explorer's accessibility queries down, by
    opening a TRIVIALLY small CLI tab (not "big" at all) and then timing
    click_row_side against tiny Explorer files, same as recon_explorer."""
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        (home / "recon-left.txt").write_text("left content\n")
        (home / "recon-right.txt").write_text("right content\n")
        tiny_left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
        tiny_right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"

        proc = launch(binary, [tiny_left, tiny_right], scratch, home=home)
        try:
            wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            rows = wait_rows(14)
            print(f"PROBE tab rows: {rows!r}", flush=True)

            r = poll_ui(
                "click_any",
                "Explorer",
                predicate=lambda r: r.startswith("CLICKED"),
                timeout=LAUNCH_TIMEOUT_S,
                call_timeout=30,
            )
            print(f"PROBE click Explorer: {r!r}", flush=True)

            t0 = time.monotonic()
            r = ui("click_row_side", "recon-left.txt", "left", timeout=45)
            print(
                f"PROBE click_row_side-left (with another tab open): {r!r} "
                f"({time.monotonic() - t0:.1f}s)",
                flush=True,
            )
        finally:
            terminate(proc)
    return 0


def recon_explorer(binary, break_mode=False):
    """Not a scored case. Same pivot as recon_settings - probes instead of
    a dump_roles bulk dump. Both Explorer panes default to `$HOME` itself
    (`explorer.rs`'s `default_explorer_dir()` when `remember_explorer_dirs`
    is off, which it is by default) - the first attempt put the fixture
    files one level down in subdirectories and got an empty aligned view
    within its 1s wait; this one puts two distinctly-named files directly
    in `$HOME` (so both panes show the same two file rows immediately,
    no directory navigation needed) and polls count_rows instead of a
    fixed sleep, since `dioxus_swdir_tree`'s scan is genuinely async."""
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        (home / "recon-left.txt").write_text("left content\n")
        (home / "recon-right.txt").write_text("right content\n")
        proc = launch(binary, [], scratch, home=home)
        try:
            wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            rows = poll_ui(
                "count_rows",
                predicate=lambda r: r not in ("0", ""),
                timeout=LAUNCH_TIMEOUT_S,
            )
            print(f"PROBE row-count-settled: {rows!r}", flush=True)
            _probe("filename-left-text", "find_text", "recon-left.txt")
            _probe("filename-left-click-row", "click_row", "recon-left.txt")
            _probe("filename-right-click-row", "click_row", "recon-right.txt")
            # P06's click_row_side kept timing out (45s+) against its
            # 4,000-line fixtures even after removing `position of e` - test
            # the *same* command against these trivially small files to
            # isolate whether the slowness is fixture-size-related or a
            # logic bug in click_row_side's occurrence-counting rewrite.
            t0 = time.monotonic()
            r = ui("click_row_side", "recon-left.txt", "left", timeout=30)
            print(
                f"PROBE click_row_side-left: {r!r} ({time.monotonic() - t0:.1f}s)",
                flush=True,
            )
            t0 = time.monotonic()
            r = ui("click_row_side", "recon-right.txt", "right", timeout=30)
            print(
                f"PROBE click_row_side-right: {r!r} ({time.monotonic() - t0:.1f}s)",
                flush=True,
            )
            _probe("compare-btn-text", "find_text", "Compare")
            _probe("compare-btn-click", "click_button", "Compare")
        finally:
            terminate(proc)
    return 0


# ── M5-C / F63 investigation ────────────────────────────────────────────────


def _generate_pair_with_sentinels(dir_, left_name, right_name, n_lines, sentinels):
    """Like P06's `_generate_large_pair`, but places an arbitrary map of
    `{line_index: sentinel_text}` instead of a single fixed one at line 5 -
    needed here to test whether content near the TOP (already known
    findable, per P06) versus content deep in the middle/bottom of a
    file crossing F63's ~30-100 line threshold behaves differently."""
    left_path = Path(dir_) / left_name
    right_path = Path(dir_) / right_name
    left_lines = []
    right_lines = []
    for i in range(n_lines):
        base = f"line {i:07d} padding text to make the diff heavier xxxxxxxxxxxxxxxxxxxx\n"
        left_lines.append(base)
        if i in sentinels:
            right_lines.append(f"{sentinels[i]}\n")
        elif i % 20 == 10:
            right_lines.append(f"line {i:07d} CHANGED padding text yyyyyyyyyyyyyyyyyyyyyyyyyy\n")
        else:
            right_lines.append(base)
    left_path.write_text("".join(left_lines))
    right_path.write_text("".join(right_lines))
    return left_path, right_path


def recon_f63_investigation(binary, break_mode=False):
    """Not a scored case. Resolves F63 (handoff M5-C §4): does a diff pair's
    content above ~30-100 lines fail to reach the macOS accessibility tree
    because of a genuine product accessibility defect, or because the
    harness's plain "query right after launch" pattern races WebKit's own
    viewport-based accessibility-tree population (the hypothesis already
    recorded in P06's `_generate_large_pair` docstring, never tested until
    now)?

    Four independent probes, in order, each printed as its own PROBE line
    so the real CI run's log is the evidence, not this docstring:

    1. **Long-wait control** (rules out "just needs more time"): poll
       count_rows and a deep (near-bottom) sentinel for 90s with zero
       interaction - far longer than every other case's LAUNCH_TIMEOUT_S.
    2. **list_roles**: does this view expose a real AXScrollArea/AXScrollBar
       at all, distinct from the AXRow count itself?
    3. **Scroll-bar value probe**: if any AXScrollBar exists, set its value
       toward 1.0 (bottom) via the same direct-AXValue-write technique
       M5-B's `set_value` already established for other controls, then
       re-check the deep sentinel.
    4. **Keyboard-scroll probe**: click a known-visible top-of-file row
       (real focus, not just a query), send real Page Down key events
       (`send_key`, keycode 121) via System Events, then re-check the deep
       sentinel.

    A 200-line fixture is used (well past the confirmed ~100-line failure
    point) with sentinels at line 5 (top - known findable per P06) and line
    150 (deep - the one this investigation is actually about).
    """
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        top_sentinel = "F63-TOP-SENTINEL-KNOWN-FINDABLE"
        deep_sentinel = "F63-DEEP-SENTINEL-LINE-150"
        left, right = _generate_pair_with_sentinels(
            scratch, "f63-left.txt", "f63-right.txt", 200, {5: top_sentinel, 150: deep_sentinel}
        )
        proc = launch(binary, [left, right], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"PROBE: never registered a window: {exc}", flush=True)
                return 0

            print(f"PROBE top-sentinel-immediate: {ui('find_text', top_sentinel, timeout=20)!r}", flush=True)

            # ── 1. Long-wait control, no interaction ────────────────────
            deadline = time.monotonic() + 90
            last_rows = None
            last_deep = None
            while time.monotonic() < deadline:
                try:
                    last_rows = ui("count_rows", timeout=20)
                except subprocess.TimeoutExpired:
                    last_rows = "TIMEOUT"
                try:
                    last_deep = ui("find_text", deep_sentinel, timeout=20)
                except subprocess.TimeoutExpired:
                    last_deep = "TIMEOUT"
                if last_deep.startswith("FOUND"):
                    break
                time.sleep(3)
            print(
                f"PROBE long-wait-control (90s, no interaction): "
                f"count_rows={last_rows!r} deep_sentinel={last_deep!r}",
                flush=True,
            )

            # ── 2. Role tally ────────────────────────────────────────────
            roles = _probe("role-tally", "list_roles")

            # ── 3. Scroll-bar value probe ────────────────────────────────
            scrollbar_worked = False
            if roles and "AXScrollBar=0" not in roles:
                for n in range(1, 4):
                    before = _probe(f"scrollbar-{n}-get-before", "get_value", "AXScrollBar", str(n))
                    if before is None or before == "NOT_FOUND":
                        break
                    _probe(f"scrollbar-{n}-set-to-1.0", "set_value", "AXScrollBar", str(n), "1.0")
                    after = _probe(f"scrollbar-{n}-get-after", "get_value", "AXScrollBar", str(n))
                    time.sleep(1.0)
                    deep_after_scrollbar = _probe(f"scrollbar-{n}-deep-sentinel-after", "find_text", deep_sentinel)
                    if deep_after_scrollbar and deep_after_scrollbar.startswith("FOUND"):
                        scrollbar_worked = True
            else:
                print(f"PROBE scrollbar-probe-skipped: no AXScrollBar in tally ({roles!r})", flush=True)

            # ── 4. Keyboard-scroll probe ─────────────────────────────────
            r = _probe("focus-top-row-click", "click_row", top_sentinel[:20])
            r2 = _probe("send-key-pagedown-x40", "send_key", "121", "40")
            time.sleep(1.0)
            deep_after_keys = _probe("deep-sentinel-after-keyboard-scroll", "find_text", deep_sentinel)
            rows_after_keys = _probe("rows-after-keyboard-scroll", "count_rows")

            print(
                f"PROBE F63-SUMMARY: scrollbar_revealed_deep_content={scrollbar_worked} "
                f"keyboard_scroll_revealed_deep_content="
                f"{bool(deep_after_keys and deep_after_keys.startswith('FOUND'))}",
                flush=True,
            )
        finally:
            terminate(proc)
    return 0


def recon_f63_v2_single_call(binary, break_mode=False):
    """Not a scored case. `recon_f63_investigation`'s first real dispatch
    surfaced a confound: after ~90s of repeated rapid `entire contents of w`
    calls (the long-wait control's poll loop, one call roughly every 3s),
    every subsequent call - including the follow-on `list_roles`,
    `click_row`, and post-scroll `find_text`/`count_rows` calls - started
    hitting the harness's own 20s subprocess timeout, not returning a quick
    empty/NOT_FOUND. That is a materially different symptom from P06's
    original finding (a prompt, repeatable "0"/"NOT_FOUND" with no
    subprocess timeout, at 100-400 lines) - consistent with this
    investigation's own repeated heavy queries degrading the WebProcess/
    accessibility server's responsiveness over the run, not with the
    underlying question this case exists to answer. This case isolates
    that: ONE fresh launch, ONE single `find_text`/`count_rows` call each,
    with a much longer subprocess timeout (150s) than any other case in
    this harness uses, and nothing else run beforehand - to see whether the
    query is genuinely slow-but-eventually-correct (a harness-timeout
    artifact) or genuinely returns empty/NOT_FOUND promptly regardless of
    how long it's given (not a timeout problem at all)."""
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        deep_sentinel = "F63-V2-DEEP-SENTINEL-LINE-60"
        left, right = _generate_pair_with_sentinels(
            scratch, "f63v2-left.txt", "f63v2-right.txt", 100, {60: deep_sentinel}
        )
        proc = launch(binary, [left, right], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"PROBE: never registered a window: {exc}", flush=True)
                return 0

            t0 = time.monotonic()
            try:
                r = ui("count_rows", timeout=150)
                print(f"PROBE single-count-rows: {r!r} ({time.monotonic() - t0:.1f}s)", flush=True)
            except subprocess.TimeoutExpired:
                print(f"PROBE single-count-rows: TIMEOUT-AT-150s ({time.monotonic() - t0:.1f}s)", flush=True)

            t0 = time.monotonic()
            try:
                r = ui("find_text", deep_sentinel, timeout=150)
                print(f"PROBE single-deep-sentinel: {r!r} ({time.monotonic() - t0:.1f}s)", flush=True)
            except subprocess.TimeoutExpired:
                print(f"PROBE single-deep-sentinel: TIMEOUT-AT-150s ({time.monotonic() - t0:.1f}s)", flush=True)
        finally:
            terminate(proc)
    return 0


def recon_f63_v3_count_rows_alone(binary, break_mode=False):
    """Not a scored case. `recon_f63_v2_single_call`'s result was the pivotal
    one for F63: a single `find_text` call against a 100-line pair's deep
    (line 60) sentinel, given a 150s timeout instead of the usual 20s,
    returned `FOUND` after 95.8s - content DOES reach the accessibility
    tree well past the previously-assumed 30-100 line failure threshold; it
    is just far slower to enumerate via this bulk `entire contents of w`
    AppleScript technique than any case's default per-call timeout allows.
    That run's `count_rows` call (issued first, before find_text) returned
    '0' in only 1.3s though - a real asymmetry worth resolving on its own,
    since count_rows and find_text both call the identical `safeContents`
    enumeration. This isolates count_rows alone, with a long (150s) timeout
    and nothing run before it in the same launch, to see whether it too
    just needs more time (matching find_text) or is structurally different
    (e.g. its own error handling short-circuits to 0 rather than falling
    through to the same slow-but-complete enumeration find_text used)."""
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        left, right = _generate_pair_with_sentinels(
            scratch, "f63v3-left.txt", "f63v3-right.txt", 100, {}
        )
        proc = launch(binary, [left, right], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"PROBE: never registered a window: {exc}", flush=True)
                return 0

            t0 = time.monotonic()
            try:
                r = ui("count_rows", timeout=150)
                print(f"PROBE count-rows-alone-150s: {r!r} ({time.monotonic() - t0:.1f}s)", flush=True)
            except subprocess.TimeoutExpired:
                print(f"PROBE count-rows-alone-150s: TIMEOUT-AT-150s ({time.monotonic() - t0:.1f}s)", flush=True)

            # Immediately afterward, in the SAME launch: does a second
            # count_rows call (now that the tree has presumably been
            # walked/populated once already) come back fast and correct?
            t0 = time.monotonic()
            try:
                r = ui("count_rows", timeout=150)
                print(f"PROBE count-rows-second-call: {r!r} ({time.monotonic() - t0:.1f}s)", flush=True)
            except subprocess.TimeoutExpired:
                print(f"PROBE count-rows-second-call: TIMEOUT-AT-150s ({time.monotonic() - t0:.1f}s)", flush=True)
        finally:
            terminate(proc)
    return 0


def recon_p03_scroll(binary, break_mode=False):
    """Not a scored case. P03's horizontal-scroll-mirror requirement (RFC-
    078: "horizontal scrolling mirrors between panes without feedback/
    jitter") has no precedent anywhere in this program on any platform.
    Before writing p03's real assertions, this establishes: (1) does a wide
    fixture (long lines, forcing `.diff-col-left`/`.diff-col-right`'s
    `overflow-x: auto` to actually overflow) produce real AXScrollBar
    elements on macOS at all, and (2) what document-order index
    corresponds to which pane's horizontal scrollbar, so `get_value`/
    `set_value`'s existing `AXScrollBar` role addressing (established for
    the F63 investigation) can be used to drive and read pane scroll
    position directly, without needing pixel-level screenshot comparison."""
    left = REPO_ROOT / "tests/fixtures/text/left_all_hunk_kinds.txt"
    right = REPO_ROOT / "tests/fixtures/text/right_all_hunk_kinds.txt"
    with tempfile.TemporaryDirectory() as scratch:
        home = Path(scratch) / "home"
        home.mkdir()
        wide_left = Path(scratch) / "wide-left.txt"
        wide_right = Path(scratch) / "wide-right.txt"
        pad = "X" * 60
        lines_l = [f"line {i:03d} {pad} {pad} {pad} left-tail\n" for i in range(5)]
        lines_r = [f"line {i:03d} {pad} {pad} {pad} right-tail-CHANGED\n" if i == 2
                   else f"line {i:03d} {pad} {pad} {pad} left-tail\n" for i in range(5)]
        wide_left.write_text("".join(lines_l))
        wide_right.write_text("".join(lines_r))

        proc = launch(binary, [wide_left, wide_right], scratch, home=home)
        try:
            try:
                wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
            except (PermissionWall, TimeoutError) as exc:
                print(f"PROBE: never registered a window: {exc}", flush=True)
                return 0
            r = poll_ui("count_rows", predicate=lambda r: r not in ("0", ""), timeout=LAUNCH_TIMEOUT_S)
            print(f"PROBE rows: {r!r}", flush=True)

            roles = _probe("role-tally", "list_roles")

            for n in range(1, 5):
                before = _probe(f"scrollbar-{n}-get", "get_value", "AXScrollBar", str(n))
                if before is None or before == "NOT_FOUND":
                    break

            # The child-tree walk above found AXScrollBar=0 even though
            # AXScrollArea=1 - standard NSAccessibility exposes a scroll
            # area's bars as ATTRIBUTE-valued references
            # (AXHorizontalScrollBar/AXVerticalScrollBar), not ordinary
            # children a plain `UI elements of` walk would ever find.
            for n in range(1, 3):
                r = _probe(f"scroll-area-{n}-bars", "scroll_area_bars", str(n))
                if r is None or r == "NOT_FOUND":
                    break
        finally:
            terminate(proc)
    return 0


# ── F46 — Gatekeeper, verified as documented (RFC-078 B4 stage B) ──────────

# RFC-078's corrected F46 row / handoff 148 item 4: the message Gatekeeper
# shows depends on whether the release is ad hoc signed (F262) - below
# `0.206.0` it's "damaged"; from `0.206.0` it's "Not Opened" instead
# (`installation.md`'s macOS section quotes whichever one applies). Two
# constants, chosen by the binary's own reported version - so rehearsing
# against `0.205.0` and the real run against `0.206.0` each test the
# truth for that exact build, not a value someone forgot to flip.
EXPECTED_GATEKEEPER_MESSAGE_UNSIGNED = (
    '"ForskScope" is damaged and can\'t be opened. You should move it to the Trash.'
)
EXPECTED_GATEKEEPER_MESSAGE_SIGNED = (
    '"ForskScope" Not Opened. Apple could not verify "ForskScope" is free of '
    "malware that may harm your Mac or compromise your privacy."
)


def _normalize_gatekeeper_text(s):
    """Apple's dialog renders typographic quotes - a right single quote
    for an apostrophe, curly double quotes around "ForskScope" (round 6,
    review 306: the raw log of run `48021966070` has `“ForskScope”`, not
    straight quotes) - normalize both sides before comparing so that
    difference alone never fails the check."""
    return s.replace("’", "'").replace("“", '"').replace("”", '"')


def _version_tuple(v):
    """Best-effort `(major, minor, patch)` from a version string such as
    `"0.205.0"` - truncates at the first non-digit in each dot-separated
    part (so `"0.206.0-rc1"` reads as `(0, 206, 0)`), padding with zeros
    if there are fewer than three parts."""
    parts = []
    for p in v.split(".")[:3]:
        digits = ""
        for ch in p:
            if not ch.isdigit():
                break
            digits += ch
        parts.append(int(digits) if digits else 0)
    while len(parts) < 3:
        parts.append(0)
    return tuple(parts)


def _expected_gatekeeper_message(binary):
    """Reads the binary's own `--version` (via `run_diagnostics`, the
    same source `p01` already trusts for this) rather than taking a tag
    as a separate argument - the build under test is the single source
    of truth for which message it should produce."""
    code, out, _err = run_diagnostics(binary)
    version_str = ""
    if code == 0 and out:
        first_line = out.splitlines()[0]
        version_str = first_line.removeprefix("ForskScope ").strip()
    signed_release = _version_tuple(version_str) >= (0, 206, 0)
    return (
        EXPECTED_GATEKEEPER_MESSAGE_SIGNED if signed_release else EXPECTED_GATEKEEPER_MESSAGE_UNSIGNED,
        version_str,
    )


def _click_core_services_ui_agent_button(button_name, timeout=20):
    """Click `button_name` on whatever `CoreServicesUIAgent` window/sheet
    is open (the Gatekeeper dialog's own process - see
    `_dump_core_services_ui_agent_dialog_texts`), via System Events.
    Deliberately not `pkill -x CoreServicesUIAgent`: round 6 (review 305)
    found that doesn't actually close the dialog - the same dialog was
    still there, stacked behind a later one, in that round's own
    screenshot."""
    script = (
        'tell application "System Events"\n'
        '  if not (exists process "CoreServicesUIAgent") then return "NO_PROCESS"\n'
        '  tell process "CoreServicesUIAgent"\n'
        "    repeat with w in windows\n"
        "      try\n"
        f'        click button "{button_name}" of w\n'
        '        return "OK"\n'
        "      end try\n"
        "    end repeat\n"
        "  end tell\n"
        '  return "BUTTON_NOT_FOUND"\n'
        "end tell\n"
    )
    r = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, timeout=timeout)
    if r.returncode != 0:
        return f"<osascript failed: {r.stderr.strip()}>"
    return r.stdout.strip()


def _macos_pgrep_pids(name=PROC_NAME):
    """A names-only snapshot of running PIDs - the same `pgrep -x`
    before/after shape `show_to_person`'s PID discovery already uses
    below. On its own this is read-only; it exists so a caller can diff
    a `before`/`after` pair and stop only the PID(s) that appeared in
    between (review 313/round 5, item 2: a blanket `pkill -x` by name
    can reach any ForskScope the owner already has open, on CI too, not
    only locally)."""
    pg = subprocess.run(["pgrep", "-x", name], capture_output=True, text=True)
    return set(pg.stdout.split())


def _macos_stop_new_pids(before_pids, name=PROC_NAME):
    """Stop only the PID(s) that appeared since `before_pids` - this
    launch's own process(es), never every process of that name."""
    for pid in _macos_pgrep_pids(name) - before_pids:
        subprocess.run(["kill", "-9", pid], capture_output=True)


def f46_gatekeeper(binary, break_mode=False):
    """`gh release download`/`actions/checkout` never apply the quarantine
    extended attribute a real browser or `curl`-to-Finder download would,
    so `matrix-plan.md` §1/F46 (R2) has this case apply it by hand, then
    verifies what a user actually sees - the dialog itself, read via
    `CoreServicesUIAgent`'s accessible text (round 4/5's `recon_gatekeeper`
    found `spctl --assess` refuses identically whether quarantined or not,
    because of F262's then-unrelated signing gap, so it is not a signal
    this case can gate on any more):

    1. quarantine the app, `open` it, and confirm the dialog's text
       matches the message expected for *this binary's own version*
       (`_expected_gatekeeper_message`, not just that some dialog
       exists);
    2. dismiss it with **Cancel** via System Events (not
       `pkill -x CoreServicesUIAgent` - see
       `_click_core_services_ui_agent_button`'s docstring), and confirm no
       ForskScope dialog is left;
    3. run the guide's `xattr -d com.apple.quarantine` line exactly,
       `open` again, and confirm the app's own window exists (System
       Events, a window of the `forskscope` process - not `pgrep`: round 6
       found a process can exist while Gatekeeper still blocks it, in
       states B and C of `recon_gatekeeper`, so a process existing is not
       proof the app actually opened).

    `--break`: skips the `xattr -d` step and nothing else - the same
    assertions above run unconditionally either way. No separate
    break-mode branch decides pass/fail (round 6, review 306's third
    strike on this exact inversion): with quarantine left in place, the
    final window check times out and this case returns 1, like any other
    real failure - that returned 1 is the falsifiability proof, read
    externally, not printed as a success by this function.
    """
    app_path = str(Path(binary).resolve().parents[2])
    if not app_path.endswith(".app"):
        print(
            f"FAIL: could not derive the .app bundle path from {binary!r} (got {app_path!r})",
            file=sys.stderr,
        )
        return 1

    def open_app(label):
        # A quarantined app can make `open` itself hang past any
        # reasonable timeout - round 4/5's `recon_gatekeeper` found this
        # exact behavior (state B/C: "open hangs but process runs
        # anyway"), likely a Gatekeeper prompt nobody answers. Caught and
        # reported as its own observed state, not left to crash this case
        # the way an uncaught `TimeoutExpired` did a prior probe's run.
        try:
            r = subprocess.run(["open", "-n", app_path], capture_output=True, text=True, timeout=20)
            print(f"open ({label}): exit {r.returncode}: {r.stdout}{r.stderr}")
        except subprocess.TimeoutExpired:
            print(f"open ({label}): did not return within 20s (treated as its own observed state)")

    expected_message, version_str = _expected_gatekeeper_message(binary)
    print(f"binary reports version {version_str!r}; expecting: {expected_message!r}")

    quarantine_value = f"0083;{int(time.time()):x};Safari;"
    subprocess.run(
        ["xattr", "-w", "com.apple.quarantine", quarantine_value, app_path], check=True
    )

    before_quarantined = _macos_pgrep_pids()
    open_app("quarantined")

    deadline = time.monotonic() + 20
    dialog_text = "NO_PROCESS"
    while time.monotonic() < deadline:
        dialog_text = _dump_core_services_ui_agent_dialog_texts()
        if dialog_text not in ("NO_PROCESS", ""):
            break
        time.sleep(0.5)

    normalized_expected = _normalize_gatekeeper_text(expected_message)
    normalized_dialog_text = _normalize_gatekeeper_text(dialog_text)
    if normalized_expected not in normalized_dialog_text:
        print(
            f"FAIL: Gatekeeper's dialog did not show the guide's message.\n"
            f"  expected (normalized): {normalized_expected!r}\n"
            f"  dialog text: {dialog_text!r}",
            file=sys.stderr,
        )
        _macos_stop_new_pids(before_quarantined)
        return 1
    print(f"OK: dialog text matches the guide: {dialog_text!r}")

    click_r = _click_core_services_ui_agent_button("Cancel")
    print(f"click Cancel: {click_r!r}")
    if click_r != "OK":
        print(f"FAIL: could not click Cancel on the Gatekeeper dialog: {click_r}", file=sys.stderr)
        _macos_stop_new_pids(before_quarantined)
        return 1

    time.sleep(1)
    remaining = _dump_core_services_ui_agent_dialog_texts()
    if "ForskScope" in remaining:
        print(
            f"FAIL: a ForskScope dialog is still open after clicking Cancel: {remaining!r}",
            file=sys.stderr,
        )
        _macos_stop_new_pids(before_quarantined)
        return 1
    print("OK: no ForskScope dialog left after Cancel.")

    # Round 6 found a process can exist while Gatekeeper still blocks it
    # (states B/C of recon_gatekeeper) - stop whatever the quarantined
    # open above actually spawned, by its own PID, before the next one.
    _macos_stop_new_pids(before_quarantined)

    if not break_mode:
        subprocess.run(["xattr", "-d", "com.apple.quarantine", app_path], check=True)

    before_second = _macos_pgrep_pids()
    open_app(f"after xattr -d={not break_mode}")

    try:
        width, height = wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
    except (PermissionWall, TimeoutError) as exc:
        # No break-mode branch here, deliberately (round 6, review 306):
        # with `--break` skipping `xattr -d` above, this is exactly where
        # the window never appears and this case is meant to return 1 -
        # the same path a genuine regression would take, not a separate
        # "OK(break)" the harness declares for itself. `--break` changed
        # one input (the quarantine attribute stays); it does not change
        # what counts as pass or fail here.
        print(f"FAIL: {exc}", file=sys.stderr)
        # Best-effort: if `open` above raised its own dialog (likely,
        # since quarantine is still present under `--break`), nothing
        # else here dismisses it.
        _click_core_services_ui_agent_button("Cancel")
        _macos_stop_new_pids(before_second)
        return 1

    _macos_stop_new_pids(before_second)
    print(
        f"OK: Gatekeeper's dialog matched the guide; the app opened a real "
        f"{width}x{height} window (xattr -d applied: {not break_mode})."
    )
    return 0


def _dump_core_services_ui_agent_dialog_texts():
    """Every static-text value of every `CoreServicesUIAgent` window
    (System Events, `entire contents` to reach text nested inside a
    sheet's own group), one per line - `CoreServicesUIAgent` is the
    process that owns the "...can't be opened because..." Gatekeeper
    dialog, not `forskscope` itself, so this does not go through
    `macos_ui.applescript`'s `ui()` (scoped to `PROC_NAME`/`pid_target`),
    a one-off AppleScript inline instead, the same way this function's
    other system-level checks (`spctl`, `xattr`) are plain `subprocess`
    calls rather than routed through that app-scoped companion script."""
    script = (
        'tell application "System Events"\n'
        '  if not (exists process "CoreServicesUIAgent") then return "NO_PROCESS"\n'
        '  tell process "CoreServicesUIAgent"\n'
        "    set out to {}\n"
        "    repeat with w in windows\n"
        "      try\n"
        "        set everyElement to entire contents of w\n"
        "        repeat with elem in everyElement\n"
        "          try\n"
        "            if class of elem is static text then\n"
        "              set v to value of elem\n"
        "              if v is not missing value then set end of out to (v as string)\n"
        "            end if\n"
        "          end try\n"
        "        end repeat\n"
        "      end try\n"
        "    end repeat\n"
        "  end tell\n"
        "end tell\n"
        "set AppleScript's text item delimiters to linefeed\n"
        "return out as string"
    )
    r = subprocess.run(["osascript", "-e", script], capture_output=True, text=True, timeout=20)
    if r.returncode != 0:
        return f"<osascript failed: {r.stderr.strip()}>"
    return r.stdout.strip()


def recon_gatekeeper(binary, break_mode=False):
    """Not a scored case. RFC-078 B4 stage B2 round 4 (review 302, F262):
    `spctl --assess` refuses the 0.205.0 bundle identically whether
    quarantined or not, because of an unrelated code-signing gap
    (`build-dmg.sh` signs nothing but the linker's own signature of the
    binary) - so the CLI assessment alone can't tell us what a real user
    sees. This measures that directly, for three states, each one
    recording `spctl --assess`, `codesign --verify --deep --strict -v`,
    the `open` result, `pgrep -x`, then (after a 5s wait, giving
    LaunchServices time to actually show a dialog) a screenshot
    (`screencapture -x`) and every static text of every
    `CoreServicesUIAgent` window (the process that owns the "can't be
    opened" sheet), closing that dialog before the next state.
      State A: the app as shipped (this checkout's own bundle), no
        quarantine attribute.
      State B: as shipped, quarantined (the same by-hand `xattr -w` this
        probe's round-2/3 version already used, simulating the browser
        download `gh release download`/`actions/checkout` never does -
        matrix-plan.md §1/F46 R2).
      State C: a *copy* of the bundle (via `ditto`, which preserves
        extended attributes/resource forks correctly, unlike a plain
        `cp -R`), re-signed ad hoc as a whole bundle
        (`codesign --force --deep --sign -`), quarantined - never
        mutates the original checkout, so states A and B stay
        reproducible if this probe runs more than once.
    Always returns 0 - a step that fails is printed, never fatal (this
    informs a later `f46_gatekeeper`/packaging decision; it does not gate
    anything itself)."""
    app_path = str(Path(binary).resolve().parents[2])
    if not app_path.endswith(".app"):
        print(f"PROBE: could not derive the .app bundle path from {binary!r} (got {app_path!r})", flush=True)
        return 0

    artifacts_dir = REPO_ROOT / ".git-exclude" / "gatekeeper-screenshots"
    artifacts_dir.mkdir(parents=True, exist_ok=True)

    def run(*args, timeout=30):
        try:
            r = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
            print(
                f"PROBE $ {' '.join(args)}\n  exit={r.returncode} stdout={r.stdout.strip()!r} stderr={r.stderr.strip()!r}",
                flush=True,
            )
            return r
        except subprocess.TimeoutExpired:
            print(f"PROBE $ {' '.join(args)}\n  did not return within {timeout}s", flush=True)
            return None

    def close_gatekeeper_dialog():
        subprocess.run(["pkill", "-x", "CoreServicesUIAgent"], capture_output=True)
        time.sleep(1)

    def probe_state(label, app_path_for_state):
        print(f"PROBE === State {label}: {app_path_for_state} ===", flush=True)
        run("spctl", "--assess", "--type", "execute", "-v", app_path_for_state)
        run("codesign", "--verify", "--deep", "--strict", "-v", app_path_for_state)

        close_gatekeeper_dialog()
        time.sleep(1)
        before_pids = _macos_pgrep_pids()
        # No `-W`: it waits for the app to quit, so a launch that works
        # would time out (review 301). A quarantined, unsigned app can
        # still make `open` itself hang past any reasonable timeout -
        # likely a Gatekeeper prompt nobody answers, which the screenshot
        # and dialog texts below are here to confirm (review 304) - so a
        # timeout here is caught and reported
        # as its own observed state, not left to crash the whole probe
        # the way a prior run's own `TimeoutExpired` did (round 3, F46).
        open_r = run("open", "-n", app_path_for_state, timeout=20)
        open_result = (
            "did not return within 20s (treated as its own observed state, not an error)"
            if open_r is None
            else f"exit={open_r.returncode}"
        )

        time.sleep(5)
        pg = subprocess.run(["pgrep", "-x", PROC_NAME], capture_output=True, text=True)
        launched = bool(pg.stdout.strip())

        screenshot_path = artifacts_dir / f"gatekeeper-state-{label}.png"
        shot = subprocess.run(
            ["screencapture", "-x", str(screenshot_path)], capture_output=True, text=True, timeout=20
        )
        if shot.returncode != 0:
            print(f"PROBE screencapture (state {label}) failed: {shot.stderr.strip()}", flush=True)
        else:
            print(f"PROBE screenshot (state {label}): {screenshot_path}", flush=True)

        dialog_texts = _dump_core_services_ui_agent_dialog_texts()
        print(
            f"PROBE open (state {label}): {open_result} -> process running: {launched}\n"
            f"  CoreServicesUIAgent dialog texts: {dialog_texts!r}",
            flush=True,
        )

        close_gatekeeper_dialog()
        _macos_stop_new_pids(before_pids)
        time.sleep(1)

    run("sw_vers")
    run("spctl", "--status")

    # State A: the app as shipped (this checkout's own bundle), no
    # quarantine attribute.
    subprocess.run(["xattr", "-d", "com.apple.quarantine", app_path], capture_output=True)
    probe_state("A-shipped-no-quarantine", app_path)

    # State B: as shipped, quarantined.
    quarantine_value = f"0083;{int(time.time()):x};Safari;"
    subprocess.run(["xattr", "-w", "com.apple.quarantine", quarantine_value, app_path], check=True)
    probe_state("B-shipped-quarantined", app_path)
    subprocess.run(["xattr", "-d", "com.apple.quarantine", app_path], capture_output=True)

    # State C: a copy, ad-hoc-signed as a whole bundle, quarantined -
    # never touches the original bundle used by states A/B.
    with tempfile.TemporaryDirectory() as scratch:
        signed_app_path = str(Path(scratch) / Path(app_path).name)
        ditto = run("ditto", app_path, signed_app_path)
        if ditto is not None and ditto.returncode == 0:
            run("codesign", "--force", "--deep", "--sign", "-", signed_app_path)
            try:
                subprocess.run(
                    ["xattr", "-w", "com.apple.quarantine", quarantine_value, signed_app_path],
                    check=True,
                    capture_output=True,
                    text=True,
                )
            except subprocess.CalledProcessError as e:
                print(
                    f"PROBE: applying quarantine to State C's copy failed: {e.stderr.strip() if e.stderr else e}",
                    flush=True,
                )
            probe_state("C-adhoc-signed-quarantined", signed_app_path)
        else:
            print("PROBE: ditto copy for State C failed - skipping that state", flush=True)

    print("PROBE: done - see the per-state blocks above for the real decision surface.", flush=True)
    return 0


# ── P13 — `forskscope compare`/`forskscope mcp` (scripts and agents) ───────


# review 309/310 (B4 stage B3 round 2): `_p13_write_fixture_pair`,
# `_p13_check_cli`, `_McpClient` and `_p13_generate_slow_pair` used to be
# defined here, near-identically duplicated in linux_harness.py and
# windows_harness.py too (~260 lines total) - now one shared module.
from _p13_common import (  # noqa: E402
    McpClient as _McpClient,
    p13_check_cli_core as _p13_check_cli,
    p13_check_concurrent_refusal,
    p13_check_show_to_person_gated,
    p13_generate_slow_pair as _p13_generate_slow_pair,
    p13_write_fixture_pair as _p13_write_fixture_pair,
)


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
        pg = subprocess.run(["pgrep", "-x", PROC_NAME], capture_output=True, text=True)
        before_pids = set(pg.stdout.split())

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
                pg = subprocess.run(["pgrep", "-x", PROC_NAME], capture_output=True, text=True)
                grown = set(pg.stdout.split()) - before_pids
                if grown:
                    new_pid = next(iter(grown))
                else:
                    time.sleep(0.5)
            if new_pid is None:
                return "show_to_person: no new forskscope process appeared"

            try:
                width, height = wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S, proc_name=f"pid:{new_pid}")
            except (PermissionWall, TimeoutError) as exc:
                return f"show_to_person: {exc}"
            if width <= 0 or height <= 0:
                return f"show_to_person: window has non-positive extents ({width}x{height})"
            subprocess.run(["kill", new_pid], capture_output=True)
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
    3. The Windows console's own named risk is Windows-only; not run
       here.
    4. The library-less-container check is Linux-only; not run here.
    5. `forskscope mcp --root <dir>`: a `compare` call returns the
       documented `structuredContent`; a second concurrent call is
       refused immediately, not queued; `show_to_person` (only with
       `--allow-show`) opens a real window - found by PID (`pid:<n>`
       addressing, built for P06's same-name-collision problem), not
       plain `PROC_NAME`, since the MCP server process shares that name
       too while still running.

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


_P14_TCPDUMP_PID_PATTERN = re.compile(r"\bpid\s+(\d+)\b")
_P14_TCPDUMP_IPV4_PATTERN = re.compile(r"\b(\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3})\.\d+\s*[<>]")
_P14_TCPDUMP_IPV6_PATTERN = re.compile(r"\b((?:[0-9a-fA-F]{0,4}:){2,7}[0-9a-fA-F]{0,4})\.\d+\s*[<>]")


def _p14_check_network_tcpdump_start(scratch):
    """Starts `tcpdump` on the `pktap` pseudo-interface with `-k`
    (per-packet process metadata - handoff 146 B3 round 3 §4's exact
    mechanism for macOS, matching Linux's `strace -f -e trace=connect`
    and Windows's connection-audit log: see every attempt, not a
    point-in-time sample). `-n` avoids a DNS lookup per packet, which
    could itself block.

    Review 315/round 9 #1-2: `pktap` needs root - `sudo -n` (GitHub's
    macOS runners grant passwordless `sudo`) - and this now waits for
    tcpdump's own "listening on" line before returning, so a capture
    that never actually started cannot look identical to one that
    started and genuinely saw nothing. Returns `(proc, log, listening)`;
    the caller must treat `listening=False` as an instrument failure,
    never silently as "nothing captured"."""
    log = Path(scratch) / f"tcpdump-{time.monotonic_ns()}.log"
    proc = subprocess.Popen(
        ["sudo", "-n", "tcpdump", "-i", "pktap,all", "-n", "-k", "-l"],
        stdout=open(log, "w"),
        stderr=subprocess.STDOUT,
    )
    deadline = time.monotonic() + 10
    listening = False
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            break
        if log.exists() and "listening on" in log.read_text(errors="replace"):
            listening = True
            break
        time.sleep(0.2)
    return proc, log, listening


def _p14_tcpdump_find_attributed_packets(log, launched_pid):
    """Reads `log` so far and returns `(attributed, dropped)`: non-
    loopback (`127.0.0.0/8`/`::1` excluded - review 315/round 9 #4,
    IPv6 included, not only IPv4) packet lines, split by whether the
    same line's own `-k` metadata names `launched_pid` - review 315/
    round 9 #3: every non-loopback packet on the machine matched
    before, which would fail the idle check on nothing but the runner's
    own background traffic once capture genuinely worked at all."""
    attributed = []
    dropped = []
    if not log.exists():
        return attributed, dropped
    for line in log.read_text(errors="replace").splitlines():
        addr = None
        for m in _P14_TCPDUMP_IPV4_PATTERN.finditer(line):
            candidate = m.group(1)
            if not candidate.startswith("127.") and candidate != "0.0.0.0":
                addr = candidate
                break
        if addr is None:
            for m in _P14_TCPDUMP_IPV6_PATTERN.finditer(line):
                candidate = m.group(1)
                if candidate not in ("::1", "::"):
                    addr = candidate
                    break
        if addr is None:
            continue
        pid_match = _P14_TCPDUMP_PID_PATTERN.search(line)
        if pid_match is not None and int(pid_match.group(1)) == launched_pid:
            attributed.append(line.strip())
        else:
            dropped.append(line.strip())
    return attributed, dropped


def _p14_check_network_tcpdump_stop(proc, log, launched_pid):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)
    attributed, dropped = _p14_tcpdump_find_attributed_packets(log, launched_pid)
    if dropped:
        print(f"_p14_check_network_tcpdump_stop: dropped {len(dropped)} non-loopback packet(s) not attributed to pid {launched_pid}:")
        for line in dropped[:10]:
            print(f"_p14_check_network_tcpdump_stop:   {line}")
    if not attributed:
        # Review 315/round 8: first real dispatch of this mechanism on a
        # real macOS runner failed here with zero captured lines at all
        # - this harness never checked whether tcpdump itself actually
        # ran (pktap can need elevated privilege) versus genuinely
        # capturing nothing. Print what's really in the log (or that
        # there's nothing) instead of only reporting "no bad packet"
        # either way - exit code 124/an empty log/a permission line are
        # three different findings, not one.
        lines = log.read_text(errors="replace").splitlines() if log.exists() else []
        print(
            f"_p14_check_network_tcpdump_stop: tcpdump exit={proc.returncode!r}, "
            f"log exists={log.exists()}, {len(lines)} line(s) captured total"
        )
        for line in lines[:20]:
            print(f"_p14_check_network_tcpdump_stop:   {line}")
    return attributed


def _p14_check_network_positive_control(proc_name=None):
    """Clicking *Check for updates* (`installation.md`'s one documented
    exception) must be reachable - Settings -> the "ℹ" *About
    ForskScope* button -> *Check for updates*, the same navigation
    Linux's P14 drives, here through `macos_ui.applescript`'s own
    `click_button`/`find_text`. Returns an error string, or `None`."""
    r = click_wait("Settings", timeout=LAUNCH_TIMEOUT_S, proc_name=proc_name)
    if not r.startswith("CLICKED"):
        return f"could not find the Settings button: {r}"
    time.sleep(0.3)
    r = click_wait("About ForskScope", timeout=LAUNCH_TIMEOUT_S, proc_name=proc_name)
    if not r.startswith("CLICKED"):
        return f"could not find the About ForskScope button: {r}"
    time.sleep(0.3)
    r = click_wait("Check for updates", timeout=LAUNCH_TIMEOUT_S, proc_name=proc_name)
    if not r.startswith("CLICKED"):
        return f"could not find the Check for updates button: {r}"
    return None


def _p14_check_refusal(label, program_binary, scratch, flag_args):
    """`flag_args` is the observed input the caller already built (empty
    under `--break`, since that case's own point is omitting the
    refusing flag - round 3/4): this reads only that, never
    `break_mode` itself (review 313/round 5), so there is no second
    branch that declares success under `--break` - the one rule below
    just produces a different, and still checked, expected outcome
    when the flag was never passed."""
    r = subprocess.run([str(program_binary), *flag_args], capture_output=True, text=True, timeout=15, cwd=scratch)
    if not flag_args:
        if r.returncode != 0:
            return f"{label} (flag omitted): expected exit 0, got {r.returncode}: stderr={r.stderr!r}"
        return None
    if r.returncode != 2:
        return f"{label}: expected exit 2, got {r.returncode}: stdout={r.stdout!r} stderr={r.stderr!r}"
    if r.stdout.strip():
        return f"{label}: expected nothing on stdout, got: {r.stdout!r}"
    if "not available on macOS" not in r.stderr:
        return f"{label}: stderr does not match the documented message: {r.stderr!r}"
    return None


def _p14_state_network(binary, scratch, break_mode):
    """The one P14 state with a live window on macOS. Review 314/F264:
    a `forskscope-data` marker folder has no placement claim to check
    here - `data_location.rs` ignores it on macOS, confirmed by its own
    test - so this state was never really about that folder; it is
    named for what it actually checks: no non-loopback packet while
    idle (captured attempt-level via `tcpdump` on `pktap -k`, not a
    point-in-time sample), then that same capture mechanism's own
    positive control (*Check for updates* must produce a real one).

    `--break` (an input, not the expected value): *Check for updates*
    is clicked *during* the capture window this check reads as "idle",
    so the one, unconditional "no non-loopback packet" assertion fails
    for a real reason - there now is one. No second branch decides
    pass/fail; the later positive-control check below is simply never
    reached once the first one already failed, the same as every other
    multi-assertion state in this file.

    Review 315/round 9 #1/#2/#5: `tcpdump` needs root and must prove it
    is actually listening before anything else happens, or "never
    started" and "started but saw nothing" are indistinguishable; the
    positive control polls for its own attributed packet for up to 15s
    before the capture stops, instead of stopping right after the
    click."""
    home = scratch / "home"
    home.mkdir()
    tcpdump_proc, tcpdump_log, listening = _p14_check_network_tcpdump_start(scratch)
    if not listening:
        terminate_tcpdump = tcpdump_proc
        try:
            terminate_tcpdump.terminate()
        except Exception:  # noqa: BLE001
            pass
        return "network: tcpdump never reported listening on pktap - instrument failure, not 'nothing captured'"
    proc = launch(binary, [], scratch, home=home)
    try:
        try:
            wait_for_window(time.monotonic() + LAUNCH_TIMEOUT_S)
        except TimeoutError as exc:
            return str(exc)
        if break_mode:
            control_err = _p14_check_network_positive_control()
            if control_err is not None:
                return f"network positive control (during the idle capture, --break): {control_err}"
        idle_bad = _p14_check_network_tcpdump_stop(tcpdump_proc, tcpdump_log, proc.pid)
        if idle_bad:
            return f"network while idle: {idle_bad!r}"

        tcpdump_proc, tcpdump_log, listening = _p14_check_network_tcpdump_start(scratch)
        if not listening:
            tcpdump_proc.terminate()
            return "network positive control: tcpdump never reported listening on pktap - instrument failure, not 'nothing captured'"
        control_err = _p14_check_network_positive_control()
        if control_err is None:
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                attributed, _dropped = _p14_tcpdump_find_attributed_packets(tcpdump_log, proc.pid)
                if attributed:
                    break
                time.sleep(0.5)
        control_bad = _p14_check_network_tcpdump_stop(tcpdump_proc, tcpdump_log, proc.pid)
        if control_err is not None:
            return f"network positive control: {control_err}"
        if not control_bad:
            return "network positive control: clicking Check for updates produced no captured non-loopback packet"
    finally:
        terminate(proc)
    return None


def p14(binary, break_mode=False):
    """RFC-078's P14, rebuilt per review 311/312/handoff 146 B3 rounds
    3-6's approved method.

    - **Network** (F264/review 314: not a `forskscope-data` placement
      claim - `data_location.rs` ignores that folder on macOS - so this
      state is named for what it actually checks): the one state with a
      live window, no non-loopback packet while idle, then that same
      capture's own positive control.
    - **`--private` and `--data-dir` both refuse to start**
      (`data_location.rs`'s `DataLocationError::NotAvailableOnPlatform`,
      confirmed directly against the source: "... is not available on
      macOS: ..."), exit 2, nothing on stdout.

    `--break` (an input, not the expected value, review 311/312: P14 is
    one of the cases a plain expected-value flip is not accepted for) -
    each refusal check omits the flag it would otherwise pass
    (`--private`/`--data-dir`), so the real behaviour is a normal exit-0
    launch instead, and `_p14_check_refusal`'s one rule (reading the
    flag actually passed, never `break_mode` itself - review 313/round
    5) fails for that real reason. The network state's own `--break` is
    described on `_p14_state_network`.

    Review 313/round 5: `p14()` runs every state regardless of an
    earlier failure, printing each one's own OK/FAIL line, so a
    `--break` run is evidence from all three states, not just the
    first.
    """
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)

        states = [
            ("network", lambda: _p14_state_network(binary, scratch, break_mode)),
            (
                "--private",
                lambda: _p14_check_refusal(
                    "--private", Path(binary), scratch, [] if break_mode else ["--private"]
                ),
            ),
            (
                "--data-dir",
                lambda: _p14_check_refusal(
                    "--data-dir", Path(binary), scratch, [] if break_mode else ["--data-dir", str(scratch / "d")]
                ),
            ),
        ]
        failed = False
        for label, fn in states:
            err = fn()
            if err is not None:
                print(f"FAIL ({label}): {err}", file=sys.stderr)
                failed = True
            else:
                print(f"OK ({label})")

    if failed:
        return 1
    print(
        "OK: no non-loopback network attempt was observed except the documented update "
        "check; both --private and --data-dir refuse to start, exit 2, with the documented "
        "stderr message."
    )
    return 0


CASES = {
    "p01": p01,
    "p02": p02,
    "p09": p09,
    "p10": p10,
    "p04": p04,
    "p05": p05,
    "p08_exit": p08_exit,
    "p08_continue": p08_continue,
    "p08_reset": p08_reset,
    "p08_fs": p08_fs,
    "p12": p12,
    "p06": p06,
    "p03": p03,
    "p07": p07,
    "p11_modal_focus": p11_modal_focus,
    "p13": p13,
    "p14": p14,
    "recon_settings": recon_settings,
    "recon_session_save": recon_session_save,
    "recon_tab_plus_explorer": recon_tab_plus_explorer,
    "recon_generated_pair_alone": recon_generated_pair_alone,
    "recon_explorer": recon_explorer,
    "recon_f63_investigation": recon_f63_investigation,
    "recon_f63_v2_single_call": recon_f63_v2_single_call,
    "recon_f63_v3_count_rows_alone": recon_f63_v3_count_rows_alone,
    "recon_p03_scroll": recon_p03_scroll,
    "recon_gatekeeper": recon_gatekeeper,
    "f46_gatekeeper": f46_gatekeeper,
}


def _require_ci_environment():
    """Review 315/round 7, the Windows analogue: several cases here
    (`p01`'s cold launch, `p02`, the mergetool sub-test, others) call
    `launch()` with no `home=` override at all, so they run against the
    real `$HOME` - `dirs_next::config_dir()` then resolves to the real
    `~/Library/Application Support/forskscope` - and there is no macOS
    equivalent of `session.sh`'s own isolated `$HOME` to run this
    against instead. The same 2026-12-09 class of incident, with no
    sandboxed alternative - refuses unconditionally off CI."""
    if os.environ.get("GITHUB_ACTIONS") == "true":
        return
    print(
        "macos_harness.py: several cases here run against the real $HOME (no "
        "session.sh-equivalent isolation exists on macOS) - refusing to run outside CI, "
        "where GITHUB_ACTIONS=true is set automatically.",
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
