//! Recursive directory comparison with incremental digest progress (RFC-037, RFC-038, RFC-040).
//!
//! Phase 1 (fast): `list_recursive_for_display_with_cancel` walks both trees;
//! common files get `RecStatus::Computing`.  Phase 2: per-file digest tasks
//! update entries in-place so the table refreshes as results arrive. Both
//! phases share one `DigestEpoch` (F78) — a root change cancels and
//! supersedes whichever phase is in flight.

use std::path::{Path, PathBuf};

use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;

use forskscope_compare::IgnoreRules;
use forskscope_compare::dir::{
    DigestOutcome, ErrorSide, RecEntry, RecStatus, file_digest_equal_with_cancel,
    list_recursive_for_display_with_rules,
};
use forskscope_ui_logic::explore::failed_row::{
    classify_error_kind, classify_error_side, failed_row_catalog_id, side_catalog_id,
};
use forskscope_ui_logic::{DeepCompareSummary, DeepFilter, apply_filter};

use crate::i18n::{t, tf};
use crate::keyboard::focus_handle;
use crate::state::{DirOp, Lang, Modal, Store, open_compare};
use crate::ui::view::BidiText;
use crate::ui::view::digest_epoch::{DigestEpoch, EpochStamp};

/// The export buttons' tooltip, distinguishing the two disabled reasons
/// review 174 §2b asks for: a cancelled *listing* ("nothing to export at
/// all, compare again") reads differently from an ordinary in-progress
/// comparison ("wait, or stop the comparison"). `enabled_text` is the key
/// to show once the button is not disabled at all.
fn export_disabled_tooltip(
    disabled: bool,
    listing_cancelled: bool,
    lang: Lang,
    enabled_text: &'static str,
) -> String {
    if !disabled {
        t(lang, enabled_text)
    } else if listing_cancelled {
        t(lang, "compare-again-then-export")
    } else {
        t(lang, "finish-comparing-or-cancel-before-exporting")
    }
}

/// Review 174 §2b: which phase, if any, a user-initiated Cancel stopped —
/// not merely whether one happened. See `DeepCompareView`'s `cancel_state`
/// field doc for why phase matters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CancelState {
    None,
    /// Cancel landed during phase 1 (the listing walk) - `entries` is
    /// empty or partial, never exportable.
    DuringListing,
    /// Cancel landed during phase 2 (digest) - the listing finished;
    /// unfinished rows are "Not compared", but the rest is real and
    /// exportable.
    DuringDigest,
}

/// Review 174 §2b, the state-level rule: a phase-1 (listing) cancel is
/// never exportable — `entries` is empty or partial, and `is_scan`/
/// `in_flight` both read `false` once it returns (phase 1 never reaches
/// the line that sets `total_common`), so without this special case the
/// export buttons would read "nothing in progress" and happily write a
/// report of an incomplete tree. A phase-2 (digest) cancel is always
/// exportable, overriding `in_flight`'s own stale-`true` reading (nothing
/// ever makes `done` reach `tc` for rows a cancel left unfinished).
fn export_disabled(state: CancelState, is_scan: bool, in_flight: bool) -> bool {
    match state {
        CancelState::DuringListing => true,
        CancelState::DuringDigest => false,
        CancelState::None => is_scan || in_flight,
    }
}

/// Review 174 §2a, the state-level rule: a `Computing` row reads "still
/// comparing" only while something genuinely still is — never once any
/// cancel has landed, even a phase-2 one that leaves the rest of the
/// result real and exportable.
fn row_in_progress(state: CancelState, in_flight: bool) -> bool {
    in_flight && state == CancelState::None
}

/// RFC-097 stage 3 §3: "the first row is selected when the list appears,
/// and again whenever a filter change removes the selected row." `current`
/// is kept as long as it is still in `visible`; otherwise the first visible
/// row takes over, or `None` if nothing is visible at all. A plain function
/// over plain data (not a `Signal`), like `row_in_progress`/`export_disabled`
/// above, so it is directly testable without a Dioxus runtime.
fn fixed_up_selection(visible: &[PathBuf], current: Option<&Path>) -> Option<PathBuf> {
    if current.is_some_and(|sel| visible.iter().any(|p| p.as_path() == sel)) {
        current.map(Path::to_path_buf)
    } else {
        visible.first().cloned()
    }
}

#[component]
pub fn DeepCompareView(left_root: PathBuf, right_root: PathBuf, lang: Lang) -> Element {
    // Clone once outside all closures so the props aren't moved piecemeal.
    let lr = left_root.clone();
    let rr = right_root.clone();

    let entries: Signal<Vec<RecEntry>> = use_signal(Vec::new);
    #[allow(unused_mut)]
    let mut scanning: Signal<bool> = use_signal(|| true);
    #[allow(unused_mut)]
    let mut computed: Signal<usize> = use_signal(|| 0);
    #[allow(unused_mut)]
    let mut total_common: Signal<usize> = use_signal(|| 0);
    let mut filter: Signal<DeepFilter> = use_signal(DeepFilter::default);
    // F78: tracks the roots this view last (re)started a scan for, so a
    // `use_effect` re-run that isn't an actual root change (this component
    // has no reactive signal dependencies of its own) doesn't spawn a
    // second, redundant scan on top of one already in flight.
    // F111: the ignore rules are part of what a scan was run for, so a settings
    // change re-scans too (a scan under old rules is a different answer).
    let mut scan_roots: Signal<Option<(PathBuf, PathBuf, IgnoreRules)>> = use_signal(|| None);
    // RFC-092 §0 (handoff 084): "a comparison that was cancelled can be
    // exported" has no existing trigger otherwise - a root change already
    // supersedes in-flight work (F78), but discards it for the new roots
    // rather than leaving it in place to export. Reset whenever a new scan
    // actually starts (`roots_changed` below); set by the Cancel button.
    //
    // Review 174 §2b: *which phase* was cancelled matters. A phase-1
    // (listing) cancel leaves `entries` empty or partial - nothing
    // meaningful to export, and `is_scan`/`in_flight` both read `false`
    // afterwards (phase 1 never reached the line that sets `total_common`),
    // so without this the export buttons would read "not in progress" and
    // happily write a report of an incomplete, misleading "0 files" tree.
    // Only a phase-2 (digest) cancel leaves a real, exportable partial
    // result, with its unfinished rows reading "Not compared" (§2a).
    let mut cancel_state: Signal<CancelState> = use_signal(|| CancelState::None);
    // RFC-097 stage 3 §3: the selected row's identity (`rel_path`), the one
    // this view's row actions are shown on. `None` only before the first
    // row ever appears - the fixup effect below sets it to the first
    // visible row as soon as `entries`/`filter` give it one, and again
    // whenever a filter change removes whichever row was selected.
    let mut selected: Signal<Option<PathBuf>> = use_signal(|| None);
    // RFC-087's `tab_handles` pattern (`state.rs`), keyed by `rel_path`
    // instead of tab position: each row's own `MountedData`, captured on
    // mount, so Up/Down can move real DOM focus (roving tabindex) rather
    // than only the `selected` signal.
    let row_handles: Signal<std::collections::HashMap<PathBuf, std::rc::Rc<MountedData>>> =
        use_signal(std::collections::HashMap::new);
    // F276 (RFC-080's 2026-12-28 amendment): a phase-2 digest error's
    // kind+side, keyed by `rel_path` - kept outside `entries` rather than
    // on `RecEntry`/`RecStatus` themselves (the amendment's own point:
    // `RecStatus` is `Copy`, and a comparison report prints its word, so
    // neither can carry this without leaking it there too). Written only
    // under `apply_epoch_result`'s own stamp/epoch guard, and cleared
    // whenever phase 1 replaces the whole entry list (a new scan, or
    // re-running Compare on the same roots) - a reason keyed by a
    // `rel_path` from a previous run must never survive to describe a
    // different run's row.
    let failed_reasons: Signal<std::collections::HashMap<PathBuf, FailedRowReason>> =
        use_signal(std::collections::HashMap::new);
    let mut store = use_context::<Store>();
    // F78: owns the generation guard, the cancellation token shared by
    // both phases, and the concurrency bound this view already had -
    // replacing the ad hoc per-effect-run `Semaphore` below with one that
    // survives `restart()`, matching `explorer.rs`.
    let mut digest_epoch: Signal<DigestEpoch> =
        use_signal(|| DigestEpoch::new(forskscope_compare::DIGEST_CONCURRENCY_LIMIT));

    use_effect(move || {
        let lr1 = lr.clone();
        let rr1 = rr.clone();
        let lr2 = lr.clone(); // for phase-2 absolute-path construction
        let rr2 = rr.clone();
        let mut ent = entries;
        let mut scan = scanning;
        let mut tc = total_common;
        let mut comp = computed;
        let mut reasons = failed_reasons;

        // Read the same way the Explorer reads them (`explorer.rs`), from the
        // current settings each time, not captured at mount.
        let rules = store.settings.read().ignore_rules();
        let key = (lr1.clone(), rr1.clone(), rules.clone());
        let roots_changed = *scan_roots.read() != Some(key.clone());
        if !roots_changed {
            return;
        }
        scan_roots.set(Some(key));
        cancel_state.set(CancelState::None);
        // Cancel outstanding work under the old roots (both phases share
        // this token) before anything else observes the new ones.
        digest_epoch.write().restart();
        scan.set(true);
        comp.set(0);
        tc.set(0);

        // Taken once, here, before phase 1 starts - not re-minted per
        // phase-2 task after the `await` below. Review 075 §4: re-minting
        // inside the spawned task (after phase 1's await) is only correct
        // because nothing currently awaits between a `restart()` and the
        // last `begin_task()`; that invariant is easy to break silently
        // (a future progress update, a yield, a chunked build) and nothing
        // enforces it. Taking the stamp/token/semaphore up front removes
        // the dependency on that invariant entirely - phase 2 always
        // applies against the generation phase 1 itself ran under.
        let (stamp, token, sem) = digest_epoch.read().begin_task();

        spawn(async move {
            let list_token = token.clone();
            // F79: `list_recursive_for_display_with_cancel` now returns a
            // `RecursiveScan` - `entries` plus `left_root_unreadable`/
            // `right_root_unreadable`, so a root that cannot even be opened
            // is distinguishable from an empty tree at the type level.
            // F110: a root that cannot be opened makes every entry the walk
            // *did* collect (all from the other side) an artefact of the
            // failed read, not a fact about the trees - confirmed by running
            // it against a real unreadable root, which left every left-side
            // file at `LeftOnly` and `BatchCopyButtons` offering to copy all
            // of them. `demote_entries_under_an_unreadable_root` is the same
            // ruling RFC-080 tier 1 already applies (`dir_verdict`'s module
            // doc), using the vocabulary this view already has rather than a
            // second "Unknown": every entry becomes `RecStatus::Unreadable`,
            // which `can_cmp`/`can_copy_left_to_right`/`can_copy_right_to_left`
            // already exclude from comparison and copy.
            let initial = tokio::task::spawn_blocking(move || {
                list_recursive_for_display_with_rules(&lr1, &rr1, &list_token, &rules)
            })
            .await
            .map(forskscope_ui_logic::demote_entries_under_an_unreadable_root)
            .unwrap_or_default();

            if token.is_cancelled() {
                // Superseded before phase 1 finished - the run that
                // superseded us already reset `scanning`/`entries` for its
                // own roots; leave them alone rather than showing this
                // run's partial listing.
                return;
            }

            // Build the list of (rel, abs_left, abs_right) for common pairs.
            let pairs: Vec<(PathBuf, PathBuf, PathBuf)> = initial
                .iter()
                .filter(|e| e.status == RecStatus::Computing)
                .map(|e| {
                    (
                        e.rel_path.clone(),
                        lr2.join(&e.rel_path),
                        rr2.join(&e.rel_path),
                    )
                })
                .collect();

            tc.set(pairs.len());
            replace_entries_and_clear_reasons(&mut ent.write(), &mut reasons.write(), initial);
            scan.set(false);

            // Phase 2: digest tasks, bounded by the epoch's semaphore
            // (DIGEST_CONCURRENCY_LIMIT concurrent blocking operations) to
            // avoid overwhelming the thread pool on large directory trees.
            for (rel, lp, rp) in pairs {
                let mut e2 = ent;
                let mut cp2 = comp;
                let mut reasons2 = reasons;
                let file_token = token.clone();
                let sem2 = sem.clone();
                let epoch_signal = digest_epoch;
                // F276: kept for `classify_error_side` after `lp`/`rp` are
                // moved into the blocking closure below - "the exact two
                // paths passed to that pair's digest" (handoff 159).
                let lp_for_side = lp.clone();
                let rp_for_side = rp.clone();
                spawn(async move {
                    // Acquired here, inside the task, never held across an
                    // await beforehand.
                    let _permit = sem2.acquire_owned().await;
                    let outcome = tokio::task::spawn_blocking(move || {
                        file_digest_equal_with_cancel(&lp, &rp, &file_token)
                    })
                    .await;
                    // F276 round 2: a reference, so `outcome` is still
                    // available afterward for `digest_task_status` to
                    // consume by value.
                    let reason =
                        failed_row_reason_from_digest_outcome(&outcome, &lp_for_side, &rp_for_side);
                    let Some(status) = digest_task_status(outcome) else {
                        return;
                    };
                    apply_epoch_result(
                        &mut e2.write(),
                        &mut reasons2.write(),
                        &rel,
                        status,
                        reason,
                        stamp,
                        &epoch_signal.read(),
                    );
                    let next = *cp2.read() + 1;
                    cp2.set(next);
                });
            }
        });
    });

    // RFC-097 stage 3 §3: "the first row is selected when the list appears,
    // and again whenever a filter change removes the selected row." Tracks
    // `entries`/`filter` itself (not the render body's own `visible`, a
    // plain `Vec` computed below) so it reruns exactly when either one
    // actually changes - recomputing the filter here is cheap, and doing
    // so is what makes `entries.read()`/`filter.read()` register as this
    // effect's dependencies.
    use_effect(move || {
        let f = *filter.read();
        let snap = entries.read();
        let visible_now: Vec<PathBuf> = apply_filter(&snap, f)
            .into_iter()
            .map(|e| e.rel_path.clone())
            .collect();
        drop(snap);
        let current = selected.peek().clone();
        selected.set(fixed_up_selection(&visible_now, current.as_deref()));
    });

    let f = *filter.read();
    let snap = entries.read();
    // F75: one source of truth for these counts, replacing six separate
    // inline `.filter().count()` passes over the same slice.
    let summary = DeepCompareSummary::from_entries(&snap, f);
    let changed = summary.changed;
    let equal = summary.equal;
    let left_only = summary.left_only;
    let right_only = summary.right_only;
    // F79: counted separately from `different`/`equal`/etc. rather than
    // folded into either - it is not a verdict, so it must not be
    // presented as one.
    let unreadable = summary.unreadable;
    let computing = summary.computing;
    let done = *computed.read();
    let tc = *total_common.read();
    let is_scan = *scanning.read();
    let in_flight = !is_scan && tc > 0 && done < tc;
    let state = *cancel_state.read();
    let still_comparing = export_disabled(state, is_scan, in_flight);
    let listing_cancelled = state == CancelState::DuringListing;
    // RFC-101 stage B, item 17 (reply 198 §2, review 232 §3.3): the one
    // translated separator for the whole summary list below, computed
    // once and reused — never re-looked-up next to a second translated
    // message inside the same `format!`, which is exactly the join
    // RFC-101 §1 forbids. FLAGGED for the owner (202a): kept exactly as
    // it reads today until approved.
    let deep_compare_sep = format!(" {} ", t(lang, "deep-compare-list-separator"));
    let visible: Vec<RecEntry> = apply_filter(&snap, f).into_iter().cloned().collect();
    let all_entries: Vec<RecEntry> = snap.iter().cloned().collect();
    drop(snap);

    rsx! {
        div { class: "deep-compare",
            div { class: "deep-roots",
                span { class: "deep-root-label", {t(lang, "left")}": " }
                span { class: "deep-root-path",
                    {forskscope_desktop::platform::display_path(&left_root).display().to_string()}
                }
                span { class: "deep-root-sep", " ↔ " }
                span { class: "deep-root-label", {t(lang, "right")}": " }
                span { class: "deep-root-path",
                    {forskscope_desktop::platform::display_path(&right_root).display().to_string()}
                }
            }
            div { class: "deep-compare-toolbar",
                span { class: "deep-label", {t(lang, "deep-compare-2")} }
                button { class: DeepFilter::Different.button_class(f),
                    onclick: move |_| filter.set(DeepFilter::Different), {t(lang, "different")} }
                button { class: DeepFilter::All.button_class(f),
                    onclick: move |_| filter.set(DeepFilter::All), {t(lang, "all")} }
                button { class: DeepFilter::Equal.button_class(f),
                    onclick: move |_| filter.set(DeepFilter::Equal), {t(lang, "equal-only")} }
                span { class: "spacer" }
                BatchCopyButtons { entries, left_root: left_root.clone(), right_root: right_root.clone() }
                // RFC-092 §1: two separate buttons here (unlike a file
                // comparison's single "Export report…" beside "Export
                // patch" under "More ▼") - the RFC asks for both, offered
                // directly, in a folder comparison's own toolbar.
                button {
                    disabled: still_comparing,
                    title: export_disabled_tooltip(still_comparing, listing_cancelled, lang, "Export a comparison report"),
                    onclick: {
                        let lr = left_root.clone();
                        let rr = right_root.clone();
                        let all = all_entries.clone();
                        move |_| {
                            store.modal.set(Modal::ExportDirReport(
                                lr.clone(), rr.clone(), all.clone(),
                                crate::ui::view::diff_actions::ReportExportFormat::Html,
                            ));
                        }
                    },
                    {t(lang, "export-report-2")}
                }
                button {
                    disabled: still_comparing,
                    title: export_disabled_tooltip(still_comparing, listing_cancelled, lang, "Export a unified-diff patch file"),
                    onclick: {
                        let lr = left_root.clone();
                        let rr = right_root.clone();
                        let all = all_entries.clone();
                        move |_| {
                            store.modal.set(Modal::ExportDirReport(
                                lr.clone(), rr.clone(), all.clone(),
                                crate::ui::view::diff_actions::ReportExportFormat::Patch,
                            ));
                        }
                    },
                    {t(lang, "export-patch-2")}
                }
                // Visible only while something is genuinely still running
                // and nothing has been cancelled yet - once `state` leaves
                // `None`, `in_flight`'s own stale-true reading (nothing
                // ever makes `done` reach `tc` for rows a cancel left
                // unfinished) would otherwise keep this button shown
                // forever.
                if state == CancelState::None && (is_scan || in_flight) {
                    button {
                        title: t(lang, "stop-comparing-entries-not-yet-compared-stay-as-they-are"),
                        onclick: move |_| {
                            // Cancels the shared token without changing
                            // `scan_roots` - the effect above only restarts
                            // a scan when the roots/rules key actually
                            // changes, so this just stops outstanding work
                            // in place. Phase-2 tasks already in flight see
                            // their token cancelled and return without
                            // applying a result (existing `DigestOutcome::
                            // Cancelled` handling), leaving those entries at
                            // `RecStatus::Computing` - which both the view
                            // and a report now read as "Not compared"
                            // (review 174 §2a/§3).
                            let during_listing = *scanning.read();
                            digest_epoch.write().restart();
                            scanning.set(false);
                            cancel_state.set(if during_listing {
                                CancelState::DuringListing
                            } else {
                                CancelState::DuringDigest
                            });
                        },
                        {t(lang, "cancel")}
                    }
                }
            }
            if is_scan {
                div { class: "deep-scanning", {t(lang, "scanning")} }
            } else if listing_cancelled {
                // Review 174 §2b: phase 1 never finished - `entries` is
                // empty or partial, so the table below would otherwise
                // show a misleadingly small or empty listing as if it were
                // complete. Neither export button is reachable in this
                // state either (`still_comparing` above).
                div { class: "deep-cancelled", {t(lang, "cancelled-compare-again-to-see-the-folders")} }
            } else {
                div { class: "deep-stats",
                    {
                        [
                            tf(lang, "deep-compare-different-count", &[], Some(changed as i64)),
                            tf(lang, "deep-compare-equal-count", &[], Some(equal as i64)),
                            tf(lang, "deep-compare-left-only-count", &[], Some(left_only as i64)),
                            tf(lang, "deep-compare-right-only-count", &[], Some(right_only as i64)),
                        ]
                        .join(&deep_compare_sep)
                    }
                    if unreadable > 0 {
                        span { class: "deep-progress",
                            {format!(
                                "{deep_compare_sep}{}",
                                tf(lang, "deep-compare-unreadable-count", &[], Some(unreadable as i64)),
                            )}
                        }
                    }
                    if computing > 0 || in_flight {
                        span { class: "deep-progress",
                            {format!(" · {} {}/{}…", t(lang, "checking-2"), done, tc)}
                        }
                    }
                }
                // RFC-097 stage 3 §3: `role="grid"`, one `role="row"` per
                // entry - the pattern the handoff names explicitly, chosen
                // over `listbox`/`option` because those may not contain
                // interactive children (the per-row buttons). Each row
                // owns a roving `tabindex` (RFC-087's own pattern, keyed by
                // `rel_path` instead of tab position): only the selected
                // row is a Tab stop, so "Tab reaches the list" always lands
                // on it directly, and a further Tab reaches its own
                // buttons next in the DOM.
                div {
                    class: "deep-table", role: "grid",
                    aria_label: t(lang, "folder-comparison-results"),
                    for (idx, entry) in visible.iter().enumerate() {
                        DeepRow {
                            entry: entry.clone(), lang,
                            left_root: left_root.clone(), right_root: right_root.clone(),
                            // review 174 §2a: `is_scan` is always false in
                            // this branch (`listing_cancelled` and
                            // "Scanning…" are the other two) - a Computing
                            // row here is still being digested only while
                            // `in_flight` AND nothing was cancelled; after
                            // Cancel (either phase - this branch is only
                            // reached post-`listing_cancelled` check), the
                            // same row must read "Not compared", not
                            // "Comparing…".
                            in_progress: row_in_progress(state, in_flight),
                            // F276: looked up here, not re-derived inside
                            // `DeepRow` - the map lives on this component.
                            reason: failed_reasons.read().get(&entry.rel_path).copied(),
                            selected, row_handles,
                            prev: (idx > 0).then(|| visible[idx - 1].rel_path.clone()),
                            next: visible.get(idx + 1).map(|e| e.rel_path.clone()),
                        }
                    }
                }
            }
        }
    }
}

// F73/F68 (review 068 §5, handoff §2): this component used to substitute
// `store.settings.read().last_left_dir`/`last_right_dir` (Explorer's
// remembered pane directory) for the actual compare roots, because it was
// never given them - unlike `BatchCopyButtons`, which receives `left_root`/
// `right_root` as props one call site up and was always correct. That
// substitution both hid the per-row buttons when `remember_explorer_dirs`
// was off (F68) and, when the substitute happened to differ from the real
// roots, sent a copy or Compare silently to the wrong location (F73). Taking
// `left_root`/`right_root` as props here removes the substitution and the
// gate it required - the roots are now always present, so there is nothing
// left to gate on.
/// F276 (RFC-080's 2026-12-28 amendment): a Deep Compare file row's
/// unreadable reason, by kind and side - kept outside `RecStatus`
/// (`Copy`, and a comparison report prints its word) and `RecEntry`
/// (shared structural data), in the view's own `failed_reasons` map
/// instead. `Copy` itself, since reading one per row on every render
/// should cost nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FailedRowReason {
    kind: forskscope_compare::IoErrorKind,
    side: ErrorSide,
}

/// F276: the same catalog lookup `dir_pane.rs`'s own `failed_row_label`
/// uses for the Explorer - duplicated rather than shared, matching this
/// codebase's existing per-view pattern of a few lines over the one
/// shared `ui-logic` table (`failed_row_catalog_id`/`side_catalog_id`),
/// rather than a new cross-view helper for two call sites.
fn failed_row_label(kind: forskscope_compare::IoErrorKind, side: ErrorSide, lang: Lang) -> String {
    let id = failed_row_catalog_id(kind, side);
    match side_catalog_id(side) {
        Some(side_id) => tf(lang, id, &[("side", &t(lang, side_id))], None),
        None => t(lang, id),
    }
}

/// F80/RFC-009 §7: the accessible label for `status`, in `lang` - every
/// variant must yield a non-empty string, since a bare glyph with no
/// `title` gives a screen reader nothing to announce. Reuses the six keys
/// the Explorer work already added (handoff 007) rather than inventing
/// near-duplicates - only `Symlink` is new here.
/// Review 174 §3: this is now a thin wrapper over
/// `forskscope_compare::dir::status_key`, the one function a comparison
/// report's renderer also reads (`report::html`) - same i18n keys, so the
/// two can never say different things about the same `RecStatus`. See
/// `status_key`'s own doc for `in_progress`.
///
/// F276: `reason`, when given with a known side, replaces that word with
/// F259's own kind/side sentence - the same text the Explorer already
/// shows for the same kind of failure (amendment point 1: "there is no
/// new text"). A side that isn't known keeps this view's own bare
/// `status_key` word (`Unreadable`), never the Explorer's "Comparison
/// failed" - amendment point 2: each view's existing generic word stays
/// its own. `digest_task_status`/`apply_epoch_result` never produce a
/// reason for a row marked unreadable while the folders were listed
/// (amendment point 4), so `reason` is `None` there regardless of
/// `status`.
fn status_label(
    status: RecStatus,
    in_progress: bool,
    reason: Option<FailedRowReason>,
    lang: Lang,
) -> String {
    if let Some(r) = reason
        && r.side != ErrorSide::NotKnown
    {
        return failed_row_label(r.kind, r.side, lang);
    }
    t(
        lang,
        forskscope_compare::dir::status_key(status, in_progress),
    )
}

/// F82: `(glyph, CSS class)` for `status`, from the shared vocabulary both
/// this view and the Explorer render through
/// (`forskscope_ui_logic::StatusGlyph`) — extracted to its own function,
/// the same reason `status_label` above is one, so the wiring is directly
/// testable rather than only inspectable inside `DeepRow`'s body.
fn status_glyph(status: RecStatus) -> (char, &'static str) {
    let concept = forskscope_ui_logic::StatusGlyph::for_rec_status(status);
    (concept.glyph(), concept.css_class())
}

#[component]
fn DeepRow(
    entry: RecEntry,
    lang: Lang,
    left_root: PathBuf,
    right_root: PathBuf,
    in_progress: bool,
    /// F276: this row's own unreadable reason, if any - looked up by the
    /// caller from `failed_reasons` (keyed by `rel_path`), since that map
    /// lives in `DeepCompareView`, not here.
    reason: Option<FailedRowReason>,
    /// RFC-097 stage 3 §3: the selected row's `rel_path`, shared by every
    /// row - this one's own selection is a comparison against `entry`, not
    /// a separate `bool` prop, so there is exactly one row selected by
    /// construction.
    mut selected: Signal<Option<PathBuf>>,
    /// RFC-087's `tab_handles` pattern, keyed by `rel_path` - lets Up/Down
    /// move real DOM focus onto the newly-selected row (roving tabindex),
    /// not only the `selected` signal.
    mut row_handles: Signal<std::collections::HashMap<PathBuf, std::rc::Rc<MountedData>>>,
    /// The previous/next row's `rel_path` in filtered order, computed once
    /// by the caller (`visible` already has the order; re-deriving it per
    /// row here would need the whole list anyway).
    prev: Option<PathBuf>,
    next: Option<PathBuf>,
) -> Element {
    let mut store = use_context::<Store>();
    let (icon, cls) = status_glyph(entry.status);
    let path_str = entry.rel_path.display().to_string();
    let can_cmp = can_compare(entry.status);
    // Copy direction: LeftOnly/Changed → copy left→right; RightOnly → copy right→left.
    // Changed entries show both directions (RFC-062 B3). F68: this is now
    // the *entire* visibility condition for the per-row copy buttons - no
    // `remember_explorer_dirs`/settings gate remains for it to interact
    // with, unlike the old `has_left_root && has_right_root && ...` form.
    let copy_left_to_right: bool = can_copy_left_to_right(entry.status);
    let copy_right_to_left: bool = can_copy_right_to_left(entry.status);
    let e2 = entry.clone();
    let lr_cmp = left_root.clone();
    let rr_cmp = right_root.clone();
    // F80: one span for every status, not a per-status branch (review 076
    // recorded that a second special case, added later, would be worse
    // than the uniform absence F79 started from). `role: "img"` +
    // `aria_label` is the pattern F74 established in `dir_pane.rs`;
    // `title` kept for the mouse tooltip.
    let label = status_label(entry.status, in_progress, reason, lang);
    let is_selected = selected.read().as_deref() == Some(entry.rel_path.as_path());
    let row_class = if is_selected {
        "deep-row selected"
    } else {
        "deep-row"
    };
    // RFC-097 stage 3 §3: "the selected row is announced with its path and
    // status" - an explicit row-level `aria_label` rather than letting the
    // row's accessible name fall out of its children's text (which would
    // also run the action buttons' own labels into it on the selected row).
    // F235: `aria_label` is a plain AT string (no markup support), so it
    // gets the `<U+XXXX>` escape; the visible `.deep-path` span below
    // marks the same name with `BidiText` instead.
    let row_label = format!(
        "{}, {label}",
        forskscope_compare::escape_to_plain_marker(&path_str)
    );
    let rel_for_handle = entry.rel_path.clone();
    let rel_for_select = entry.rel_path.clone();
    let e2d = entry.clone();
    let lr_d = left_root.clone();
    let rr_d = right_root.clone();
    let e2k = entry.clone();
    let lr_k = left_root.clone();
    let rr_k = right_root.clone();
    rsx! {
        div {
            class: "{row_class}",
            role: "row",
            tabindex: if is_selected { "0" } else { "-1" },
            aria_selected: if is_selected { "true" } else { "false" },
            aria_label: "{row_label}",
            onmounted: move |e| { row_handles.write().insert(rel_for_handle.clone(), e.data()); },
            onclick: move |_| { selected.set(Some(rel_for_select.clone())); },
            ondoubleclick: move |_| {
                if can_cmp {
                    let (lp, rp) = left_then_right(&e2d, &lr_d, &rr_d);
                    open_compare(&mut store, lp, rp);
                }
            },
            onkeydown: move |e: Event<KeyboardData>| {
                match e.key() {
                    Key::Enter => {
                        e.prevent_default();
                        if can_cmp {
                            let (lp, rp) = left_then_right(&e2k, &lr_k, &rr_k);
                            open_compare(&mut store, lp, rp);
                        }
                    }
                    Key::ArrowUp => {
                        if let Some(target) = prev.clone() {
                            e.prevent_default();
                            selected.set(Some(target.clone()));
                            focus_handle(row_handles.read().get(&target).cloned());
                        }
                    }
                    Key::ArrowDown => {
                        if let Some(target) = next.clone() {
                            e.prevent_default();
                            selected.set(Some(target.clone()));
                            focus_handle(row_handles.read().get(&target).cloned());
                        }
                    }
                    _ => {}
                }
            },
            span { class: "deep-cell", role: "gridcell",
                span {
                    class: "dir-status {cls}",
                    role: "img",
                    aria_label: "{label}",
                    title: "{label}",
                    "{icon}"
                }
                span { class: "deep-path", BidiText { text: path_str.clone(), lang } }
                span { class: "dir-size", {size_label(&entry)} }
            }
            if is_selected && (can_cmp || copy_left_to_right || copy_right_to_left) {
                span { class: "deep-actions", role: "gridcell",
                    if can_cmp {
                        button { class: "deep-compare-btn",
                            onclick: move |e| {
                                e.stop_propagation();
                                let (lp, rp) = left_then_right(&e2, &lr_cmp, &rr_cmp);
                                open_compare(&mut store, lp, rp);
                            },
                            {t(lang, "compare")}
                        }
                    }
                    if copy_left_to_right {
                        {
                            let entry3 = entry.clone();
                            let l = left_root.clone();
                            let r = right_root.clone();
                            rsx! {
                                button {
                                    class: "deep-compare-btn",
                                    title: t(lang, "copy-to-right"),
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        let (src, dst) = left_then_right(&entry3, &l, &r);
                                        store.modal.set(Modal::ConfirmDirOp(DirOp { src, dst, label: String::new() }));
                                    },
                                    {t(lang, "copy-to-right")}
                                }
                            }
                        }
                    }
                    if copy_right_to_left {
                        {
                            let entry4 = entry.clone();
                            let l = left_root.clone();
                            let r = right_root.clone();
                            rsx! {
                                button {
                                    class: "deep-compare-btn",
                                    title: t(lang, "copy-to-left"),
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        let (src, dst) = right_then_left(&entry4, &l, &r);
                                        store.modal.set(Modal::ConfirmDirOp(DirOp { src, dst, label: String::new() }));
                                    },
                                    {t(lang, "copy-to-left")}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// F78: applies a completed phase-2 digest result to `entries` only if
/// `stamp` is still current for `epoch`. Locating the entry by `rel_path`
/// happens after `ent.set(initial)` may already have replaced the whole
/// list with a later run's listing - without this guard, a stale result
/// would either land on an unrelated entry that now occupies the same
/// `rel_path`, or (once the map is keyed correctly) silently resurrect a
/// verdict from superseded roots. `can_copy_left_to_right`/
/// `BatchCopyButtons`/`can_cmp` all key off `entry.status`, so a stale
/// `Equal` here is a real data-safety defect (F78 §2), not a display glitch.
/// Resolves a phase-2 digest task's own result to a verdict, or `None` for
/// "no verdict" - takes the plain `spawn_blocking`/`spawn_blocking`-join
/// result directly (not a `Signal`, nothing Dioxus-specific) so a test can
/// drive it without an async runtime beyond a plain `tokio::runtime` (F211).
///
/// `None` covers two cases the caller must treat alike: a cancelled
/// comparison (`Ok(Ok(DigestOutcome::Cancelled))` - established nothing,
/// the root change that cancelled this already superseded this run) and a
/// join error (`Err(_)` - the blocking task itself panicked, which has no
/// real verdict either). Before this handoff, a join error fell back to
/// `Some(RecStatus::Changed)` - asserting a verdict nothing ever measured.
///
/// F276 round 2 (review 410 item 2): the `Ok(Err(err))` arm pulled out of
/// the spawn site into its own pure function - digest outcome and the
/// pair's two paths in, `Option<FailedRowReason>` out, directly testable
/// against every `IoErrorKind` and every path shape without an async
/// runtime. Takes `outcome` by reference so the caller can still pass it
/// by value into `digest_task_status` afterward.
fn failed_row_reason_from_digest_outcome(
    outcome: &Result<Result<DigestOutcome, forskscope_compare::CoreError>, tokio::task::JoinError>,
    left: &Path,
    right: &Path,
) -> Option<FailedRowReason> {
    match outcome {
        Ok(Err(err)) => Some(FailedRowReason {
            kind: classify_error_kind(err),
            side: classify_error_side(err, left, right),
        }),
        _ => None,
    }
}

/// An I/O error (`Ok(Err(_))`) is `RecStatus::Unreadable`, not a verdict -
/// a file nobody could read was never actually found to differ.
fn digest_task_status(
    outcome: Result<Result<DigestOutcome, forskscope_compare::CoreError>, tokio::task::JoinError>,
) -> Option<RecStatus> {
    match outcome {
        Err(_) => None,
        Ok(Ok(DigestOutcome::Equal)) => Some(RecStatus::Equal),
        Ok(Ok(DigestOutcome::Different)) => Some(RecStatus::Changed),
        Ok(Ok(DigestOutcome::Cancelled)) => None,
        Ok(Err(_)) => Some(RecStatus::Unreadable),
    }
}

/// Takes `entries` and `epoch` directly (not `Signal`s) so a test can drive
/// it without a Dioxus runtime, mirroring `explorer.rs`'s
/// `apply_epoch_result`.
///
/// F276: `reason` is written into `reasons` under the exact same
/// `epoch.is_current(stamp)` guard as `status` is written into
/// `entries` - one function, one check, so a stale run's reason can
/// never land any more than its status can. `None` removes any reason
/// already keyed by `rel` (the common case - most digest results carry
/// none), rather than leaving a previous run's reason to outlive the
/// verdict that replaced it.
fn apply_epoch_result(
    entries: &mut [RecEntry],
    reasons: &mut std::collections::HashMap<PathBuf, FailedRowReason>,
    rel: &Path,
    status: RecStatus,
    reason: Option<FailedRowReason>,
    stamp: EpochStamp,
    epoch: &DigestEpoch,
) {
    if !epoch.is_current(stamp) {
        return;
    }
    if let Some(entry) = entries.iter_mut().find(|e| e.rel_path == rel) {
        entry.status = status;
    }
    match reason {
        Some(r) => {
            reasons.insert(rel.to_path_buf(), r);
        }
        None => {
            reasons.remove(rel);
        }
    }
}

/// F276 round 2 (review 410 item 3): one function that replaces the
/// whole entry list and clears every carried-over reason together,
/// called where `ent.set(initial)` used to stand alone - a reason from
/// a previous run of these same roots can no longer be set once, then
/// cleared in a second, separate statement that a later edit could drop
/// without anything here catching it.
fn replace_entries_and_clear_reasons(
    entries: &mut Vec<RecEntry>,
    reasons: &mut std::collections::HashMap<PathBuf, FailedRowReason>,
    new_entries: Vec<RecEntry>,
) {
    *entries = new_entries;
    reasons.clear();
}

/// `(entry`'s path under `left_root`, under `right_root)` - used for both
/// the Compare button and "Copy to right" (whose destination is the second
/// element). Takes the compare roots as plain parameters, never reads
/// `store.settings` - the F73 defect was exactly that the old code read
/// `store.settings.read().last_left_dir`/`last_right_dir` (Explorer's
/// remembered pane directory) here instead, which can silently differ from
/// the roots actually being compared.
fn left_then_right(entry: &RecEntry, left_root: &Path, right_root: &Path) -> (PathBuf, PathBuf) {
    (
        left_root.join(&entry.rel_path),
        right_root.join(&entry.rel_path),
    )
}

/// The swapped pair, for "Copy to left": source under `right_root`,
/// destination under `left_root`.
fn right_then_left(entry: &RecEntry, left_root: &Path, right_root: &Path) -> (PathBuf, PathBuf) {
    (
        right_root.join(&entry.rel_path),
        left_root.join(&entry.rel_path),
    )
}

/// F68: whether the per-row "Copy to right"/"Copy to left" buttons appear
/// depends on `entry.status` alone - these take no `Store`/`AppSettings`
/// parameter, so there is nothing left for `remember_explorer_dirs` (or any
/// other setting) to gate. The old code additionally required
/// `store.settings.read().last_left_dir`/`last_right_dir` to be `Some`,
/// which is exactly what `remember_explorer_dirs` off left `None`.
// F135: `LeftOnlyDir`/`RightOnlyDir` are deliberately absent from both lists
// below, and safely so - a positive `matches!` allow-list fails *closed*
// for a variant it does not name, so these two buttons simply do not
// appear for an empty one-sided directory rather than offering a copy
// that would fail (`batch_copy`, what these buttons feed, copies files
// and has no `RecStatus` awareness of its own). Creating the directory on
// the other side is `merge_plan.rs`'s `DirectoryMergeAction::CreateDirectory`
// - a different, currently UI-disconnected code path - not this one;
// adding that capability here is a feature decision this handoff does not
// make, not an oversight.
fn can_copy_left_to_right(status: RecStatus) -> bool {
    matches!(status, RecStatus::Changed | RecStatus::LeftOnly)
}

fn can_copy_right_to_left(status: RecStatus) -> bool {
    matches!(status, RecStatus::Changed | RecStatus::RightOnly)
}

/// F79: nothing was measured for an unreadable entry, so it can be neither
/// compared nor copied in either direction (see `can_copy_left_to_right`/
/// `can_copy_right_to_left` above).
///
/// F135: `LeftOnlyDir`/`RightOnlyDir` excluded explicitly, not left to fall
/// through - this is a `matches!`, so a new variant left off this list
/// would default to `true` (fails open) rather than being caught by the
/// compiler. There is nothing to open a text diff of: the row names an
/// empty directory, not a file. A free function, like `can_copy_left_to_right`
/// above, for the same reason: directly testable rather than only
/// inspectable inside `DeepRow`'s body.
fn can_compare(status: RecStatus) -> bool {
    !matches!(
        status,
        RecStatus::Equal
            | RecStatus::Computing
            | RecStatus::Symlink
            | RecStatus::Unreadable
            | RecStatus::LeftOnlyDir
            | RecStatus::RightOnlyDir
    )
}

fn size_label(e: &RecEntry) -> String {
    match (e.left_size, e.right_size) {
        (Some(l), Some(r)) if l != r => format!("{} → {}", fmt(l), fmt(r)),
        (Some(s), _) | (_, Some(s)) => fmt(s),
        _ => String::new(),
    }
}
fn fmt(n: u64) -> String {
    if n < 1024 {
        format!("{n}B")
    } else if n < 1_048_576 {
        format!("{:.1}KB", n as f64 / 1024.0)
    } else {
        format!("{:.1}MB", n as f64 / 1_048_576.0)
    }
}

// ─── Batch copy buttons ───────────────────────────────────────────────────────

#[component]
fn BatchCopyButtons(
    entries: Signal<Vec<RecEntry>>,
    left_root: PathBuf,
    right_root: PathBuf,
) -> Element {
    let mut store = use_context::<Store>();
    let lang = store.lang();
    let snap = entries.read();
    let has_changes = snap
        .iter()
        .any(|e| !matches!(e.status, RecStatus::Equal | RecStatus::Computing));
    if !has_changes {
        return rsx! {};
    }

    let lr = left_root.clone();
    let rr = right_root.clone();
    let lr2 = left_root;
    let rr2 = right_root;

    // "Copy all →" = copy left-only and changed files to the right tree.
    // F79: shares `can_copy_left_to_right` with `DeepRow`'s per-row button
    // rather than re-deriving the same status set inline - the previous
    // duplication meant "not copyable" had to be kept correct in two
    // places by hand; a single source of truth is what actually makes
    // `RecStatus::Unreadable`'s exclusion from this manifest provable.
    let to_right: Vec<(PathBuf, PathBuf)> = snap
        .iter()
        .filter(|e| can_copy_left_to_right(e.status))
        .map(|e| (lr.join(&e.rel_path), rr.join(&e.rel_path)))
        .collect();
    // "Copy all ←" = copy right-only and changed files to the left tree
    let to_left: Vec<(PathBuf, PathBuf)> = snap
        .iter()
        .filter(|e| can_copy_right_to_left(e.status))
        .map(|e| (rr2.join(&e.rel_path), lr2.join(&e.rel_path)))
        .collect();
    drop(snap);

    let tr_count = to_right.len();
    let tl_count = to_left.len();
    rsx! {
        if tr_count > 0 {
            button {
                class: "filter-btn",
                title: tf(lang, "deep-compare-copy-to-right-title", &[], Some(tr_count as i64)),
                onclick: move |_| {
                    use crate::state::{BatchCopySpec, Modal};
                    store.modal.set(Modal::ConfirmBatchCopy(BatchCopySpec {
                        items: to_right.clone(),
                        label: tf(lang, "deep-compare-copy-to-right-title", &[], Some(tr_count as i64)),
                    }));
                },
                {tf(lang, "deep-compare-copy-to-right-short", &[], Some(tr_count as i64))}
            }
        }
        if tl_count > 0 {
            button {
                class: "filter-btn",
                title: tf(lang, "deep-compare-copy-to-left-title", &[], Some(tl_count as i64)),
                onclick: move |_| {
                    use crate::state::{BatchCopySpec, Modal};
                    store.modal.set(Modal::ConfirmBatchCopy(BatchCopySpec {
                        items: to_left.clone(),
                        label: tf(lang, "deep-compare-copy-to-left-title", &[], Some(tl_count as i64)),
                    }));
                },
                {tf(lang, "deep-compare-copy-to-left-short", &[], Some(tl_count as i64))}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppSettings;

    // ── Review 174 §2b: Cancel's two untrue states, at the state level ─────

    #[test]
    fn a_cancel_during_listing_leaves_exports_disabled_even_once_is_scan_and_in_flight_both_read_false()
     {
        // Exactly the state phase 1 leaves behind right after a cancel:
        // `scanning.set(false)` already ran, and `total_common` was never
        // set (phase 1 returns before reaching that line), so `in_flight`
        // (`!is_scan && tc > 0 && ...`) reads `false` too.
        assert!(export_disabled(CancelState::DuringListing, false, false));
    }

    #[test]
    fn a_cancel_during_digest_leaves_exports_enabled_despite_in_flight_still_reading_true() {
        // `in_flight` never naturally clears after a digest-phase cancel -
        // nothing left in flight ever makes `done` reach `tc`. The naive
        // formula `is_scan || (in_flight && state != DuringDigest)` gets
        // this one case right by accident but still gets the listing-phase
        // case above wrong (`DuringListing` with both already `false`) -
        // `export_disabled`'s explicit match on `state` is what covers
        // both.
        assert!(!export_disabled(CancelState::DuringDigest, false, true));
    }

    #[test]
    fn with_nothing_cancelled_the_ordinary_is_scan_or_in_flight_rule_still_applies() {
        assert!(export_disabled(CancelState::None, true, false));
        assert!(export_disabled(CancelState::None, false, true));
        assert!(!export_disabled(CancelState::None, false, false));
    }

    #[test]
    fn a_row_stops_reading_in_progress_the_moment_any_cancel_lands() {
        // Falsifies the bug review 174 §2a found: before this, a Computing
        // row's `in_progress` was computed as `in_flight && !cancelled`
        // where `cancelled` was a plain bool with no phase - which this
        // function's signature makes impossible to regress to, since
        // there is no bare bool to pass instead of `CancelState`.
        assert!(row_in_progress(CancelState::None, true));
        assert!(!row_in_progress(CancelState::DuringDigest, true));
        assert!(!row_in_progress(CancelState::DuringListing, true));
        assert!(!row_in_progress(CancelState::None, false));
    }

    fn entry(rel: &str) -> RecEntry {
        RecEntry {
            rel_path: PathBuf::from(rel),
            status: RecStatus::Changed,
            left_size: None,
            right_size: None,
        }
    }

    fn entry_with_status(rel: &str, status: RecStatus) -> RecEntry {
        RecEntry {
            rel_path: PathBuf::from(rel),
            status,
            left_size: None,
            right_size: None,
        }
    }

    // F73: a per-row copy or Compare must land under the actual compare
    // roots, never under Explorer's remembered pane directory -
    // `last_left_dir`/`last_right_dir` can silently differ from these, and
    // the old code read those instead of the roots it was never given.
    // These roots are deliberately distinct from any plausible
    // `last_left_dir`/`last_right_dir` value a test could invent, so a
    // regression that substituted a different directory back in would show
    // up as the wrong assertion here, not a coincidentally-matching one.

    #[test]
    fn left_then_right_joins_the_relative_path_onto_each_actual_root() {
        let e = entry("sub/file.txt");
        let left_root = Path::new("/compare/left-root");
        let right_root = Path::new("/compare/right-root");

        let (src, dst) = left_then_right(&e, left_root, right_root);

        assert_eq!(src, PathBuf::from("/compare/left-root/sub/file.txt"));
        assert_eq!(dst, PathBuf::from("/compare/right-root/sub/file.txt"));
    }

    #[test]
    fn right_then_left_swaps_source_and_destination() {
        let e = entry("sub/file.txt");
        let left_root = Path::new("/compare/left-root");
        let right_root = Path::new("/compare/right-root");

        let (src, dst) = right_then_left(&e, left_root, right_root);

        assert_eq!(src, PathBuf::from("/compare/right-root/sub/file.txt"));
        assert_eq!(dst, PathBuf::from("/compare/left-root/sub/file.txt"));
    }

    #[test]
    fn copy_targets_do_not_depend_on_any_remembered_explorer_directory() {
        // The whole point of F73's fix: these functions take the compare
        // roots as plain parameters and have no access to `store.settings`
        // at all, so there is no `last_left_dir`/`last_right_dir` for them
        // to substitute even by accident. A `last_right_dir` that differs
        // from `right_root` (the exact condition that produced F73's
        // silent wrong-location write) cannot influence this result,
        // because it is never in scope here.
        let e = entry("changed.txt");
        let compare_root_left = Path::new("/tmp/root-a");
        let compare_root_right = Path::new("/tmp/root-b");
        let remembered_explorer_dir = Path::new("/home/user"); // never passed in

        let (_src, dst) = left_then_right(&e, compare_root_left, compare_root_right);

        assert_eq!(dst, PathBuf::from("/tmp/root-b/changed.txt"));
        assert_ne!(dst, remembered_explorer_dir.join("changed.txt"));
    }

    // F68: with the old `has_left_root && has_right_root && ...` gate, an
    // entry that should show a copy button (Changed/LeftOnly/RightOnly)
    // would not, once `remember_explorer_dirs` left `last_left_dir`/
    // `last_right_dir` as `None`. These functions take only `RecStatus`,
    // so there is no settings state left to test against - a `Some`/`None`
    // `last_left_dir` simply cannot appear in their signature. Confirmed by
    // status alone, matching every status this component's caller can
    // produce.

    #[test]
    fn copy_to_right_is_available_for_left_only_and_changed_entries() {
        assert!(can_copy_left_to_right(RecStatus::LeftOnly));
        assert!(can_copy_left_to_right(RecStatus::Changed));
        assert!(!can_copy_left_to_right(RecStatus::RightOnly));
        assert!(!can_copy_left_to_right(RecStatus::Equal));
        assert!(!can_copy_left_to_right(RecStatus::Computing));
        assert!(!can_copy_left_to_right(RecStatus::Symlink));
        // F79 §8.4: nothing was measured for an unreadable entry - it must
        // never be copyable.
        assert!(!can_copy_left_to_right(RecStatus::Unreadable));
        // F135: fails closed by default, confirmed rather than assumed -
        // `batch_copy` copies files and has no directory-creation path, so
        // neither empty-one-sided-directory status offers this button.
        assert!(!can_copy_left_to_right(RecStatus::LeftOnlyDir));
        assert!(!can_copy_left_to_right(RecStatus::RightOnlyDir));
    }

    #[test]
    fn copy_to_left_is_available_for_right_only_and_changed_entries() {
        assert!(can_copy_right_to_left(RecStatus::RightOnly));
        assert!(can_copy_right_to_left(RecStatus::Changed));
        assert!(!can_copy_right_to_left(RecStatus::LeftOnly));
        assert!(!can_copy_right_to_left(RecStatus::Equal));
        assert!(!can_copy_right_to_left(RecStatus::Computing));
        assert!(!can_copy_right_to_left(RecStatus::Symlink));
        assert!(!can_copy_right_to_left(RecStatus::Unreadable));
        assert!(!can_copy_right_to_left(RecStatus::LeftOnlyDir));
        assert!(!can_copy_right_to_left(RecStatus::RightOnlyDir));
    }

    /// F135 decision #6: `can_cmp` must not be true merely because nobody
    /// added a variant to its exclusion list - falsified directly by
    /// checking what the `matches!` macro would otherwise default to.
    /// Comparing an empty directory as text makes no sense; the row must
    /// never offer it.
    #[test]
    fn an_empty_one_sided_directory_cannot_be_compared() {
        assert!(!can_compare(RecStatus::LeftOnlyDir));
        assert!(!can_compare(RecStatus::RightOnlyDir));
    }

    #[test]
    fn ordinary_one_sided_and_changed_entries_can_be_compared() {
        assert!(can_compare(RecStatus::LeftOnly));
        assert!(can_compare(RecStatus::RightOnly));
        assert!(can_compare(RecStatus::Changed));
    }

    // F79 §8.4: `BatchCopyButtons` builds its manifest by filtering on
    // `can_copy_left_to_right`/`can_copy_right_to_left` (not a separate,
    // re-derived predicate - see the comment at its call site), so the two
    // tests above are also the proof that an `Unreadable` entry can never
    // appear in "copy all changed"'s manifest, closing the exact defect
    // F78 §2 described for a stale `Equal`: a genuinely different but
    // unreadable file silently dropped from a batch copy the user is told
    // succeeded.

    // F78 §8.1: drives `apply_epoch_result` directly against a real
    // `Vec<RecEntry>` and a real `DigestEpoch` - no Dioxus runtime needed.
    // This is the guard `deep_compare.rs` lacked entirely before F78: a
    // phase-2 result located its entry by `rel_path` after `ent.set(initial)`
    // may already have replaced the whole list with a later run's listing,
    // and nothing stopped a superseded verdict from landing on whatever now
    // occupies that path. Given `can_copy_left_to_right`/`BatchCopyButtons`/
    // `can_cmp` all key off `entry.status` (F78 §2), a stale `Equal` here
    // silently drops a genuinely-differing file from "copy all changed".
    //
    // Falsified by temporarily removing the `if !epoch.is_current(stamp) {
    // return; }` guard in `apply_epoch_result` - the first assertion below
    // then fails (the stale `Equal` lands). Restored.
    #[test]
    fn a_stale_stamp_result_does_not_mutate_deep_compares_entries() {
        let mut epoch = DigestEpoch::new(4);
        let (stale_stamp, _, _) = epoch.begin_task();
        // The roots changed after `stale_stamp` was taken.
        epoch.restart();
        let (current_stamp, _, _) = epoch.begin_task();

        let mut entries = vec![entry_with_status("a.txt", RecStatus::Computing)];
        let mut reasons = std::collections::HashMap::new();

        apply_epoch_result(
            &mut entries,
            &mut reasons,
            Path::new("a.txt"),
            RecStatus::Equal,
            None,
            stale_stamp,
            &epoch,
        );
        assert_eq!(
            entries[0].status,
            RecStatus::Computing,
            "a stale-stamp result must not mutate the entry"
        );

        apply_epoch_result(
            &mut entries,
            &mut reasons,
            Path::new("a.txt"),
            RecStatus::Equal,
            None,
            current_stamp,
            &epoch,
        );
        assert_eq!(entries[0].status, RecStatus::Equal);
    }

    // F276 Part 3 item 2: the same stamp/epoch guard also covers
    // `reasons` - a stale run's reason must never land, just as its
    // status never lands. Falsified by moving the `reasons.insert(...)`
    // call above the `if !epoch.is_current(stamp) { return; }` check in
    // `apply_epoch_result` - the first assertion below then fails (the
    // stale reason lands). Restored.
    #[test]
    fn a_stale_stamp_reason_does_not_land_in_the_reasons_map() {
        let mut epoch = DigestEpoch::new(4);
        let (stale_stamp, _, _) = epoch.begin_task();
        epoch.restart();
        let (current_stamp, _, _) = epoch.begin_task();

        let mut entries = vec![entry_with_status("a.txt", RecStatus::Computing)];
        let mut reasons = std::collections::HashMap::new();
        let reason = Some(FailedRowReason {
            kind: forskscope_compare::IoErrorKind::PermissionDenied,
            side: ErrorSide::Left,
        });

        apply_epoch_result(
            &mut entries,
            &mut reasons,
            Path::new("a.txt"),
            RecStatus::Unreadable,
            reason,
            stale_stamp,
            &epoch,
        );
        assert!(
            reasons.is_empty(),
            "a stale-stamp result must not record a reason either"
        );

        apply_epoch_result(
            &mut entries,
            &mut reasons,
            Path::new("a.txt"),
            RecStatus::Unreadable,
            reason,
            current_stamp,
            &epoch,
        );
        assert_eq!(reasons.get(Path::new("a.txt")), reason.as_ref());
    }

    /// Part 3 item 2's second half (review 410 item 3): a replaced list
    /// holds no old reasons - `replace_entries_and_clear_reasons` sets
    /// the new list and clears `reasons` in one call, so a reason from
    /// before the replacement can never be the only thing a later edit
    /// forgets to clear. Falsified by commenting out the `reasons.clear()`
    /// line in `replace_entries_and_clear_reasons` - the second assertion
    /// below then fails (the old reason survives). Restored.
    #[test]
    fn a_replaced_list_holds_no_old_reasons() {
        let mut entries = vec![entry_with_status("a.txt", RecStatus::Unreadable)];
        let mut reasons = std::collections::HashMap::new();
        reasons.insert(
            PathBuf::from("a.txt"),
            FailedRowReason {
                kind: forskscope_compare::IoErrorKind::PermissionDenied,
                side: ErrorSide::Left,
            },
        );

        let new_entries = vec![entry_with_status("b.txt", RecStatus::Computing)];
        replace_entries_and_clear_reasons(&mut entries, &mut reasons, new_entries.clone());

        assert_eq!(entries, new_entries);
        assert!(
            reasons.is_empty(),
            "a reason from before the replacement must not survive it"
        );
    }

    // ── F276 round 2 (review 410 item 2): failed_row_reason_from_digest_outcome ──

    fn core_io_err(
        path: &str,
        kind: forskscope_compare::IoErrorKind,
    ) -> forskscope_compare::CoreError {
        forskscope_compare::CoreError::Io {
            path: Some(PathBuf::from(path)),
            operation: forskscope_compare::IoOperation::Read,
            kind,
            message: "x".into(),
        }
    }

    type DigestOutcomeResult =
        Result<Result<DigestOutcome, forskscope_compare::CoreError>, tokio::task::JoinError>;

    /// Part 3 item 1 (review 410 item 2): every `IoErrorKind`, with the
    /// error's own path equal to the left path, to the right path, and to
    /// neither.
    #[test]
    fn every_kind_is_kept_with_the_right_side_for_left_right_and_an_unmatched_path() {
        use forskscope_compare::IoErrorKind;
        let left = Path::new("/a/left.txt");
        let right = Path::new("/a/right.txt");
        let kinds = [
            IoErrorKind::PermissionDenied,
            IoErrorKind::NotFound,
            IoErrorKind::InUse,
            IoErrorKind::LocationUnavailable,
            IoErrorKind::Other,
        ];
        for kind in kinds {
            let left_outcome: DigestOutcomeResult = Ok(Err(core_io_err("/a/left.txt", kind)));
            assert_eq!(
                failed_row_reason_from_digest_outcome(&left_outcome, left, right),
                Some(FailedRowReason {
                    kind,
                    side: ErrorSide::Left
                }),
                "{kind:?}, left path"
            );

            let right_outcome: DigestOutcomeResult = Ok(Err(core_io_err("/a/right.txt", kind)));
            assert_eq!(
                failed_row_reason_from_digest_outcome(&right_outcome, left, right),
                Some(FailedRowReason {
                    kind,
                    side: ErrorSide::Right
                }),
                "{kind:?}, right path"
            );

            let unmatched_outcome: DigestOutcomeResult =
                Ok(Err(core_io_err("/somewhere/else.txt", kind)));
            assert_eq!(
                failed_row_reason_from_digest_outcome(&unmatched_outcome, left, right),
                Some(FailedRowReason {
                    kind,
                    side: ErrorSide::NotKnown
                }),
                "{kind:?}, unmatched path"
            );
        }
    }

    /// Part 3 item 1's other bullet: every non-error outcome gives `None`
    /// - no reason to keep when there was no error to classify.
    #[test]
    fn every_non_error_outcome_gives_no_reason() {
        let left = Path::new("/a/left.txt");
        let right = Path::new("/a/right.txt");
        let equal: DigestOutcomeResult = Ok(Ok(DigestOutcome::Equal));
        let different: DigestOutcomeResult = Ok(Ok(DigestOutcome::Different));
        let cancelled: DigestOutcomeResult = Ok(Ok(DigestOutcome::Cancelled));
        assert_eq!(
            failed_row_reason_from_digest_outcome(&equal, left, right),
            None
        );
        assert_eq!(
            failed_row_reason_from_digest_outcome(&different, left, right),
            None
        );
        assert_eq!(
            failed_row_reason_from_digest_outcome(&cancelled, left, right),
            None
        );

        // A join error (the blocking task itself panicked) - same real-
        // `JoinError` pattern `a_panicked_digest_task_gives_no_verdict_
        // never_different` below already uses, no public constructor
        // otherwise exists.
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let join_result: DigestOutcomeResult = rt.block_on(async {
            tokio::task::spawn_blocking(
                || -> Result<DigestOutcome, forskscope_compare::CoreError> {
                    panic!("simulated digest-task panic");
                },
            )
            .await
        });
        assert!(join_result.is_err(), "the task must actually have panicked");
        assert_eq!(
            failed_row_reason_from_digest_outcome(&join_result, left, right),
            None
        );
    }

    // F211: `digest_task_status` is the one place a digest task's own
    // result becomes a verdict (or no verdict) - tested directly, no
    // Dioxus runtime needed, the same reasoning `apply_epoch_result`'s own
    // tests above already follow.

    #[test]
    fn a_real_measurement_becomes_its_own_verdict() {
        assert_eq!(
            digest_task_status(Ok(Ok(DigestOutcome::Equal))),
            Some(RecStatus::Equal)
        );
        assert_eq!(
            digest_task_status(Ok(Ok(DigestOutcome::Different))),
            Some(RecStatus::Changed)
        );
    }

    #[test]
    fn a_cancelled_comparison_gives_no_verdict() {
        assert_eq!(digest_task_status(Ok(Ok(DigestOutcome::Cancelled))), None);
    }

    #[test]
    fn an_io_error_is_unreadable_never_a_verdict_of_different() {
        let io_err = std::io::Error::other("permission denied");
        let core_err = forskscope_compare::CoreError::io(
            Path::new("blocked.txt"),
            forskscope_compare::IoOperation::Read,
            &io_err,
        );
        assert_eq!(
            digest_task_status(Ok(Err(core_err))),
            Some(RecStatus::Unreadable),
            "F211: an I/O error must be Unreadable, never a verdict of Different"
        );
    }

    #[test]
    fn a_panicked_digest_task_gives_no_verdict_never_different() {
        // F211: before this handoff, a join error (the blocking task
        // itself panicked) fell back to `Some(RecStatus::Changed)` -
        // asserting a verdict nothing ever measured. A real `JoinError`
        // has no public constructor, so this spawns a task that actually
        // panics and joins it for real - the same `tokio::runtime`
        // pattern `dir_pane.rs`'s own tests already use for async code,
        // no Dioxus runtime involved.
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let join_result = rt.block_on(async {
            tokio::task::spawn_blocking(
                || -> Result<DigestOutcome, forskscope_compare::CoreError> {
                    panic!("simulated digest-task panic");
                },
            )
            .await
        });
        assert!(join_result.is_err(), "the task must actually have panicked");
        assert_eq!(
            digest_task_status(join_result),
            None,
            "F211: a panicked digest task must give no verdict, never Different"
        );
    }

    // F80 §7.1: every `RecStatus` variant must yield a non-empty
    // accessible label, in every supported language - the same shape as
    // `dir_pane.rs`'s `every_row_status_kind_has_a_non_empty_label_in_every_language`.
    // A bare glyph with no `title`/`aria_label` gives a screen reader
    // nothing to announce, and this view's statuses gate the copy
    // controls (`can_copy_left_to_right`/`can_copy_right_to_left`/
    // `can_cmp`), so a screen-reader user currently cannot tell *why* a
    // row offers no copy button.
    #[test]
    fn every_rec_status_has_a_non_empty_label_in_every_language() {
        let statuses = [
            RecStatus::Changed,
            RecStatus::LeftOnly,
            RecStatus::RightOnly,
            RecStatus::LeftOnlyDir,
            RecStatus::RightOnlyDir,
            RecStatus::Equal,
            RecStatus::Computing,
            RecStatus::Unreadable,
            RecStatus::Symlink,
        ];
        for status in statuses {
            for lang in [Lang::En, Lang::Ja] {
                let label = status_label(status, true, None, lang);
                assert!(
                    !label.is_empty(),
                    "{status:?} has an empty accessible label for {lang:?}"
                );
            }
        }
    }

    // F80 §7.2: no two statuses share a label - each must be announceable
    // as a distinct thing. (Explorer's `LeftOnly`/`RightOnly` needed the
    // same fix in review 077 §4b - checked here from the start rather than
    // discovered later.)
    #[test]
    fn no_two_statuses_share_a_label() {
        let statuses = [
            RecStatus::Changed,
            RecStatus::LeftOnly,
            RecStatus::RightOnly,
            RecStatus::LeftOnlyDir,
            RecStatus::RightOnlyDir,
            RecStatus::Equal,
            RecStatus::Computing,
            RecStatus::Unreadable,
            RecStatus::Symlink,
        ];
        let labels: std::collections::HashSet<String> = statuses
            .iter()
            .map(|s| status_label(*s, true, None, Lang::En))
            .collect();
        assert_eq!(
            labels.len(),
            statuses.len(),
            "every RecStatus must have a distinct label"
        );
    }

    // F80: a symlink is reported, not compared - core does not follow
    // cross-root symlinks. The label must say the link was not followed,
    // not merely that one exists, so it does not read as a verdict about
    // the (unexamined) target.
    #[test]
    fn symlink_label_says_not_followed_not_a_verdict() {
        let label = status_label(RecStatus::Symlink, true, None, Lang::En);
        assert!(
            label.to_lowercase().contains("not followed"),
            "the symlink label must say the link was not followed: {label:?}"
        );
    }

    // Review 174 §3: the live view and a comparison report must say the
    // *same* thing for the same `RecStatus` - both now read
    // `forskscope_compare::dir::status_key`, but that is a structural
    // guarantee, not a test; this makes it an explicit, regression-proof
    // one, in both languages. A report never renders mid-scan, so its
    // reading is always `in_progress: false` - asserted against
    // `status_label(status, false, lang)`, not the live (`true`) call the
    // other tests in this module use.
    #[test]
    fn the_live_view_and_a_report_say_the_same_thing_for_every_status_in_both_languages() {
        let statuses = [
            RecStatus::Changed,
            RecStatus::LeftOnly,
            RecStatus::RightOnly,
            RecStatus::LeftOnlyDir,
            RecStatus::RightOnlyDir,
            RecStatus::Equal,
            RecStatus::Computing,
            RecStatus::Unreadable,
            RecStatus::Symlink,
        ];
        for status in statuses {
            for lang in [Lang::En, Lang::Ja] {
                let view_label = status_label(status, false, None, lang);
                let report_label = t(lang, forskscope_compare::dir::status_key(status, false));
                assert_eq!(
                    view_label, report_label,
                    "{status:?}/{lang:?}: the view said {view_label:?}, a report would say {report_label:?}"
                );
            }
        }
    }

    // Review 174 §2a: a Computing row reads differently depending on
    // whether something is actually still comparing it right now.
    #[test]
    fn computing_reads_comparing_while_live_and_not_compared_once_it_is_not() {
        for lang in [Lang::En, Lang::Ja] {
            let live = status_label(RecStatus::Computing, true, None, lang);
            let done = status_label(RecStatus::Computing, false, None, lang);
            assert_ne!(
                live, done,
                "{lang:?}: 'still comparing' and 'stopped without a verdict' must read differently"
            );
        }
    }

    // ── F276 (RFC-080's 2026-12-28 amendment): status_label's reason ─────────

    /// Review 410 item 1: this test is circular - it builds its own
    /// expected text from the same calls `status_label` makes
    /// (`failed_row_catalog_id`, `side_catalog_id`, `tf`), so a wrong
    /// sentence in the code would still pass it. Kept anyway as a
    /// wiring-regression check (every kind/side/language combination is
    /// non-empty and reachable), but it does not stand in for
    /// `the_label_matches_rfc_080s_f259_table_literally` below, which
    /// checks against the amendment's own literal sentences instead.
    #[test]
    fn every_kind_each_side_matches_f259s_catalog_sentence_in_both_languages() {
        use forskscope_compare::IoErrorKind;
        let kinds = [
            IoErrorKind::PermissionDenied,
            IoErrorKind::NotFound,
            IoErrorKind::InUse,
            IoErrorKind::LocationUnavailable,
            IoErrorKind::Other,
        ];
        for lang in [Lang::En, Lang::Ja] {
            for kind in kinds {
                for side in [ErrorSide::Left, ErrorSide::Right] {
                    let reason = Some(FailedRowReason { kind, side });
                    let label = status_label(RecStatus::Unreadable, false, reason, lang);
                    let id = failed_row_catalog_id(kind, side);
                    let side_id = side_catalog_id(side).expect("Left/Right always have one");
                    let expected = tf(lang, id, &[("side", &t(lang, side_id))], None);
                    assert_eq!(label, expected, "{kind:?}/{side:?}/{lang:?}");
                }
            }
        }
    }

    /// Review 410 item 1: the amendment's own literal sentences (RFC-080,
    /// F259's table) - the specification itself, typed in here rather
    /// than rebuilt from the same catalog calls the code under test
    /// makes. One kind on the left, a different kind on the right, in
    /// both languages.
    #[test]
    fn the_label_matches_rfc_080s_f259_table_literally() {
        let in_use_left = Some(FailedRowReason {
            kind: forskscope_compare::IoErrorKind::InUse,
            side: ErrorSide::Left,
        });
        assert_eq!(
            status_label(RecStatus::Unreadable, false, in_use_left, Lang::En),
            "Comparison failed: another program has the left file locked",
        );
        assert_eq!(
            status_label(RecStatus::Unreadable, false, in_use_left, Lang::Ja),
            "比較失敗: 左のファイルを別のプログラムがロックしています",
        );

        let no_permission_right = Some(FailedRowReason {
            kind: forskscope_compare::IoErrorKind::PermissionDenied,
            side: ErrorSide::Right,
        });
        assert_eq!(
            status_label(RecStatus::Unreadable, false, no_permission_right, Lang::En),
            "Comparison failed: you don't have permission to read the right file",
        );
        assert_eq!(
            status_label(RecStatus::Unreadable, false, no_permission_right, Lang::Ja),
            "比較失敗: 右のファイルを読む権限がありません",
        );
    }

    /// Part 3 item 3's other bullet: "a side not known renders
    /// Unreadable, and its Japanese word" - Deep Compare's own existing
    /// bare word (amendment point 2), never the Explorer's "Comparison
    /// failed", which is a different catalog message entirely.
    #[test]
    fn a_side_not_known_reason_keeps_deep_compares_own_bare_word_in_both_languages() {
        for lang in [Lang::En, Lang::Ja] {
            let reason = Some(FailedRowReason {
                kind: forskscope_compare::IoErrorKind::Other,
                side: ErrorSide::NotKnown,
            });
            let label = status_label(RecStatus::Unreadable, false, reason, lang);
            let bare = t(
                lang,
                forskscope_compare::dir::status_key(RecStatus::Unreadable, false),
            );
            assert_eq!(
                label, bare,
                "{lang:?}: an unknown side must keep this view's own word, not the Explorer's"
            );
            assert_ne!(
                label,
                t(lang, "comparison-failed"),
                "{lang:?}: must not fall back to the Explorer's generic word either"
            );
        }
    }

    /// A known-side reason really does change what's rendered, for the
    /// row with no reason at all (`None`, e.g. a row made unreadable
    /// while listing, amendment point 4) - not merely a different string
    /// by coincidence.
    #[test]
    fn a_known_side_reason_overrides_the_bare_unreadable_word() {
        for lang in [Lang::En, Lang::Ja] {
            let reason = Some(FailedRowReason {
                kind: forskscope_compare::IoErrorKind::PermissionDenied,
                side: ErrorSide::Left,
            });
            let with_reason = status_label(RecStatus::Unreadable, false, reason, lang);
            let without = status_label(RecStatus::Unreadable, false, None, lang);
            assert_ne!(
                with_reason, without,
                "{lang:?}: a known-side reason must replace the bare word"
            );
        }
    }

    // ── F82: shared status vocabulary ────────────────────────────────────────

    // Falsification 1/2: `status_glyph` is what `DeepRow` actually calls
    // for its `(icon, cls)` (see its body above) — if it drifted from the
    // shared table (a hardcoded value re-added here, or one arm out of
    // sync with `RowStatusKind`'s side in `ui-logic`), this fails, and so
    // does the cross-view test in `ui-logic` for the six overlapping
    // concepts.
    #[test]
    fn status_glyph_matches_the_shared_vocabulary_for_every_status() {
        let statuses = [
            RecStatus::Changed,
            RecStatus::LeftOnly,
            RecStatus::RightOnly,
            RecStatus::LeftOnlyDir,
            RecStatus::RightOnlyDir,
            RecStatus::Equal,
            RecStatus::Computing,
            RecStatus::Unreadable,
            RecStatus::Symlink,
        ];
        for status in statuses {
            let (icon, cls) = status_glyph(status);
            let expected = forskscope_ui_logic::StatusGlyph::for_rec_status(status);
            assert_eq!(
                icon,
                expected.glyph(),
                "{status:?} glyph must match the shared table"
            );
            assert_eq!(
                cls,
                expected.css_class(),
                "{status:?} CSS class must match the shared table"
            );
        }
    }

    // F82 §2: Equal/Different/Computing must use the target vocabulary
    // (`=`/`≠`/`…`), not Deep Compare's old `✓`/`⚠`/`⊙` — a checkmark reads
    // as approval, a warning triangle claims severity an ordinary diff
    // does not have, and `…` is universally understood where `⊙` was not.
    #[test]
    fn deep_compare_adopts_the_target_glyphs_not_its_old_ones() {
        assert_eq!(status_glyph(RecStatus::Equal).0, '=');
        assert_eq!(status_glyph(RecStatus::Changed).0, '≠');
        assert_eq!(status_glyph(RecStatus::Computing).0, '…');
    }

    // ── fixed_up_selection (RFC-097 stage 3 §3) ───────────────────────────────

    // Falsify by returning `current.map(Path::to_path_buf)` unconditionally
    // (never falling back): a removed-by-filter selection then stays
    // selected, pointing at a row no longer in `visible` - confirmed; restored.
    #[test]
    fn a_selection_the_filter_removed_falls_back_to_the_first_visible_row() {
        let visible = vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")];
        let gone = PathBuf::from("c.txt"); // was selected, no longer visible
        assert_eq!(
            fixed_up_selection(&visible, Some(&gone)),
            Some(PathBuf::from("a.txt"))
        );
    }

    #[test]
    fn a_selection_still_visible_is_kept_exactly_as_is() {
        let visible = vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")];
        assert_eq!(
            fixed_up_selection(&visible, Some(&PathBuf::from("b.txt"))),
            Some(PathBuf::from("b.txt"))
        );
    }

    // The list's first appearance: nothing was ever selected.
    #[test]
    fn no_prior_selection_picks_the_first_visible_row() {
        let visible = vec![PathBuf::from("only.txt")];
        assert_eq!(
            fixed_up_selection(&visible, None),
            Some(PathBuf::from("only.txt"))
        );
    }

    #[test]
    fn an_empty_list_selects_nothing() {
        assert_eq!(fixed_up_selection(&[], None), None);
        assert_eq!(fixed_up_selection(&[], Some(&PathBuf::from("gone"))), None);
    }

    // ── DeepRow markup (RFC-097 stage 3 §3) ───────────────────────────────────

    fn root_with(props: (RecEntry, Option<PathBuf>)) -> Element {
        let (e, selected_path) = props;
        use_context_provider(|| Store::new(AppSettings::default(), Default::default(), false));
        let selected = Signal::new_in_scope(selected_path, ScopeId::ROOT);
        let row_handles = Signal::new_in_scope(std::collections::HashMap::new(), ScopeId::ROOT);
        rsx! {
            DeepRow {
                entry: e, lang: Lang::En,
                left_root: PathBuf::from("/l"), right_root: PathBuf::from("/r"),
                in_progress: false,
                reason: None,
                selected, row_handles,
                prev: None, next: None,
            }
        }
    }

    fn deep_row_text_nodes(selected_path: Option<PathBuf>) -> (Vec<String>, Vec<(String, String)>) {
        let e = entry_with_status("sub/changed.txt", RecStatus::Changed);
        let mut vdom = VirtualDom::new_with_props(root_with, (e, selected_path));
        let mutations = vdom.rebuild_to_vec();
        let texts: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect();
        let attrs: Vec<(String, String)> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute { name, value, .. } => {
                    Some((name.to_string(), format!("{value:?}")))
                }
                _ => None,
            })
            .collect();
        (texts, attrs)
    }

    /// Falsify by dropping the `is_selected &&` half of the actions' guard
    /// (leaving only the status checks): "Compare" then renders on an
    /// unselected row too - confirmed; restored.
    #[test]
    fn an_unselected_row_renders_no_action_buttons() {
        let (texts, attrs) = deep_row_text_nodes(None);
        assert!(
            !texts.iter().any(|t| t == "Compare"),
            "an unselected row must show no actions, got {texts:?}"
        );
        assert!(
            !texts
                .iter()
                .any(|t| t == "Copy to right" || t == "Copy to left"),
            "an unselected row must show no copy actions, got {texts:?}"
        );
        assert!(
            attrs
                .iter()
                .any(|(n, v)| n == "tabindex" && v.contains("-1")),
            "an unselected row must not be a Tab stop, got {attrs:?}"
        );
        assert!(
            attrs
                .iter()
                .any(|(n, v)| n == "aria-selected" && v.contains("false")),
            "an unselected row must carry aria-selected=false, got {attrs:?}"
        );
    }

    /// The converse: the selected row shows every action its status allows,
    /// at full strength (RFC-097 stage 3's own wording) - not dimmed, just
    /// present or absent. Falsify by requiring `is_selected` on nothing: the
    /// "Compare" assertion then fails to distinguish from the unselected
    /// case above (both would pass regardless of the guard).
    #[test]
    fn the_selected_row_shows_every_action_its_status_allows() {
        let (texts, attrs) = deep_row_text_nodes(Some(PathBuf::from("sub/changed.txt")));
        assert!(
            texts.iter().any(|t| t == "Compare"),
            "the selected row must show Compare, got {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Copy to right"),
            "the selected row must show Copy to right, got {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Copy to left"),
            "the selected row must show Copy to left, got {texts:?}"
        );
        assert!(
            attrs
                .iter()
                .any(|(n, v)| n == "tabindex" && v.contains('0') && !v.contains("-1")),
            "the selected row must be the one Tab stop, got {attrs:?}"
        );
        assert!(
            attrs
                .iter()
                .any(|(n, v)| n == "aria-selected" && v.contains("true")),
            "the selected row must carry aria-selected=true, got {attrs:?}"
        );
        assert!(
            attrs.iter().any(|(n, v)| n == "aria-label"
                && v.contains("sub/changed.txt")
                && v.contains("Different")),
            "the selected row's own label must carry its path and status, got {attrs:?}"
        );
    }

    /// F235: a bidi control character in a Deep Compare row's own
    /// `rel_path` never reaches the rendered page raw — `.deep-path`
    /// shows `BidiText`'s own marker, and the row's own `aria-label`
    /// shows the `<U+XXXX>` escape instead. Falsify by reverting
    /// `DeepRow`'s `BidiText { text: path_str.clone(), lang }` back to a
    /// bare `"{path_str}"`, or its `escape_to_plain_marker(&path_str)`
    /// call back to the bare `path_str`: the corresponding assertion
    /// below then fails.
    #[test]
    fn a_bidi_control_character_in_a_deep_rows_own_path_never_reaches_the_rendered_page_raw() {
        let e = entry_with_status("invoice\u{202E}fdp.exe", RecStatus::Changed);
        let mut vdom = VirtualDom::new_with_props(root_with, (e, None));
        let mutations = vdom.rebuild_to_vec();

        let texts: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::CreateTextNode { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect();
        for text in &texts {
            assert!(
                !text.chars().any(forskscope_compare::is_bidi_control),
                "a bidi control character reached a rendered text node: {text:?}"
            );
        }
        assert!(
            texts.iter().any(|t| t.contains("RLO")),
            "expected the RLO marker token among the rendered text nodes: {texts:?}"
        );

        let labels: Vec<String> = mutations
            .edits
            .iter()
            .filter_map(|m| match m {
                dioxus_core::Mutation::SetAttribute {
                    name: "aria-label",
                    value,
                    ..
                } => Some(format!("{value:?}")),
                _ => None,
            })
            .collect();
        assert!(
            !labels.iter().any(|l| l.contains('\u{202E}')),
            "the raw control character must never reach aria-label either: {labels:?}"
        );
        assert!(
            labels.iter().any(|l| l.contains("<U+202E>")),
            "expected the <U+202E> escape among the aria-label values: {labels:?}"
        );
    }
}
