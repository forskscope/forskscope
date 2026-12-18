//! RFC-091's amendment (2026-12-19, handoff 152): on Windows, `tao` ends
//! the program with `std::process::exit`, which maps to `ExitProcess`
//! there - that skips every `atexit` handler, so the private/webview
//! temporary folders this process creates were never removed (F266,
//! F269). The web view also holds its own files open until the app's
//! process has actually ended, so removal has to wait for that, not just
//! run at a slightly different point in this process's own lifetime.
//!
//! So on Windows a second, small process - this binary, re-launched with
//! `--internal-remove-temp-folders <pid>` - waits for the app process to
//! end, then removes both temporary folders. Linux keeps today's
//! `atexit` removal (`startup_resolve::register_temp_folder_for_removal`),
//! which works there: `tao`'s own exit path there reaches `exit()`, which
//! does run `atexit` handlers. macOS refuses both modes before any of
//! this is ever reached.
//!
//! [`parse_watcher_args`] and [`temp_folders_for`] are pure and compiled
//! on every platform (handoff 152 part A item 7: "they run on Linux, so
//! keep the logic pure") - only starting and running the watcher itself
//! are Windows-only.

use std::path::{Path, PathBuf};

/// Handoff 152 part A.1: the only shape that is the watcher - exactly
/// two arguments, the flag then one plain decimal process ID with no
/// sign, no leading zero, not `0`, and nothing after it. Anything else
/// isn't the watcher, the same way an unrecognized `--` flag isn't
/// today - `main()` falls through to its ordinary startup path.
pub(crate) fn parse_watcher_args(args: &[String]) -> Option<u32> {
    let [flag, pid] = args else {
        return None;
    };
    if flag != "--internal-remove-temp-folders" {
        return None;
    }
    parse_plain_decimal_pid(pid)
}

fn parse_plain_decimal_pid(text: &str) -> Option<u32> {
    if text.is_empty() || text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok()
}

/// Handoff 152 part A.2: the two temporary folders a process `pid`
/// created (or may have created) - named from this one place so
/// `startup_resolve::private_data_root`/`webview_temp_root` and the
/// watcher always agree. The watcher never accepts a path, only ever a
/// `pid`, from which these two names are rebuilt.
pub(crate) fn temp_folders_for(pid: u32, temp_dir: &Path) -> [PathBuf; 2] {
    [
        temp_dir.join(format!("forskscope-private-{pid}")),
        temp_dir.join(format!("forskscope-webview-{pid}")),
    ]
}

/// Handoff 152 part A.3: starts the watcher at most once per process (a
/// `OnceLock`), the first time either temporary folder is created.
/// Windows only - `startup_resolve::register_temp_folder_for_removal`'s
/// own branch is the only caller, and only takes this path on Windows.
#[cfg(target_os = "windows")]
static WATCHER_STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
pub(crate) fn ensure_started(first_folder: &Path) {
    WATCHER_STARTED.get_or_init(|| start_watcher(first_folder));
}

#[cfg(target_os = "windows")]
fn start_watcher(first_folder: &Path) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW};

    let Ok(exe) = std::env::current_exe() else {
        warn_could_not_start(first_folder);
        return;
    };
    let pid = std::process::id().to_string();
    let spawn = |flags: u32| {
        Command::new(&exe)
            .arg("--internal-remove-temp-folders")
            .arg(&pid)
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .creation_flags(flags)
            .spawn()
    };
    // Part A.3: retried once without the breakaway flag if it's refused -
    // `CREATE_BREAKAWAY_FROM_JOB` fails `CreateProcess` outright when the
    // parent job (if any) doesn't allow it, rather than silently being
    // ignored, so a plain spawn error is the right signal to retry on.
    let started = spawn(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB)
        .or_else(|_| spawn(CREATE_NO_WINDOW))
        .is_ok();
    if !started {
        warn_could_not_start(first_folder);
    }
}

#[cfg(target_os = "windows")]
fn warn_could_not_start(folder: &Path) {
    eprintln!(
        "forskscope: could not start the temporary folder removal; {} may be left behind",
        folder.display()
    );
}

/// Handoff 152 part A.4: the watcher itself, `main()`'s only call to this
/// after [`parse_watcher_args`] recognizes its own invocation. Reads no
/// settings, creates no window, initializes no web view, opens no
/// socket, and writes nothing else - exactly `OpenProcess`,
/// `WaitForSingleObject`, then the two removals.
#[cfg(target_os = "windows")]
pub(crate) fn run_watcher(claimed_parent_pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    let Some(real_parent_pid) = real_parent_process_id() else {
        eprintln!(
            "forskscope: the watcher could not find its own real parent process; exiting \
             without removing anything"
        );
        return;
    };
    if real_parent_pid != claimed_parent_pid {
        eprintln!(
            "forskscope: the watcher's real parent ({real_parent_pid}) does not match the pid \
             it was given ({claimed_parent_pid}); exiting without removing anything"
        );
        return;
    }

    // SAFETY: a plain Win32 handle open; the result is checked for null
    // before any other call uses it.
    let handle = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            claimed_parent_pid,
        )
    };
    if handle.is_null() {
        eprintln!(
            "forskscope: the watcher could not open process {claimed_parent_pid}; exiting \
             without removing anything"
        );
        return;
    }

    // SAFETY: `GetCurrentProcess` returns a pseudo-handle that needs no
    // closing; `handle` was just checked non-null above.
    let (parent_created, own_created) = unsafe {
        (
            creation_time_filetime(handle),
            creation_time_filetime(GetCurrentProcess()),
        )
    };
    let earlier = matches!((parent_created, own_created), (Some(p), Some(o)) if p < o);
    if !earlier {
        eprintln!(
            "forskscope: the watcher's target process {claimed_parent_pid} was not created \
             before the watcher itself; exiting without removing anything"
        );
        // SAFETY: handle was opened above and is still valid.
        unsafe { CloseHandle(handle) };
        return;
    }

    // SAFETY: handle is a valid, open process handle with SYNCHRONIZE
    // rights, requested above.
    unsafe { WaitForSingleObject(handle, INFINITE) };
    // SAFETY: handle is still the same valid handle opened above.
    unsafe { CloseHandle(handle) };

    let temp_dir = std::env::temp_dir();
    for dir in temp_folders_for(claimed_parent_pid, &temp_dir) {
        if let Err(err) = crate::startup_resolve::remove_dir_retrying(
            &dir,
            121,
            std::time::Duration::from_millis(250),
        ) {
            eprintln!(
                "forskscope: could not remove the temporary folder {}: {err}",
                dir.display()
            );
        }
    }
}

/// Handoff 152 part A.4: "check that its own parent process ID is that
/// `<pid>`" - the watcher's real parent, read from a process snapshot
/// (`CreateToolhelp32Snapshot`/`Process32First`/`Process32Next`) rather
/// than trusted from the argument alone, so a stray or malicious
/// `--internal-remove-temp-folders <pid>` invocation naming an unrelated
/// process is refused rather than acted on.
#[cfg(target_os = "windows")]
fn real_parent_process_id() -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32, Process32First, Process32Next, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;

    // SAFETY: a plain Win32 call with no preconditions.
    let own_pid = unsafe { GetCurrentProcessId() };
    // SAFETY: `TH32CS_SNAPPROCESS` with a process ID of 0 snapshots every
    // process; the returned handle is checked against the documented
    // sentinel before use.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut entry = PROCESSENTRY32 {
        dwSize: size_of::<PROCESSENTRY32>() as u32,
        ..Default::default()
    };
    // SAFETY: `entry.dwSize` is set as `Process32First`/`Process32Next`
    // require, and `snapshot` was just checked valid above.
    let mut has_entry = unsafe { Process32First(snapshot, &mut entry) } != 0;
    let mut parent = None;
    while has_entry {
        if entry.th32ProcessID == own_pid {
            parent = Some(entry.th32ParentProcessID);
            break;
        }
        // SAFETY: same preconditions as `Process32First` above.
        has_entry = unsafe { Process32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: `snapshot` is the same valid handle obtained above.
    unsafe { CloseHandle(snapshot) };
    parent
}

/// Handoff 152 part A.4: "that the process's creation time is earlier
/// than the watcher's own" - guards against a `pid` the OS has already
/// reused for an unrelated, later process by the time the watcher opens
/// it, which [`real_parent_process_id`]'s own check cannot catch on its
/// own (a reused pid can still be the real parent's, from the OS's point
/// of view, once that slot is reassigned).
#[cfg(target_os = "windows")]
unsafe fn creation_time_filetime(handle: windows_sys::Win32::Foundation::HANDLE) -> Option<u64> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetProcessTimes;

    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: `handle` is a valid, open process handle (or the current
    // process's pseudo-handle, which needs no separate validity check);
    // the four FILETIME outputs are zero-initialized and sized exactly
    // as this call requires - the caller's own safety contract.
    let ok = unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    Some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_watcher_args_accepts_a_plain_decimal_pid() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "123".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), Some(123));
    }

    #[test]
    fn parse_watcher_args_accepts_pid_one() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "1".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), Some(1));
    }

    #[test]
    fn parse_watcher_args_refuses_a_different_flag() {
        let args = vec!["--data-dir".to_string(), "123".to_string()];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_zero() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "0".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_a_leading_zero() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "05".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_a_sign() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "+5".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_a_path() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "C:\\temp".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_two_process_ids() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "123".to_string(),
            "456".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_an_extra_argument() {
        let args = vec![
            "--internal-remove-temp-folders".to_string(),
            "123".to_string(),
            "--extra".to_string(),
        ];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_the_flag_alone() {
        let args = vec!["--internal-remove-temp-folders".to_string()];
        assert_eq!(parse_watcher_args(&args), None);
    }

    #[test]
    fn parse_watcher_args_refuses_no_arguments_at_all() {
        assert_eq!(parse_watcher_args(&[]), None);
    }

    #[test]
    fn temp_folders_for_names_the_private_root_then_the_webview_root() {
        let temp = Path::new("/tmp");
        assert_eq!(
            temp_folders_for(42, temp),
            [
                PathBuf::from("/tmp/forskscope-private-42"),
                PathBuf::from("/tmp/forskscope-webview-42"),
            ]
        );
    }
}
