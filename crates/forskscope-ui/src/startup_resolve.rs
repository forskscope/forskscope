//! RFC-091 §1: the impure facts `resolve_data_location` needs, and the
//! web-view `Config` wiring that follows from its answer. Bin-only, the
//! same way `webview2` is (`main.rs` is the only caller of any of this —
//! `startup_mode`, used by the lib target too, holds the result and the
//! shared queries `config_dir`/`manifest_dir`/`is_private`).

use std::path::{Path, PathBuf};

use dioxus_desktop::Config;
use forskscope_ui_logic::Platform;

use crate::startup_mode::DataLocation;

/// The platform fact `resolve_data_location` needs for RFC-091 §2a, read
/// once here (the one impure/environment-reading side) rather than inside
/// the pure resolver itself, so criterion 9's resolver test can exercise
/// macOS from any machine by passing `Platform::MacOs` directly.
pub(crate) fn current_platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::MacOs
    } else {
        Platform::Other
    }
}

/// RFC-091 §2: "detected at startup by an actual write probe, not by
/// permission bits" — permission bits can lie (root, ACLs, a read-only
/// mount reported as writable, an overlay filesystem), so this writes a
/// real file into `dir` and removes it again, the same thing any later
/// settings/session/manifest write into this folder will actually attempt.
pub(crate) fn probe_writable(dir: &Path) -> bool {
    let probe = dir.join(".forskscope-write-probe");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        true
    } else {
        false
    }
}

/// RFC-091 §1: "`--data-dir`'s folder is created if it does not exist" —
/// the marker-folder case already exists by definition (that is how it was
/// found), so `create_dir_all` is a no-op on it. Then [`probe_writable`],
/// the same write attempt any later settings/session/manifest save into
/// this folder will make. A folder that cannot even be created counts as
/// not writable, the same outcome as one that exists but fails the probe —
/// neither is a reason to exit (RFC-091 §2's "Read-only data location"):
/// ForskScope still starts, reads what it can, and saves nothing.
/// Split out of `main()` (F247/handoff 131) so a test can drive it
/// directly — `main()` itself is bin-only and outside `cargo test --lib`'s
/// reach, but so is this whole module, so the point is narrower: giving
/// this exact two-step logic a name a test can call without needing a
/// `--data-dir` process launch.
pub(crate) fn ensure_portable_dir_and_probe_writable(dir: &Path) -> bool {
    std::fs::create_dir_all(dir).is_ok() && probe_writable(dir)
}

/// The program's real folder — `std::env::current_exe()`, symbolic links
/// resolved. `None` if either call fails, which `resolve_data_location`
/// treats as "no marker folder to find" (RFC-091 §1 row 3 falls through to
/// row 4, Installed) rather than an error — a program that cannot even
/// locate itself has no portable folder to offer.
pub(crate) fn program_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let real = resolve_real_exe(&exe)?;
    real.parent().map(Path::to_path_buf)
}

/// `std::fs::canonicalize`, split out of [`program_dir`] so a test can
/// exercise the symlink-resolution claim directly (RFC-091 §1: "a link in
/// `~/bin` to a program elsewhere uses the real program's folder") without
/// needing to relaunch the test binary through a symlink.
fn resolve_real_exe(exe_path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(exe_path).ok()
}

/// Whether `forskscope-data` exists directly inside `dir` — RFC-091 §1's
/// marker folder. A plain existence check, not a "looks writable" guess:
/// portable mode is never inferred from a folder merely being writable
/// (§2: "never guessed").
pub(crate) fn marker_exists(dir: &Path) -> bool {
    dir.join("forskscope-data").is_dir()
}

/// Retries removing `dir` up to `attempts` times (at least once), `delay`
/// apart — RFC-091 handoff 150 §2/F265: a writer can still be mid-write
/// when the `atexit` handler runs (the private root's own
/// `.cache/mesa_shader_cache` lost exactly this race — P14 run
/// `49514199349` — while `remove_dir_all`'s single try, its error
/// silently dropped with `let _ =`, reported nothing). Treats `dir` not
/// existing — before the first try, or after one that returns `Ok`
/// without actually leaving it gone — as success; otherwise sleeps
/// `delay` and tries again. Returns the last error once every attempt
/// has left `dir` still there.
///
/// A small function taking only the path, the count and the delay, with
/// no knowledge of *why* it is being called, so it can be tested
/// directly against a real folder — including the one case production
/// code can't easily exercise, a removal that never succeeds.
pub(crate) fn remove_dir_retrying(
    dir: &Path,
    attempts: u32,
    delay: std::time::Duration,
) -> std::io::Result<()> {
    let mut last_err = None;
    for attempt in 0..attempts.max(1) {
        if attempt > 0 {
            std::thread::sleep(delay);
        }
        match std::fs::remove_dir_all(dir) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => last_err = Some(err),
        }
        if !dir.exists() {
            return Ok(());
        }
    }
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::other("the temporary folder still exists after every removal attempt")
    }))
}

/// Every temporary folder this process must remove before it exits —
/// RFC-091's `--private` root and F266's Windows-only WebView2 folder
/// (handoff 150 §3) both register here. On Linux and macOS, through
/// [`register_temp_folder_for_removal`]'s `atexit` dispatcher, which
/// walks every registered folder rather than one `libc::atexit` call per
/// folder — `atexit` gives no ordering guarantee across repeated
/// registrations, so one registration that owns the whole list is the
/// simpler contract. **On Windows, this list is never read at all**
/// (RFC-091's amendment, handoff 152): `tao` ends the program with
/// `std::process::exit`, which is `ExitProcess` there, and that skips
/// every `atexit` handler — [`register_temp_folder_for_removal`] starts
/// [`temp_watcher`]'s own watcher process instead, which rebuilds both
/// folders' names from the pid alone ([`temp_watcher::temp_folders_for`])
/// rather than reading anything registered here.
#[cfg(not(target_os = "windows"))]
static TEMP_FOLDERS_TO_REMOVE: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
#[cfg(not(target_os = "windows"))]
static TEMP_FOLDER_REMOVAL_REGISTERED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
fn register_temp_folder_for_removal(dir: PathBuf) {
    crate::temp_watcher::ensure_started(&dir);
}

#[cfg(not(target_os = "windows"))]
fn register_temp_folder_for_removal(dir: PathBuf) {
    if let Ok(mut folders) = TEMP_FOLDERS_TO_REMOVE.lock() {
        folders.push(dir);
    }
    TEMP_FOLDER_REMOVAL_REGISTERED.get_or_init(|| {
        // SAFETY: `remove_registered_temp_folders` takes no arguments and
        // returns nothing, matching `atexit`'s required signature
        // exactly; it only reads `TEMP_FOLDERS_TO_REMOVE`, a `Mutex` safe
        // to touch from the single thread `atexit` handlers run on.
        unsafe { libc::atexit(remove_registered_temp_folders) };
    });
}

/// **Why `atexit`, not a `Drop` guard on a `main()` local.**
/// `dioxus_desktop::launch::launch` returns `!`: on every platform this
/// project targets, it hands the event loop to the OS toolkit and the
/// process exits from inside that call, never returning control to `main`.
/// A cleanup guard held in a local there would never run its `Drop`.
/// `libc::atexit` is registered instead — every supported platform's C
/// runtime still invokes `atexit` handlers on the same `exit()` the event
/// loop ultimately calls to end the process.
///
/// RFC-091 handoff 150 §2: retries via [`remove_dir_retrying`] rather
/// than one try with the error ignored, and — the promise can't be kept
/// at that point, since the window is already gone, so there is no
/// dialog to show it in — prints one line on stderr for whichever
/// folder is still there after every attempt, instead of staying silent
/// about a broken promise.
#[cfg(not(target_os = "windows"))]
extern "C" fn remove_registered_temp_folders() {
    let folders = match TEMP_FOLDERS_TO_REMOVE.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => return,
    };
    for dir in &folders {
        if let Err(err) = remove_dir_retrying(dir, 5, std::time::Duration::from_millis(100)) {
            eprintln!(
                "forskscope: could not remove the temporary folder {}: {err}",
                dir.display()
            );
        }
    }
}

/// Private mode's one temporary data root —
/// `<tmp>/forskscope-private-<pid>` — created lazily on first use and
/// shared by [`redirect_xdg_dirs`] (Linux) and [`configure_webview_data_dir`]
/// so both agree on the same folder instead of each creating, and leaving
/// behind, their own. `None` if the folder could not even be created (e.g.
/// the system temp directory itself is unwritable) — every caller treats
/// that as "fall back to today's default" rather than failing to start.
static PRIVATE_DATA_ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

fn private_data_root() -> Option<PathBuf> {
    PRIVATE_DATA_ROOT
        .get_or_init(|| {
            let [dir, _] =
                crate::temp_watcher::temp_folders_for(std::process::id(), &std::env::temp_dir());
            if std::fs::create_dir_all(&dir).is_ok() {
                register_temp_folder_for_removal(dir.clone());
                Some(dir)
            } else {
                warn_could_not_create_temp_folder();
                None
            }
        })
        .clone()
}

/// Handoff 150 round 2 §1: [`private_data_root`]/[`webview_temp_root`]
/// failing to create their folder must not leave the web view falling
/// back to its own default location — inside the user's home folder,
/// the very thing F266 fixes — without a trace. Still prefers starting
/// over refusing: failing to launch over a temporary folder would be
/// worse. `OnceLock::get_or_init`'s own closure runs at most once per
/// process for each of the two callers, so this already prints at most
/// once per folder, with no separate "already warned" flag needed.
fn warn_could_not_create_temp_folder() {
    eprintln!(
        "forskscope: could not create a temporary folder; the web view will use its default location"
    );
}

/// F266's own temporary folder (handoff 150 §3): when a Portable data
/// folder isn't writable, WebView2 on Windows can't be pointed at
/// `<data>/webview` either — it gets this instead,
/// `<tmp>/forskscope-webview-<pid>`, created lazily on first use and
/// removed at exit by the exact same [`register_temp_folder_for_removal`]
/// mechanism as the Private root: one temporary-folder cleanup, not a
/// second copy of it. Not `cfg`-gated: harmless to compile everywhere,
/// since [`resolve_webview_data_dir`] only ever chooses
/// [`WebviewDataDir::WindowsTemporary`] when [`WebviewPlatform::Windows`]
/// was actually passed in, which [`current_webview_platform`] only
/// returns on a real Windows build.
static WEBVIEW_TEMP_ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

fn webview_temp_root() -> Option<PathBuf> {
    WEBVIEW_TEMP_ROOT
        .get_or_init(|| {
            let [_, dir] =
                crate::temp_watcher::temp_folders_for(std::process::id(), &std::env::temp_dir());
            if std::fs::create_dir_all(&dir).is_ok() {
                register_temp_folder_for_removal(dir.clone());
                Some(dir)
            } else {
                warn_could_not_create_temp_folder();
                None
            }
        })
        .clone()
}

/// The `<data>` root RFC-091 §2's table and §3's temp folder both describe:
/// the chosen folder for Portable, the one shared private temp folder
/// (created on first call) for Private, `None` for Installed — today's
/// behaviour, nothing redirected.
pub(crate) fn data_root(location: &DataLocation) -> Option<PathBuf> {
    match location {
        DataLocation::Installed => None,
        DataLocation::Portable(dir) => Some(dir.clone()),
        DataLocation::Private => private_data_root(),
    }
}

/// Which web view [`resolve_webview_data_dir`] is deciding for — passed
/// in rather than read internally, the same reason [`Platform`] is:
/// [`current_webview_platform`] is the one impure read
/// (`cfg!(target_os = "windows")`), kept outside the pure decision so a
/// test can exercise the Windows branch from any machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WebviewPlatform {
    /// WebView2: cannot run at all without somewhere writable (F266).
    Windows,
    /// WebKitGTK/WKWebView: unaffected by F266 — Linux keeps its own
    /// promise there (P14 passes), and macOS never reaches this case at
    /// all (`resolve_data_location` refuses Private/Portable on
    /// macOS before `configure_webview_data_dir` is ever called).
    Other,
}

pub(crate) fn current_webview_platform() -> WebviewPlatform {
    if cfg!(target_os = "windows") {
        WebviewPlatform::Windows
    } else {
        WebviewPlatform::Other
    }
}

/// Handoff 151/F268: WebView2's own Chromium process made DNS/HTTPS
/// connections on its own while idle, unrelated to the app's own *Check
/// for updates* (P14, `49685809001`). The harness's own attempt to pass
/// switches through `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` never reached
/// the browser process - the app sets its own arguments, and they took
/// precedence (`49696310802`) - so the switches have to come from here
/// instead. wry 0.53.5's own `WebViewBuilderExtWindows::with_additional_browser_args`
/// doc comment: setting this replaces its default argument string rather
/// than adding to it, so today's two defaults (the ones wry passes on its
/// own, plus the autoplay switch Dioxus's own autoplay setting adds) are
/// repeated here, verbatim, before the four that keep the web view quiet
/// while idle.
///
/// Round 3 (handoff 151, F268's own last two queries, root-caused by
/// handoff 146 round 31's DNS capture via source-port attribution): the
/// three switches above stopped WebView2's own background traffic, but
/// the web view still resolved `dioxus.index.html` - the host of the page
/// address `dioxus-desktop` 0.7.9 hard-codes on Windows
/// (`src/protocol.rs:19`) - because Chromium resolves a URL's host before
/// wry's own request interception ever serves it. The web view has no
/// network role of its own: its page is served in-process, and its one
/// live channel is to `127.0.0.1`; *Check for updates* is made by
/// `forskscope.exe`, not the web view. So the sixth switch tells
/// Chromium's own resolver to answer every lookup itself, with
/// `127.0.0.1`/`localhost` carved out for the one channel that's real:
/// `--host-resolver-rules="MAP * ~NOTFOUND , EXCLUDE 127.0.0.1 , EXCLUDE localhost"`.
///
/// Handoff 153/F270: none of the above stops the browser process from
/// writing Windows' own account-token cache
/// (`%LOCALAPPDATA%\Microsoft\TokenBroker\Cache\*.tbres`, P14's
/// `50456091172`/`50456093966`/`50463007354`/`50463023417`, the writer
/// named as `msedgewebview2.exe`, a direct child of `forskscope.exe`
/// with no `--type=`). WebView2Feedback issue #5760 (open, no
/// Microsoft reply) describes the browser process loading Microsoft's
/// OneAuth/WAM sign-in component in the background, with SSO off,
/// reaching Microsoft endpoints through the operating system rather
/// than Chromium's own network stack - which is why
/// `--host-resolver-rules` above doesn't stop it. On WebView2 runtime
/// 157 that issue reports disabling all four of
/// `msOneAuthWAM,msLazyLoadOneAuthInWebView,msLoadOneAuthInBackground,msForceOneAuthWAM`
/// together stopped it (no subset did); on 158 (this project's own
/// runtime) the report is unclear.
///
/// Round 3 (handoff 153, F270, review 352): that four-name attempt was
/// measured and did not stop the writes (P14's own A/B pilot, arm B,
/// `50472510505`/`50472521200`/`50472533472`, all three writing in
/// `normal`). This is an **experiment under measurement**, not an
/// accepted fix: #5760's own remaining 22 names (covering AAD/MSA PRT
/// SSO, M365 web-to-browser sign-in, and enterprise provider token
/// prefetch - every OS-account-identity name that issue lists besides
/// the four already here) are added to the same switch. It will be
/// reverted if the next measurement round still shows writes. All of
/// these names are undocumented; Chromium ignores any
/// `--disable-features` name it doesn't recognize, so adding them
/// can't break anything. Chromium honors only one `--disable-features`
/// switch, so they're appended to the existing one rather than given
/// their own.
pub(crate) fn windows_browser_args() -> &'static str {
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msOneAuthWAM,msLazyLoadOneAuthInWebView,msLoadOneAuthInBackground,msForceOneAuthWAM,msImplicitSignin,msImplicitSignInNetworkRetry,msFetchOfficeEndpoints,msEnterpriseProviderTokenPrefetch,msEnableProfileAADAccountSSO,msEdgeOSAccountInfoSubstrate,msEdgeOSAccountInfoManagerCache,msPrimaryOSAccountInfoCache,msM365LinksImplicitSignin,msM365LinksWindowsAccountTelemetry,msM365LinkInsights,msM365BrowsingSignals,msEdgeM365PopupDecider,msSeamlessWebToBrowserSignIn,msEnableWebToBrowserSignIn,msEnableAADWebToBrowserSignIn,msEmxFetchPoliciesOnProfileSignin,msAllowMSAPrtSSOForNonMSAProfile,msAutoToggleMSAPrtSSOForNonMSAProfile,msAutoToggleAADPrtSSOForNonAADProfile,msShowUXForAADPrtSSOForNonAADProfile,msSendSSODiagnostics \
     --autoplay-policy=no-user-gesture-required \
     --disable-background-networking --disable-component-update --no-pings \
     --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE 127.0.0.1 , EXCLUDE localhost\""
}

/// [`resolve_webview_data_dir`]'s own answer — kept distinct from a bare
/// `Option<PathBuf>` because `None` would otherwise have to mean both
/// "unchanged" and "the temporary folder, not yet created," two outcomes
/// [`configure_webview_data_dir`] has to handle very differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WebviewDataDir {
    /// Installed, or a Private/Portable folder that could not even be
    /// created — today's behaviour, `dioxus_desktop` picks its own
    /// platform default.
    Unchanged,
    /// Private, or a writable Portable folder: `<data>/webview`.
    Fixed,
    /// Portable, not writable, Windows only (F266): WebView2's own
    /// temporary folder, [`webview_temp_root`], removed at exit by the
    /// same mechanism as the Private root.
    WindowsTemporary,
}

/// RFC-091 §3/F266 (handoff 150 §3): pure — never touches the
/// filesystem, so every combination is testable without one. The actual
/// folder (created, or found already unwritable) is
/// [`configure_webview_data_dir`]'s own job, the one caller.
pub(crate) fn resolve_webview_data_dir(
    location: &DataLocation,
    portable_writable: Option<bool>,
    platform: WebviewPlatform,
) -> WebviewDataDir {
    match location {
        DataLocation::Installed => WebviewDataDir::Unchanged,
        DataLocation::Private => WebviewDataDir::Fixed,
        DataLocation::Portable(_) => {
            if portable_writable == Some(false) && platform == WebviewPlatform::Windows {
                WebviewDataDir::WindowsTemporary
            } else {
                WebviewDataDir::Fixed
            }
        }
    }
}

/// Points the web-view's own `with_data_directory` storage at `<data>/webview`
/// for Portable/Private, or leaves `cfg` unchanged for `Installed`/a Private
/// folder that could not be created — today's behaviour, where
/// `dioxus_desktop` picks its own platform default. `portable_writable` is
/// [`crate::startup_mode::PORTABLE_WRITABLE`]'s own value, read by the
/// caller (`main()`) and passed in, the same way `location` already is.
///
/// F266 (handoff 150 §3): a Portable folder that failed its own write
/// probe can't be handed to WebView2 on Windows either — [`webview_temp_root`]
/// instead, so WebView2 always gets somewhere it can actually write.
pub(crate) fn configure_webview_data_dir(
    cfg: Config,
    location: &DataLocation,
    portable_writable: Option<bool>,
) -> Config {
    match resolve_webview_data_dir(location, portable_writable, current_webview_platform()) {
        WebviewDataDir::Unchanged => cfg,
        WebviewDataDir::Fixed => match data_root(location) {
            Some(dir) => cfg.with_data_directory(dir.join("webview")),
            None => cfg,
        },
        WebviewDataDir::WindowsTemporary => match webview_temp_root() {
            Some(dir) => cfg.with_data_directory(dir),
            None => cfg,
        },
    }
}

/// The three XDG Base Directory variables WebKitGTK, GLib and GTK take
/// their default cache/data/state locations from, each pointed at its own
/// subfolder of `data` — pure, so the mapping itself is testable without
/// touching the environment. `redirect_xdg_dirs` below is this function's
/// only caller, and it is Linux-only, so this is too — a non-Linux build
/// would otherwise flag it as dead code.
#[cfg(target_os = "linux")]
fn xdg_override_paths(data: &Path) -> [(&'static str, PathBuf); 3] {
    [
        ("XDG_CACHE_HOME", data.join("xdg").join("cache")),
        ("XDG_DATA_HOME", data.join("xdg").join("data")),
        ("XDG_STATE_HOME", data.join("xdg").join("state")),
    ]
}

/// Private mode's own two disk-shader-cache variables, Mesa's and
/// NVIDIA's (RFC-091 handoff 150 §1/F265): a shader cache written into a
/// folder this process is about to delete at quit is pure cost, and it
/// was the one writer observed racing the removal (P14 run
/// `49514199349`, `.cache/mesa_shader_cache/...`). Portable keeps its
/// own cache — that's the point of portability — so this is Private
/// only; Installed is untouched either way. Fixed values, no `data`
/// dependency, pure like [`xdg_override_paths`] for the same reason:
/// testable without touching the environment.
#[cfg(target_os = "linux")]
fn private_only_env_overrides() -> [(&'static str, &'static str); 2] {
    [
        ("MESA_SHADER_CACHE_DISABLE", "true"),
        ("__GL_SHADER_DISK_CACHE", "0"),
    ]
}

/// Handoff 150 round 2 §2: the full environment mapping for a
/// `DataLocation`, pure like [`xdg_override_paths`] and
/// [`private_only_env_overrides`] — [`redirect_xdg_dirs`] only applies
/// it, so every one of its three branches (0 variables for Installed, 3
/// for Portable, 5 for Private) is testable without touching the real
/// environment. `data` is only read for Portable/Private; Installed's
/// own branch ignores it, since [`redirect_xdg_dirs`]'s early return
/// never calls this with `data_root(location)` empty-handed in the
/// first place, but the condition — not just the override list's own
/// shape — is what this function itself tests.
#[cfg(target_os = "linux")]
fn env_overrides(location: &DataLocation, data: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    match location {
        DataLocation::Installed => Vec::new(),
        DataLocation::Portable(_) => xdg_override_paths(data)
            .into_iter()
            .map(|(name, path)| (name, path.into_os_string()))
            .collect(),
        DataLocation::Private => xdg_override_paths(data)
            .into_iter()
            .map(|(name, path)| (name, path.into_os_string()))
            .chain(
                private_only_env_overrides()
                    .into_iter()
                    .map(|(name, value)| (name, std::ffi::OsString::from(value))),
            )
            .collect(),
    }
}

/// RFC-091 §2 (review 167): `with_data_directory` alone leaves WebKitGTK's
/// cache and HSTS storage behind — confirmed live (request 156a/157): `wry`
/// 0.53.5's `WebContextImpl::new` only wires `with_data_directory` through
/// to WebKitGTK's own *data* directory, not its cache, and upstream's
/// partial fix (wry #1547) is pinned out of reach by `dioxus-desktop` 0.7.9.
/// WebKitGTK, GLib and GTK all take their **default** cache/data/state
/// locations from `XDG_CACHE_HOME`/`XDG_DATA_HOME`/`XDG_STATE_HOME` instead
/// — the supported, documented way to relocate them, and (per the same
/// measurement) it also catches the toolkit's own `gvfs-metadata`/`glycin`
/// writes that `with_data_directory` was never going to move.
///
/// **Must run before GTK initializes and before any other thread exists**
/// — GLib caches these values on first use, so this has to be called at the
/// very top of `main`, before anything else touches the data-location
/// result. `XDG_CONFIG_HOME` is deliberately left alone: reading the user's
/// GTK theme and font settings is wanted, and nothing is ever written
/// there. A no-op for `Installed` (`data_root` returns `None`) and for a
/// Private folder that could not be created.
///
/// Linux only. macOS's WKWebView does not read these variables at all (a
/// separate RFC-091 amendment to the owner covers that); Windows's
/// WebView2 already keeps its cache inside what `with_data_directory` sets
/// (review 167).
#[cfg(target_os = "linux")]
pub(crate) fn redirect_xdg_dirs(location: &DataLocation) {
    let Some(data) = data_root(location) else {
        return;
    };
    for (_, path) in xdg_override_paths(&data) {
        let _ = std::fs::create_dir_all(path);
    }
    let overrides = env_overrides(location, &data);
    let names: Vec<&'static str> = overrides.iter().map(|(name, _)| *name).collect();
    forskscope_desktop::env_passthrough::record_before_override(&names);
    // SAFETY: called at the very start of main(), before dioxus_desktop,
    // tao or GTK initialize anything and before any other thread exists in
    // this process — the precondition std::env::set_var's edition-2024
    // unsafety exists to flag. No other code in this process reads or
    // writes any of these variables before this point.
    unsafe {
        for (name, value) in &overrides {
            std::env::set_var(name, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_platform_is_macos_only_under_cfg_target_os_macos() {
        let platform = current_platform();
        if cfg!(target_os = "macos") {
            assert_eq!(platform, Platform::MacOs);
        } else {
            assert_eq!(platform, Platform::Other);
        }
    }

    #[test]
    fn probe_writable_is_true_for_a_real_writable_directory() {
        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-probe-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&base).unwrap();

        assert!(probe_writable(&base));
        // The probe file must not be left behind.
        assert_eq!(std::fs::read_dir(&base).unwrap().count(), 0);

        std::fs::remove_dir_all(&base).ok();
    }

    /// RFC-091 §1/`--data-dir`'s own folder-creation claim — the folder
    /// does not exist yet, same as a freshly typed `--data-dir` path.
    /// Falsify by dropping the `create_dir_all` call and this fails: the
    /// probe would then be attempted against a folder that was never
    /// created, which `std::fs::write` reports as not writable.
    #[test]
    fn ensure_portable_dir_and_probe_writable_creates_a_missing_folder_and_reports_it_writable() {
        let dir = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-datadir-{}-{}",
            std::process::id(),
            line!()
        ));
        assert!(!dir.exists(), "must start out missing, like --data-dir");

        assert!(ensure_portable_dir_and_probe_writable(&dir));
        assert!(dir.is_dir());

        std::fs::remove_dir_all(&dir).ok();
    }

    /// The marker-folder case: the folder already exists (that's how it
    /// was found), so `create_dir_all` must be a no-op, not an error.
    #[test]
    fn ensure_portable_dir_and_probe_writable_is_fine_with_an_already_existing_folder() {
        let dir = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-datadir-existing-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        assert!(ensure_portable_dir_and_probe_writable(&dir));

        std::fs::remove_dir_all(&dir).ok();
    }

    /// RFC-091 §2's "nothing falls back to the home folder" for a Portable
    /// location that cannot be written to — a parent that does not exist
    /// means `create_dir_all` fails, and this returns `false` rather than
    /// trying anywhere else.
    #[cfg(unix)]
    #[test]
    fn ensure_portable_dir_and_probe_writable_is_false_when_the_folder_cannot_be_created() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-datadir-ro-parent-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o500)).unwrap();
        let unwritable_child = base.join("data-dir-that-cannot-be-made");

        let writable = ensure_portable_dir_and_probe_writable(&unwritable_child);

        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(&base).ok();

        assert!(
            !writable,
            "a folder that cannot even be created must report as not writable, not fall back \
             anywhere else - this test does not apply running as root"
        );
    }

    #[cfg(unix)]
    #[test]
    fn probe_writable_is_false_for_a_read_only_directory() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-probe-ro-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o500)).unwrap();

        let writable = probe_writable(&base);

        // Restore write permission before cleanup, regardless of outcome.
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(&base).ok();

        assert!(
            !writable,
            "a directory with no write permission for its owner must fail the probe - this test does not apply running as root, which bypasses the permission check entirely"
        );
    }

    /// RFC-091 §1: "a link in `~/bin` to a program elsewhere uses the real
    /// program's folder." Falsify by having `resolve_real_exe` return its
    /// input unchanged (skip `canonicalize`) and this must fail — the
    /// resolved parent would then be the symlink's own folder, not the
    /// real program's.
    #[test]
    fn resolve_real_exe_follows_a_symlink_to_the_real_program_folder() {
        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-{}-{}",
            std::process::id(),
            line!()
        ));
        let real_dir = base.join("real");
        let link_dir = base.join("bin");
        std::fs::create_dir_all(&real_dir).unwrap();
        std::fs::create_dir_all(&link_dir).unwrap();
        let real_exe = real_dir.join("forskscope");
        std::fs::write(&real_exe, b"").unwrap();
        let link = link_dir.join("forskscope");

        #[cfg(unix)]
        std::os::unix::fs::symlink(&real_exe, &link).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(&real_exe, &link).unwrap();

        let resolved = resolve_real_exe(&link).expect("canonicalize should follow the symlink");
        assert_eq!(resolved, real_exe.canonicalize().unwrap());
        assert_eq!(
            resolved.parent().unwrap(),
            real_dir.canonicalize().unwrap(),
            "the resolved folder must be the real program's, not the symlink's"
        );

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn resolve_real_exe_on_a_plain_non_symlink_path_resolves_to_itself() {
        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-plain-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let exe = base.join("forskscope");
        std::fs::write(&exe, b"").unwrap();

        let resolved = resolve_real_exe(&exe).unwrap();
        assert_eq!(resolved, exe.canonicalize().unwrap());

        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn marker_exists_is_true_only_for_a_real_directory_named_forskscope_data() {
        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-marker-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&base).unwrap();
        assert!(!marker_exists(&base), "nothing there yet");

        std::fs::write(base.join("forskscope-data"), b"not a directory").unwrap();
        assert!(
            !marker_exists(&base),
            "a file named forskscope-data is not the marker"
        );
        std::fs::remove_file(base.join("forskscope-data")).unwrap();

        std::fs::create_dir(base.join("forskscope-data")).unwrap();
        assert!(marker_exists(&base));

        std::fs::remove_dir_all(&base).ok();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn xdg_override_paths_names_a_distinct_subfolder_per_variable() {
        let data = Path::new("/portable/data");
        let overrides = xdg_override_paths(data);
        assert_eq!(overrides[0], ("XDG_CACHE_HOME", data.join("xdg/cache")));
        assert_eq!(overrides[1], ("XDG_DATA_HOME", data.join("xdg/data")));
        assert_eq!(overrides[2], ("XDG_STATE_HOME", data.join("xdg/state")));
    }

    // ── F247 (handoff 131): data_root, every mode ──────────────────────────

    #[test]
    fn data_root_is_none_for_installed() {
        assert_eq!(data_root(&DataLocation::Installed), None);
    }

    #[test]
    fn data_root_is_the_chosen_folder_for_portable() {
        let dir = PathBuf::from("/mnt/usb/data");
        assert_eq!(data_root(&DataLocation::Portable(dir.clone())), Some(dir));
    }

    /// Private's own temp root — real filesystem, but the system temp
    /// directory, never the user's home, and exactly what production does
    /// (the same `PRIVATE_DATA_ROOT` `OnceLock` `main()` itself would use).
    #[test]
    fn data_root_for_private_is_a_real_folder_under_the_system_temp_dir() {
        let dir = data_root(&DataLocation::Private).expect("temp dir must be writable in CI");
        assert_eq!(
            dir,
            std::env::temp_dir().join(format!("forskscope-private-{}", std::process::id()))
        );
        assert!(
            dir.is_dir(),
            "private_data_root must create the folder, not just name it"
        );
    }

    /// RFC-091 §3: "a temporary folder removed when ForskScope exits" — the
    /// one claim in this module that cannot be observed from inside the
    /// same process (the cleanup is an `atexit` handler; `PRIVATE_DATA_ROOT`
    /// is a `OnceLock` that only ever creates the folder once per process,
    /// so calling `private_data_root()` again here would just hand back the
    /// same, still-live folder, never trigger the removal). Re-executes
    /// this very test binary as a child process, asking it to run only
    /// `print_private_data_root_for_exit_check` below and print the path it
    /// got, then — once that child has exited normally, which is what
    /// fires `atexit` — checks the folder is gone.
    ///
    /// Falsify by commenting out `libc::atexit(remove_private_data_root)`
    /// in `private_data_root`: the folder then survives the child's exit
    /// and this test fails on the final `assert!(!dir.exists())`.
    #[test]
    fn the_private_folder_is_removed_once_the_process_that_created_it_exits() {
        let exe = std::env::current_exe().expect("test binary path");
        let output = std::process::Command::new(&exe)
            .args([
                "--exact",
                "startup_resolve::tests::print_private_data_root_for_exit_check",
                "--ignored",
                "--nocapture",
            ])
            .output()
            .expect("re-running the test binary as a child process must succeed");
        assert!(
            output.status.success(),
            "child test run failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let line = stdout
            .lines()
            .find(|l| l.starts_with("PRIVATE_ROOT="))
            .unwrap_or_else(|| panic!("child never printed its private root: {stdout}"));
        let dir = PathBuf::from(line.trim_start_matches("PRIVATE_ROOT="));
        assert!(
            !dir.exists(),
            "the private folder must be removed once the process that created it exits"
        );
    }

    /// Not a check on its own — the companion `--exact --ignored`-invoked
    /// half of
    /// [`the_private_folder_is_removed_once_the_process_that_created_it_exits`],
    /// which is its only caller. `#[ignore]` (review 260 §3.3) keeps a
    /// plain `cargo test` from counting this as a check of its own: it
    /// asserts nothing and would pass on every ordinary run regardless of
    /// whether `FORSKSCOPE_PRINT_PRIVATE_ROOT` is set.
    #[test]
    #[ignore = "companion of the_private_folder_is_removed_once_the_process_that_created_it_exits"]
    fn print_private_data_root_for_exit_check() {
        let dir = data_root(&DataLocation::Private).expect("temp dir must be writable");
        println!("PRIVATE_ROOT={}", dir.display());
    }

    /// RFC-091 §2/review 167: the three XDG variables must actually end up
    /// pointing inside the portable data folder — this is `redirect_xdg_dirs`
    /// run for real, not just its pure path mapping, confirming the whole
    /// resolver (data_root -> xdg_override_paths -> env::set_var) runs
    /// correctly from one call, the way `main()`'s first line does it.
    /// Falsify by removing the `std::env::set_var` loop and this fails —
    /// `std::env::var` would still read whatever the ambient test process
    /// already had (almost certainly unset).
    #[cfg(target_os = "linux")]
    #[test]
    fn redirect_xdg_dirs_points_all_three_variables_inside_the_data_folder() {
        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-xdg-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&base).unwrap();

        redirect_xdg_dirs(&DataLocation::Portable(base.clone()));

        assert_eq!(
            std::env::var("XDG_CACHE_HOME").unwrap(),
            base.join("xdg/cache").to_str().unwrap()
        );
        assert_eq!(
            std::env::var("XDG_DATA_HOME").unwrap(),
            base.join("xdg/data").to_str().unwrap()
        );
        assert_eq!(
            std::env::var("XDG_STATE_HOME").unwrap(),
            base.join("xdg/state").to_str().unwrap()
        );
        assert!(base.join("xdg/cache").is_dir());
        assert!(base.join("xdg/data").is_dir());
        assert!(base.join("xdg/state").is_dir());

        std::fs::remove_dir_all(&base).ok();
    }

    // ── Handoff 150 §1: Private disables the disk shader cache ─────────────

    #[cfg(target_os = "linux")]
    #[test]
    fn private_only_env_overrides_disables_both_shader_caches() {
        let overrides = private_only_env_overrides();
        assert_eq!(
            overrides,
            [
                ("MESA_SHADER_CACHE_DISABLE", "true"),
                ("__GL_SHADER_DISK_CACHE", "0"),
            ]
        );
    }

    /// Handoff 150 round 2 §2: `env_overrides` is pure, so the Private
    /// condition - not just the override list's own shape - is testable
    /// without racing `redirect_xdg_dirs_points_all_three_variables_inside_the_data_folder`'s
    /// own real `XDG_*` mutation (both would otherwise touch the same
    /// process-global variables from separate test threads).
    #[cfg(target_os = "linux")]
    #[test]
    fn env_overrides_is_empty_for_installed() {
        let data = PathBuf::from("/does/not/matter");
        assert_eq!(env_overrides(&DataLocation::Installed, &data), Vec::new());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn env_overrides_is_the_three_xdg_variables_for_portable() {
        let data = PathBuf::from("/mnt/usb/data");
        let overrides = env_overrides(&DataLocation::Portable(data.clone()), &data);
        let names: Vec<&str> = overrides.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["XDG_CACHE_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME"]);
        assert_eq!(overrides[0].1, data.join("xdg/cache").into_os_string());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn env_overrides_is_the_three_xdg_variables_plus_both_shader_caches_for_private() {
        let data = PathBuf::from("/tmp/forskscope-private-0");
        let overrides = env_overrides(&DataLocation::Private, &data);
        let names: Vec<&str> = overrides.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            [
                "XDG_CACHE_HOME",
                "XDG_DATA_HOME",
                "XDG_STATE_HOME",
                "MESA_SHADER_CACHE_DISABLE",
                "__GL_SHADER_DISK_CACHE",
            ]
        );
    }

    // ── Handoff 150 §2: the removal retries ─────────────────────────────────

    #[test]
    fn remove_dir_retrying_removes_a_folder_with_nested_contents() {
        let dir = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-retry-nested-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("a/b/file"), b"x").unwrap();

        let result = remove_dir_retrying(&dir, 5, std::time::Duration::from_millis(1));

        assert!(result.is_ok(), "{result:?}");
        assert!(!dir.exists());
    }

    #[test]
    fn remove_dir_retrying_treats_an_already_gone_path_as_success() {
        let dir = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-retry-missing-{}-{}",
            std::process::id(),
            line!()
        ));
        assert!(!dir.exists(), "must start out missing");

        let result = remove_dir_retrying(&dir, 5, std::time::Duration::from_millis(1));

        assert!(result.is_ok(), "{result:?}");
    }

    /// RFC-091 handoff 150 §2: "the function returns the error after
    /// exactly the given number of attempts." `base`'s own write
    /// permission is removed, which blocks removing `target` *from* `base`
    /// (the final `rmdir`, however many times it's retried) while leaving
    /// `target` itself (and its own contents) fully writable, so every one
    /// of the `attempts` tries genuinely runs `remove_dir_all` and genuinely
    /// fails the same way, rather than failing once and short-circuiting.
    /// `delay` is kept at 1ms so the test stays fast; the loop's own
    /// structure — `attempts - 1` sleeps between `attempts` real tries — is
    /// what's under test, not the real 100ms production delay.
    #[cfg(unix)]
    #[test]
    fn remove_dir_retrying_returns_the_error_after_every_attempt_fails() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!(
            "forskscope-startup-resolve-test-retry-parent-{}-{}",
            std::process::id(),
            line!()
        ));
        let target = base.join("cannot-be-removed");
        std::fs::create_dir_all(target.join("contents")).unwrap();
        std::fs::write(target.join("contents/file"), b"x").unwrap();
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o500)).unwrap();

        let attempts = 5;
        let start = std::time::Instant::now();
        let result = remove_dir_retrying(&target, attempts, std::time::Duration::from_millis(1));
        let elapsed = start.elapsed();

        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(&base).ok();

        assert!(
            result.is_err(),
            "removal from a read-only parent must never succeed"
        );
        assert!(
            elapsed >= std::time::Duration::from_millis((attempts - 1) as u64),
            "must sleep between every one of the {attempts} attempts, not give up early: {elapsed:?}"
        );
    }

    // ── Handoff 150 §3: WebView2's own temporary folder on Windows ─────────

    #[test]
    fn resolve_webview_data_dir_is_unchanged_for_installed() {
        assert_eq!(
            resolve_webview_data_dir(&DataLocation::Installed, None, WebviewPlatform::Windows),
            WebviewDataDir::Unchanged
        );
        assert_eq!(
            resolve_webview_data_dir(&DataLocation::Installed, None, WebviewPlatform::Other),
            WebviewDataDir::Unchanged
        );
    }

    #[test]
    fn resolve_webview_data_dir_is_fixed_for_private_on_every_platform() {
        assert_eq!(
            resolve_webview_data_dir(&DataLocation::Private, None, WebviewPlatform::Windows),
            WebviewDataDir::Fixed
        );
        assert_eq!(
            resolve_webview_data_dir(&DataLocation::Private, None, WebviewPlatform::Other),
            WebviewDataDir::Fixed
        );
    }

    #[test]
    fn resolve_webview_data_dir_is_fixed_for_a_writable_portable_folder_on_every_platform() {
        let dir = DataLocation::Portable(PathBuf::from("/mnt/usb/data"));
        assert_eq!(
            resolve_webview_data_dir(&dir, Some(true), WebviewPlatform::Windows),
            WebviewDataDir::Fixed
        );
        assert_eq!(
            resolve_webview_data_dir(&dir, Some(true), WebviewPlatform::Other),
            WebviewDataDir::Fixed
        );
    }

    // ── Handoff 151: F268's quieting switches ──────────────────────────────

    /// A double quote toggles whether whitespace splits the current token,
    /// without itself appearing in the result - the same basic rule
    /// `CommandLineToArgvW` (and so WebView2's own command-line parser)
    /// applies. `split_whitespace` alone would cut the sixth switch's own
    /// `host-resolver-rules` value in the middle of its spaces.
    fn split_windows_command_line(s: &str) -> Vec<String> {
        let mut tokens = Vec::new();
        let mut current = String::new();
        let mut in_quotes = false;
        for c in s.chars() {
            match c {
                '"' => in_quotes = !in_quotes,
                c if c.is_whitespace() && !in_quotes => {
                    if !current.is_empty() {
                        tokens.push(std::mem::take(&mut current));
                    }
                }
                c => current.push(c),
            }
        }
        if !current.is_empty() {
            tokens.push(current);
        }
        tokens
    }

    #[test]
    fn windows_browser_args_repeats_wrys_default_then_adds_the_quieting_switches() {
        let tokens = split_windows_command_line(windows_browser_args());
        assert_eq!(
            tokens,
            [
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msOneAuthWAM,msLazyLoadOneAuthInWebView,msLoadOneAuthInBackground,msForceOneAuthWAM,msImplicitSignin,msImplicitSignInNetworkRetry,msFetchOfficeEndpoints,msEnterpriseProviderTokenPrefetch,msEnableProfileAADAccountSSO,msEdgeOSAccountInfoSubstrate,msEdgeOSAccountInfoManagerCache,msPrimaryOSAccountInfoCache,msM365LinksImplicitSignin,msM365LinksWindowsAccountTelemetry,msM365LinkInsights,msM365BrowsingSignals,msEdgeM365PopupDecider,msSeamlessWebToBrowserSignIn,msEnableWebToBrowserSignIn,msEnableAADWebToBrowserSignIn,msEmxFetchPoliciesOnProfileSignin,msAllowMSAPrtSSOForNonMSAProfile,msAutoToggleMSAPrtSSOForNonMSAProfile,msAutoToggleAADPrtSSOForNonAADProfile,msShowUXForAADPrtSSOForNonAADProfile,msSendSSODiagnostics",
                "--autoplay-policy=no-user-gesture-required",
                "--disable-background-networking",
                "--disable-component-update",
                "--no-pings",
                "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1 , EXCLUDE localhost",
            ],
            "must hold today's two arguments verbatim, then exactly the four F268 switches - \
             nothing else - and the quoted sixth switch must still parse as one argument, the \
             way Chromium's own command-line parser will see it"
        );
    }

    /// F266: the one combination that changes — a non-writable Portable
    /// folder gets WebView2 a temporary folder, but only on Windows;
    /// elsewhere `configure_webview_data_dir` still hands WebView2/WebKitGTK
    /// the unwritable `<data>/webview` unchanged (today's behaviour — Linux
    /// keeps its own promise there, and macOS never reaches this function
    /// at all).
    #[test]
    fn resolve_webview_data_dir_is_windows_temporary_only_for_a_non_writable_portable_folder_on_windows()
     {
        let dir = DataLocation::Portable(PathBuf::from("/mnt/usb/data"));
        assert_eq!(
            resolve_webview_data_dir(&dir, Some(false), WebviewPlatform::Windows),
            WebviewDataDir::WindowsTemporary
        );
        assert_eq!(
            resolve_webview_data_dir(&dir, Some(false), WebviewPlatform::Other),
            WebviewDataDir::Fixed
        );
    }
}
