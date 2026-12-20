# RFC 091: Portable and Private Modes, and a Windows Program That Runs by Copying

**Status.** Implemented (`0.193.0`, `a4fb730`; reviews 170, 171).
**Accepted.** 2026-10-15 by the project owner.
**Amended.** 2026-10-17, by the owner's decision: on macOS the two modes refuse to start (§2a). The system web view's own storage on Linux is redirected through the XDG directories (§2). F200. Amended again 2026-12-15, by the owner's decision (F266): on Windows, when the data folder isn't writable, the system web view's data goes into a temporary folder removed on quit. Handoff 150.
**Amended 2026-12-19** (F266, F269, at the end), by the owner's acceptance: the temporary folder is removed on Windows by a small watcher process, because there the exit-time removal never runs (Linux keeps it). Handoff 152.
**Scheduling.** `0.193.0`. See `ROADMAP.md` §
"Remaining proposed RFCs".
**Tracks.** The owner's idea, 2026-10-15: improve portability, store settings
beside the program or not at all, and say so on the website. It also resolves
F45 (a): the Windows program depends on the Visual C++ runtime. The owner
accepted the direction on 2026-10-15.
**Amends.** RFC-076 (where settings and session are stored) and
RFC-011 (session persistence). Each carries a one-line Status note pointing here.
**Touches.**
- `crates/forskscope-ui-logic/src/compare/startup.rs` (argument parsing)
- `crates/forskscope-ui/src/main.rs`
- `crates/forskscope-ui/src/state.rs` (`config_file_path`)
- `ui/overlay/modals/copy.rs` (manifest folder)
- the status bar and About
- the WebView data directory (`dioxus-desktop` `Config::with_data_directory`)
- `.cargo/config.toml` (Windows linking)
- `release.yml` (a Windows import check)
- `docs/src/users/installation.md`, `docs/src/intermediate/cli.md`

## Summary

Three additions, so that ForskScope runs where the home folder is shared,
restricted or not writable at all:

1. **Portable mode.**
   - A folder named `forskscope-data` beside the program, or a folder given with
     `--data-dir <path>`, holds everything the app writes.
   - Nothing is written to the home folder.
2. **Private mode** (`--private`).
   - ForskScope starts from default settings, reads no saved settings or
     session, and writes nothing that outlives the run.
3. **The Windows program carries its own Visual C++ runtime.**
   - `forskscope.exe` runs by copying it, on any Windows with the WebView2
     runtime.

## Motivation

**Where ForskScope runs today.** It writes in four places, all under the user's
home folder:

| What | Where |
|---|---|
| Settings and session | the platform config folder (`dirs_next::config_dir`) |
| Batch-copy manifests | the platform data folder |
| The web view's own storage | Linux: `~/.local/share/forskscope` and `~/.cache/forskscope`; Windows: `%LOCALAPPDATA%\forskscope` |

So it cannot be carried on a USB drive with its settings. On a virtual desktop
or a locked-down machine where the home folder is not writable, it cannot keep
settings at all. On a shared machine, everything a user compared is recorded in
that user's session file. A user may be **forbidden to write to the home
folder**, and portability is what lets the app work there.

**Windows needs more than the program.** `forskscope.exe` imports
`VCRUNTIME140.dll` and `VCRUNTIME140_1.dll` (F45). On a Windows without the
Visual C++ redistributable, it fails at launch with *"VCRUNTIME140.dll was not
found"*. The Microsoft Store package does not declare that dependency either
(`AppxManifest.xml` lists only the device family).

F45 recorded this in August 2026, and the WebView2 half got a startup check.
Linking the runtime in was never proposed: an oversight, not a decision.

## Design

### 1. How ForskScope decides where to keep its data: once, at startup

**Before reading any file,** ForskScope resolves one *data location* in this
order. The first match wins:

| # | Condition | Mode | Location |
|---|---|---|---|
| 1 | `--private` | **Private** | nothing kept (§3) |
| 2 | `--data-dir <path>` | **Portable** | `<path>` |
| 3 | A folder named `forskscope-data` beside the program | **Portable** | that folder |
| 4 | Otherwise | **Installed** (today) | the platform folders, unchanged |

- **"Beside the program"** is the folder of the program file, with symbolic links
  resolved (`std::env::current_exe`, canonicalized). A link in `~/bin` to a
  program elsewhere uses the real program's folder.
- **Portable mode is never guessed.** A writable program folder alone does not
  switch it on. Otherwise files would appear beside a program in `~/bin` or a
  download folder.
- **`--private` with `--data-dir`** is a contradiction. ForskScope prints why and
  exits with status 2, before opening a window.
- **`--data-dir`'s folder** is created if it does not exist. A relative path is
  taken from the current directory.
- **The decision is made once.** It cannot change while running, so all four
  kinds of data always agree on where they are.

### 2. Portable mode

Everything the app writes goes inside the data location:

| What | Path inside the data location |
|---|---|
| Settings | `settings.json` |
| Session | `session.json` |
| Batch-copy manifests | `manifests/` |
| The web view's storage | `webview/`, given to `dioxus-desktop` as its data directory |

- **Nothing is written under the home folder by ForskScope.** The test for this
  (Acceptance 3) runs with the home folder **read-only**.
  - Some writes belong to the system's toolkit, not to ForskScope, for example
    GTK or fontconfig caches. The test lists any it observes, and says whether
    the app still works when they fail.
  - Those are documented, not hidden.
- **If the data location is not writable,** for example a read-only drive or
  share, ForskScope still starts, with saved settings if they can be read:
  - The status bar says *Portable (read-only): changes are not saved*.
  - ForskScope **never falls back silently** to the home folder.
- **The status bar always shows the mode** in portable: *Portable*, with the
  folder in its tooltip.
- **About and *Copy diagnostics*** show the mode and the data location.
- **No automatic import from an installed copy.** Moving existing settings is
  one documented step: copy `settings.json` into the folder. A surprise copy of
  someone's settings onto a USB drive is worse than one manual step.
- **Where it applies:** the downloaded program on Windows and Linux. An AUR or
  Store installation has a program folder that is not writable, so the marker
  folder cannot exist there. `--data-dir` and `--private` work on Windows and
  Linux, and refuse to start on macOS (§2a).
- **macOS:** see §2a. The marker folder is ignored there. macOS runs an unsigned
  app from a hidden, read-only copy (App Translocation), so *beside the
  program* is not a stable place.
- **Trust:** whoever can write the program's folder can choose its settings.
  Settings hold no commands or anything that runs today (verified 2026-10-15),
  so that grants nothing. **Any future setting that runs or names a program must
  be reviewed against portable mode before it is added.**

**The system web view's own storage, on Linux (F200).** `dioxus-desktop`
0.7.9's pinned `wry` sets only WebKitGTK's base data directory, so its cache and
HSTS file would stay in home. Before GTK initialises and before any thread
exists, ForskScope therefore sets `XDG_CACHE_HOME`, `XDG_DATA_HOME` and
`XDG_STATE_HOME` to folders inside the data location. That also captures the
toolkit's own writes, such as file-chooser metadata. Every child process
ForskScope starts gets the user's original values back. `XDG_CONFIG_HOME` is not
changed, so the user's GTK settings are still read.

**On Windows,** WebView2 keeps its cache inside the user data folder that
`with_data_directory` sets. This is measured, not assumed. If it is shown to
escape, Windows gets §2a's refusal until it is fixed.

### 2a. A mode that cannot keep its promise does not start

**The owner's principle, 2026-10-17:** a mode either keeps its promise fully or
is not offered. Users must never be left to rely on a guarantee that silently
does not hold.

**On macOS,** `dioxus-desktop` neither applies the data directory to WKWebView nor
exposes a non-persistent store. So the system web view would keep its cache in
`~/Library` whatever the mode, and neither mode's promise can be kept there.
Therefore, **on macOS:**

- **`--private` and `--data-dir` refuse to start.** ForskScope prints one plain
  message and exits with status 2, before any window opens. For example:
  - *"--private is not available on macOS: the system web view keeps its own
    data in your home folder, so ForskScope cannot promise to save nothing."*
  - The `--data-dir` message says that ForskScope cannot keep everything in the
    chosen folder.
- **`--help` does not list the two options on macOS,** rather than listing them
  with a caveat.
- **The installed mode is unchanged.**
- **Revisit** when the framework can relocate or disable WKWebView's storage.

**The same rule binds every platform.** No status bar, About text or document
carries a platform exception for these modes. Where a mode runs, its promise is
whole.

### 3. Private mode (`--private`)

- **Reads nothing:** no settings, no session. It starts from defaults with an
  empty Explorer at the home folder, or at the current folder if the home folder
  cannot be read.
- **Writes nothing that outlives the run.** Changes made in Settings apply for
  this run only.
- **The web view needs somewhere to write while running,** so it gets a new
  folder under the system's temporary directory, removed when ForskScope exits.
- **Compared files themselves** are still read and, when the user saves a merge,
  written. Private mode is about ForskScope's own records, not the user's
  files, and the help text says so.
- **The status bar always shows** *Private: nothing is saved*. A Settings change
  says the same next to it.
- **The name follows browsers' *private window*:** nothing is kept after it
  closes. Unlike a browser, it also does not read saved settings, and the help
  text says so: *start with default settings, and save nothing*.

### 4. Windows: the Visual C++ runtime built in

- **Link the Visual C++ runtime statically, and keep the Universal C runtime
  dynamic.** This is Microsoft's *hybrid CRT*:
  - `-C target-feature=+crt-static` for `x86_64-pc-windows-msvc`;
  - plus linker arguments that exclude the static UCRT (`libucrt.lib`) and use
    the dynamic one (`ucrt.lib`).
  - It goes in `.cargo/config.toml`, so every Windows build, the zip's and the
    Store's, gets it.
- **Why hybrid, not fully static:** the UCRT is part of Windows 10 and later, and
  Windows Update services it. Linking it statically would freeze its security
  fixes into each release. The Visual C++ runtime proper (`VCRUNTIME140*.dll`)
  is the part that may be missing, and it is small.
- **Risks, and how each is met:**
  - **C code compiled into the program must use the same runtime.** Crates that
    compile C through `cc` follow `crt-static` automatically. The build fails
    on a mismatch rather than misbehaving.
  - **Memory passed between different runtimes is dangerous.** ForskScope's one
    foreign component, WebView2, is reached through COM, which uses its own
    allocators.
  - **A slightly larger program,** about 100 to 200 KB. Measure and report.
- **A release gate,** like Linux's 16-library check (F179):
  - The Windows job lists `forskscope.exe`'s imported DLLs and fails if any is
    `VCRUNTIME*.dll`, `MSVCP*.dll`, or not on an explicit allow-list of Windows
    system DLLs.
  - A new import must be justified, as on Linux.
- **The Store package needs no change.** It declares no runtime dependency
  today, and after this it needs none.

### 5. Arguments, help and documentation

- `--help` gains `--data-dir <path>` and `--private`. They combine with the
  existing forms: `forskscope --private a.txt b.txt` opens a comparison
  privately.
- The flags are parsed before `parse_startup_args`'s file arguments, like
  `--version` and `--diagnostics`. An unknown `--` flag is an error, not a file
  name.
- **The user guide gains *Running portably*:**
  - the marker folder, `--data-dir`, `--private`;
  - what each writes, and what it does not;
  - how to move existing settings;
  - one line saying the modes are for Windows and Linux, with the reason macOS
    is excluded for now.

## Non-goals

- Bundling GTK or WebKitGTK on Linux (an AppImage). The program still needs the
  system's web view, and the website says so.
- Bundling the WebView2 runtime on Windows. Windows 11 includes it, and
  ForskScope already checks for it at startup.
- Syncing or importing settings between installed and portable copies.
- A Settings control for the mode. The mode is chosen at startup, by design.

## Acceptance criteria

1. **The resolution order of §1:**
   - each row selects its mode;
   - `--private` with `--data-dir` exits 2 with a message;
   - a symbolic link to the program uses the real program's folder.
   Unit tests on the pure resolver, each falsified.
2. **Portable mode:** settings, session, manifests and web-view storage all
   appear inside the data location, and nowhere else.
3. **Read-only home, on Linux** (`bwrap --ro-bind "$HOME" "$HOME"`):
   - portable mode starts, compares, saves its settings in the portable folder,
     and restores them on the next start;
   - a file-system watch on `$HOME` lists every write attempt;
   - any attempt that is not ForskScope's own is named, with what fails, if
     anything.
4. **Read-only data location:** the app starts, says so in the status bar,
   writes nothing anywhere, and never writes to home.
5. **Private mode:**
   - starts with defaults despite an existing settings file;
   - after a run with a settings change, two comparisons and a quit, no
     ForskScope file is newer than the start, and the temporary web-view folder
     is gone.
6. **Windows:**
   - the release gate lists `forskscope.exe`'s imports, with no
     `VCRUNTIME*.dll`, and fails when the static linking is removed;
   - the size change is reported;
   - the app runs on the CI Windows runner.
   
   A clean-Windows run is not possible in CI. The import table is the proof, as
   the 16-library check is on Linux.
7. **The status bar and About** show the mode in Portable, Portable (read-only)
   and Private.
8. **`--help`, `cli.md` and *Running portably*** describe exactly the behaviour
   above.
9. **On macOS,** `--private` and `--data-dir` each exit with status 2 and their
   message, before any window, in a unit test of the resolver with the platform
   as a parameter. `--help` there omits them.

## Open questions

None.

## Amendment, 2026-12-16: remove the temporary folder from outside the app (F266, F269)

**Status: accepted by the owner, 2026-12-19.** For `0.206.0`. Implemented by handoff 152. It
changes how §3's promise is kept, not the promise: "removed when ForskScope exits".

**The gap.** Today the app registers the removal with the C runtime's `atexit`. On Windows that
never runs:
- `tao`, the window library under Dioxus, ends the program with `std::process::exit`
  (`tao` 0.34.8, `platform_impl/windows/event_loop.rs`, `run`);
- on Windows, Rust's `process::exit` calls `ExitProcess` (`std/src/sys/exit.rs`), which skips
  `atexit` handlers.

On CI, a build of `749aaefa` showed this: the web view's temporary folder survived a clean quit,
and no "could not remove" line appeared on stderr, because the removal never ran (F266, handoff
146 round 27, `49696287160`). The same path removes `--private`'s folder. So on Windows,
`--private` almost certainly leaves its folder, with the web view's data, in the temporary
directory, and has done since `0.193.0` (F269, being confirmed).

**Why the app can't remove it itself.** Calling the removal before the exit wouldn't help. The
web view's processes keep their files open until the app's own process has ended. So the folder
can only be removed from outside, after the app's process is gone.

**The design.**
1. **On Windows, when ForskScope creates a temporary folder,** it starts one copy of itself as a
   watcher. That happens with `--private`, and with Portable and a non-writable folder. The watcher has no window, reads no settings, and opens no network connection.
2. **The watcher takes only the app's process ID.** It works out the folder paths itself:
   `<temp>/forskscope-private-<pid>` and `<temp>/forskscope-webview-<pid>`. It never accepts a
   path, so it can't be pointed at any other folder.
3. **It holds the app's process from the start,** through a process handle, so a reused process
   ID can't fool it. It also checks that the process ID is its parent's.
4. **When the app's process ends,** for any reason, it removes the folders. It retries for up to
   30 seconds, because the web view's own processes end shortly after the app. Then it exits. If
   the folder still exists after the last try, it writes one stderr line, as today:
   `forskscope: could not remove the temporary folder <path>: <error>`.
5. **Linux keeps the removal at exit.** It works there (F265, proven on CI): Linux lets a folder
   be deleted while files in it are still open, and `process::exit` runs `atexit` handlers. A
   watcher would also fail on Linux in exactly the setups that matter: inside a sandbox with its
   own process space (Flatpak, and P14's `bwrap --unshare-pid`), every process left when the app
   exits is killed, the watcher included. *Corrected by the architect 2026-12-19, before any code,
   from "the watcher replaces the `atexit` removal on both platforms": the same promise, the
   mechanism that works on each platform.*
6. **macOS** is unchanged: both modes refuse to start there.

**The watcher is not a subcommand** (RFC-096 §1). It is one internal option, checked before
anything else and not listed in `--help`. It's in the maintainers' docs. It writes nothing but
the removal.

**What users see:**
- **On Windows, Task Manager shows a second, small `forskscope` process** while a temporary
  folder is in use.
- The guide's private-mode paragraph gets one sentence: "On Windows, while it runs, a second,
  small ForskScope process waits to remove that folder after it quits."

**No promise is added.** If the whole process tree is killed, the watcher goes too, and the
guide doesn't claim otherwise.

**Alternatives rejected:**
- the `atexit` removal: it doesn't run on Windows;
- removing the folder just before exit: the web view still holds its files;
- clearing old folders at the next launch: the data would stay until then, maybe forever, which
  breaks "nothing is kept after it closes".

**Acceptance:**
- **Unit tests:** the path derivation from a process ID; refusing any argument but one
  process ID; the remove-with-retries loop, with the wait kept separate.
- **P14 on a build of the fix:**
  - Windows: the `--private` and non-writable states show the folder used during the run and
    gone after a clean quit;
  - Linux: state 6 still OK;
  - `--break` fails the same checks.

## Amendment, 2026-12-20: Windows' account-token cache is outside the promise, and disclosed (F270)

**Status: accepted by the owner, 2026-12-20.** For `0.206.0`. Implemented by handoff 153.

**The gap.** On Windows, Microsoft's web view component, WebView2 (runtime 158), writes a few
small files to Windows' own account-token cache, `%LOCALAPPDATA%\Microsoft\TokenBroker\Cache\*.tbres`,
in the user's home folder. The writer is the web view's browser process, a child of ForskScope.
It happens with a `forskscope-data` folder, `--data-dir` and `--private` alike. It happens about
once per test run, as one web-view session shuts down, whether the window is closed or the app is
killed.

**What was tried.** Handoff 153, eleven rounds of Windows P14 measurement:
- disabling 4 undocumented features, then 29: neither stopped it, and the 29 moved the web view
  outside ForskScope's process tree;
- WebView2's InPrivate mode, through a patched `dioxus-desktop`: it didn't stop it;
- killing the app is not the cause: a clean close also wrote, and a deliberate kill didn't.

No supported WebView2 option exists (WebView2Feedback #5760, open). The trigger is inside
Microsoft's runtime.

**The decision.** The owner chose to tell users rather than refuse these modes on Windows, which
would have followed the macOS precedent (§ Non-goals and `installation.md`). The promise, on
Windows, is that everything **of ForskScope's own** stays in the chosen folder: settings,
session, and the web view's data. Windows' account-token cache is Windows' file, which
ForskScope neither reads nor can prevent. `installation.md` and the CLI guide say so.

**How it stays honest.** Windows P14 keeps counting these writes. Only `.tbres` files under that
folder, written by `msedgewebview2.exe` in ForskScope's tree, are excused. Any other write to the
home folder still fails, and so does one of these by `forskscope.exe` itself. If a future
runtime stops writing them, the count shows it, and this amendment and the guides' sentence come
out.
