# Handoff 152: F266 and F269, on Windows a watcher removes the temporary folder

**RFC:** RFC-091, amended 2026-12-19 (accepted by the owner), the amendment at the end. RFC-096
carries a one-line note.
**From:** the architect, 2026-12-19. **For:** `0.206.0`.
**Reply:** `.git-exclude/review-request/240-f266-f269-watcher.md`.

Read the amendment first. In short:
- on Windows the `atexit` removal never runs, because `tao` ends the program with
  `std::process::exit`, which on Windows is `ExitProcess`;
- the web view holds its files until the app's process has ended.

So on Windows a watcher process removes the folders once the app is gone. Linux keeps today's
removal at exit, which works there.

## Part A: the product

1. **Dispatch first.** At the very top of `main`, before argument parsing, logging, the
   environment work or anything else: if the arguments are exactly
   `--internal-remove-temp-folders <pid>`, run the watcher and exit. It is Windows only. On
   other platforms the option is an unknown argument, as today.
   - A pure `parse_watcher_args(args) -> Option<u32>`: accept only that option followed by one
     plain decimal process ID, with no sign, no leading zero, not `0`, and nothing after it.
     Anything else isn't the watcher.
2. **A pure `temp_folders_for(pid, temp_dir) -> [PathBuf; 2]`:** `forskscope-private-<pid>` and
   `forskscope-webview-<pid>`. `private_data_root()` and `webview_temp_root()` use it too, so the
   names come from one place. The watcher never accepts a path.
3. **Starting the watcher (Windows).** The first time either folder is created, start one watcher
   for the process (a `OnceLock`), replacing the `atexit` registration on Windows.
   - `std::env::current_exe()` with `--internal-remove-temp-folders <own pid>`;
   - stdin and stdout null, stderr inherited (its one possible line reaches the same terminal);
   - the working directory is the temp folder's parent, never inside either folder;
   - `CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB`, retried once without the breakaway flag if
     it's refused.
   - If the watcher can't start, print once: `forskscope: could not start the temporary folder
     removal; <path> may be left behind`. The app still starts.
4. **The watcher (Windows):**
   - Open the parent with `OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION)` at once.
   - Check that its own parent process ID is that `<pid>`, and that the process's creation time is
     earlier than the watcher's own. If either check fails, print one line and exit without
     removing anything.
   - `WaitForSingleObject(INFINITE)`.
   - Then remove both folders, whichever exist, with `remove_dir_retrying`: every 250 ms, for up to
     30 s.
   - On final failure, print the existing line: `forskscope: could not remove the temporary folder
     <path>: <error>`.
   - Exit. It reads no settings, creates no window, initializes no web view, opens no socket and
     writes nothing else.
5. **Linux keeps the `atexit` removal unchanged.** macOS refuses both modes, as today.
6. **Docs:**
   - **`installation.md`,** in the private-mode paragraph, add the amendment's sentence: "On
     Windows, while it runs, a second, small ForskScope process waits to remove that folder after
     it quits."
   - **The maintainers' docs** say where startup and platforms are described: the internal option,
     what it accepts, and that it isn't a subcommand.
   - **`cli.md`** doesn't list it.
7. **Tests** (they run on Linux, so keep the logic pure):
   - `parse_watcher_args`: accepted and refused forms, including a path, two process IDs, `+5`,
     `05`, `0`, and an extra argument;
   - `temp_folders_for`;
   - the remove-with-retries loop with the wait kept separate: removing a nested folder works, an
     absent folder counts as success, and it stops at the time limit.
   - The Windows-only wait and spawn code stays thin, and Windows GNU clippy covers it.

## Part B: the harness (Windows P14)

The removal now happens after the app's process ends, within 30 s. So in the `--private` and
non-writable states:
- **After a clean quit,** poll for the folder to disappear: up to 35 s, every 500 ms. Print how
  long it took.
- **Then check the watcher has exited.** No `forskscope.exe` process whose parent was the app is
  still running.
- If the folder is still there at 35 s, print what's left, the app's stderr and the watcher's
  state.
- `--break` is unchanged: the folder never exists, so the during-run check fails.

## Acceptance

On `build_ref=<the pushed commit>`:
- **Windows P14, normal:** `--private` and the non-writable state OK, each printing "existed while
  running", the time to removal and the watcher's exit. `--break` fails both.
- **Linux P14:** state 6 OK in one normal run; `--break` fails.
- **The MSIX build** (`release.yml`): find out whether a packaged desktop app's child processes
  are ended when the app exits (a job object). Quote the source. If so, say whether
  `CREATE_BREAKAWAY_FROM_JOB` is allowed there. If you can't settle it from documentation, say
  so; don't guess.

**Gates:**
- `cargo test`;
- `cargo clippy --all-targets -D warnings`, native and `--target x86_64-pc-windows-gnu`;
- `cargo fmt --all --check`;
- the `cargo xtask` gates;
- py_compile on the harness.

Don't flip the ROADMAP status.

## Round 2 (2026-12-19, after reply 240 and review 337)

**Pushed:** `497be75c` → `feacf005` (Part A) and `836bcb10` → `72ed694a` (Part B), cherry-picked
alone onto `origin/main`. On the cherry-pick:
- `cargo test`: 529 passed;
- clippy, native and `x86_64-pc-windows-gnu`: clean, apart from the `app-json-settings` warning,
  which F267 (held) removes;
- fmt, py_compile and YAML: clean.

The design is followed: one dispatch first, a pure parser, paths derived from the process ID,
the parent and creation-time checks, the breakaway retry, and Linux unchanged.

**One false claim, one fix.** The reply says the watcher's working directory is the folder's
parent. The code sets none, so the watcher inherits the app's: the user's folder, or the program's
folder on a USB stick, kept busy for up to 30 s after quit. Add `.current_dir(std::env::temp_dir())`
to the spawn. Commit it alone, and don't describe code you haven't written.

**The MSIX question is honestly unsettled. Thank you for saying so.** It goes into F269's record
as open: the packaged build's watcher survival must be measured, not assumed, when B4 runs the
MSIX build.

**Acceptance:** handoff 146, B3 round 29, on
`build_ref=feacf0058c52045cc95e271426e741fc06c673c5` now. After the working-directory commit is
pushed: one more Windows normal run on that commit.

**Reply:** `240a-f266-f269-round-2.md`.
