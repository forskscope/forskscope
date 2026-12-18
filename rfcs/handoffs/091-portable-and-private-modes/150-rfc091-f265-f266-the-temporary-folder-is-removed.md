# Handoff 150: F265 and F266, the temporary folder is removed

**RFC:** RFC-091 (portable and private modes), amended 2026-12-15 by the owner's decision
(F266).
**From:** the architect, 2026-12-15 (review 328).
**Ships:** `0.206.0`.

**Why.** Two promises in `installation.md` ("Running portably") are broken today:

- **F265:** `--private` "keeps nothing", and its temporary folder is removed when ForskScope
  quits. On CI (Linux, software rendering), a clean quit with exit status 0 sometimes leaves
  `/tmp/forskscope-private-<pid>`. It holds only `xdg/cache/mesa_shader_cache/…`; everything else
  was removed, and every remaining file was written before exit (P14 run `49514199349`). So the
  exit handler ran, `remove_dir_all` failed against a writer still active, and
  `remove_private_data_root` ignores the error (`let _ =`). It's intermittent: it didn't happen in
  `49535023705`.
- **F266:** with a data folder that isn't writable, ForskScope "does not fall back to writing your
  home folder instead". On Windows, WebView2, run by ForskScope's own process tree, then writes
  to `%LOCALAPPDATA%\Microsoft\EdgeWebView\User Data` (P14 run `49525295123`, attributed via
  events 4663 and 4688). WebView2 can't run without a writable folder. **The owner's decision**
  (2026-12-15): in that case, WebView2's data goes into a temporary folder that's removed on quit,
  the model `--private` already uses on Windows, and the guide says so.

## 1. Nothing writes a GPU shader cache into a temporary folder (F265)

A shader cache in a folder that's deleted at quit is pure cost, and it's the one writer we've
seen racing the removal. In `--private` only (the portable folder keeps its cache, which is the
point of portability), on Linux:

- **Set** `MESA_SHADER_CACHE_DISABLE=true` and `__GL_SHADER_DISK_CACHE=0`, beside the XDG
  overrides in `redirect_xdg_dirs`: before GTK, before any thread, inherited by WebKit's
  processes.
- **Record them** in the same `env_passthrough::record_before_override` call as the XDG
  variables. It's a `OnceLock`, so a second call is silently ignored. Programs ForskScope starts
  (external tools) then get the person's own values back, exactly as the XDG variables do.
- **Make the mapping pure and tested,** like `xdg_override_paths`: Private → these two plus the
  three XDG variables; Portable → the three XDG variables only; Installed → nothing.

## 2. The removal retries, and never fails silently (F265)

`remove_private_data_root` (the `atexit` handler):
- **Retries:** if `remove_dir_all` fails, or the folder still exists afterwards, it tries again,
  up to 5 attempts, 100 ms apart.
- **If the folder still exists after that,** it prints one line on stderr:
  `forskscope: could not remove the temporary folder <path>: <error>`. The promise can't be kept
  in that case, so saying so is the honest outcome. No dialog: the window is already gone.
- **Put the loop in a small function** that takes the path, the attempt count and the delay, so
  it can be tested on a real temporary folder:
  - a folder with nested contents is removed, and the function returns success;
  - a path that's already gone is success;
  - when removal can't succeed, the function returns the error after exactly the given number
    of attempts. Construct that case so it works on every platform the tests run on.

## 3. Windows: WebView2 gets a temporary folder when the data folder isn't writable (F266)

- **When the data location is Portable and `PORTABLE_WRITABLE` is false,** on Windows,
  `configure_webview_data_dir` uses `<system temp>\forskscope-webview-<pid>` instead of
  `<data>\webview`. It's created on first use, and removed at exit by the same retrying handler
  as section 2: one temporary-folder mechanism with one `atexit` registration, not a second copy.
- **Linux and macOS are unchanged.** Linux keeps its promise there (P14 passes), and macOS refuses
  these modes.
- **Make the choice a pure function,** taking the location, the writability and the platform, as
  `resolve_data_location` takes `Platform`. Test every combination:
  - Installed → unchanged;
  - Private → the private root;
  - Portable and writable → `<data>/webview`;
  - Portable and not writable → the temporary folder on Windows, `<data>/webview` elsewhere.

## 4. The guide

In `installation.md`, after "…and does not fall back to writing your home folder instead.", add:

> On Windows, the system web view can't run without somewhere to write, so in that case it uses a
> temporary folder, which ForskScope removes when it quits.

Search `docs/` and `README.md` for the same promise ("does not fall back", "not writable",
"read-only data location"). Keep every copy in step, and quote each place in the reply.

## Acceptance

- **The unit tests above,** with their names quoted. `cargo test`, `cargo clippy` (including
  `--target x86_64-pc-windows-gnu`), `cargo fmt --check` and the `cargo xtask` gates all pass.
- **Linux P14,** after handoff 146's `strace -y` change: three normal runs. State 6 is OK in all
  three. Its trace shows no path containing `mesa_shader_cache` at all, which proves the writer
  is gone, not just that the race was lost. Its `--break` still fails.
- **Windows P14:** a normal run with `--data-dir (non-writable)` OK, and nothing attributed under
  `%LOCALAPPDATA%\Microsoft\EdgeWebView`. Its `--break` still fails. The normal state's network
  check has its own fix in handoff 146, round 20, and may still fail for that reason, so report
  it separately.
- **The home listing** before and after any local real-UI run, as always.

## Rules

Local-run safety: handoff 146's rules, every launch isolated. Don't flip any ROADMAP status: that
column is mine. Reply in `.git-exclude/review-request/` as `236-f265-f266-temporary-folder.md`.

## Round 2 (2026-12-15, after reply 236 and review 329)

**Pushed:** `b4d7c0d0`, cherry-picked as is. I ran `cargo test` (513 passed, the eight new tests
listed) and `cargo clippy --all-targets -D warnings` on the cherry-pick. The design matches the
handoff:
- one shared removal, registered once;
- an exit handler that can't panic;
- the shader-cache variables recorded in the single `record_before_override` call.

Catching the `unwrap_or_default` empty-name trap before it shipped was well done.

**Two small follow-ups, in one commit:**
1. **No silent fallback to home.** If `webview_temp_root()` or `private_data_root()` can't create
   its folder, `configure_webview_data_dir` leaves `cfg` unchanged, so WebView2 writes its default
   location in the home folder: the very thing F266 fixes, silently. Print one line on stderr,
   once: `forskscope: could not create a temporary folder; the web view will use its default
   location`. Keep starting: failing to start over a temp folder would be worse.
2. **Test the condition, not only the list.** Make the environment mapping pure:
   `env_overrides(location, data) -> Vec<(name, value)>`, with `redirect_xdg_dirs` only applying
   it. Test it for Private (5 variables), Portable (the 3 XDG) and Installed (none). It touches no
   process environment, so it can't race.

**Acceptance stands:** Linux P14 state 6 OK in three normal runs, with no `mesa_shader_cache` in
the `-y` trace; Windows non-writable OK, with nothing under `EdgeWebView`. Run these on the pushed
code now; don't wait for the follow-ups, which don't change behavior on CI.

**Reply:** `236a-f265-f266-round-2.md`.

## Round 3 (2026-12-16, after reply 236a and review 330)

**Pushed:** `c6adfc9e` → `749aaefa`: the stderr warning on a failed temp folder, and the pure
`env_overrides` with three tests. `cargo test` on the cherry-pick: 516 passed. Clippy's only
warning is `app-json-settings`, which F267 removes.

**Your round-2 acceptance findings are void,** and that's not your code's fault. Every run
tested the **released 0.205.0** (`ASSET=forskscope-v0.205.0-…`), which has none of this
handoff. So:
- the "shader-cache variable doesn't take effect" finding is void;
- the "F266 unchanged" finding is void.

My acceptance didn't name the binary. It does now: handoff 146 round 22 adds a `build_ref`
input, and the acceptance runs use `build_ref` = `749aaefa`.

**First, a local check (cheapest):**
- Build `749aaefa` locally.
- Under `session.sh`, with Xwayland and `LIBGL_ALWAYS_SOFTWARE=1` as before, run P14's state 6
  with the `-y` trace against that binary.
- Expected: state 6 OK, and **no** trace line containing `mesa_shader_cache`.
- If Mesa still writes there, report the Mesa version and the lines. Then the variable really
  isn't honored, and I'll redesign.
- Include the home listing before and after.

**Then CI:** handoff 146, round 22, section 4.

**Reply:** `236b-f265-f266-round-3.md`.

## Round 4 (2026-12-16, after reply 236b and review 331)

**The local check is accepted.** On `749aaefa`, under software rendering, state 6 was OK twice,
and the full 2638-line trace contained no `mesa_shader_cache` line. So the variable works where
Mesa runs as on CI. Round 2's contrary finding came from the wrong binary.

**CI acceptance:** handoff 146 round 23.
- Linux: section 1, now.
- Windows: after section 2's commit.

F265 and F266 are marked fixed in the ROADMAP when both pass. Your reply for this handoff can be
part of `235ah`.

## Round 5 (2026-12-16, after reply 235ah and review 332)

**F265 is accepted and fixed.** On a build of `749aaefa`, Linux P14 state 6 was OK in three
normal runs, the printed trace had no `mesa_shader_cache` line, and `--break` fails.

**F266:** the Windows run is in handoff 146, round 24. It runs now, on the same build.

## Round 6 (2026-12-16, after reply 235ai and review 333)

**F266, half proven.** On a build of `749aaefa`, the non-writable state is OK (`49685809001`):
nothing was written to the default location. Under `--break` (`49685821082`) the default
`%LOCALAPPDATA%\forskscope\EBWebView` is written, as expected.

**Still to show,** since the audit leaves `%TEMP%` out:
- the web view used `<temp>\forskscope-webview-<pid>`;
- the folder is gone after a clean quit.

The second half matters on Windows: if a web-view child process still holds a file when the exit
handler runs, 5 × 100 ms may not be enough. Handoff 146, round 25, section 1 adds both checks. If
the folder survives a clean quit, report what's left and the stderr line. The fix is then mine to
design.

## Round 7 (2026-12-19): F266's removal moves to handoff 152

F265 is done. F266's remaining half, removing the temporary folder on Windows, can't work
through `atexit` (see RFC-091's 2026-12-16 amendment, accepted 2026-12-19). It continues in
handoff 152, together with F269. This handoff is closed.
