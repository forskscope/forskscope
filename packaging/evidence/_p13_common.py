"""Shared P13 pieces across linux_harness.py/windows_harness.py/
macos_harness.py (RFC-078, `claims-inventory.md`'s "Scripts and agents"
row). Review 309/310 (B4 stage B3 round 2): these were duplicated
near-identically (~260 lines total) across all three harnesses before
this module existed. The genuinely platform-specific tails - Linux's
container/console-free steps, Windows's real-console step 3,
show_to_person's per-platform process-finding - stay in each harness,
since unifying those would hide real platform differences rather than
remove duplication.
"""

import json
import os
import queue
import subprocess
import tempfile
import threading
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent.parent


def p13_write_fixture_pair(scratch):
    left = Path(scratch) / "left.txt"
    right = Path(scratch) / "right.txt"
    left.write_text("line1\nline2\nline3\n")
    right.write_text("line1\nCHANGED\nline3\n")
    return left, right


def p13_generate_slow_pair(scratch):
    """A folder pair large enough that a real comparison takes
    measurably longer than the time between two back-to-back stdin
    writes - the window the concurrent-refusal check needs to observe
    "Busy" before the first call's own response arrives."""
    left_dir = Path(scratch) / "slow-left"
    right_dir = Path(scratch) / "slow-right"
    left_dir.mkdir()
    right_dir.mkdir()
    for n in range(40):
        lines = [f"line {i:06d} padding text xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n" for i in range(3000)]
        (left_dir / f"f{n:03d}.txt").write_text("".join(lines))
        lines[1500] = "CHANGED\n"
        (right_dir / f"f{n:03d}.txt").write_text("".join(lines))
    return left_dir, right_dir


def p13_check_cli_core(binary, break_mode=False):
    """Step 1 (exit codes/stdout) and step 2 (--format json against the
    schema) - platform-independent subprocess behaviour. Returns an
    error string, or None if everything matched.

    `--break` (review 309/310: each step gets its own falsifiable input,
    not just step 5's concurrency check):

    - step 1: the "identical pair" call is given a genuinely differing
      second file instead of an identical one, so the fixed "exit 0"
      assertion fails for a real reason.
    - step 2: a required field (`counts`) is deleted from the real,
      parsed JSON document before validating it against the schema -
      proving `jsonschema.validate` actually inspects the document
      rather than passing vacuously no matter what it's given.
    """
    import jsonschema

    binary = str(binary)
    with tempfile.TemporaryDirectory() as scratch:
        left, right = p13_write_fixture_pair(scratch)
        same_a = Path(scratch) / "same_a.txt"
        same_b = Path(scratch) / "same_b.txt"
        same_a.write_text("same\n")
        same_b.write_text("same\n" if not break_mode else "different\n")

        r = subprocess.run([binary, "compare", str(left), str(right)], capture_output=True, text=True, timeout=15)
        if r.returncode != 1:
            return f"differing pair: expected exit 1, got {r.returncode}"
        for marker in ("What was compared", "Left:", "Right:", "The changes", "@@"):
            if marker not in r.stdout:
                return f"differing pair's stdout is missing {marker!r}: {r.stdout!r}"

        r = subprocess.run(
            [binary, "compare", str(same_a), str(same_b)], capture_output=True, text=True, timeout=15
        )
        if r.returncode != 0:
            return f"identical pair: expected exit 0, got {r.returncode}"
        if "identical" not in r.stdout.lower():
            return f"identical pair's stdout does not say so: {r.stdout!r}"

        r = subprocess.run(
            [binary, "compare", str(left), str(Path(scratch) / "does-not-exist.txt")],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if r.returncode != 2:
            return f"missing path: expected exit 2, got {r.returncode}"

        r = subprocess.run(
            [binary, "compare", str(left), str(right), "--format", "json"],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if r.returncode != 1:
            return f"--format json: expected exit 1, got {r.returncode}"
        try:
            doc = json.loads(r.stdout)
        except json.JSONDecodeError as e:
            return f"--format json: stdout is not valid JSON: {e}"
        if doc.get("schema") != "forskscope.comparison/1":
            return f"--format json: unexpected schema tag {doc.get('schema')!r}"
        if break_mode:
            doc.pop("counts", None)
        schema_path = REPO_ROOT / "docs" / "schemas" / "forskscope.comparison.v1.json"
        schema = json.loads(schema_path.read_text())
        try:
            jsonschema.validate(doc, schema)
        except jsonschema.ValidationError as e:
            return f"--format json: failed schema validation: {e.message}"
    return None


class McpClient:
    """RFC-094 §4 / `jsonrpc.rs`: one JSON message per line on stdin/
    stdout, no Content-Length framing - confirmed by reading the server
    loop directly, not assumed from a generic MCP client library.

    Review 311 (B4 stage B3 round 3): launched with an isolated
    `XDG_CONFIG_HOME` under `scratch` - the same convention every other
    case in these harnesses already follows - instead of the bare
    ambient environment. The ambient-environment launch was exactly the
    mechanism behind the local-run safety incident this round's `--break`
    fixes already addressed elsewhere; this harness can run on a
    personal machine, not only CI, so this is not a CI-only concern."""

    def __init__(self, binary, roots, allow_show=False, scratch=None):
        args = [str(binary), "mcp"]
        for root in roots:
            args += ["--root", str(root)]
        if allow_show:
            args.append("--allow-show")
        env = dict(os.environ)
        if scratch is not None:
            config_home = Path(scratch) / "mcp-config"
            config_home.mkdir(parents=True, exist_ok=True)
            env["XDG_CONFIG_HOME"] = str(config_home)
        self.proc = subprocess.Popen(
            args,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
            env=env,
        )
        # review 311: `readline()` blocks with no timeout of its own, so
        # the previous shape here (poll a deadline, call readline() each
        # time) could hang forever on the first call that never responds
        # - the stated `timeout` was never actually enforced. A
        # background reader thread plus a real, timeout-respecting
        # `queue.get()` bounds it for real, and works the same way on
        # all three platforms (unlike `selectors`, which only supports
        # sockets on Windows, not arbitrary pipes).
        self._lines = queue.Queue()

        def _reader():
            try:
                for line in self.proc.stdout:
                    self._lines.put(line)
            finally:
                self._lines.put(None)

        self._reader_thread = threading.Thread(target=_reader, daemon=True)
        self._reader_thread.start()

    def send(self, msg):
        self.proc.stdin.write(json.dumps(msg) + "\n")
        self.proc.stdin.flush()

    def recv(self, timeout=15):
        try:
            line = self._lines.get(timeout=timeout)
        except queue.Empty:
            raise TimeoutError("no MCP response within timeout") from None
        if line is None:
            raise TimeoutError("MCP server's stdout closed with no response")
        return json.loads(line)

    def initialize(self):
        self.send(
            {
                "jsonrpc": "2.0",
                "id": 0,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": {"name": "p13-harness", "version": "0"},
                },
            }
        )
        self.recv()
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}})

    def call(self, msg_id, name, arguments):
        self.send(
            {"jsonrpc": "2.0", "id": msg_id, "method": "tools/call", "params": {"name": name, "arguments": arguments}}
        )

    def close(self):
        self.proc.terminate()
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def p13_check_concurrent_refusal(client, left, right, slow_left, slow_right, break_mode):
    """A `compare` call on the slow pair, then a second concurrent call
    on the fast pair - the second must be refused ("busy"), and - in
    normal mode only - that refusal must arrive *before* the slow
    call's own result (order-checked: review 309/310 found the previous
    shape here only matched responses by id, regardless of which
    arrived first, so a too-fast fixture could pass vacuously).

    `--break` (an input, not the expected value): under `break_mode`
    the two calls are serialized - the first call's response is read
    before the second is even sent - so nothing is ever "busy" when the
    second arrives, and the refusal check below fails for a real
    reason. The order check only runs in normal mode (review 311: it
    ran unconditionally before this fix, so `--break` failed as
    "instrument failure" instead of at the check it's meant to
    exercise - serializing the calls already makes order moot under
    `--break`, there's nothing left for that check to add there).

    Normal mode, review 312/handoff 146 round 4 §2: a fixture too fast
    to prove anything and a server that silently *queues* the second
    call instead of refusing it produce the exact same observable - the
    slow call's own result arrives first - and both used to be labelled
    "instrument failure", which hides the real defect (queuing) this
    check exists to catch. A short, non-blocking check for a reply
    already waiting, taken right after sending the slow call and before
    sending the second one, tells them apart: if the slow call has
    already answered, the fixture really was too fast - "instrument
    failure" is the right label. If it hasn't, the second call is sent,
    and whatever happens next is real: a prompt Busy refusal is the
    passing case; the slow call's result still arriving first after
    that is now definitely queuing, not a fast fixture, and is reported
    as the product failure it is.

    Returns an error string, or None if everything matched."""
    if break_mode:
        client.call(2, "compare", {"left": str(slow_left), "right": str(slow_right)})
        client.recv()
        client.call(3, "compare", {"left": str(left), "right": str(right)})
        resp = client.recv()
    else:
        client.call(2, "compare", {"left": str(slow_left), "right": str(slow_right)})
        try:
            early = client.recv(timeout=0.05)
        except TimeoutError:
            early = None
        if early is not None:
            return (
                f"instrument failure: the slow call's own result (id {early.get('id')!r}) "
                "answered before the second call was even sent - too fast to prove the "
                "refusal is immediate rather than merely eventual"
            )
        client.call(3, "compare", {"left": str(left), "right": str(right)})
        resp_a = client.recv()
        resp_b = client.recv()
        del resp_b  # only its arrival (consumed above) matters, not its content
        if resp_a.get("id") != 3:
            return (
                f"the slow call's own result (id {resp_a.get('id')!r}) arrived before the "
                "second call's response, even though it had not answered when the second "
                "call was sent - the server queued the second call instead of refusing it"
            )
        resp = resp_a
    second_refused = "error" in resp and "busy" in resp["error"].get("message", "").lower()
    if not second_refused:
        return f"second concurrent call was not refused while the first was still running: {resp!r}"
    return None


def p13_check_show_to_person_gated(binary, roots, break_mode):
    """`show_to_person` must not be offered at all without
    `--allow-show` (`scripts-and-agents.md`/this case's own docstring:
    "only with --allow-show"). Returns an error string, or None.

    `--break` (an input, not the expected value): launches the server
    *with* `--allow-show` anyway, so the fixed "must be absent"
    assertion below fails for a real reason - the input changed, not
    the expectation."""
    client = McpClient(binary, roots, allow_show=break_mode, scratch=roots[0])
    try:
        client.initialize()
        client.send({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})
        tools_resp = client.recv()
        tool_names = {t["name"] for t in tools_resp.get("result", {}).get("tools", [])}
        if "show_to_person" in tool_names:
            return f"show_to_person is offered without --allow-show: {tool_names!r}"
    finally:
        client.close()
    return None
