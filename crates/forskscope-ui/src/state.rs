//! Application UI state and the core <-> UI glue (RFC-003 §state ownership).
//!
//! Submodules:
//! - `settings`  — `AppSettings`, `DiffProfile`, theme/lang/font types
//! - `types`     — `BatchResultSpec`, `DirOp`
//! - `tab`       — `CompareTab`, `TabState`, `swap_sides`, `change_diff_options`, `set_diff_options`
//! - `compare`   — `open_compare`, `reload_tab`, `load_and_diff`, dir tabs
//! - `session`   — `save_session`, `restore_session`, `close_tab` (RFC-076 repository-backed)
//! - `profile`   — `add_profile`, `remove_profile`, `select_profile`

pub mod compare;
pub mod profile;
pub mod session;
pub mod settings;
pub mod tab;
pub(crate) mod tab_labels;
pub(crate) mod tab_nav;
pub mod types;

pub use compare::{
    StartupAction, classify_startup_request, close_dir_tab, fs_probe, open_compare,
    open_compare_request, open_dir_compare, open_startup_mismatch_error, reload_tab,
};
pub(crate) use compare::{
    activate_adjacent_tab, activate_tab_at, dir_tab_title, open_compare_request_with_options,
    reload_tab_with_options,
};
pub use profile::{add_profile, remove_profile, select_profile};
pub(crate) use session::request_close_file_tab;
pub use session::{close_tab, resolve_session, restore_tabs, save_session};
pub use settings::{
    AppSettings, BatchCopySpec, ColourVision, Contrast, DiffAlgorithmSetting, DiffFontFamily, Lang,
    SystemColorScheme, Theme,
};
pub use tab::{
    CompareTab, TabState, change_diff_options, change_encoding, set_diff_options, set_encoding,
    swap_sides,
};
pub use types::{BatchResultSpec, DirOp, LargeLoadPrompt, LargeLoadTarget};

use dioxus::prelude::*;
use forskscope_desktop::persist::schema::session::runtime::SessionRuntimeResolution;
use forskscope_desktop::persist::schema::settings::PersistedSettings;
use forskscope_desktop::persist::schema::settings::runtime::SettingsRuntimeResolution;
use forskscope_ui_logic::{CompareTabId, CompareTabIdAllocator, LoadIdentityError};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

thread_local! {
    /// F95: a per-thread override of the config root, consulted by
    /// [`config_file_path`] before it falls back to `dirs_next::config_dir()`.
    /// Thread-local rather than a process-global `XDG_CONFIG_HOME` behind a
    /// mutex — the mutex only ever serialized the tests that took it, never
    /// the tests that resolved a config path *without* naming the env var
    /// (any settings/session test, transitively, through this function) — so
    /// concurrent test threads raced on one process-global value regardless.
    /// A thread-local override removes the race instead of narrowing it:
    /// each test thread resolves its own root, with nothing to serialize.
    static CONFIG_ROOT_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Resolves `settings.json`/`session.json`'s explicit path (RFC-076: the
/// repositories never resolve a platform config directory themselves — that
/// stays a UI/infrastructure concern). Falls back to the current directory
/// if the platform config directory cannot be determined, matching the
/// fallback this crate used before it dropped the `app-json-settings`
/// dependency (F267) in favor of resolving the path itself. Production
/// resolution is unchanged by F95: [`CONFIG_ROOT_OVERRIDE`] is only ever set by
/// [`ConfigRootOverrideGuard`], a `#[cfg(test)]`-only type.
///
/// RFC-091: in Portable mode the file sits directly in the chosen data
/// folder, with no `forskscope` subfolder — that subfolder exists only to
/// keep this app's files apart from every other app's inside a *shared*
/// platform config folder, which a folder the user picked on purpose
/// already is not. Never called while
/// [`crate::startup_mode::is_private`] — every settings/session read or
/// write site checks that first — so [`crate::startup_mode::config_dir`]
/// returning `None` there and falling through to the Installed-mode
/// default is an inert fallback for a path this crate's own code never
/// actually constructs for I/O in that mode, not a correctness dependency.
///
/// F246 (handoff 130, review 256 §3): **one join, not two.**
/// [`crate::startup_mode::config_dir`] already resolves the *exact*
/// folder a file belongs in — `<platform config dir>/forskscope` for
/// Installed (its own `real_config_dir`), or the chosen folder itself,
/// unchanged, for Portable (RFC-091 §2's "no `forskscope` subfolder").
/// `beaeb9d` (F237, `0.200.0`) added a *second* `.join("forskscope")`
/// here, on top of a root that—for Installed—already ended in
/// `forskscope`, and—for Portable—was never supposed to gain that
/// subfolder at all. Every `0.200.0`–`0.203.x` write landed one folder
/// deeper than any other release reads from. Fixed by not re-adding it:
/// the root this function receives, from the override or from
/// `config_dir()`, is already exactly where the file belongs.
pub(crate) fn config_file_path(file_name: &str) -> PathBuf {
    let override_root = CONFIG_ROOT_OVERRIDE.with(|o| o.borrow().clone());
    // F237: under cfg(test), a missing override is a bug, not a case to
    // fall back from — `cargo test --workspace` was found writing
    // settings.json/session.json into the real platform config folder on
    // every local run, because this function's production fallback
    // resolved a real folder whenever a test reached it without first
    // setting a ConfigRootOverrideGuard. Panicking turns that silent
    // real-folder write into an immediate test failure naming the fix.
    #[cfg(test)]
    let root = override_root.unwrap_or_else(|| {
        panic!(
            "config_file_path(\"{file_name}\") called with no ConfigRootOverrideGuard in \
             place — this test would otherwise resolve and write a real per-user folder. \
             Set one first: `let _guard = ConfigRootOverrideGuard::set(scratch_dir);`"
        )
    });
    #[cfg(not(test))]
    let root = override_root
        .or_else(crate::startup_mode::config_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    root.join(file_name)
}

/// F246 (handoff 130 §2): the path `config_file_path` resolved to before
/// this fix — `0.200.0`–`0.203.x`'s own misplaced location for the same
/// file, computed from the exact same root `config_file_path` itself
/// uses (one function still decides the root; this just joins it
/// differently), so there remains exactly one place that root comes
/// from. Used only by the one-time startup relocation
/// (`ui/view/settings.rs`'s `load`, `state/session.rs`'s
/// `resolve_session`) — every other call site wants the current,
/// correct path and calls `config_file_path` directly.
pub(crate) fn misplaced_config_file_path(file_name: &str) -> PathBuf {
    let correct = config_file_path(file_name);
    match correct.parent() {
        Some(root) => root.join("forskscope").join(file_name),
        None => PathBuf::from("forskscope").join(file_name),
    }
}

/// F95: a test-only, thread-local override of the root [`config_file_path`]
/// resolves against. RAII rather than a manual set/reset pair: cargo test's
/// default harness reuses worker threads across tests, so a test that
/// panicked between setting and clearing an override by hand would leak it
/// onto whatever test the runtime schedules next on that same thread. `Drop`
/// restores exactly what was there before `set` — nesting-safe, though
/// nothing in this crate nests it.
#[cfg(test)]
pub(crate) struct ConfigRootOverrideGuard(Option<PathBuf>);

#[cfg(test)]
impl ConfigRootOverrideGuard {
    pub(crate) fn set(root: PathBuf) -> Self {
        let previous = CONFIG_ROOT_OVERRIDE.with(|o| o.borrow_mut().replace(root));
        Self(previous)
    }
}

#[cfg(test)]
impl Drop for ConfigRootOverrideGuard {
    fn drop(&mut self) {
        CONFIG_ROOT_OVERRIDE.with(|o| *o.borrow_mut() = self.0.take());
    }
}

// ── Modal variants ────────────────────────────────────────────────────────────

#[derive(Clone)]
pub enum Modal {
    None,
    Settings,
    /// A save conflicted. `target` is the exact path that conflicting save
    /// attempted — the tab's own save target for an ordinary `save_tab`
    /// conflict, or the Save As destination for a Save As conflict.
    /// Confirming must overwrite this exact path, never silently fall back
    /// to whatever the tab's current save target happens to be (RFC-077,
    /// review 048 C1).
    ConfirmOverwrite(usize, std::path::PathBuf),
    SaveAs(usize, String),
    /// Save As chose a destination that already exists on disk (RFC-077
    /// test design: "select an existing Save As destination: overwrite
    /// confirmation is required"). Distinct from `ConfirmOverwrite`: this
    /// fires *before* any write is attempted, from a plain existence check
    /// in `SaveAsModal` — not from a `CoreError::Conflict` a save produced.
    /// Confirming proceeds to the real `save_as` call, which still runs its
    /// own fresh precondition check (a true race between this confirmation
    /// and the write still surfaces as `ConfirmOverwrite`).
    ConfirmSaveAsOverwrite(usize, std::path::PathBuf),
    ConfirmReload(usize),
    ConfirmSwap(usize),
    /// A diff-option toggle (ignore whitespace/case, algorithm) that
    /// actually moves a hunk boundary would discard applied merge work and
    /// the undo/redo stack — `set_diff_options` rebuilds `MergeSession`
    /// from scratch (F40). `options` is the new value to install on
    /// confirm, computed at click time so the toolbar doesn't need a
    /// second enum describing which control was used. Same hazard class as
    /// `ConfirmSwap`. RFC-086 (amending RFC-015 §8 rule 4): this modal only
    /// fires when the recompute is *not* hunk-stable — see
    /// `change_diff_options`'s doc comment for the compatibility check
    /// that skips it otherwise.
    ConfirmDiffOptionChange(usize, forskscope_compare::DiffOptions),
    /// RFC-083 §3: choosing a new encoding re-decodes the right side and
    /// discards applied merge work and the undo/redo stack, the same
    /// `recompute_diff` hazard `ConfirmDiffOptionChange` guards — see
    /// `change_encoding`'s doc comment. `String` is the chosen label.
    ConfirmEncodingChange(usize, String),
    ConfirmDirOp(DirOp),
    ConfirmClose(usize),
    ConfirmBatchCopy(BatchCopySpec),
    BatchResult(BatchResultSpec),
    About,
    KeyboardRef,
    /// RFC-076 patch 6: a blocking settings-recovery dialog (future-version,
    /// corrupt, or a failed migration commit) — the resolution the dialog
    /// renders and acts on. Never dismissible by Escape (see `app.rs`).
    SettingsRecovery(SettingsRuntimeResolution),
    /// Session mirror of [`Self::SettingsRecovery`].
    SessionRecovery(SessionRuntimeResolution),
    /// F84: the file pair is large enough to require confirmation before
    /// loading (`LoadGuard::ConfirmPrompt`) — nothing has been loaded yet.
    /// Confirming resumes `target` with `opts` already suppressed as the
    /// guard demands; cancelling discards the prompt and loads nothing.
    ConfirmLargeLoad(LargeLoadPrompt),
    /// F52: a non-conflict save failure (`diff_actions::handle_result`'s
    /// `Err(e)` arm, excluding `CoreError::Conflict` — that stays
    /// `ConfirmOverwrite`, RFC-077/review 048 C1). `target` is the exact
    /// path the failed save attempted; `view` is the recovery dialog to
    /// render.
    SaveError(
        usize,
        std::path::PathBuf,
        forskscope_ui_logic::SaveErrorView,
    ),
    /// RFC-092 (handoff 084): the comparison-report/unified-diff export
    /// dialog for a file comparison, by tab index.
    ExportReport(usize),
    /// RFC-092 (handoff 084): the same, for a folder comparison. `entries`
    /// is a snapshot of Deep Compare's table taken when the dialog opened,
    /// not re-read live. `initial_format` lets the toolbar's two separate
    /// buttons ("Export report…" / "Export patch…") open the one dialog
    /// pre-selected, since the RFC asks for both to be offered.
    ExportDirReport(
        std::path::PathBuf,
        std::path::PathBuf,
        Vec<forskscope_compare::dir::RecEntry>,
        crate::ui::view::diff_actions::ReportExportFormat,
    ),
}

// ── Toast / notice ────────────────────────────────────────────────────────────

/// Severity of a user-facing notice / toast (RFC-063 C5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoticeSeverity {
    Success,
    Info,
    Warning,
    Error,
}

impl NoticeSeverity {
    /// RFC-102 §1: an error or warning takes keyboard focus when it
    /// appears (so a screen reader speaks it on every platform,
    /// including Linux, where live regions are silent — F226); success
    /// and info notices stay passive, announced only through the one
    /// permanent live region (`app.rs`'s `PassiveLiveRegion`, §3), never
    /// by moving focus.
    pub fn takes_focus(self) -> bool {
        matches!(self, Self::Warning | Self::Error)
    }
}

/// A single action button a toast can offer, beside its own dismiss-on-click
/// (RFC-092 §2: "After saving, a notice offers Open"). Kept to exactly one
/// action, and — per handoff 084 — not reused anywhere else in that
/// handoff: a second use would need its own decision about what "the
/// action" means for a toast in general, which this one does not make.
#[derive(Clone, PartialEq, Debug)]
pub struct NoticeAction {
    pub label: String,
    /// The file path the action opens, via
    /// `forskscope_desktop::external_tool::open_path`.
    pub path: String,
}

/// A user-facing notice shown as a toast (RFC-102 §2/§3) and, for a
/// passive severity, also announced through the one permanent live
/// region (`app.rs`'s `PassiveLiveRegion`). `message` stays structured
/// (review 239 §2.1) — a toast is a `div` in the page, markup is
/// possible, and a notice with user data (`{ $error }`, a path, a
/// reason) must isolate it the same way the error tab and the recovery
/// dialogs already do.
#[derive(Clone, PartialEq, Debug)]
pub struct Notice {
    pub message: crate::i18n::TranslatableMessage,
    pub severity: NoticeSeverity,
    pub action: Option<NoticeAction>,
    /// Unique per construction (RFC-102 §2: "two errors in quick
    /// succession: the newer replaces the older ... focus stays on the
    /// toast") — used as the toast's own `key` in `app.rs`, so a second
    /// focus-taking notice replacing the first is a genuinely new DOM
    /// node (its `onmounted` fires again, re-focusing *Dismiss*/the
    /// action button), never a same-node attribute patch Dioxus could
    /// otherwise choose not to remount.
    pub id: u64,
}

fn next_notice_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Notice {
    pub fn success(msg: crate::i18n::TranslatableMessage) -> Self {
        Self {
            message: msg,
            severity: NoticeSeverity::Success,
            action: None,
            id: next_notice_id(),
        }
    }
    pub fn info(msg: crate::i18n::TranslatableMessage) -> Self {
        Self {
            message: msg,
            severity: NoticeSeverity::Info,
            action: None,
            id: next_notice_id(),
        }
    }
    pub fn warning(msg: crate::i18n::TranslatableMessage) -> Self {
        Self {
            message: msg,
            severity: NoticeSeverity::Warning,
            action: None,
            id: next_notice_id(),
        }
    }
    pub fn error(msg: crate::i18n::TranslatableMessage) -> Self {
        Self {
            message: msg,
            severity: NoticeSeverity::Error,
            action: None,
            id: next_notice_id(),
        }
    }
    /// Attach the toast's one allowed action (RFC-092 §2's "Open").
    pub fn with_open_action(mut self, label: impl Into<String>, path: impl Into<String>) -> Self {
        self.action = Some(NoticeAction {
            label: label.into(),
            path: path.into(),
        });
        self
    }
    pub fn auto_dismiss_ms(&self) -> Option<u64> {
        match self.severity {
            NoticeSeverity::Success => Some(3500),
            NoticeSeverity::Info => Some(5000),
            NoticeSeverity::Warning | NoticeSeverity::Error => None,
        }
    }
}

// ── Store ─────────────────────────────────────────────────────────────────────

/// Application-wide reactive state. All fields are `Signal<T>` (`Copy + Clone`),
/// so `Store` itself is `Clone + Copy` — required by `use_context::<Store>()`.
#[derive(Clone, Copy)]
pub struct Store {
    pub tabs: Signal<Vec<CompareTab>>,
    compare_tab_ids: Signal<CompareTabIdAllocator>,
    pub active: Signal<Option<usize>>,
    pub dir_tabs: Signal<Vec<(PathBuf, PathBuf)>>,
    pub active_dir: Signal<Option<usize>>,
    pub settings: Signal<AppSettings>,
    /// RFC-097 stage 2 §2.1: the OS's own reported light/dark preference,
    /// live-updated by a platform-specific task started once at startup
    /// (`app.rs`) — `None` until it has reported at least once this
    /// session. Feeds `Theme::System` (`resolved_theme_css_class`) and
    /// `system_theme_offered` (Linux: offered once this has gone `Some`).
    pub system_color_scheme: Signal<Option<SystemColorScheme>>,
    /// RFC-097 stage 2 §2.2: `prefers-contrast: more`'s live reading,
    /// identically sourced and updated on every platform (measured to work
    /// everywhere, unlike `system_color_scheme`). Feeds `Contrast::System`
    /// (`resolved_contrast_css_class`).
    pub system_prefers_contrast_more: Signal<Option<bool>>,
    /// The last-resolved canonical settings (RFC-076), cached so `persist()`
    /// can merge UI-editable changes onto it without resetting fields the UI
    /// has no control over. See `AppSettings::merge_into_v2`.
    pub settings_v2_base: Signal<PersistedSettings>,
    /// `true` when the settings file is a future/corrupt/unwritable source
    /// this run could not establish is safe to overwrite — `persist()`
    /// becomes a no-op while this is set (RFC-076 "persistence_write_disabled").
    pub settings_write_disabled: Signal<bool>,
    /// Session mirror of [`Self::settings_write_disabled`].
    pub session_write_disabled: Signal<bool>,
    pub left_pick: Signal<Option<PathBuf>>,
    pub right_pick: Signal<Option<PathBuf>>,
    pub modal: Signal<Modal>,
    pub toast: Signal<Option<Notice>>,
    /// RFC-076 patch 6 / F28b: recovery dialogs still waiting to be shown.
    /// Settings and session resolve independently and either (or both) can
    /// need a blocking dialog on the same launch; queuing rather than
    /// dropping the second is what keeps both visible in sequence. See
    /// [`advance_recovery_queue`].
    pub pending_recovery: Signal<Vec<Modal>>,
    /// RFC-087: every tab-list item's own `MountedData` handle, keyed by its
    /// flat position (`tab_nav::position_of`) — not by tab identity, since a
    /// position can briefly outlive the tab that held it (a close shifts
    /// every later position down by one). Lives on `Store`, not as a
    /// `TabBar`-local signal, because the dirty-tab confirm modal
    /// (`ui/overlay/modals/tab.rs`) also needs to move focus to the tab that
    /// becomes selected once the user confirms, and it is not a descendant
    /// of `TabBar`.
    pub(crate) tab_handles: Signal<HashMap<usize, Rc<MountedData>>>,
    /// RFC-103 §3: the active diff tab's own most-recently-read
    /// on-screen geometry, cached here so `TabSnapshot::from_tab`'s
    /// plain, synchronous read can compute the toolbar's own
    /// `next_available`/`previous_available` without itself touching
    /// the page — refreshed by `DiffWorkspace`'s own scroll-stop
    /// listener and by every `move_focus` press. Store-level, not
    /// per-tab, because exactly one `DiffWorkspace` (and so one
    /// toolbar) is ever mounted at a time (`app.rs`'s own
    /// `(Some(index), None) => DiffWorkspace { index }`).
    pub(crate) on_screen_changes: Signal<crate::ui::view::diff::navigation::OnScreenGeometry>,
    /// RFC-103 round 2 (review 255 §2.2): which diff tab
    /// [`Self::on_screen_changes`] was actually read for. Hunk ids are
    /// unique only *within* one `DiffDocument` (RFC-086 §4), so a stale
    /// read left over from a tab just switched away from — or a tab
    /// whose content was just reloaded or re-compared — could otherwise
    /// be mistaken for this one's own geometry even where some ids
    /// happen to coincide. `CompareTabId` never repeats within a
    /// process (`CompareTabIdAllocator`), so comparing it is exact where
    /// comparing the flat tab index is not (closing an earlier tab
    /// shifts later ones down to an index this cache might still name).
    pub(crate) on_screen_changes_tab: Signal<Option<CompareTabId>>,
}

impl Store {
    /// Create a new `Store` with all signals owned at `ScopeId::ROOT`.
    ///
    /// Signals must be rooted at the application root scope so that tasks
    /// spawned via `spawn_forever` (which runs at `ScopeId(0)`) can write to
    /// them without triggering the "copy value hoisted" warning.
    pub fn new(
        settings: AppSettings,
        settings_v2_base: PersistedSettings,
        settings_write_disabled: bool,
    ) -> Self {
        Self {
            tabs: Signal::new_in_scope(Vec::new(), ScopeId::ROOT),
            compare_tab_ids: Signal::new_in_scope(CompareTabIdAllocator::new(), ScopeId::ROOT),
            active: Signal::new_in_scope(None, ScopeId::ROOT),
            dir_tabs: Signal::new_in_scope(Vec::new(), ScopeId::ROOT),
            active_dir: Signal::new_in_scope(None, ScopeId::ROOT),
            settings: Signal::new_in_scope(settings, ScopeId::ROOT),
            system_color_scheme: Signal::new_in_scope(None, ScopeId::ROOT),
            system_prefers_contrast_more: Signal::new_in_scope(None, ScopeId::ROOT),
            settings_v2_base: Signal::new_in_scope(settings_v2_base, ScopeId::ROOT),
            settings_write_disabled: Signal::new_in_scope(settings_write_disabled, ScopeId::ROOT),
            session_write_disabled: Signal::new_in_scope(false, ScopeId::ROOT),
            left_pick: Signal::new_in_scope(None, ScopeId::ROOT),
            right_pick: Signal::new_in_scope(None, ScopeId::ROOT),
            modal: Signal::new_in_scope(Modal::None, ScopeId::ROOT),
            toast: Signal::new_in_scope(None, ScopeId::ROOT),
            pending_recovery: Signal::new_in_scope(Vec::new(), ScopeId::ROOT),
            tab_handles: Signal::new_in_scope(HashMap::new(), ScopeId::ROOT),
            on_screen_changes: Signal::new_in_scope(Default::default(), ScopeId::ROOT),
            on_screen_changes_tab: Signal::new_in_scope(None, ScopeId::ROOT),
        }
    }
    pub fn lang(&self) -> Lang {
        self.settings.read().language
    }
    /// Seeds `system_color_scheme` with a value already known at startup
    /// (`ui::view::settings::load`'s own bounded, synchronous Linux read,
    /// review 211 §3) - every other `Store::new` call site (tests, inline
    /// component demos) leaves it at `new`'s own default, `None`, since
    /// none of them read a real OS preference. Only `app.rs`'s real
    /// startup path calls this.
    pub(crate) fn seed_system_color_scheme(&mut self, value: Option<SystemColorScheme>) {
        self.system_color_scheme.set(value);
    }
    pub(crate) fn allocate_compare_tab_id(&mut self) -> Result<CompareTabId, LoadIdentityError> {
        self.compare_tab_ids.write().allocate()
    }
    pub fn notify(&mut self, msg: crate::i18n::TranslatableMessage) {
        self.toast.set(Some(Notice::error(msg)));
    }
    pub fn notify_success(&mut self, msg: crate::i18n::TranslatableMessage) {
        self.toast.set(Some(Notice::success(msg)));
    }
    /// RFC-092 §2: after a successful export, a success toast that also
    /// offers an "Open" button for the file just saved.
    pub fn notify_success_with_open(
        &mut self,
        msg: crate::i18n::TranslatableMessage,
        open_label: impl Into<String>,
        path: impl Into<String>,
    ) {
        self.toast.set(Some(
            Notice::success(msg).with_open_action(open_label, path),
        ));
    }
    pub fn notify_info(&mut self, msg: crate::i18n::TranslatableMessage) {
        self.toast.set(Some(Notice::info(msg)));
    }
    pub fn notify_warning(&mut self, msg: crate::i18n::TranslatableMessage) {
        self.toast.set(Some(Notice::warning(msg)));
    }
    /// RFC-087: move keyboard focus to whichever tab is now active — "focus
    /// moves to the tab that became selected" after a close. Safe to call
    /// from the very event handler that triggered the close (the tab
    /// list's `on_delete`, `CloseTabModal`'s "Discard and close"), even
    /// though that component is about to unmount, because `focus_handle`
    /// (`keyboard.rs`) spawns the actual `set_focus` with `spawn_forever`,
    /// not `spawn` — see its doc for why a plain `spawn` lost the race.
    pub(crate) fn focus_active_tab(&self) {
        let file_count = self.tabs.read().len();
        let position =
            tab_nav::position_of(*self.active.read(), *self.active_dir.read(), file_count);
        crate::keyboard::focus_handle(self.tab_handles.read().get(&position).cloned());
    }
}

/// Dismisses the current modal and shows the next queued recovery dialog, if
/// any (RFC-076 patch 6 / F28b). Every recovery-dialog action handler calls
/// this instead of `store.modal.set(Modal::None)` directly, so a session
/// dialog queued behind a settings one is never silently dropped.
pub fn advance_recovery_queue(store: &mut Store) {
    let next = if store.pending_recovery.read().is_empty() {
        None
    } else {
        Some(store.pending_recovery.write().remove(0))
    };
    store.modal.set(next.unwrap_or(Modal::None));
}

/// Test-only construction of a real, usable [`Store`] (F36). `Store::new`
/// requires a live Dioxus runtime — `Signal::new_in_scope` panics without
/// one — which a bare `#[test]` fn doesn't have. A headless
/// `dioxus_core::VirtualDom` provides that runtime with no renderer, no
/// WebView, no GTK: its root component runs inside a real scope, and the
/// `Store` constructed there stays fully readable/writable after
/// `rebuild_in_place()` returns, as long as `vdom` stays alive — which it
/// does for the duration of `f`.
///
/// This closes the gap for testing `Store`-mutating logic directly: call
/// the action function under test against a real `Store` and assert on the
/// resulting `Signal` values, the same as any other unit test. It does not
/// touch rendering, event dispatch, or visual correctness — those stay
/// outside this helper's scope (F34's territory, not F36's).
///
/// Runs `f` inside the `VirtualDom`'s own runtime context
/// (`VirtualDom::in_runtime`), not just during the initial
/// `rebuild_in_place()` — a function under test may itself need
/// `Runtime::current()` to succeed (e.g. anything that calls `spawn`/
/// `spawn_forever`, confirmed while testing `open_compare_request` for
/// F61: without this, task-spawning code panics with "Components run in
/// the Dioxus runtime" once outside the bare `rebuild_in_place()` scope).
#[cfg(test)]
pub(crate) fn with_test_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    use std::cell::RefCell;

    thread_local! {
        static CAPTURED: RefCell<Option<Store>> = const { RefCell::new(None) };
    }

    fn root() -> Element {
        let store = Store::new(AppSettings::default(), Default::default(), false);
        CAPTURED.with(|c| *c.borrow_mut() = Some(store));
        rsx! {}
    }

    let mut vdom = VirtualDom::new(root);
    vdom.rebuild_in_place();
    let mut store = CAPTURED
        .with(|c| c.borrow_mut().take())
        .expect("root() must have run synchronously during rebuild_in_place()");
    let result = vdom.in_runtime(|| f(&mut store));
    drop(vdom);
    result
}

#[cfg(test)]
mod tests {
    use super::{
        ConfigRootOverrideGuard, Notice, NoticeSeverity, config_file_path,
        misplaced_config_file_path, with_test_store,
    };
    use dioxus::prelude::ReadableExt;

    // ── RFC-102 §1: which severities take focus ─────────────────────────────

    /// Falsify by flipping this match's arms - an error/warning notice
    /// would then stay passive, the exact regression RFC-102 exists to
    /// close (F226: a notice shown without moving focus is silent on
    /// Linux, WebKitGTK 2.54.3, reply 195/review 235).
    #[test]
    fn errors_and_warnings_take_focus_success_and_info_stay_passive() {
        assert!(NoticeSeverity::Error.takes_focus());
        assert!(NoticeSeverity::Warning.takes_focus());
        assert!(!NoticeSeverity::Success.takes_focus());
        assert!(!NoticeSeverity::Info.takes_focus());
    }

    #[test]
    fn every_constructed_notice_gets_a_distinct_id() {
        let a = Notice::error(crate::i18n::TranslatableMessage::new("x"));
        let b = Notice::error(crate::i18n::TranslatableMessage::new("x"));
        assert_ne!(
            a.id, b.id,
            "two notices, even with identical content, must have distinct ids - \
             RFC-102 §2's \"the newer replaces the older\" depends on this to force \
             a fresh DOM node (app.rs's `key: \"notice-{{id}}\"`), so the newer one's \
             onmounted actually re-fires and re-focuses"
        );
    }

    #[test]
    fn with_test_store_yields_a_real_usable_store() {
        with_test_store(|store| {
            store.notify_success(crate::i18n::TranslatableMessage::new("hi"));
            assert_eq!(
                store.toast.read().as_ref().map(|n| n.message.clone()),
                Some(crate::i18n::TranslatableMessage::new("hi"))
            );
        });
    }

    // ── F95: config_file_path honors the override, not just the ambient
    // XDG_CONFIG_HOME the production fallback still reads ─────────────────

    /// The seam itself, tested directly and without touching any real
    /// filesystem path: falsify by having `config_file_path` skip
    /// `CONFIG_ROOT_OVERRIDE` (fall straight to `dirs_next::config_dir()`)
    /// and this must fail — proving the injection point is exercised,
    /// not merely present (handoff 021 §4.2).
    #[test]
    fn config_file_path_honors_the_override() {
        let root = std::path::PathBuf::from("/f95-override-root");
        let _guard = ConfigRootOverrideGuard::set(root.clone());
        assert_eq!(config_file_path("session.json"), root.join("session.json"));
    }

    /// F237: the override must not outlive its guard — falsified by
    /// deleting `ConfigRootOverrideGuard`'s own `Drop` impl, which then
    /// leaves `CONFIG_ROOT_OVERRIDE` set and this call returns instead of
    /// panicking.
    #[test]
    #[should_panic(expected = "ConfigRootOverrideGuard")]
    fn config_file_path_panics_once_the_override_guard_drops() {
        let root = std::path::PathBuf::from("/f95-override-root");
        {
            let _guard = ConfigRootOverrideGuard::set(root.clone());
            assert_eq!(config_file_path("session.json"), root.join("session.json"));
        }
        // The guard has dropped — F237: this must now panic rather than
        // silently resolve a real per-user folder.
        config_file_path("session.json");
    }

    // ── F246 (handoff 130): one join, not two ───────────────────────────────

    /// An Installed-mode root — already ending in `forskscope`, exactly
    /// what `startup_mode::real_config_dir()` returns — must resolve to
    /// *itself* joined with the file name, not `forskscope` a second
    /// time. **Fails on the pre-fix code**: the override names the same
    /// folder `config_dir()` would return (handoff 130 §1's own
    /// instruction), so the old `root.join("forskscope").join(file_name)`
    /// produced `…/forskscope/forskscope/settings.json`.
    #[test]
    fn config_file_path_resolves_one_join_for_an_installed_style_root() {
        let root = std::path::PathBuf::from("/f246-config-home/forskscope");
        let _guard = ConfigRootOverrideGuard::set(root.clone());
        assert_eq!(
            config_file_path("settings.json"),
            root.join("settings.json"),
            "an Installed-mode root must not gain a second forskscope/ join"
        );
    }

    /// A Portable-mode root — the user's own chosen folder, never named
    /// `forskscope` (RFC-091 §2: "no forskscope subfolder") — must
    /// likewise resolve to itself joined with the file name. **Fails on
    /// the pre-fix code** the same way: the old code wrote to
    /// `forskscope-data/forskscope/settings.json`, reported directly in
    /// F246's row.
    #[test]
    fn config_file_path_resolves_one_join_for_a_portable_style_root() {
        let root = std::path::PathBuf::from("/media/usb/forskscope-data");
        let _guard = ConfigRootOverrideGuard::set(root.clone());
        assert_eq!(
            config_file_path("settings.json"),
            root.join("settings.json"),
            "a Portable-mode root must never gain a forskscope/ subfolder at all"
        );
    }

    /// `misplaced_config_file_path` names exactly the pre-fix location —
    /// the one real `0.200.0`–`0.203.x` installs actually wrote to —
    /// computed from the same root `config_file_path` itself resolves,
    /// not a second, separately-maintained root.
    #[test]
    fn misplaced_config_file_path_names_the_pre_fix_location() {
        let root = std::path::PathBuf::from("/f246-config-home/forskscope");
        let _guard = ConfigRootOverrideGuard::set(root.clone());
        assert_eq!(
            misplaced_config_file_path("settings.json"),
            root.join("forskscope").join("settings.json")
        );
    }
}
