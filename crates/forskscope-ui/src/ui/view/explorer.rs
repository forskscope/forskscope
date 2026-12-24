//! Explorer workspace: two-pane directory browser (RFC-054).
//!
//! This file owns signal setup, digest computation, and top-level layout.
//! Sub-components live in the `explorer/` subdirectory:
//!
//! - `tree.rs`    — the two-pane tree, one component for both layouts (RFC-054,
//!   RFC-068, handoff 071): it renders row pairs, and the layout only decides how
//!   they are paired
//! - `filter.rs`  — filter bar UI and filter predicate (RFC-067)
//! - `footer.rs`  — targets label and Compare button (RFC-069)

pub mod filter;
pub mod footer;
pub mod tree;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use dioxus::prelude::*;
use dioxus_swdir_tree::{DirectoryTree, DisplayFilter, use_scan_driver};

use forskscope_compare::IgnoreRules;
use forskscope_compare::dir::{
    DigestOutcome, EntryType, EqualityEvidence, ErrorSide, file_digest_equal_with_cancel,
    list_recursive_for_display_with_rules, recursive_diff_with_rules,
};
use forskscope_compare::error::{IoErrorKind, Result as CoreResult};
use forskscope_ui_logic::explore::batch_announcement::{
    AnnounceTiming, BatchCounts, BatchPartKind, MIN_LIVE_REGION_AGE_BEFORE_FIRST_ANNOUNCE,
    announce_timing,
};
use forskscope_ui_logic::explore::failed_row::{classify_error_kind, classify_error_side};

use crate::i18n::t;
use crate::state::Store;
use crate::ui::view::digest_epoch::{DigestEpoch, EpochStamp};
use crate::ui::view::dir_pane::{
    FilteringExecutor, NavHistory, PathBar, SharedIgnoreRules, home_dir, navigate_to, short_name,
};
use forskscope_ui_logic::{
    AlignedRow, DirVerdict, EntryClassification, FlatRow, RowData, RowStatusKind, Tier1Action,
    Tier1Trigger, Tier2Verdict, classify_two_files, dir_verdict, mirror_target, tier2_verdict,
};

use filter::{FilterBar, rows_for_layout};
use footer::ExplorerFooter;
use tree::ExplorerTree;

// ── Shared types ──────────────────────────────────────────────────────────────

/// Default directory for an explorer pane when no directory has been persisted
/// (e.g. first boot with no saved settings).
///
/// Preference order:
/// 1. the user's home directory (the most useful starting point), then
/// 2. the process working directory, then
/// 3. the filesystem root as a last resort.
///
/// Home is preferred over the working directory because at first launch the
/// working directory is wherever the app was started from — often `/` for a
/// desktop launcher — which is not a useful place to begin browsing.
///
/// Uses [`dir_pane::home_dir`] (HOME / USERPROFILE), already used elsewhere in
/// the explorer, falling back to the working directory only if home cannot be
/// resolved.
fn default_explorer_dir() -> PathBuf {
    let home = home_dir();
    if home.as_os_str().is_empty() || home == std::path::Path::new("/") {
        std::env::current_dir().unwrap_or(home)
    } else {
        home
    }
}

/// Typed key for the digest map (RFC-059 §M2).
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum DigestKey {
    Common(PathBuf),
    RightOnly(PathBuf),
}

/// RFC-080 §5 / F77 (handoff 056): the cap on a file row's **automatic**
/// content digest — what browsing starts on its own, with no click. Deep
/// Compare, which a user opens deliberately, stays uncapped (RFC-080's
/// non-goals: it "remains the place for a full per-file report").
///
/// **Basis, measured on this machine, release build, warm page cache**
/// (`file_digest_equal_with_cancel`, two byte-identical files — the worst
/// case, since it streams to the first difference and a differing pair of
/// *any* size returns after its own metadata check, no read at all):
///
/// | pair size | time |
/// |---|---|
/// | 32 MiB | 2.7 ms |
/// | 64 MiB | ~10 ms |
/// | 128 MiB | 21.0 ms |
/// | 1 GiB | 132.0 ms |
/// | 4 GiB | 486.8 ms |
///
/// Roughly linear, ≈120 ms/GiB warm. **A cold cache or a network mount costs
/// more than this table admits** — this is a floor, not a worst case, the
/// same caveat every other measured bound in this codebase carries.
///
/// **64 MiB**, chosen to equal
/// [`forskscope_compare::job::PerformanceLimits`]'s existing
/// `large_text_threshold_bytes` default — the size at which this product
/// already treats a file as no longer casually cheap, for the diff view's
/// own prompt-before-diffing threshold. Reusing that number keeps one
/// meaning of "large" in the app rather than inventing a second; it is a
/// **separate constant, not a read of that setting** — `PerformanceLimits`
/// is persisted but never read back (F126, still open), so wiring this cap
/// to it would add an eighth inert value, not a real one. If F126 is ever
/// fixed, whether to unify the two is a decision for then, not implied now.
/// At the cap, a pair costs ≈10 ms; `DIGEST_CONCURRENCY_LIMIT` (32) bounds
/// how many can run at once, so a directory of many such pairs is bounded
/// too, not merely each pair within it.
///
/// A pair whose sizes already differ costs nothing to resolve either way —
/// [`EqualityEvidence::SizeDifferent`] is free and certain, capped or not —
/// so the cap changes exactly one case: a pair with the *same* size, at
/// least one side of it at or over this bound. That pair rests at
/// [`EqualityEvidence::MetadataMatch`] instead of being read.
const AUTO_DIGEST_CAP_BYTES: u64 = 64 * 1024 * 1024;

/// F149: the Explorer tree's own display filter, driven by the same
/// `hide_dotfiles` setting as the comparison walk — see `ignore.rs`'s module
/// doc for why the tree uses this (`DisplayFilter`, instant, zero I/O) rather
/// than the `IgnoreRules`-based `FilteringExecutor` the walk uses.
///
/// `FoldersOnly` is never selected: nothing in this product has ever had a
/// reason to hide files while keeping folders, and this setting does not
/// introduce one.
fn tree_display_filter(hide_dotfiles: bool) -> DisplayFilter {
    if hide_dotfiles {
        DisplayFilter::FilesAndFolders
    } else {
        DisplayFilter::AllIncludingHidden
    }
}

/// F74 review 072 / handoff 007 §7b: the per-entry classification,
/// extracted from the `use_effect` below so a test can drive it against
/// real directories - this is the exact call site `9f355c6` got wrong
/// (`if cp.is_dir() { DigestState::Equal }`), reachable without a
/// `VirtualDom`. Takes only plain values - no signal reads here, per the
/// extraction risk `dir_pane.rs`'s `apply_navigation` split already
/// established (keep signal reads in the closure, pass plain values in).
///
/// Emits `EqualityEvidence` (core's vocabulary), not a display state - F76's
/// two instances fall out of getting this right:
/// - a directory whose counterpart is a directory → `Unknown` (the
///   Explorer never examines directory contents; that verdict is Deep
///   Compare's job, design decision handoff 002 §2 - `RowStatusKind`
///   renders `Unknown` as `NotCompared`, never a claimed `Equal`);
/// - a directory whose counterpart is a **file**, or the mirror (a file
///   whose counterpart is a directory) → `TypeMismatch` - both sides have
///   *something* at this path, so `LeftOnly`/`RightOnly` would be false;
/// - neither a directory nor a file counterpart exists → `LeftOnly`,
///   genuinely one-sided.
fn classify_entry(rel: &Path, is_dir: bool, l_root: &Path, r_root: &Path) -> EntryClassification {
    let cp = r_root.join(rel);
    if is_dir {
        if cp.is_dir() {
            EntryClassification::Final(EqualityEvidence::Unknown)
        } else if cp.is_file() {
            EntryClassification::Final(EqualityEvidence::TypeMismatch {
                left: EntryType::Directory,
                right: EntryType::File,
            })
        } else {
            EntryClassification::Final(EqualityEvidence::LeftOnly)
        }
    } else if cp.is_dir() {
        EntryClassification::Final(EqualityEvidence::TypeMismatch {
            left: EntryType::File,
            right: EntryType::Directory,
        })
    } else if cp.is_file() {
        classify_two_files(l_root.join(rel), cp, AUTO_DIGEST_CAP_BYTES)
    } else {
        EntryClassification::Final(EqualityEvidence::LeftOnly)
    }
}

/// F76's second instance: `file_digest_equal_with_cancel`'s outcome, mapped
/// to the evidence it actually establishes. A read failure (`Err`) becomes
/// `Error`, not a fabricated `DigestDifferent` - the pre-existing defect
/// this handoff closes was asserting a verdict nothing measured. `None`
/// means "establish nothing, apply nothing" (`Cancelled` - the root change
/// that cancelled this already cleared the map).
fn classify_digest_outcome(
    outcome: CoreResult<DigestOutcome>,
    left: &Path,
    right: &Path,
) -> Option<EqualityEvidence> {
    match outcome {
        Ok(DigestOutcome::Equal) => Some(EqualityEvidence::DigestEqual),
        Ok(DigestOutcome::Different) => Some(EqualityEvidence::DigestDifferent),
        Ok(DigestOutcome::Cancelled) => None,
        Err(e) => {
            // F259: kind and side, found from the real error - never
            // guessed (ui-logic's own pure rule, so this call site stays
            // mechanical).
            let kind = classify_error_kind(&e);
            let side = classify_error_side(&e, left, right);
            Some(EqualityEvidence::Error {
                kind,
                side,
                message: e.to_string(),
            })
        }
    }
}

/// F78: applies a completed async digest result to `digest_map` only if
/// `stamp` is still current for `epoch` - a comparison spawned under one
/// pair of roots that finishes after the roots changed must not land on
/// whatever entry now occupies that key. This is required even with the
/// epoch's own cancellation token: cancellation is inherently racy (a
/// comparison can finish in the window between the root change and the
/// token being observed), so the token stops wasted work while this guard
/// stops a wrong result from reaching a live key - neither substitutes for
/// the other. Takes the map and epoch directly (not `Signal`s) so a test
/// can drive it without a Dioxus runtime - the same reason F77's
/// `apply_digest_result` took the map by value, now backed by
/// `DigestEpoch::is_current` instead of a raw generation-number compare.
fn apply_epoch_result(
    digest_map: &mut HashMap<DigestKey, EqualityEvidence>,
    key: DigestKey,
    state: EqualityEvidence,
    stamp: EpochStamp,
    epoch: &DigestEpoch,
) {
    if epoch.is_current(stamp) {
        digest_map.insert(key, state);
    }
}

/// Handoff 145 Part 3 (F256), round 3 (review 387): one round of the
/// automatic digest pass's own batch — "the automatic comparisons one
/// triggering action starts" (`batch_announcement.rs`'s own doc comment).
/// Keyed by the same `EpochStamp` every comparison in the pass is already
/// spawned under (`digest_epoch`'s own stamp, not a counter of this
/// struct's own) — so a later triggering action under a still-open epoch
/// (a folder expanded before the first wave has settled) joins the round
/// already in flight and shares its one announcement, instead of silently
/// orphaning the first wave's own announcement the way superseding it
/// outright used to. A round closes once it settles; the next comparison
/// discovered under the same epoch after that opens a fresh one. Only an
/// actual new epoch (the roots changing) forces a new round regardless of
/// whether the old one had settled — a task from that old round which
/// completes late is dropped, not counted (`settle_batch_task` checks both
/// this struct's own epoch and the root epoch's `is_current`, the same
/// two-part discipline `apply_epoch_result` uses).
#[derive(Clone, Copy, Default)]
struct AutoBatch {
    epoch: Option<EpochStamp>,
    started: u32,
    settled: u32,
    counts: BatchCounts,
}

/// Amendment point 5 (F256): which bucket a settled digest result counts
/// toward - `None` only for a value `classify_digest_outcome` never
/// produces (nothing here to misclassify a folder into: this is called
/// only from the file-pair `NeedsDigest` branch).
fn batch_part_for(evidence: &EqualityEvidence) -> Option<BatchPartKind> {
    match evidence {
        EqualityEvidence::DigestEqual => Some(BatchPartKind::Identical),
        EqualityEvidence::DigestDifferent => Some(BatchPartKind::Different),
        EqualityEvidence::Error { .. } => Some(BatchPartKind::Failed),
        _ => None,
    }
}

/// Called once per discovered file that needs a digest read, with the
/// `EpochStamp` it is about to be spawned under (the same stamp
/// `digest_epoch.begin_task()` already handed out for `apply_epoch_result`
/// — not a separate identity). Never called at all for a pass that finds
/// nothing new to compare, so such a pass starts or joins no round
/// (amendment point 3: "announced only if at least one comparison actually
/// ran"). Starts a fresh round only when none is open
/// for this epoch yet — either a genuinely new epoch, or the prior round
/// under this same epoch already settled and closed; otherwise joins the
/// round already in flight, so a later triggering action under the same
/// still-open epoch shares its announcement (review 387).
fn begin_batch_task(batch: &mut AutoBatch, stamp: EpochStamp) {
    let open_for_this_epoch = batch.epoch == Some(stamp) && batch.settled < batch.started;
    if !open_for_this_epoch {
        batch.epoch = Some(stamp);
        batch.started = 0;
        batch.settled = 0;
        batch.counts = BatchCounts::default();
    }
    batch.started += 1;
}

/// One comparison's settlement into the round it was started under
/// (amendment points 1–6). `part` is `None` for a result `batch_part_for`
/// doesn't classify (never actually produced by the `NeedsDigest` path in
/// practice, but `settled` still increments regardless - review 387: an
/// uncounted result must never leave a round stuck short of its own
/// `started` count forever, since nothing else would ever complete it).
/// Returns `None` when the result must not count at all: the round it was
/// spawned under has already been replaced by one under a newer epoch
/// (this struct's own `epoch` moved on - the round was superseded while
/// the task was still running) or the root's own epoch went stale under it
/// (checked by the caller, the same way `apply_epoch_result` is).
/// Otherwise `Some` of the round's own counts so far, the final ones only
/// once every started comparison has settled - never a partial batch, per
/// point 2.
fn settle_batch_task(
    batch: &mut AutoBatch,
    stamp: EpochStamp,
    part: Option<BatchPartKind>,
    epoch_still_current: bool,
) -> Option<BatchCounts> {
    if !epoch_still_current || batch.epoch != Some(stamp) {
        return None;
    }
    batch.settled += 1;
    match part {
        Some(BatchPartKind::Different) => batch.counts.different += 1,
        Some(BatchPartKind::Identical) => batch.counts.identical += 1,
        Some(BatchPartKind::Failed) => batch.counts.failed += 1,
        None => {}
    }
    (batch.settled >= batch.started).then_some(batch.counts)
}

/// Key of a tier-1 directory verdict (RFC-080 §5): the pair of roots it was
/// measured under and the directory's path relative to both.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Tier1Key {
    pub left_root: PathBuf,
    pub right_root: PathBuf,
    pub rel: PathBuf,
}

/// Tier-1 results. **Not** `digest_map`: every tree expand clears that map
/// wholesale, so a verdict stored there would be destroyed by an unrelated
/// toggle. This has its own invalidation — cleared when the roots change and
/// when the ignore rules do — and is never persisted.
pub type Tier1Map = HashMap<Tier1Key, EqualityEvidence>;

/// The evidence a row renders. A same-named directory pair sits at `Unknown`
/// ("directory contents not compared") in `digest_map`; if a tier-1 walk has
/// produced a result for it, that result is shown instead. Nothing else is
/// overridden — a file row, a one-sided row or a type mismatch keeps its own.
pub fn row_evidence(
    base: Option<EqualityEvidence>,
    tier1: &Tier1Map,
    l_root: &Path,
    r_root: &Path,
    rel: &Path,
) -> Option<EqualityEvidence> {
    match base {
        Some(EqualityEvidence::Unknown) => {
            let key = Tier1Key {
                left_root: l_root.to_path_buf(),
                right_root: r_root.to_path_buf(),
                rel: rel.to_path_buf(),
            };
            tier1.get(&key).cloned().or(base)
        }
        other => other,
    }
}

/// RFC-097 stage 3 §2: the distinct status kinds shown by any visible row in
/// either pane right now, each paired with the `is_dir` of the row it was
/// first seen on (`status_kind_label`'s wording differs by `is_dir` for
/// `MetadataMatch` — RFC-080 §4 — so the key must carry one to reuse the
/// row's own words, never a paraphrase). Computed from the same live
/// `digest_map`/`tier1_map` every row's own badge renders from, so the key
/// updates exactly when the rows do — it is not cached separately.
///
/// Review 207 §1: the binary check goes through `filter::is_binary_cached`
/// — the exact function and cache every row's own `bin` badge already
/// reads through — rather than a direct `file_kind::classify` of its own.
/// The earlier version re-sniffed every visible file on every Explorer
/// render (an `fs::metadata` plus a read, on the UI thread, per row, per
/// render); reading the shared cache instead means a file is read at most
/// once, ever, and the key can never disagree with the row it is counted
/// from about whether that row even shows a status glyph.
pub fn visible_status_kinds(
    rows: &[AlignedRow],
    digest_map: &HashMap<DigestKey, EqualityEvidence>,
    tier1: &Tier1Map,
    binary_enabled: bool,
    mut binary_cache: Signal<HashMap<PathBuf, bool>>,
    l_root: &Path,
    r_root: &Path,
) -> Vec<(RowStatusKind, bool)> {
    let mut note =
        |seen: &mut Vec<(RowStatusKind, bool)>, row: &RowData, base: Option<EqualityEvidence>| {
            if !row.is_dir
                && !binary_enabled
                && filter::is_binary_cached(&row.abs_path, &mut binary_cache)
            {
                return;
            }
            let evidence = row_evidence(base, tier1, l_root, r_root, &row.rel_path);
            if let Some(kind) = evidence.as_ref().map(RowStatusKind::from_evidence)
                && !seen.iter().any(|(k, _)| *k == kind)
            {
                seen.push((kind, row.is_dir));
            }
        };

    let mut seen = Vec::new();
    for (left, right) in rows {
        if let Some(row) = left {
            let base = digest_map
                .get(&DigestKey::Common(row.rel_path.clone()))
                .cloned();
            note(&mut seen, row, base);
        }
        if let Some(row) = right {
            let common = digest_map
                .get(&DigestKey::Common(row.rel_path.clone()))
                .cloned();
            let right_only = digest_map
                .get(&DigestKey::RightOnly(row.rel_path.clone()))
                .cloned();
            note(&mut seen, row, common.or(right_only));
        }
    }
    seen
}

/// The directory row a tier-1 walk would be started for: the first selected
/// directory (left pane's, then right's) whose pair `digest_map` classified as
/// an unexamined same-named pair, and which has no tier-1 result yet (a cached
/// verdict, including "no verdict", is never walked again).
fn tier1_candidate(
    selected_dirs: &[PathBuf],
    digest_map: &HashMap<DigestKey, EqualityEvidence>,
    tier1: &Tier1Map,
    l_root: &Path,
    r_root: &Path,
) -> Option<PathBuf> {
    selected_dirs.iter().find_map(|rel| {
        let unexamined = matches!(
            digest_map.get(&DigestKey::Common(rel.clone())),
            Some(EqualityEvidence::Unknown)
        );
        let key = Tier1Key {
            left_root: l_root.to_path_buf(),
            right_root: r_root.to_path_buf(),
            rel: rel.clone(),
        };
        // The in-flight row's own "Comparing…" marker is not a result: it must stay
        // the candidate, or the effect would cancel the very walk it started.
        let has_result = tier1
            .get(&key)
            .is_some_and(|e| *e != EqualityEvidence::MetadataOnly);
        (unexamined && !has_result).then(|| rel.clone())
    })
}

/// Relative paths of the selected directory rows in one pane's tree.
fn selected_dirs(tree: &DirectoryTree, root: &Path) -> Vec<PathBuf> {
    tree.visible_rows()
        .into_iter()
        .filter(|(n, _)| n.is_dir && n.is_selected)
        .filter_map(|(n, _)| n.path.strip_prefix(root).ok().map(Path::to_path_buf))
        .filter(|rel| !rel.as_os_str().is_empty())
        .collect()
}

/// What tier 1 concluded, as the evidence a row renders. `Unknown` is stored
/// too — it renders as "not compared" and, being cached, stops the selection
/// effect from walking the same row again forever.
fn verdict_evidence(verdict: DirVerdict) -> EqualityEvidence {
    match verdict {
        DirVerdict::Different => EqualityEvidence::TreeDifferent,
        DirVerdict::MetadataMatch => EqualityEvidence::MetadataMatch,
        DirVerdict::Unknown => EqualityEvidence::Unknown,
    }
}

/// What a finished tier-1 walk may apply. `None` when the walk was cancelled or
/// its epoch is no longer current: a cancelled walk returns a *partial* scan,
/// and a partial scan can read as "names and sizes match" — applying it would be
/// exactly the false result cancellation exists to prevent. Checked, not assumed
/// (the F61 pattern).
fn tier1_outcome(
    scan: &forskscope_compare::dir::RecursiveScan,
    cancelled: bool,
    epoch_current: bool,
) -> Option<EqualityEvidence> {
    if cancelled || !epoch_current {
        return None;
    }
    Some(verdict_evidence(dir_verdict(scan)))
}

/// Start the tier-1 walk for `rel` (RFC-080 §3, §5). The row shows "Comparing…"
/// while it runs. It goes through a `DigestEpoch` of its own (concurrency 1: at
/// most one walk) — the same mechanism every other comparison uses, so this adds
/// no second way to cancel. A result is applied only if the epoch is still
/// current *and* the token was not cancelled: the selection moving or the roots
/// changing both `restart()` it.
#[allow(clippy::too_many_arguments)]
fn start_tier1_walk(
    rel: PathBuf,
    l_root: PathBuf,
    r_root: PathBuf,
    rules: IgnoreRules,
    lang: crate::state::Lang,
    mut tier1_map: Signal<Tier1Map>,
    tier1_epoch: Signal<DigestEpoch>,
    mut trigger: Signal<Tier1Trigger<PathBuf>>,
    announcement: Signal<String>,
) {
    let key = Tier1Key {
        left_root: l_root.clone(),
        right_root: r_root.clone(),
        rel: rel.clone(),
    };
    tier1_map
        .write()
        .insert(key.clone(), EqualityEvidence::MetadataOnly);
    let (stamp, token, sem) = tier1_epoch.read().begin_task();
    spawn(async move {
        let _permit = sem.acquire_owned().await;
        let (left, right) = (l_root.join(&rel), r_root.join(&rel));
        let walk_token = token.clone();
        let scan = tokio::task::spawn_blocking(move || {
            list_recursive_for_display_with_rules(&left, &right, &walk_token, &rules)
        })
        .await;
        trigger.write().finished(&rel);
        // Cancelled, superseded, or the walk itself panicked: nothing was
        // established, so nothing is applied. Drop the "Comparing…" marker so a
        // later rest can walk this row again.
        let Ok(scan) = scan else {
            tier1_map.write().remove(&key);
            return;
        };
        let Some(evidence) = tier1_outcome(
            &scan,
            token.is_cancelled(),
            tier1_epoch.read().is_current(stamp),
        ) else {
            return;
        };
        let kind = forskscope_ui_logic::RowStatusKind::from_evidence(&evidence);
        tier1_map.write().insert(key, evidence);
        // Completion is announced, not silently swapped in (§6): a polite live
        // region, `role="status"`, present in the Explorer at all times.
        let label = crate::ui::view::dir_pane::status_kind_label(kind, lang, true);
        announce_tier_result(announcement, format!("{}: {}", short_name(&rel), label)).await;
    });
}

/// RFC-102 §3 shape (F242, handoff 121 — review of the Windows
/// measurement's own 0-of-3 result for the Explorer's region, the
/// previous "always mounted, set directly" shape): cleared, then set
/// after a real tick, mirroring `app.rs`'s own `PassiveLiveRegion`
/// exactly — a region updated in place with no intervening clear is the
/// shape that measurement found unreliable; clear-then-set is the one
/// `app.rs`'s own passive notice already measured 3 of 3 for. Shared by
/// all three call sites that write into the Explorer's own
/// `tier1_announcement` (tier 1, tier-2 directory verify, tier-2 file
/// verify) so the fix lives in one place, not three copies of it.
async fn announce_tier_result(mut announcement: Signal<String>, text: String) {
    announcement.set(String::new());
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    announcement.set(text);
}

/// What a tier-2 directory verdict maps to as rendered evidence — the
/// directory-row counterpart of `verdict_evidence`. `Identical` is
/// `TreeIdentical`, not `DigestEqual`: see that variant's own doc comment
/// for why a directory's tier-2 conclusion must not reuse a value that
/// claims a single file's digest was computed.
fn tier2_dir_evidence(verdict: Tier2Verdict) -> EqualityEvidence {
    match verdict {
        Tier2Verdict::Identical => EqualityEvidence::TreeIdentical,
        Tier2Verdict::Different => EqualityEvidence::TreeDifferent,
        Tier2Verdict::Unknown => EqualityEvidence::Unknown,
    }
}

/// What a finished tier-2 directory walk may apply. Same cancellation
/// discipline as `tier1_outcome` (the F61 pattern: checked, not assumed) —
/// a cancelled walk returns a partial scan, and applying it would repaint a
/// row with a verdict tier 2 never actually finished establishing.
fn tier2_dir_outcome(
    scan: &forskscope_compare::dir::RecursiveScan,
    cancelled: bool,
    epoch_current: bool,
) -> Option<EqualityEvidence> {
    if cancelled || !epoch_current {
        return None;
    }
    Some(tier2_dir_evidence(tier2_verdict(scan)))
}

/// Start a tier-2 *directory* verify for `rel` (RFC-080 §3, handoff 060):
/// user-triggered, per row, offered only on a row already at the tier-1
/// match state (§4's control). Reuses tier 1's own `DigestEpoch`
/// (concurrency 1) rather than adding a second — handoff 060 §1: "Several
/// rows may run at once... share the same bound and cancellation as
/// everything else." Not routed through `Tier1Trigger`: a verify click is
/// immediate and explicit, not a rested-on selection to debounce.
#[allow(clippy::too_many_arguments)]
fn start_tier2_dir_verify(
    rel: PathBuf,
    l_root: PathBuf,
    r_root: PathBuf,
    rules: IgnoreRules,
    lang: crate::state::Lang,
    mut tier1_map: Signal<Tier1Map>,
    tier1_epoch: Signal<DigestEpoch>,
    announcement: Signal<String>,
) {
    let key = Tier1Key {
        left_root: l_root.clone(),
        right_root: r_root.clone(),
        rel: rel.clone(),
    };
    tier1_map
        .write()
        .insert(key.clone(), EqualityEvidence::MetadataOnly);
    let (stamp, token, sem) = tier1_epoch.read().begin_task();
    spawn(async move {
        let _permit = sem.acquire_owned().await;
        let (left, right) = (l_root.join(&rel), r_root.join(&rel));
        let walk_token = token.clone();
        let scan = tokio::task::spawn_blocking(move || {
            recursive_diff_with_rules(&left, &right, &walk_token, &rules)
        })
        .await;
        // Cancelled, superseded, or the walk itself panicked: nothing was
        // established, so nothing is applied. Drop the "Comparing…" marker so
        // the row returns to the tier-1 match state it started from.
        let Ok(scan) = scan else {
            tier1_map.write().remove(&key);
            return;
        };
        let Some(evidence) = tier2_dir_outcome(
            &scan,
            token.is_cancelled(),
            tier1_epoch.read().is_current(stamp),
        ) else {
            return;
        };
        let kind = forskscope_ui_logic::RowStatusKind::from_evidence(&evidence);
        tier1_map.write().insert(key, evidence);
        // Completion is announced into the same live region tier 1 added
        // (handoff 060 §5.5: "tier 1 added the live region, so announce
        // into it").
        let label = crate::ui::view::dir_pane::status_kind_label(kind, lang, true);
        announce_tier_result(announcement, format!("{}: {}", short_name(&rel), label)).await;
    });
}

/// Start a tier-2 verify for a capped *file* pair (RFC-080 §2a, §3): forces
/// an uncapped digest read, bypassing `AUTO_DIGEST_CAP_BYTES`, on explicit
/// user request. Reuses `file_digest_equal_with_cancel` and
/// `classify_digest_outcome` exactly as the automatic under-cap path does —
/// the classification this produces (`DigestEqual`/`DigestDifferent`/
/// `Error`) is the same vocabulary either way; only the trigger and the cap
/// differ. Shares tier 1's `DigestEpoch`, not `digest_map`'s own automatic
/// one (`DIGEST_CONCURRENCY_LIMIT`), since both halves of tier 2 are the
/// same deliberate, bounded pass (handoff 060 §1).
fn start_tier2_file_verify(
    rel: PathBuf,
    l_root: PathBuf,
    r_root: PathBuf,
    lang: crate::state::Lang,
    mut digest_map: Signal<HashMap<DigestKey, EqualityEvidence>>,
    tier1_epoch: Signal<DigestEpoch>,
    announcement: Signal<String>,
) {
    let key = DigestKey::Common(rel.clone());
    digest_map
        .write()
        .insert(key.clone(), EqualityEvidence::MetadataOnly);
    let (stamp, token, sem) = tier1_epoch.read().begin_task();
    spawn(async move {
        let _permit = sem.acquire_owned().await;
        let (left, right) = (l_root.join(&rel), r_root.join(&rel));
        let file_token = token.clone();
        let (blocking_left, blocking_right) = (left.clone(), right.clone());
        let joined = tokio::task::spawn_blocking(move || {
            file_digest_equal_with_cancel(&blocking_left, &blocking_right, &file_token)
        })
        .await;
        let evidence = match joined {
            Ok(outcome) => classify_digest_outcome(outcome, &left, &right),
            // A task panic carries no std::io::Error and no side - there is
            // nothing to classify (F259: ui-logic's own rule, `Other`/
            // `NotKnown`, is the honest "nothing more is known" value, not
            // a special case here).
            Err(_) => Some(EqualityEvidence::Error {
                kind: IoErrorKind::Other,
                side: ErrorSide::NotKnown,
                message: "digest comparison task panicked".to_string(),
            }),
        };
        let Some(evidence) = evidence else {
            // Cancelled - established nothing, there is no verdict to apply.
            return;
        };
        let kind = forskscope_ui_logic::RowStatusKind::from_evidence(&evidence);
        apply_epoch_result(
            &mut digest_map.write(),
            key,
            evidence,
            stamp,
            &tier1_epoch.read(),
        );
        let label = crate::ui::view::dir_pane::status_kind_label(kind, lang, false);
        announce_tier_result(announcement, format!("{}: {}", short_name(&rel), label)).await;
    });
}

/// Start a tier-2 verify for `rel` (RFC-080 §3, handoff 060), dispatching to
/// the file or directory shape — the single entry point the "Verify" control
/// calls, so callers need not decide which of the two to invoke.
#[allow(clippy::too_many_arguments)]
fn start_tier2_verify(
    rel: PathBuf,
    is_dir: bool,
    l_root: PathBuf,
    r_root: PathBuf,
    rules: IgnoreRules,
    lang: crate::state::Lang,
    tier1_map: Signal<Tier1Map>,
    digest_map: Signal<HashMap<DigestKey, EqualityEvidence>>,
    tier1_epoch: Signal<DigestEpoch>,
    announcement: Signal<String>,
) {
    if is_dir {
        start_tier2_dir_verify(
            rel,
            l_root,
            r_root,
            rules,
            lang,
            tier1_map,
            tier1_epoch,
            announcement,
        );
    } else {
        start_tier2_file_verify(
            rel,
            l_root,
            r_root,
            lang,
            digest_map,
            tier1_epoch,
            announcement,
        );
    }
}

/// Which pane currently receives keyboard events (RFC-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusedPane {
    Left,
    Right,
}

impl FocusedPane {
    pub fn toggle(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
    pub fn is_left(self) -> bool {
        self == Self::Left
    }
    pub fn is_right(self) -> bool {
        self == Self::Right
    }
}

/// A user's pending pick in one pane.
#[derive(Clone, PartialEq, Eq)]
pub enum PickKind {
    File(PathBuf),
    Dir(PathBuf),
}

impl PickKind {
    pub fn path(&self) -> &PathBuf {
        match self {
            Self::File(p) | Self::Dir(p) => p,
        }
    }
    pub fn is_file(&self) -> bool {
        matches!(self, Self::File(_))
    }
}

/// Derived action from the current left + right picks.
#[derive(Clone, PartialEq, Eq)]
pub enum CompareAction {
    Files(PathBuf, PathBuf),
    Dirs(PathBuf, PathBuf),
    None,
}

pub fn compare_action(lp: &Option<PickKind>, rp: &Option<PickKind>) -> CompareAction {
    match (lp, rp) {
        (Some(PickKind::File(l)), Some(PickKind::File(r))) => {
            CompareAction::Files(l.clone(), r.clone())
        }
        (Some(PickKind::Dir(l)), Some(PickKind::Dir(r))) => {
            CompareAction::Dirs(l.clone(), r.clone())
        }
        _ => CompareAction::None,
    }
}

// ── Explorer root component ───────────────────────────────────────────────────

#[component]
pub fn Explorer() -> Element {
    let mut store = use_context::<Store>();
    let lang = store.lang();

    // RFC-095 §4.3: in a Flatpak without the home grant, the Explorer
    // cannot show the user's own files — the sandbox's "home" holds only
    // `.local`/`.var` — so it is replaced by this one message, never a
    // browser over that empty home. The decision itself
    // (`explorer_access`) is a pure function in `forskscope-ui-logic`,
    // tested there without a Dioxus component or a real sandbox; this
    // component only reads the real Flatpak state once and renders.
    // `flatpak().in_flatpak` is fixed for the whole process, so this
    // branch is the same on every render of this component instance,
    // and the hooks below it always run in the same order — nothing
    // here violates Dioxus's hook-ordering rule. Outside a Flatpak this
    // is always `Available`: nothing changes there. A comparison already
    // open by path (§4.3: "comparisons started with paths still open")
    // is a different tab/component, unaffected.
    let flatpak = forskscope_desktop::platform::flatpak();
    if forskscope_ui_logic::explorer_access(&flatpak)
        == forskscope_ui_logic::ExplorerAccess::HomeRequired
    {
        return rsx! {
            div { class: "explorer",
                div { class: "explorer-empty",
                    div { class: "explorer-empty-icon", "🔒" }
                    p { class: "explorer-empty-title",
                        {t(lang, "home-folder-access-needed")}
                    }
                    p { class: "explorer-empty-hint",
                        {t(
                            lang,
                            "forskscope-needs-access-to-your-home-folder-to-browse-and",
                        )}
                    }
                    p { class: "explorer-empty-hint", {t(lang, "to-restore-it-run")} }
                    code { class: "path-display",
                        "flatpak override --user --filesystem=home io.github.forskscope.forskscope"
                    }
                    p { class: "explorer-empty-hint",
                        {t(
                            lang,
                            "or-use-a-permissions-manager-such-as-flatseal-then-restart",
                        )}
                    }
                }
            }
        };
    }

    // F112: the rules the scans use are a shared handle the executors read at each
    // scan request, and a memo that changes only when the rules do. The two tree
    // effects below read the memo, so a settings change re-runs them — rebuilding
    // both trees under the new rules — without a restart or a navigation.
    let settings = store.settings;
    let ignore_rules = use_memo(move || settings.read().ignore_rules());
    let shared_rules = use_hook(|| SharedIgnoreRules::new(settings.peek().ignore_rules()));
    let binary_enabled = store.settings.read().enable_binary_comparison;
    let compact_mode = store.settings.read().explorer_compact;

    // Binary sniff cache — cleared on directory change (RFC-066).
    let mut binary_cache: Signal<HashMap<PathBuf, bool>> = use_signal(Default::default);

    // ── Left pane ─────────────────────────────────────────────────────────────
    let remember = store.settings.read().remember_explorer_dirs;
    let init_l = if remember {
        store
            .settings
            .read()
            .last_left_dir
            .clone()
            .unwrap_or_else(default_explorer_dir)
    } else {
        default_explorer_dir()
    };
    let left_dir: Signal<PathBuf> = use_signal(|| init_l.clone());
    let mut left_hist: Signal<NavHistory> = use_signal(NavHistory::default);
    use_hook(|| left_hist.write().push(init_l.clone()));

    let exec_l = Arc::new(FilteringExecutor {
        rules: shared_rules.clone(),
    });
    let mut tree_l: Signal<DirectoryTree> = use_signal(|| DirectoryTree::new(init_l.clone()));
    let scans_l = use_scan_driver(tree_l, exec_l);

    let rules_l = shared_rules.clone();
    use_effect(move || {
        // Subscribes to the rules: a change re-runs this and rebuilds the tree.
        // F149: `hide_dotfiles` is part of that same memo, so toggling it also
        // rebuilds — more than the display-only change strictly needs (the raw
        // scan is unaffected by it; see `ignore.rs`'s module doc), but it is the
        // same cost F112 already accepted for every other ignore-rule change,
        // not a new one, and the filter below applies to the fresh tree either way.
        let current_rules = ignore_rules();
        rules_l.set(current_rules.clone());
        let root = left_dir.read().cloned();
        let mut nt = DirectoryTree::new(root.clone())
            .with_filter(tree_display_filter(current_rules.hide_dotfiles));
        binary_cache.write().clear();
        if let Some(req) = nt.on_toggled(&root) {
            tree_l.set(nt);
            scans_l.send(req);
        } else {
            tree_l.set(nt);
        }
    });

    // ── Right pane ────────────────────────────────────────────────────────────
    let init_r = if remember {
        store
            .settings
            .read()
            .last_right_dir
            .clone()
            .unwrap_or_else(default_explorer_dir)
    } else {
        default_explorer_dir()
    };
    let right_dir: Signal<PathBuf> = use_signal(|| init_r.clone());
    let mut right_hist: Signal<NavHistory> = use_signal(NavHistory::default);
    use_hook(|| right_hist.write().push(init_r.clone()));

    let exec_r = Arc::new(FilteringExecutor {
        rules: shared_rules.clone(),
    });
    let mut tree_r: Signal<DirectoryTree> = use_signal(|| DirectoryTree::new(init_r.clone()));
    let scans_r = use_scan_driver(tree_r, exec_r);

    let rules_r = shared_rules.clone();
    use_effect(move || {
        let current_rules = ignore_rules();
        rules_r.set(current_rules.clone());
        let root = right_dir.read().cloned();
        let mut nt = DirectoryTree::new(root.clone())
            .with_filter(tree_display_filter(current_rules.hide_dotfiles));
        binary_cache.write().clear();
        if let Some(req) = nt.on_toggled(&root) {
            tree_r.set(nt);
            scans_r.send(req);
        } else {
            tree_r.set(nt);
        }
    });

    // ── Sync panes (F151, issue #148) ──────────────────────────────────────────
    // Not persisted, matching the filter's own open-state precedent (handoff
    // 062 §2: "the filter's open state is the local precedent - follow it
    // unless you can say why syncing differs"; it doesn't here).
    let sync_locations: Signal<bool> = use_signal(|| false);
    // Anchored model (review 139 §3): each pane's directory at the moment
    // sync was switched on. `mirror_target` always mirrors relative to these,
    // never to the other pane's live position - this is what makes it
    // unaffected by any existing divergence. `.peek()` on both reads below:
    // this effect's only tracked dependency is `sync_locations` itself, so
    // it never re-runs on an ordinary pane navigation, only on the toggle.
    let mut sync_anchors: Signal<Option<(PathBuf, PathBuf)>> = use_signal(|| None);
    use_effect(move || {
        if *sync_locations.read() {
            if sync_anchors.peek().is_none() {
                sync_anchors.set(Some((left_dir.peek().clone(), right_dir.peek().clone())));
            }
        } else {
            sync_anchors.set(None);
        }
    });
    // The last (left, right) this effect observed - comparing against it is
    // how it tells which pane just navigated. Unlike the anchors above, this
    // is only ever used to find the trigger, never to compute the mirror.
    // Resynced on every run regardless of whether sync is on, so turning sync
    // on never replays a jump the panes made while it was off.
    let mut sync_prev: Signal<(PathBuf, PathBuf)> = use_signal(|| (init_l.clone(), init_r.clone()));
    use_effect(move || {
        let l = left_dir.read().cloned();
        let r = right_dir.read().cloned();
        let (prev_l, prev_r) = sync_prev.read().clone();
        // Every write below is guarded by "would this actually change the
        // value" - never an unconditional `set`, even to the same pair this
        // effect already observed. This effect depends on `sync_prev`
        // itself; an unconditional re-write every run, including the
        // steady-state no-op case, would re-trigger it forever whether or
        // not `Signal::set` happens to skip equal values, which is not a
        // guarantee this relies on.
        if !*sync_locations.read() {
            if (l.clone(), r.clone()) != (prev_l, prev_r) {
                sync_prev.set((l, r));
            }
            return;
        }
        let Some((anchor_l, anchor_r)) = sync_anchors.read().clone() else {
            return;
        };
        let l_changed = l != prev_l;
        let r_changed = r != prev_r;
        // Exactly one side changing is what "one pane navigated" means; both
        // changing at once (e.g. the initial mount) has no single triggering
        // move to mirror, so it is left alone rather than guessed at.
        if l_changed && !r_changed {
            if let Some(target) = mirror_target(&l, &anchor_l, &anchor_r)
                && target.is_dir()
            {
                // The plain primitive, never the sync-aware wrapper some
                // future refactor might add here - mirroring a mirror would
                // recurse. There is no such wrapper today; this is why there
                // must never be one without re-deriving this guard.
                navigate_to(target.clone(), false, store, right_hist, right_dir);
                sync_prev.set((l, target));
                return;
            }
            // No counterpart (handoff 062 §2): the other pane stays where it
            // is and the mode stays on - the pair still changed (left did),
            // so this still needs recording below.
        } else if r_changed && !l_changed {
            if let Some(target) = mirror_target(&r, &anchor_r, &anchor_l)
                && target.is_dir()
            {
                navigate_to(target.clone(), true, store, left_hist, left_dir);
                sync_prev.set((target, r));
                return;
            }
        } else if !l_changed && !r_changed {
            // Steady state: recording the identical pair again would be the
            // unconditional write this effect must never make.
            return;
        }
        sync_prev.set((l, r));
    });

    // ── Digest map ────────────────────────────────────────────────────────────
    let mut digest_map: Signal<HashMap<DigestKey, EqualityEvidence>> = use_signal(HashMap::new);
    let mut digest_roots: Signal<(PathBuf, PathBuf)> =
        use_signal(|| (PathBuf::new(), PathBuf::new()));
    // F78: `digest_epoch` owns the generation guard, the cancellation
    // token, and (new for the Explorer) the concurrency bound that
    // `deep_compare.rs` already had and this view didn't - one
    // `spawn_blocking` per common file, unbounded, before this change.
    // `restart()` is called at the same place `digest_map` is cleared -
    // see the `changed` block below.
    let mut digest_epoch: Signal<DigestEpoch> =
        use_signal(|| DigestEpoch::new(forskscope_compare::DIGEST_CONCURRENCY_LIMIT));

    // RFC-080 tier 1. Its own results map (see `Tier1Map`), and its own
    // `DigestEpoch` — concurrency 1, so at most one walk in flight — restarted
    // when the selection moves as well as when the roots change. The debounce
    // is the pure state machine in `ui-logic`; this view supplies the clock and
    // the spawning.
    let mut tier1_map: Signal<Tier1Map> = use_signal(HashMap::new);
    let mut tier1_epoch: Signal<DigestEpoch> = use_signal(|| DigestEpoch::new(1));
    let mut tier1_trigger: Signal<Tier1Trigger<PathBuf>> =
        use_signal(Tier1Trigger::<PathBuf>::default);
    let tier1_announcement: Signal<String> = use_signal(String::new);
    // F256 (handoff 145 Part 3): the automatic digest pass's own batch,
    // announced through this same region (`announce_tier_result`) - never
    // a second live region. See `AutoBatch`'s own doc comment.
    let mut auto_batch: Signal<AutoBatch> = use_signal(AutoBatch::default);
    let clock = use_hook(std::time::Instant::now);

    use_effect(move || {
        let l_root = left_dir.read().cloned();
        let r_root = right_dir.read().cloned();
        if l_root.as_os_str().is_empty() || r_root.as_os_str().is_empty() {
            return;
        }

        {
            let roots = digest_roots.read();
            let changed = roots.0 != l_root || roots.1 != r_root;
            drop(roots);
            if changed {
                // Cancel outstanding comparisons under the old roots
                // before anything else observes the new ones - stops
                // wasted work for whatever hasn't finished yet.
                digest_epoch.write().restart();
                digest_map.write().clear();
                // Navigation drops tier-1 results too (§5) and stops the walk.
                tier1_epoch.write().restart();
                tier1_map.write().clear();
                tier1_trigger.write().selected(clock.elapsed(), None);
                digest_roots.set((l_root.clone(), r_root.clone()));
            }
        }

        let left_entries: Vec<(PathBuf, bool)> = tree_l
            .read()
            .visible_rows()
            .into_iter()
            .filter_map(|(n, _)| {
                let rel = n.path.strip_prefix(&l_root).ok()?.to_path_buf();
                if rel.as_os_str().is_empty() {
                    return None;
                }
                Some((rel, n.is_dir))
            })
            .collect();

        for (rel, is_dir) in left_entries {
            if digest_map
                .read()
                .contains_key(&DigestKey::Common(rel.clone()))
            {
                continue;
            }
            match classify_entry(&rel, is_dir, &l_root, &r_root) {
                EntryClassification::Final(state) => {
                    digest_map.write().insert(DigestKey::Common(rel), state);
                }
                EntryClassification::NeedsDigest {
                    left_abs,
                    right_abs,
                } => {
                    let key = rel.clone();
                    let mut dmap = digest_map;
                    dmap.write().insert(
                        DigestKey::Common(key.clone()),
                        EqualityEvidence::MetadataOnly,
                    );
                    // F78: captured now, at spawn time - the stamp this
                    // comparison belongs to, the token that can stop it if
                    // the roots change before it finishes, and the
                    // semaphore permit that bounds how many of these run
                    // at once (new for the Explorer - see digest_epoch.rs).
                    let (stamp, token, sem) = digest_epoch.read().begin_task();
                    let epoch_signal = digest_epoch;
                    begin_batch_task(&mut auto_batch.write(), stamp);
                    spawn(async move {
                        // Acquired here, inside the task, after the
                        // `begin_task()` read guard above has already been
                        // dropped - never held across an await.
                        let _permit = sem.acquire_owned().await;
                        let (blocking_left, blocking_right) = (left_abs.clone(), right_abs.clone());
                        let joined = tokio::task::spawn_blocking(move || {
                            file_digest_equal_with_cancel(&blocking_left, &blocking_right, &token)
                        })
                        .await;
                        let evidence = match joined {
                            Ok(outcome) => classify_digest_outcome(outcome, &left_abs, &right_abs),
                            // A join error (the blocking task panicked) has
                            // no real verdict either - F76's second
                            // instance applies here too: establish nothing,
                            // don't fabricate one. No std::io::Error and no
                            // side either (F259: same reasoning as the
                            // tier-2 file-verify panic path above).
                            Err(_) => Some(EqualityEvidence::Error {
                                kind: IoErrorKind::Other,
                                side: ErrorSide::NotKnown,
                                message: "digest comparison task panicked".to_string(),
                            }),
                        };
                        let Some(evidence) = evidence else {
                            // Cancelled - established nothing, there is no
                            // verdict to (conditionally or not) apply. The
                            // root change that cancelled this also cleared
                            // digest_map already.
                            return;
                        };
                        let epoch_current = epoch_signal.read().is_current(stamp);
                        apply_epoch_result(
                            &mut dmap.write(),
                            DigestKey::Common(key),
                            evidence.clone(),
                            stamp,
                            &epoch_signal.read(),
                        );
                        // F256: this comparison's own part of the batch it
                        // was spawned under - settles regardless of whether
                        // `batch_part_for` can classify it, so an
                        // unclassifiable result (never actually produced
                        // here in practice) can't leave the round stuck
                        // short forever. `settle_batch_task` itself drops
                        // it (never settles) if a newer epoch's round
                        // already replaced this one, or if the root changed
                        // under it (point 4: never announced for a stale
                        // epoch).
                        let part = batch_part_for(&evidence);
                        let to_announce =
                            settle_batch_task(&mut auto_batch.write(), stamp, part, epoch_current);
                        let Some(counts) = to_announce else { return };
                        let Some(text) =
                            crate::i18n::batch_announcement_text(lang, counts, true, true)
                        else {
                            return;
                        };
                        // Round 11 (review 395): Windows commonly missed
                        // this summary when the live region carrying it
                        // had only just entered the accessibility tree
                        // (`normal`, the commonest action, 2 of 5
                        // measured). Withhold it until the region (this
                        // component, mounted at `clock`'s own zero point)
                        // has existed at least `MIN_LIVE_REGION_AGE_...`;
                        // a batch that settles later than that posts
                        // immediately, same as before this round.
                        let settled_at = clock.elapsed();
                        let timing = announce_timing(
                            Duration::ZERO,
                            settled_at,
                            settled_at,
                            MIN_LIVE_REGION_AGE_BEFORE_FIRST_ANNOUNCE,
                        );
                        if let AnnounceTiming::WaitUntil(deadline) = timing {
                            tokio::time::sleep(deadline.saturating_sub(settled_at)).await;
                            // The existing rule (point 4): dropped if a
                            // newer epoch started during the wait.
                            if !epoch_signal.read().is_current(stamp) {
                                return;
                            }
                        }
                        announce_tier_result(tier1_announcement, text).await;
                    });
                }
            }
        }

        let r_root2 = right_dir.read().cloned();
        let l_root2 = left_dir.read().cloned();
        let right_entries: Vec<PathBuf> = tree_r
            .read()
            .visible_rows()
            .into_iter()
            .filter_map(|(n, _)| {
                let rel = n.path.strip_prefix(&r_root2).ok()?.to_path_buf();
                if rel.as_os_str().is_empty() {
                    return None;
                }
                Some(rel)
            })
            .collect();
        for rel in right_entries {
            let key = DigestKey::RightOnly(rel.clone());
            if digest_map.read().contains_key(&key) {
                continue;
            }
            if !l_root2.join(&rel).exists() {
                digest_map.write().insert(key, EqualityEvidence::RightOnly);
            }
        }
    });

    // The ignore rules changing invalidates tier-1 results (a verdict under old
    // rules is a different answer) and stops any walk.
    use_effect(move || {
        let _ = ignore_rules();
        tier1_epoch.write().restart();
        tier1_map.write().clear();
        tier1_trigger.write().selected(clock.elapsed(), None);
    });

    // ── Tier-1 trigger (RFC-080 §5, criterion 7) ──────────────────────────────
    // Runs whenever the selection, the rows or the classifications change. A row
    // starts a walk only after being rested on for `TIER1_DEBOUNCE`; passing over
    // rows starts none. Reads of `tier1_map` and the trigger are `peek`s: this
    // effect writes both, and must not subscribe to its own writes.
    let rules_for_walk = shared_rules.clone();
    use_effect(move || {
        let l_root = left_dir.read().cloned();
        let r_root = right_dir.read().cloned();
        let mut selected = selected_dirs(&tree_l.read(), &l_root);
        selected.extend(selected_dirs(&tree_r.read(), &r_root));
        let candidate = tier1_candidate(
            &selected,
            &digest_map.read(),
            &tier1_map.peek(),
            &l_root,
            &r_root,
        );
        let now = clock.elapsed();
        let action = tier1_trigger.write().selected(now, candidate);
        if let Some(Tier1Action::CancelWalk) = action {
            // The selection moved off the row being walked: stop it, and drop
            // its "Comparing…" marker so the row returns to "not compared".
            tier1_epoch.write().restart();
            tier1_map
                .write()
                .retain(|_, v| *v != EqualityEvidence::MetadataOnly);
        }
        let Some(due) = tier1_trigger.peek().due_at() else {
            return;
        };
        let delay = due.saturating_sub(now);
        let rules = rules_for_walk.clone();
        let (l, r) = (l_root, r_root);
        spawn(async move {
            tokio::time::sleep(delay + std::time::Duration::from_millis(5)).await;
            let started = tier1_trigger.write().tick(clock.elapsed());
            if let Some(rel) = started {
                start_tier1_walk(
                    rel,
                    l,
                    r,
                    rules.get(),
                    lang,
                    tier1_map,
                    tier1_epoch,
                    tier1_trigger,
                    tier1_announcement,
                );
            }
        });
    });

    // ── Filter state ──────────────────────────────────────────────────────────
    let filter_open: Signal<bool> = use_signal(|| false);
    let filter_query: Signal<String> = use_signal(String::new);
    let filter_hide_bin: Signal<bool> = use_signal(|| false);
    let filter_hide_eq: Signal<bool> = use_signal(|| false);

    // ── Picks ─────────────────────────────────────────────────────────────────
    let left_pick: Signal<Option<PickKind>> = use_signal(|| None);
    let right_pick: Signal<Option<PickKind>> = use_signal(|| None);

    let mut focused_pane: Signal<FocusedPane> = use_signal(|| FocusedPane::Left);

    use_effect(move || {
        let lp = left_pick.read();
        store.left_pick.set(
            lp.as_ref()
                .filter(|p| p.is_file())
                .map(|p| p.path().clone()),
        );
    });
    use_effect(move || {
        let rp = right_pick.read();
        store.right_pick.set(
            rp.as_ref()
                .filter(|p| p.is_file())
                .map(|p| p.path().clone()),
        );
    });

    // ── Compute rows ──────────────────────────────────────────────────────────
    let l_root_snap = left_dir.read().cloned();
    let r_root_snap = right_dir.read().cloned();

    let left_flat: Vec<FlatRow> = tree_l
        .read()
        .visible_rows()
        .into_iter()
        .filter(|(n, _)| n.path != l_root_snap)
        .map(|(n, d)| (n.path.clone(), n.is_dir, n.is_expanded, n.is_selected, d))
        .collect();
    let right_flat: Vec<FlatRow> = tree_r
        .read()
        .visible_rows()
        .into_iter()
        .filter(|(n, _)| n.path != r_root_snap)
        .map(|(n, d)| (n.path.clone(), n.is_dir, n.is_expanded, n.is_selected, d))
        .collect();

    // One row model for both layouts (handoff 071 §2): `rows_for_layout` is the only
    // place rows are built, so the order of pairing and filtering is tested through the
    // same function the app calls (review 151 §2).
    let query = filter_query.read().to_lowercase();
    let rows = rows_for_layout(
        compact_mode,
        &left_flat,
        &right_flat,
        (&l_root_snap, &r_root_snap),
        &query,
        (*filter_hide_bin.read(), *filter_hide_eq.read()),
        binary_enabled,
        &digest_map.read(),
        &mut binary_cache,
    );
    let status_key = visible_status_kinds(
        &rows,
        &digest_map.read(),
        &tier1_map.read(),
        binary_enabled,
        binary_cache,
        &l_root_snap,
        &r_root_snap,
    );

    rsx! {
        div { class: "explorer",
            div { class: "explorer-browse",

                // ── Filter bar ────────────────────────────────────────────
                // RFC-069 (0.188.0 amendment)/handoff 149: controls for the
                // whole view come first, then each pane's location, then the
                // tree — so this row renders before `explorer-path-bars`, not
                // after it. DOM order is visual order here: no CSS `order`,
                // no reversed flex.
                FilterBar { lang, filter_open, filter_query, filter_hide_bin, filter_hide_eq, sync_locations }

                // ── Path bars ─────────────────────────────────────────────
                // F185: the path bar is now also the pane-focus indicator
                // and its own focus target (RFC-061 amendment) — the
                // removed pane-root cells used to do both.
                div { class: "explorer-path-bars",
                    PathBar {
                        path: left_dir.read().cloned(),
                        can_back:    left_hist.read().can_back(),
                        can_forward: left_hist.read().can_forward(),
                        on_back:    move |_| { let p = left_hist.write().back();    if let Some(p) = p { crate::ui::view::dir_pane::navigate_to_from_history(p, true,  store, left_dir); } },
                        on_forward: move |_| { let p = left_hist.write().forward(); if let Some(p) = p { crate::ui::view::dir_pane::navigate_to_from_history(p, true,  store, left_dir); } },
                        on_navigate: move |p| crate::ui::view::dir_pane::navigate_to(p, true, store, left_hist, left_dir),
                        lang,
                        is_focused: focused_pane.read().is_left(),
                        on_focus: move |_| focused_pane.set(FocusedPane::Left),
                        side_label: t(lang, "left-pane"),
                        pane_id: "left",
                    }
                    PathBar {
                        path: right_dir.read().cloned(),
                        can_back:    right_hist.read().can_back(),
                        can_forward: right_hist.read().can_forward(),
                        on_back:    move |_| { let p = right_hist.write().back();    if let Some(p) = p { crate::ui::view::dir_pane::navigate_to_from_history(p, false, store, right_dir); } },
                        on_forward: move |_| { let p = right_hist.write().forward(); if let Some(p) = p { crate::ui::view::dir_pane::navigate_to_from_history(p, false, store, right_dir); } },
                        on_navigate: move |p| crate::ui::view::dir_pane::navigate_to(p, false, store, right_hist, right_dir),
                        lang,
                        is_focused: focused_pane.read().is_right(),
                        on_focus: move |_| focused_pane.set(FocusedPane::Right),
                        side_label: t(lang, "right-pane"),
                        pane_id: "right",
                    }
                }

                // ── Tree ──────────────────────────────────────────────────
                ExplorerTree {
                    lang, rows,
                    tree_l, tree_r, scans_l, scans_r,
                    left_dir, right_dir, left_hist, right_hist,
                    left_pick, right_pick, focused_pane,
                    digest_map, tier1_map, binary_cache, binary_enabled,
                    tier1_epoch, tier1_announcement, rules: shared_rules.get(),
                }

                // ── Footer ────────────────────────────────────────────────
                ExplorerFooter { lang, left_pick, right_pick, status_key }

                // A tier-1 result is announced, not silently swapped in (RFC-080
                // §6). The app's only other polite region is the toast, which is
                // rendered only while a toast exists — a live region has to be
                // in the page before its text changes — so this minimal one is
                // added, always present and visually hidden.
                div {
                    class: "sr-only",
                    role: "status",
                    aria_live: "polite",
                    "{tier1_announcement}"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::test_support;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("fsk-ui-explorer-f74-{tag}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    // F74 review 072: drives `classify_entry` - the real call site - against
    // two real directories that share a name and genuinely differ.
    // Confirmed to fail with the original `9f355c6` defect restored (see
    // the commit message/review request for the observed failure output).
    #[test]
    fn real_directories_with_the_same_name_and_differing_contents_are_not_compared() {
        let base = temp_dir("real-path-not-equal");
        let l_root = base.join("left");
        let r_root = base.join("right");
        std::fs::create_dir_all(l_root.join("sub")).unwrap();
        std::fs::create_dir_all(r_root.join("sub")).unwrap();
        std::fs::write(l_root.join("sub/a.txt"), "left content").unwrap();
        std::fs::write(
            r_root.join("sub/a.txt"),
            "right content, genuinely different",
        )
        .unwrap();

        let rel = std::path::PathBuf::from("sub");
        let result = classify_entry(&rel, true, &l_root, &r_root);

        assert_eq!(
            result,
            EntryClassification::Final(EqualityEvidence::Unknown),
            "a same-named directory whose contents differ must never be \
             classified Equal - see 9f355c6's original defect"
        );
    }

    // Handoff 007 §8.4: F74's behaviour must survive the refactor -
    // end-to-end, not just at `classify_entry`'s own boundary. Drives the
    // real directory-pair classification THROUGH `RowStatusKind::from_evidence`
    // and confirms the row a user would see is `NotCompared`, never a
    // claimed verdict. Falsify by temporarily reverting status.rs's
    // `Unknown => NotCompared` back to `Unknown => Computing` - the
    // assertion below then fails (confirmed; restored - see the review
    // request for the observed output, shared with §8.3's falsification
    // in status.rs since both exercise the same mapping).
    #[test]
    fn a_same_named_directory_pair_still_shows_not_compared_end_to_end() {
        let base = temp_dir("dir-pair-not-compared");
        let l_root = base.join("left");
        let r_root = base.join("right");
        std::fs::create_dir_all(l_root.join("sub")).unwrap();
        std::fs::create_dir_all(r_root.join("sub")).unwrap();

        let rel = std::path::PathBuf::from("sub");
        let evidence = match classify_entry(&rel, true, &l_root, &r_root) {
            EntryClassification::Final(e) => e,
            EntryClassification::NeedsDigest { .. } => {
                panic!("a directory pair must never need a digest")
            }
        };

        assert_eq!(
            forskscope_ui_logic::RowStatusKind::from_evidence(&evidence),
            forskscope_ui_logic::RowStatusKind::NotCompared,
            "F74: a same-named directory pair must render as not-compared, \
             never a claimed verdict"
        );
    }

    // Handoff 007 §8.1 / F76's first instance: a directory on one side and
    // a same-named FILE on the other is not "only on this side" - it exists
    // on both sides, just as different types. Falsify by restoring the old
    // `Unique`/one-sided classification (temporarily collapse the
    // `cp.is_file()` branch into the final `LeftOnly` arm) - confirmed to
    // fail; restored.
    #[test]
    fn a_directory_with_a_same_named_file_counterpart_is_a_type_mismatch_not_one_sided() {
        let base = temp_dir("type-mismatch-dir-file");
        let l_root = base.join("left");
        let r_root = base.join("right");
        std::fs::create_dir_all(l_root.join("x")).unwrap();
        std::fs::create_dir_all(&r_root).unwrap();
        std::fs::write(r_root.join("x"), "a file, not a directory").unwrap();

        let rel = std::path::PathBuf::from("x");
        let result = classify_entry(&rel, true, &l_root, &r_root);

        assert_eq!(
            result,
            EntryClassification::Final(EqualityEvidence::TypeMismatch {
                left: EntryType::Directory,
                right: EntryType::File,
            }),
            "a directory whose counterpart is a same-named file must be a \
             type mismatch, not falsely reported as present on one side only"
        );
    }

    // The mirror of the case above: a file whose counterpart is a
    // same-named directory. Same defect family, opposite sides.
    #[test]
    fn a_file_with_a_same_named_directory_counterpart_is_a_type_mismatch() {
        let base = temp_dir("type-mismatch-file-dir");
        let l_root = base.join("left");
        let r_root = base.join("right");
        std::fs::create_dir_all(&l_root).unwrap();
        std::fs::write(l_root.join("x"), "a file").unwrap();
        std::fs::create_dir_all(r_root.join("x")).unwrap();

        let rel = std::path::PathBuf::from("x");
        let result = classify_entry(&rel, false, &l_root, &r_root);

        assert_eq!(
            result,
            EntryClassification::Final(EqualityEvidence::TypeMismatch {
                left: EntryType::File,
                right: EntryType::Directory,
            })
        );
    }

    // A directory with no counterpart at all (nothing at that path on the
    // right) is genuinely one-sided - unchanged behaviour, renamed from the
    // pre-F76 `Unique` vocabulary to `LeftOnly`.
    #[test]
    fn a_directory_with_no_counterpart_at_all_is_left_only() {
        let base = temp_dir("dir-no-counterpart");
        let l_root = base.join("left");
        let r_root = base.join("right");
        std::fs::create_dir_all(l_root.join("only-here")).unwrap();
        std::fs::create_dir_all(&r_root).unwrap();

        let rel = std::path::PathBuf::from("only-here");
        let result = classify_entry(&rel, true, &l_root, &r_root);

        assert_eq!(
            result,
            EntryClassification::Final(EqualityEvidence::LeftOnly)
        );
    }

    // F77/F145 (handoff 056, handoff 060 §4): `classify_two_files`'s own
    // tests (the automatic-digest cap) now live with it in
    // `forskscope-ui-logic::explore::classify_pair` - a pure decision with
    // no Dioxus type involved, moved there per handoff 060's instruction.
    // `classify_entry`'s tests above still exercise it through this file's
    // own `classify_entry`, which calls the moved function with
    // `AUTO_DIGEST_CAP_BYTES`.

    // Handoff 007 §8.2 / F76's second instance: a failed digest comparison
    // establishes nothing and must not be reported as `Different`. Drives
    // `classify_digest_outcome` with a REAL `Err` produced by
    // `file_digest_equal_with_cancel` against a path that does not exist
    // (portable, no permission tricks needed - `fs::metadata` fails the
    // same way on every platform) rather than a hand-constructed error
    // value, so this is the real call site's output, not a synthetic
    // stand-in. Falsify by temporarily changing the `Err(e) => ...` arm to
    // `Err(_) => Some(EqualityEvidence::DigestDifferent)` - confirmed to
    // fail; restored.
    #[test]
    fn a_failed_comparison_is_reported_as_error_not_different() {
        let missing_a = std::path::Path::new("/nonexistent/fsk-explorer-f76/a");
        let missing_b = std::path::Path::new("/nonexistent/fsk-explorer-f76/b");
        let outcome = forskscope_compare::dir::file_digest_equal_with_cancel(
            missing_a,
            missing_b,
            &forskscope_compare::CancellationToken::new(),
        );
        assert!(outcome.is_err(), "a nonexistent path must fail to compare");

        let evidence = classify_digest_outcome(outcome, missing_a, missing_b);

        assert!(
            matches!(evidence, Some(EqualityEvidence::Error { .. })),
            "a failed comparison must be reported as Error, not a fabricated \
             verdict: {evidence:?}"
        );
        // F259: `fs::metadata(a)` fails first, before `b` is ever touched,
        // so the error's own path is `missing_a` - kind `NotFound`, side
        // `Left`, found from the real error, not assumed.
        assert!(
            matches!(
                evidence,
                Some(EqualityEvidence::Error {
                    kind: IoErrorKind::NotFound,
                    side: ErrorSide::Left,
                    ..
                })
            ),
            "expected NotFound on the left side: {evidence:?}"
        );
        assert!(
            !matches!(evidence, Some(EqualityEvidence::DigestDifferent)),
            "must never collapse a read failure into Different"
        );
    }

    // F78: drives `apply_epoch_result` directly against a real `HashMap`
    // and a real `DigestEpoch` - no Dioxus runtime needed, since the
    // function takes both by value/reference rather than as `Signal`s.
    // Per handoff 004 §14 (still true here): the race that makes this
    // defect *reachable* is timing-dependent, but the guard itself is
    // not - it is a plain stamp/generation comparison, tested
    // deterministically by constructing the stale case directly rather
    // than trying to race a real root change against a real spawn.
    //
    // This replaces F77's `a_stale_generation_result_does_not_mutate_the_map`
    // / `a_current_generation_result_is_applied`, which drove the removed
    // `apply_digest_result` - review 074's falsification was re-run against
    // this converted call site by temporarily short-circuiting the
    // `if epoch.is_current(stamp)` check above to always insert, and
    // confirming the first assertion below then fails; restored.
    #[test]
    fn a_stale_stamp_result_does_not_mutate_the_map() {
        let mut epoch = DigestEpoch::new(4);
        let (stale_stamp, _, _) = epoch.begin_task();
        // The roots changed after `stale_stamp` was taken.
        epoch.restart();

        let mut map: HashMap<DigestKey, EqualityEvidence> = HashMap::new();
        let key = DigestKey::Common(PathBuf::from("a.txt"));

        apply_epoch_result(
            &mut map,
            key.clone(),
            EqualityEvidence::DigestEqual,
            stale_stamp,
            &epoch,
        );

        assert!(
            !map.contains_key(&key),
            "a stale-stamp result must not mutate the map"
        );
    }

    #[test]
    fn a_current_stamp_result_is_applied() {
        let epoch = DigestEpoch::new(4);
        let (stamp, _, _) = epoch.begin_task();

        let mut map: HashMap<DigestKey, EqualityEvidence> = HashMap::new();
        let key = DigestKey::Common(PathBuf::from("a.txt"));

        apply_epoch_result(
            &mut map,
            key.clone(),
            EqualityEvidence::DigestEqual,
            stamp,
            &epoch,
        );

        assert_eq!(map.get(&key), Some(&EqualityEvidence::DigestEqual));
    }

    // ── F256: the automatic digest pass's own batch ───────────────────────────

    #[test]
    fn batch_part_for_classifies_every_digest_outcome_and_nothing_else() {
        assert_eq!(
            batch_part_for(&EqualityEvidence::DigestEqual),
            Some(BatchPartKind::Identical)
        );
        assert_eq!(
            batch_part_for(&EqualityEvidence::DigestDifferent),
            Some(BatchPartKind::Different)
        );
        assert_eq!(
            batch_part_for(&EqualityEvidence::Error {
                kind: IoErrorKind::Other,
                side: ErrorSide::NotKnown,
                message: String::new(),
            }),
            Some(BatchPartKind::Failed)
        );
        // Never reached from the `NeedsDigest` branch in practice, but a
        // value this function was never meant to classify must come back
        // `None`, not a guessed bucket.
        assert_eq!(batch_part_for(&EqualityEvidence::LeftOnly), None);
    }

    /// A run with nothing new to compare starts no round at all - `None`
    /// stays `None`, `begin_batch_task` is never called, so `started`
    /// stays 0. Exercised indirectly by every other test below, which all
    /// call `begin_batch_task` at least once; this one asserts the
    /// zero-call case explicitly.
    #[test]
    fn a_run_that_starts_nothing_leaves_the_batch_untouched() {
        let batch = AutoBatch::default();
        assert_eq!(batch.started, 0);
        assert_eq!(batch.epoch, None);
    }

    /// Several comparisons found in the same pass share one round: the
    /// first call opens the round under this epoch; later calls in the
    /// same pass reuse it (point: "a batch is one triggering action", not
    /// one comparison).
    #[test]
    fn several_comparisons_in_one_pass_share_one_round() {
        let epoch = DigestEpoch::new(4);
        let (stamp, _, _) = epoch.begin_task();
        let mut batch = AutoBatch::default();
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);
        assert_eq!(batch.started, 3);
        assert_eq!(batch.epoch, Some(stamp));
    }

    /// Review 387 (handoff 145 round 3): a later triggering action under
    /// the *same still-open* epoch — a folder expanded before the first
    /// wave has settled, say — joins the round already in flight rather
    /// than opening a competing one that would silently orphan the first
    /// wave's own announcement. Falsified by dropping the
    /// `batch.settled < batch.started` half of `begin_batch_task`'s own
    /// "already open" check (treating any epoch match as open, settled or
    /// not): this test still passes then, but the next one
    /// (`a_later_pass_under_the_same_but_already_settled_epoch_opens_a_fresh_round`)
    /// fails.
    #[test]
    fn a_later_pass_under_the_same_still_open_epoch_joins_the_round_in_flight() {
        let epoch = DigestEpoch::new(4);
        let (stamp, _, _) = epoch.begin_task();
        let mut batch = AutoBatch::default();
        // First wave: opening the pair finds two files needing a digest.
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);
        // A later pass under the *same* epoch (a folder expanded before
        // the first wave settled) finds one more.
        begin_batch_task(&mut batch, stamp);
        assert_eq!(
            batch.started, 3,
            "the later discovery must join, not reset, the round"
        );

        assert_eq!(
            settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Identical), true),
            None
        );
        assert_eq!(
            settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Identical), true),
            None
        );
        let counts = settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Different), true)
            .expect("all three comparisons from both waves complete one combined round");
        assert_eq!(
            counts,
            BatchCounts {
                identical: 2,
                different: 1,
                failed: 0,
            }
        );
    }

    /// Once a round under an epoch has fully settled (and announced), a
    /// *later* discovery under that same still-current epoch opens a fresh
    /// round rather than reopening the one that already announced —
    /// falsified by dropping the `batch.settled < batch.started` check
    /// from `begin_batch_task` entirely (always "join" on an epoch match):
    /// the fresh round's own `started` would then read 3 (1 carried over
    /// from the closed round plus 2 new) instead of 2, and its eventual
    /// counts would include the already-announced round's own comparison.
    #[test]
    fn a_later_pass_under_the_same_but_already_settled_epoch_opens_a_fresh_round() {
        let epoch = DigestEpoch::new(4);
        let (stamp, _, _) = epoch.begin_task();
        let mut batch = AutoBatch::default();

        begin_batch_task(&mut batch, stamp);
        settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Identical), true)
            .expect("the one-comparison round completes and announces");

        // A later pass under the same epoch, discovered after that round
        // already closed.
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);
        assert_eq!(
            batch.started, 2,
            "a fresh round must not carry over the closed one's count"
        );

        assert_eq!(
            settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Different), true),
            None,
            "1 of 2 in the fresh round is not yet complete"
        );
        let counts = settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Failed), true)
            .expect("the fresh round's own two comparisons complete it");
        assert_eq!(
            counts,
            BatchCounts {
                different: 1,
                failed: 1,
                ..Default::default()
            },
            "must not include the earlier, already-announced round's own count"
        );
    }

    /// Point 2 (settlement): the batch is `None` (not yet worth
    /// announcing) until every comparison it started has a result, then
    /// `Some` with the full, final counts - never a partial batch.
    #[test]
    fn a_batch_is_not_worth_announcing_until_every_comparison_has_settled() {
        let epoch = DigestEpoch::new(4);
        let (stamp, _, _) = epoch.begin_task();
        let mut batch = AutoBatch::default();
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);
        assert_eq!(batch.started, 3);

        assert_eq!(
            settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Different), true),
            None,
            "1 of 3 settled must not yet be worth announcing"
        );
        assert_eq!(
            settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Identical), true),
            None,
            "2 of 3 settled must not yet be worth announcing"
        );
        let counts = settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Failed), true)
            .expect("3 of 3 settled is a complete batch");
        assert_eq!(
            counts,
            BatchCounts {
                different: 1,
                identical: 1,
                failed: 1,
            }
        );
    }

    /// Point 4: a comparison that settles after the root's own epoch went
    /// stale must not count toward the batch at all — not even silently
    /// added to `settled` without being announced, which would let a
    /// later, still-current-looking call complete a round that in truth
    /// never finished. `epoch_still_current` reflects one shared root
    /// epoch, not a per-task coin flip, so once it goes stale every
    /// remaining comparison in the round sees it stale too: the round
    /// simply never settles, which is point 4's own "never announced",
    /// not a bug to route around.
    #[test]
    fn a_result_under_a_stale_epoch_is_dropped_not_counted() {
        let epoch = DigestEpoch::new(4);
        let (stamp, _, _) = epoch.begin_task();
        let mut batch = AutoBatch::default();
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);

        assert_eq!(
            settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Different), false),
            None,
            "a stale-epoch result must not count"
        );
        assert_eq!(batch.settled, 0, "it must not be counted as settled either");

        // The round's other comparison, settling under the same stale
        // epoch: still dropped, still never completes the round.
        assert_eq!(
            settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Identical), false),
            None,
            "the round's other comparison is under the same stale epoch too"
        );
        assert_eq!(batch.settled, 0, "a stale round never settles at all");
    }

    /// Review 387: a result `batch_part_for` doesn't classify (never
    /// actually produced by the `NeedsDigest` path in practice) still
    /// settles — `settled` increments so the round can still complete, it
    /// just adds to no bucket. Without this, a single uncounted result
    /// would leave `settled` forever behind `started`, and the round would
    /// never announce. Falsified by returning early (dropping the result
    /// entirely) instead of still incrementing `settled` for a `None`
    /// part: the round then never completes even once every comparison
    /// has a result.
    #[test]
    fn an_uncounted_result_still_settles() {
        let epoch = DigestEpoch::new(4);
        let (stamp, _, _) = epoch.begin_task();
        let mut batch = AutoBatch::default();
        begin_batch_task(&mut batch, stamp);
        begin_batch_task(&mut batch, stamp);

        assert_eq!(
            settle_batch_task(&mut batch, stamp, None, true),
            None,
            "1 of 2 settled, even uncounted, is not yet worth announcing"
        );
        let counts = settle_batch_task(&mut batch, stamp, Some(BatchPartKind::Different), true)
            .expect("the round completes once every comparison has settled, counted or not");
        assert_eq!(
            counts,
            BatchCounts {
                different: 1,
                ..Default::default()
            },
            "the uncounted result must not have landed in any bucket"
        );
    }

    /// A result spawned under a round that a genuinely new epoch (the
    /// roots changing) already replaced must not count toward the *new*
    /// round - falsified by dropping the `batch.epoch != Some(stamp)`
    /// check in `settle_batch_task`: the stray result would then complete
    /// the new round one comparison early.
    #[test]
    fn a_result_from_a_superseded_round_does_not_count_toward_the_new_one() {
        let mut epoch = DigestEpoch::new(4);
        let (stale_stamp, _, _) = epoch.begin_task();
        let mut batch = AutoBatch::default();
        begin_batch_task(&mut batch, stale_stamp);

        // The roots changed: a genuinely new epoch, not just a later pass
        // under the same one.
        epoch.restart();
        let (current_stamp, _, _) = epoch.begin_task();
        begin_batch_task(&mut batch, current_stamp);

        assert_eq!(
            settle_batch_task(
                &mut batch,
                stale_stamp,
                Some(BatchPartKind::Different),
                true
            ),
            None,
            "a result from the superseded epoch's round must not count"
        );
        assert_eq!(
            batch.settled, 0,
            "it must not be mistaken for progress on the current round"
        );

        let counts =
            settle_batch_task(&mut batch, current_stamp, Some(BatchPartKind::Failed), true)
                .expect("the current round's own single comparison completes it");
        assert_eq!(
            counts,
            BatchCounts {
                failed: 1,
                ..Default::default()
            }
        );
    }

    // ── RFC-080 tier 1 ───────────────────────────────────────────────────────
    //
    // Real temporary trees, the real fast listing (`list_recursive_for_display_*`)
    // and the real fold (`dir_verdict`) — nothing here is a helper this change
    // introduces standing in for the thing it tests. Permission-dependent tests
    // are unix-only and skip, loudly, when `chmod` has no effect (running as root).

    use forskscope_compare::CancellationToken;
    use forskscope_compare::dir::RecursiveScan;

    fn tier1_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("fsk-tier1-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("l")).unwrap();
        std::fs::create_dir_all(d.join("r")).unwrap();
        d
    }

    fn write(base: &Path, rel: &str, content: &str) {
        let p = base.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, content).unwrap();
    }

    fn walk(l: &Path, r: &Path) -> RecursiveScan {
        list_recursive_for_display_with_rules(
            l,
            r,
            &CancellationToken::new(),
            &IgnoreRules::default(),
        )
    }

    fn verdict(l: &Path, r: &Path) -> DirVerdict {
        dir_verdict(&walk(l, r))
    }

    /// Criterion 1: differing only in a file's **size** is `Different`.
    #[test]
    fn a_pair_differing_only_in_a_files_size_is_different() {
        let b = tier1_dir("size");
        write(&b.join("l"), "d/a.txt", "one");
        write(&b.join("r"), "d/a.txt", "three");
        write(&b.join("l"), "same.txt", "s");
        write(&b.join("r"), "same.txt", "s");
        assert_eq!(verdict(&b.join("l"), &b.join("r")), DirVerdict::Different);
        let _ = std::fs::remove_dir_all(&b);
    }

    /// Criteria 2 and 3 (tier-1 halves), and the proof that **no contents are
    /// read**: the trees hold a file whose contents differ at identical size, and
    /// the verdict does not move. Were contents read, this would be `Different`.
    #[test]
    fn contents_that_differ_at_identical_size_are_a_metadata_match_never_different() {
        let b = tier1_dir("samesize");
        write(&b.join("l"), "a.txt", "abcdef");
        write(&b.join("r"), "a.txt", "abcdeX"); // one character, same size
        write(&b.join("l"), "sub/b.txt", "same");
        write(&b.join("r"), "sub/b.txt", "same");
        let v = verdict(&b.join("l"), &b.join("r"));
        assert_eq!(v, DirVerdict::MetadataMatch);
        // ... and it is not equality, on any of the ways a row could read it.
        let evidence = verdict_evidence(v);
        assert!(!evidence.is_equal());
        let kind = forskscope_ui_logic::RowStatusKind::from_evidence(&evidence);
        assert_eq!(kind, forskscope_ui_logic::RowStatusKind::MetadataMatch);
        assert_ne!(kind, forskscope_ui_logic::RowStatusKind::Equal);
        let _ = std::fs::remove_dir_all(&b);
    }

    /// Criterion 3: an identical pair is a tier-1 match, **never `Identical`** from
    /// tier 1 alone.
    #[test]
    fn an_identical_pair_is_a_metadata_match_never_identical() {
        let b = tier1_dir("identical");
        for side in ["l", "r"] {
            write(&b.join(side), "a.txt", "same");
            write(&b.join(side), "d/b.txt", "same too");
        }
        let v = verdict(&b.join("l"), &b.join("r"));
        assert_eq!(v, DirVerdict::MetadataMatch);
        assert!(!verdict_evidence(v).is_equal());
        let _ = std::fs::remove_dir_all(&b);
    }

    /// F149: tier 1's verdict follows `hide_dotfiles`, both ways, through the
    /// same `IgnoreRules` mechanism the Explorer's own scan and Deep Compare
    /// use — not a parallel one. A pair differing only in a dotfile is
    /// `Different` by default (issue #146's contradiction: core's walk saw it,
    /// so tier 1 did too) and `MetadataMatch` once hidden entries are excluded,
    /// which is also the fix for that contradiction, one level up.
    #[test]
    fn tier_1s_verdict_follows_hide_dotfiles_both_ways() {
        let b = tier1_dir("hide-dotfiles");
        write(&b.join("l"), "keep.txt", "same");
        write(&b.join("r"), "keep.txt", "same");
        write(&b.join("l"), ".foo/x.txt", "hi");

        let t = CancellationToken::new();
        let shown = list_recursive_for_display_with_rules(
            &b.join("l"),
            &b.join("r"),
            &t,
            &IgnoreRules::default(),
        );
        assert_eq!(
            dir_verdict(&shown),
            DirVerdict::Different,
            "shown by default"
        );

        let hidden = IgnoreRules {
            hide_dotfiles: true,
            ..Default::default()
        };
        let excluded =
            list_recursive_for_display_with_rules(&b.join("l"), &b.join("r"), &t, &hidden);
        assert_eq!(
            dir_verdict(&excluded),
            DirVerdict::MetadataMatch,
            "excluded once hide_dotfiles is set"
        );
        let _ = std::fs::remove_dir_all(&b);
    }

    /// The "no reads" proof, stronger: a file with **no read permission** and the
    /// same size on both sides. Reading its contents would fail; the metadata-only
    /// listing does not, so the verdict is still a match.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_file_is_never_opened_by_tier_1() {
        use std::os::unix::fs::PermissionsExt;
        let b = tier1_dir("noread");
        write(&b.join("l"), "secret.bin", "0123456789");
        write(&b.join("r"), "secret.bin", "abcdefghij");
        let f = b.join("l/secret.bin");
        let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o000));
        if std::fs::read(&f).is_ok() {
            test_support::permission_guard_failed();
            return;
        }
        let v = verdict(&b.join("l"), &b.join("r"));
        let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644));
        let _ = std::fs::remove_dir_all(&b);
        assert_eq!(v, DirVerdict::MetadataMatch, "a read would have failed");
    }

    /// Criterion 4: an unreadable **subdirectory** and an unreadable **root** are
    /// `Unknown` — neither a verdict nor a tier-1 match.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_subdirectory_and_an_unreadable_root_are_unknown() {
        use std::os::unix::fs::PermissionsExt;
        let b = tier1_dir("unreadable");
        for side in ["l", "r"] {
            write(&b.join(side), "ok.txt", "same");
            write(&b.join(side), "locked/x.txt", "same");
        }
        let locked = b.join("l/locked");
        let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000));
        if std::fs::read_dir(&locked).is_ok() {
            test_support::permission_guard_failed();
            return;
        }
        let sub = verdict(&b.join("l"), &b.join("r"));
        let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755));

        let root = b.join("r");
        let _ = std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o000));
        // F143 (handoff 063 §1): this used to fold "chmod had no effect" into
        // `None` and let the final `assert_eq!` fail on that by coincidence -
        // explicit now, same as the subdirectory guard just above, so a root
        // run reports why rather than leaving a mismatched `Option` to explain
        // itself.
        if std::fs::read_dir(&root).is_ok() {
            test_support::permission_guard_failed();
            let _ = std::fs::remove_dir_all(&b);
            return;
        }
        let root_verdict = verdict(&b.join("l"), &root);
        let _ = std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::remove_dir_all(&b);

        assert_eq!(sub, DirVerdict::Unknown, "an unreadable subdirectory");
        assert_eq!(root_verdict, DirVerdict::Unknown, "an unreadable root");
    }

    /// Criterion 8: a symlink on either side is `Unknown`, not a verdict.
    #[cfg(unix)]
    #[test]
    fn a_symlink_on_either_side_is_unknown() {
        let b = tier1_dir("symlink");
        write(&b.join("l"), "a.txt", "same");
        write(&b.join("r"), "a.txt", "same");
        write(&b.join("l"), "target.txt", "t");
        write(&b.join("r"), "target.txt", "t");
        std::os::unix::fs::symlink(b.join("l/target.txt"), b.join("l/link")).unwrap();
        write(&b.join("r"), "link", "a regular file of the same name");
        assert_eq!(verdict(&b.join("l"), &b.join("r")), DirVerdict::Unknown);
        assert_eq!(verdict(&b.join("r"), &b.join("l")), DirVerdict::Unknown);
        let _ = std::fs::remove_dir_all(&b);
    }

    /// Criterion 5, the applying half: a walk whose token was cancelled returns a
    /// **partial** scan, and applying it would show a false result. The outcome is
    /// `None` when cancelled or superseded, however the scan reads. Falsify by
    /// dropping the `cancelled` test in `tier1_outcome`: the first assertion fails.
    #[test]
    fn a_cancelled_or_superseded_walk_applies_nothing() {
        let b = tier1_dir("cancel");
        write(&b.join("l"), "a.txt", "same");
        write(&b.join("r"), "a.txt", "same");
        // A walk cancelled up front returns whatever it had — here, an empty scan,
        // which would fold to a match.
        let token = CancellationToken::new();
        token.cancel();
        let partial = list_recursive_for_display_with_rules(
            &b.join("l"),
            &b.join("r"),
            &token,
            &IgnoreRules::default(),
        );
        assert_eq!(
            dir_verdict(&partial),
            DirVerdict::MetadataMatch,
            "the premise"
        );
        assert_eq!(tier1_outcome(&partial, token.is_cancelled(), true), None);
        assert_eq!(tier1_outcome(&partial, false, false), None, "superseded");
        assert!(tier1_outcome(&partial, false, true).is_some());
        let _ = std::fs::remove_dir_all(&b);
    }

    /// Criterion 5, the cancelling half — the token is *observed*, not assumed:
    /// the protocol the trigger effect follows (a selection that moves off the
    /// walked row returns `CancelWalk`, and the view `restart()`s the epoch) really
    /// cancels the token the walk was handed and outdates its stamp.
    #[test]
    fn the_selection_moving_cancels_the_token_the_walk_was_given() {
        let mut trigger: Tier1Trigger<PathBuf> = Tier1Trigger::default();
        let mut epoch = DigestEpoch::new(1);
        let t0 = std::time::Duration::ZERO;
        trigger.selected(t0, Some(PathBuf::from("a")));
        assert_eq!(
            trigger.tick(forskscope_ui_logic::TIER1_DEBOUNCE),
            Some(PathBuf::from("a"))
        );
        let (stamp, token, _) = epoch.begin_task();
        assert!(!token.is_cancelled());

        if let Some(Tier1Action::CancelWalk) = trigger.selected(t0, Some(PathBuf::from("b"))) {
            epoch.restart();
        }
        assert!(
            token.is_cancelled(),
            "the walk's token must observe the cancellation"
        );
        assert!(!epoch.is_current(stamp), "and its result must be outdated");
    }

    // The candidate: only an unexamined same-named directory pair that has no
    // result yet, and the in-flight row keeps being one (or the effect would
    // cancel the walk it started); a cached "no verdict" is never walked again.
    #[test]
    fn only_an_unexamined_directory_pair_without_a_result_is_a_candidate() {
        let (l, r) = (PathBuf::from("/l"), PathBuf::from("/r"));
        let dir = PathBuf::from("d");
        let key = || Tier1Key {
            left_root: l.clone(),
            right_root: r.clone(),
            rel: dir.clone(),
        };
        let digest = |e: EqualityEvidence| {
            let mut m = HashMap::new();
            m.insert(DigestKey::Common(dir.clone()), e);
            m
        };
        let unexamined = digest(EqualityEvidence::Unknown);
        let sel = [dir.clone()];

        assert_eq!(
            tier1_candidate(&sel, &unexamined, &HashMap::new(), &l, &r),
            Some(dir.clone())
        );
        // Not an unexamined directory pair: a file digest, a type mismatch, nothing.
        for other in [
            EqualityEvidence::DigestEqual,
            EqualityEvidence::MetadataOnly,
            EqualityEvidence::LeftOnly,
        ] {
            assert_eq!(
                tier1_candidate(&sel, &digest(other), &HashMap::new(), &l, &r),
                None
            );
        }
        assert_eq!(
            tier1_candidate(&sel, &HashMap::new(), &HashMap::new(), &l, &r),
            None
        );
        // The in-flight marker keeps it a candidate; any result, including "no
        // verdict", ends it.
        let mut cache = HashMap::new();
        cache.insert(key(), EqualityEvidence::MetadataOnly);
        assert_eq!(
            tier1_candidate(&sel, &unexamined, &cache, &l, &r),
            Some(dir.clone())
        );
        for done in [
            EqualityEvidence::TreeDifferent,
            EqualityEvidence::MetadataMatch,
            EqualityEvidence::Unknown,
        ] {
            cache.insert(key(), done);
            assert_eq!(tier1_candidate(&sel, &unexamined, &cache, &l, &r), None);
        }
    }

    /// A result overrides only the unexamined-directory state, and only under the
    /// roots it was measured for.
    #[test]
    fn a_tier_1_result_overrides_only_the_unexamined_directory_state_under_its_roots() {
        let (l, r) = (PathBuf::from("/l"), PathBuf::from("/r"));
        let rel = PathBuf::from("d");
        let mut cache = HashMap::new();
        cache.insert(
            Tier1Key {
                left_root: l.clone(),
                right_root: r.clone(),
                rel: rel.clone(),
            },
            EqualityEvidence::MetadataMatch,
        );
        let unknown = Some(EqualityEvidence::Unknown);
        assert_eq!(
            row_evidence(unknown.clone(), &cache, &l, &r, &rel),
            Some(EqualityEvidence::MetadataMatch)
        );
        // Other roots (navigation): not shown.
        assert_eq!(
            row_evidence(unknown, &cache, &PathBuf::from("/elsewhere"), &r, &rel),
            Some(EqualityEvidence::Unknown)
        );
        // A file's digest verdict, or a one-sided row, is never overridden.
        for base in [
            Some(EqualityEvidence::DigestEqual),
            Some(EqualityEvidence::LeftOnly),
            None,
        ] {
            assert_eq!(row_evidence(base.clone(), &cache, &l, &r, &rel), base);
        }
    }

    // ── RFC-080 tier 2 (handoff 060) ─────────────────────────────────────────
    //
    // Real temporary trees, the real full walk (`recursive_diff_with_rules`) and
    // the real fold (`tier2_verdict`) — the same discipline tier 1's own tests
    // above follow, and for the same reason: nothing here is a helper this
    // change introduces standing in for the thing it tests.

    fn verify(l: &Path, r: &Path) -> Tier2Verdict {
        tier2_verdict(&recursive_diff_with_rules(
            l,
            r,
            &CancellationToken::new(),
            &IgnoreRules::default(),
        ))
    }

    /// Criterion 2, end to end: a pair differing only in content at identical
    /// size reads at the tier-1 match state after tier 1 (proven again here,
    /// not assumed) and `Different` after tier 2 actually reads the bytes.
    #[test]
    fn criterion_2_same_size_different_content_is_a_tier_1_match_then_different() {
        let b = tier1_dir("tier2-criterion-2");
        write(&b.join("l"), "a.txt", "abcdef");
        write(&b.join("r"), "a.txt", "abcdeX"); // one character, same size
        assert_eq!(
            verdict(&b.join("l"), &b.join("r")),
            DirVerdict::MetadataMatch,
            "tier 1: no contents read, so this is as far as it gets"
        );
        assert_eq!(
            verify(&b.join("l"), &b.join("r")),
            Tier2Verdict::Different,
            "tier 2: the bytes are actually read, and they differ"
        );
        let _ = std::fs::remove_dir_all(&b);
    }

    /// Criterion 3, end to end, and its permanent clause: an identical pair is
    /// a tier-1 match after tier 1 and `Identical` after tier 2 — and tier 1's
    /// own evidence mapping (`verdict_evidence`) can **never** produce
    /// `TreeIdentical` for any `DirVerdict` it is given, which this checks
    /// exhaustively over the enum rather than only the one case the
    /// directories happen to produce. `DirVerdict` itself has no `Identical`
    /// variant to begin with — a type-level guarantee this test also exercises
    /// at the value level, so a future refactor that widened the enum would
    /// still be caught here.
    #[test]
    fn criterion_3_identical_pair_is_a_tier_1_match_then_identical_never_from_tier_1_alone() {
        let b = tier1_dir("tier2-criterion-3");
        for side in ["l", "r"] {
            write(&b.join(side), "a.txt", "same");
            write(&b.join(side), "d/b.txt", "same too");
        }
        assert_eq!(
            verdict(&b.join("l"), &b.join("r")),
            DirVerdict::MetadataMatch,
            "tier 1: names and sizes match, nothing read"
        );
        assert_eq!(
            verify(&b.join("l"), &b.join("r")),
            Tier2Verdict::Identical,
            "tier 2: every file was actually read and matched"
        );
        for v in [
            DirVerdict::Different,
            DirVerdict::MetadataMatch,
            DirVerdict::Unknown,
        ] {
            assert_ne!(
                verdict_evidence(v),
                EqualityEvidence::TreeIdentical,
                "{v:?}: tier 1's own mapping must never claim identity"
            );
        }
        let _ = std::fs::remove_dir_all(&b);
    }

    /// Tier 2's directory fold reaches `RowStatusKind::Equal` through
    /// `TreeIdentical`, not a value a file row also produces by coincidence —
    /// `tier2_dir_evidence` is the one place that mapping happens, so this
    /// pins it directly rather than only through the end-to-end test above.
    #[test]
    fn tier2_dir_evidence_maps_identical_to_tree_identical_and_different_to_tree_different() {
        assert_eq!(
            tier2_dir_evidence(Tier2Verdict::Identical),
            EqualityEvidence::TreeIdentical
        );
        assert_eq!(
            tier2_dir_evidence(Tier2Verdict::Different),
            EqualityEvidence::TreeDifferent
        );
        assert_eq!(
            tier2_dir_evidence(Tier2Verdict::Unknown),
            EqualityEvidence::Unknown
        );
    }

    /// Criterion 5 (tier 2's half), the applying side — same discipline as
    /// `a_cancelled_or_superseded_walk_applies_nothing` above: a cancelled
    /// walk returns a partial scan that can read as fully equal, and applying
    /// it would show an identity tier 2 never actually established.
    #[test]
    fn a_cancelled_or_superseded_tier_2_walk_applies_nothing() {
        let b = tier1_dir("tier2-cancel");
        write(&b.join("l"), "a.txt", "same");
        write(&b.join("r"), "a.txt", "same");
        let token = CancellationToken::new();
        token.cancel();
        let partial =
            recursive_diff_with_rules(&b.join("l"), &b.join("r"), &token, &IgnoreRules::default());
        assert_eq!(
            tier2_verdict(&partial),
            Tier2Verdict::Identical,
            "the premise: a cancelled-up-front walk returns an empty, falsely-identical scan"
        );
        assert_eq!(
            tier2_dir_outcome(&partial, token.is_cancelled(), true),
            None
        );
        assert_eq!(
            tier2_dir_outcome(&partial, false, false),
            None,
            "superseded"
        );
        assert!(tier2_dir_outcome(&partial, false, true).is_some());
        let _ = std::fs::remove_dir_all(&b);
    }

    // `start_tier2_verify`/`start_tier2_dir_verify`/`start_tier2_file_verify`
    // themselves call `spawn`, which needs a live component scope `with_test_store`'s
    // `in_runtime` does not provide (same reason `start_tier1_walk` above has
    // no direct unit test either) - their pure decisions
    // (`tier2_dir_evidence`, `tier2_dir_outcome`) are tested above instead,
    // and the dispatch itself is checked in the real app (review request).

    // ── visible_status_kinds (RFC-097 stage 3 §2) ─────────────────────────────

    fn row(rel: &str, is_dir: bool) -> RowData {
        RowData {
            abs_path: std::path::PathBuf::from("/does/not/exist").join(rel),
            rel_path: std::path::PathBuf::from(rel),
            is_dir,
            is_expanded: false,
            is_selected: false,
            depth: 0,
        }
    }

    /// A fresh, empty `binary_cache` signal - every `visible_status_kinds`
    /// test needs one, and review 207 §1's fix means that can no longer be
    /// a plain function parameter the caller skips past; it needs a live
    /// scope to construct (`use_signal`), hence `with_test_store`.
    fn empty_binary_cache() -> Signal<HashMap<PathBuf, bool>> {
        Signal::new_in_scope(HashMap::new(), ScopeId::ROOT)
    }

    // Falsify by changing the dedup check from `!seen.iter().any(...)` to
    // always pushing: this then fails on the duplicate `Equal` row (confirmed;
    // restored).
    #[test]
    fn each_distinct_kind_is_listed_once_in_first_seen_order() {
        crate::state::with_test_store(|_store| {
            let l_root = std::path::PathBuf::from("/l");
            let r_root = std::path::PathBuf::from("/r");
            let mut digest_map = HashMap::new();
            digest_map.insert(
                DigestKey::Common(std::path::PathBuf::from("a.txt")),
                EqualityEvidence::DigestEqual,
            );
            digest_map.insert(
                DigestKey::Common(std::path::PathBuf::from("b.txt")),
                EqualityEvidence::DigestDifferent,
            );
            digest_map.insert(
                DigestKey::Common(std::path::PathBuf::from("c.txt")),
                EqualityEvidence::DigestEqual, // same kind as a.txt - must not repeat
            );
            digest_map.insert(
                DigestKey::RightOnly(std::path::PathBuf::from("d.txt")),
                EqualityEvidence::RightOnly,
            );
            let rows: Vec<AlignedRow> = vec![
                (Some(row("a.txt", false)), None),
                (Some(row("b.txt", false)), None),
                (Some(row("c.txt", false)), None),
                (None, Some(row("d.txt", false))),
            ];

            let kinds = visible_status_kinds(
                &rows,
                &digest_map,
                &Tier1Map::new(),
                /* binary_enabled */ true,
                empty_binary_cache(),
                &l_root,
                &r_root,
            );

            assert_eq!(
                kinds,
                vec![
                    (RowStatusKind::Equal, false),
                    (RowStatusKind::Different, false),
                    (RowStatusKind::RightOnly, false),
                ],
                "the repeated Equal (c.txt) must not add a second entry, and \
                 order must follow first appearance"
            );
        });
    }

    // Falsify by dropping the `!row.is_dir && !binary_enabled` guard's
    // cache check (always `false`): the blocked file then wrongly appears
    // in the key (confirmed; restored).
    #[test]
    fn a_binary_blocked_file_contributes_no_entry() {
        crate::state::with_test_store(|_store| {
            let base = temp_dir("status-key-binary-blocked");
            let path = base.join("bin.dat");
            // A NUL byte is enough for `file_kind::classify` to call this binary.
            std::fs::write(&path, [0u8, 1, 2, 3]).unwrap();

            let mut digest_map = HashMap::new();
            digest_map.insert(
                DigestKey::Common(std::path::PathBuf::from("bin.dat")),
                EqualityEvidence::DigestDifferent,
            );
            let rows: Vec<AlignedRow> = vec![(
                Some(RowData {
                    abs_path: path.clone(),
                    rel_path: std::path::PathBuf::from("bin.dat"),
                    is_dir: false,
                    is_expanded: false,
                    is_selected: false,
                    depth: 0,
                }),
                None,
            )];

            let blocked = visible_status_kinds(
                &rows,
                &digest_map,
                &Tier1Map::new(),
                /* binary_enabled */ false,
                empty_binary_cache(),
                &base,
                &base,
            );
            assert_eq!(
                blocked,
                Vec::new(),
                "a row rendering the \"bin\" badge must contribute no status glyph"
            );

            let allowed = visible_status_kinds(
                &rows,
                &digest_map,
                &Tier1Map::new(),
                /* binary_enabled */ true,
                empty_binary_cache(),
                &base,
                &base,
            );
            assert_eq!(
                allowed,
                vec![(RowStatusKind::Different, false)],
                "once binary comparison is enabled, the same row's status is shown"
            );

            let _ = std::fs::remove_dir_all(&base);
        });
    }

    // Review 207 §1: the key must read the *same* cache the rows fill
    // (`filter::is_binary_cached`), never re-sniff on its own - so a
    // second call for the same rows reads no file. Falsify by reverting to
    // a direct `file_kind::classify` call: deleting the file between the
    // two calls then makes the second call's "is it binary" read fail
    // (`classify` on a missing path returns `FileKind::Missing`, not
    // `Binary`), wrongly un-blocking the row - this test then fails.
    #[test]
    fn a_binary_file_is_read_at_most_once_across_repeated_calls() {
        crate::state::with_test_store(|_store| {
            let base = temp_dir("status-key-binary-cached-once");
            let path = base.join("bin.dat");
            std::fs::write(&path, [0u8, 1, 2, 3]).unwrap();

            let mut digest_map = HashMap::new();
            digest_map.insert(
                DigestKey::Common(std::path::PathBuf::from("bin.dat")),
                EqualityEvidence::DigestDifferent,
            );
            let rows: Vec<AlignedRow> = vec![(
                Some(RowData {
                    abs_path: path.clone(),
                    rel_path: std::path::PathBuf::from("bin.dat"),
                    is_dir: false,
                    is_expanded: false,
                    is_selected: false,
                    depth: 0,
                }),
                None,
            )];
            let binary_cache = empty_binary_cache();

            let first = visible_status_kinds(
                &rows,
                &digest_map,
                &Tier1Map::new(),
                false,
                binary_cache,
                &base,
                &base,
            );
            assert_eq!(first, Vec::new(), "blocked on the first call");

            // The file is gone, so a fresh sniff would no longer see it as
            // binary at all (`classify` reads `FileKind::Missing` for an
            // absent path) - the cached answer must still be used.
            std::fs::remove_file(&path).unwrap();

            let second = visible_status_kinds(
                &rows,
                &digest_map,
                &Tier1Map::new(),
                false,
                binary_cache,
                &base,
                &base,
            );
            assert_eq!(
                second,
                Vec::new(),
                "the cached verdict must survive the file's removal - a second \
                 call must not re-read it"
            );

            let _ = std::fs::remove_dir_all(&base);
        });
    }

    // Falsify by hard-coding `is_dir: false` when pushing into `seen`: the
    // directory's `MetadataMatch` row then reads with the file-form wording
    // ("Size matches…") instead of the directory-form one — this surfaces
    // in `footer.rs`, not here, but the `bool` this test checks is exactly
    // what that wording is chosen from (confirmed; restored).
    #[test]
    fn metadata_match_keeps_the_is_dir_it_was_first_seen_on() {
        crate::state::with_test_store(|_store| {
            let l_root = std::path::PathBuf::from("/l");
            let r_root = std::path::PathBuf::from("/r");
            let mut digest_map = HashMap::new();
            digest_map.insert(
                DigestKey::Common(std::path::PathBuf::from("sub")),
                EqualityEvidence::MetadataMatch,
            );
            let rows: Vec<AlignedRow> = vec![(Some(row("sub", true)), None)];

            let kinds = visible_status_kinds(
                &rows,
                &digest_map,
                &Tier1Map::new(),
                true,
                empty_binary_cache(),
                &l_root,
                &r_root,
            );

            assert_eq!(kinds, vec![(RowStatusKind::MetadataMatch, true)]);
        });
    }
}
