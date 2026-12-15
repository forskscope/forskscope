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
