//! The automatic digest pass's own batch announcement (F256, RFC-080's
//! amendment, "announce the automatic results").
//!
//! A batch is the automatic comparisons one triggering action starts
//! (opening/navigating a pair, expanding a folder, changing what's shown).
//! This module is the rule for *whether* and *what* to announce once a
//! batch has settled — never the text itself (RFC-093 crate boundaries,
//! same as [`crate::explore::failed_row`]): the caller looks up each part's
//! catalog id, applies its own plural form, and joins with the translated
//! separator.
//!
//! [`announce_timing`] (handoff 145 round 11, review 395) is a second,
//! separate rule: *when* to post a settled batch's own text, not whether.
//! Windows measured a screen reader commonly missing the summary when the
//! live region carrying it had only just entered the accessibility tree
//! (`normal`, the commonest action, 2 of 5; `late`, which waited, 5 of 5) —
//! a settled batch's text is withheld until the region has existed for at
//! least [`MIN_LIVE_REGION_AGE_BEFORE_FIRST_ANNOUNCE`], not posted the
//! instant it settles.

use std::time::Duration;

/// How many files in a settled batch fell into each row vocabulary bucket
/// (amendment point 5: files only — a folder keeps its own tier-1
/// announcement, so a folder's result is never counted here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BatchCounts {
    pub different: u32,
    pub identical: u32,
    pub failed: u32,
}

/// Which row vocabulary bucket one part of the announcement names
/// (amendment point 6, in the order the message lists them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchPartKind {
    Different,
    Identical,
    Failed,
}

/// The catalog id for one part's text (`"{ $count } different"` etc.,
/// amendment's own message table) — plural-aware, so the caller must pass
/// a count (`tf`, not `t`).
pub fn batch_part_catalog_id(kind: BatchPartKind) -> &'static str {
    match kind {
        BatchPartKind::Different => "batch-announcement-different",
        BatchPartKind::Identical => "batch-announcement-identical",
        BatchPartKind::Failed => "batch-announcement-failed",
    }
}

/// Amendment points 2–6: whether a settled batch is announced, and if so,
/// which non-zero parts, in the message's own order (different, identical,
/// failed). Takes the batch as already settled (every comparison in it has
/// a result — a precondition the caller establishes, since only the caller
/// tracks "still pending"); this function decides only what the settled
/// counts are worth saying.
///
/// - `ran_any`: point 3 — at least one comparison in the batch actually
///   ran. A row that needed no reading (left only, right only) was never
///   `Comparing…`, so it never makes a batch announcement on its own.
/// - `epoch_still_current`: point 4 — the epoch this batch ran under must
///   still be the current one (the user didn't navigate away first).
///
/// Returns `None` when nothing should be announced at all (not ran, not
/// current, or every count is zero — amendment point 6, "zero counts are
/// left out", taken to its conclusion: an announcement with every part left
/// out is no announcement). Otherwise, the non-zero parts in order, each
/// with its count.
pub fn batch_announcement_parts(
    counts: BatchCounts,
    ran_any: bool,
    epoch_still_current: bool,
) -> Option<Vec<(BatchPartKind, u32)>> {
    if !ran_any || !epoch_still_current {
        return None;
    }
    let parts: Vec<(BatchPartKind, u32)> = [
        (BatchPartKind::Different, counts.different),
        (BatchPartKind::Identical, counts.identical),
        (BatchPartKind::Failed, counts.failed),
    ]
    .into_iter()
    .filter(|(_, n)| *n > 0)
    .collect();
    if parts.is_empty() {
        return None;
    }
    Some(parts)
}

/// Round 11 (review 395): how long a live region must have existed before
/// its first batch summary is posted. 1.5 s is the one product change
/// tried first; a caller that re-measures and finds this still too short
/// falls back to 3 s once, per the handoff's own instruction, by passing
/// that value to [`announce_timing`] instead of changing this constant.
pub const MIN_LIVE_REGION_AGE_BEFORE_FIRST_ANNOUNCE: Duration = Duration::from_millis(1500);

/// What a settled batch's own caller must do with its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnounceTiming {
    /// Post the text now.
    PostNow,
    /// Wait until this instant (on the same clock `now` was read from),
    /// then post — unless a newer epoch has started by then, the existing
    /// rule [`batch_announcement_parts`] already enforces, which the
    /// caller re-checks itself since this function only decides timing.
    WaitUntil(Duration),
}

/// Whether a settled batch's own text may be posted yet. `mounted_at` is
/// when the live region carrying it first appeared, `settled_at` is when
/// this particular batch settled (always `<= now`), and `now` is the
/// caller's own current reading of the same clock — a second call after a
/// `WaitUntil` sleep passes the same `mounted_at`/`settled_at` with a
/// later `now`. `settled_at` is not itself compared against anything: the
/// decision only depends on how old the region is *now*, so a batch that
/// settled long after the region was already old enough posts
/// immediately regardless of when exactly it settled.
pub fn announce_timing(
    mounted_at: Duration,
    settled_at: Duration,
    now: Duration,
    min_region_age: Duration,
) -> AnnounceTiming {
    debug_assert!(settled_at <= now, "a batch cannot settle in the future");
    let earliest = mounted_at + min_region_age;
    if now >= earliest {
        AnnounceTiming::PostNow
    } else {
        AnnounceTiming::WaitUntil(earliest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── point 3: only a batch where something actually ran is announced ──────

    #[test]
    fn a_batch_where_nothing_ran_is_never_announced() {
        let counts = BatchCounts {
            different: 3,
            ..Default::default()
        };
        assert_eq!(batch_announcement_parts(counts, false, true), None);
    }

    // ── point 4: never announced if the epoch is no longer current ───────────

    #[test]
    fn a_batch_under_a_stale_epoch_is_never_announced() {
        let counts = BatchCounts {
            different: 3,
            ..Default::default()
        };
        assert_eq!(batch_announcement_parts(counts, true, false), None);
    }

    // ── point 6: zero counts are left out ─────────────────────────────────────

    #[test]
    fn a_zero_count_bucket_is_left_out() {
        let counts = BatchCounts {
            different: 3,
            identical: 0,
            failed: 1,
        };
        let parts = batch_announcement_parts(counts, true, true).unwrap();
        assert_eq!(
            parts,
            vec![(BatchPartKind::Different, 3), (BatchPartKind::Failed, 1)]
        );
    }

    #[test]
    fn all_zero_counts_announce_nothing_even_if_something_ran() {
        let counts = BatchCounts::default();
        assert_eq!(batch_announcement_parts(counts, true, true), None);
    }

    // ── point 6: the parts keep the message's own order ───────────────────────

    #[test]
    fn parts_are_ordered_different_identical_failed() {
        let counts = BatchCounts {
            different: 1,
            identical: 1,
            failed: 1,
        };
        let parts = batch_announcement_parts(counts, true, true).unwrap();
        assert_eq!(
            parts,
            vec![
                (BatchPartKind::Different, 1),
                (BatchPartKind::Identical, 1),
                (BatchPartKind::Failed, 1),
            ]
        );
    }

    // ── point 5: counts files only (nothing here to sum folders in - this
    // function only ever sees what the caller passes, so the real guarantee
    // is at the call site, which must not fold a folder's tier-1 result into
    // `BatchCounts`; that call site is Part 3, not yet wired) ────────────────

    // ── falsification, as the handoff asked: removing the zero-filter
    // breaks `a_zero_count_bucket_is_left_out` ────────────────────────────────
    // Changing the `.filter(|(_, n)| *n > 0)` line above to `.filter(|_| true)`
    // and rerunning that one test gives a real failure:
    //   assertion `left == right` failed
    //     left: [(Different, 3), (Identical, 0), (Failed, 1)]
    //    right: [(Different, 3), (Failed, 1)]
    // Reverted; not committed.

    // ── round 11 (review 395): announce_timing ────────────────────────────────

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A batch settled before the region is old enough waits until it is.
    #[test]
    fn settling_before_the_minimum_age_waits_until_the_deadline() {
        let settled = ms(500);
        assert_eq!(
            announce_timing(Duration::ZERO, settled, settled, ms(1500)),
            AnnounceTiming::WaitUntil(ms(1500))
        );
    }

    /// A batch that settles once the region is already old enough posts
    /// right away.
    #[test]
    fn settling_after_the_minimum_age_posts_now() {
        let settled = ms(2000);
        assert_eq!(
            announce_timing(Duration::ZERO, settled, settled, ms(1500)),
            AnnounceTiming::PostNow
        );
    }

    /// A later recheck (the caller's own sleep-then-retry, after a
    /// `WaitUntil`) posts exactly once the deadline is reached, not before.
    #[test]
    fn a_later_recheck_posts_once_the_deadline_is_reached() {
        let settled = ms(500);
        assert_eq!(
            announce_timing(Duration::ZERO, settled, ms(1499), ms(1500)),
            AnnounceTiming::WaitUntil(ms(1500)),
            "one ms short of the deadline"
        );
        assert_eq!(
            announce_timing(Duration::ZERO, settled, ms(1500), ms(1500)),
            AnnounceTiming::PostNow
        );
    }

    /// A batch that settles long after the region is already old enough
    /// posts now regardless of exactly when it settled (point made in the
    /// doc comment above: `settled_at` doesn't gate the decision, only
    /// `now` does).
    #[test]
    fn a_late_settling_batch_posts_now_however_long_after_mount_it_settled() {
        assert_eq!(
            announce_timing(Duration::ZERO, ms(60_000), ms(60_000), ms(1500)),
            AnnounceTiming::PostNow
        );
    }

    // ── falsification, as the handoff asked: posting unconditionally
    // breaks `settling_before_the_minimum_age_waits_until_the_deadline` ───────
    // Changing this function's body to `let _ = (mounted_at, settled_at,
    // now, min_region_age); AnnounceTiming::PostNow` and rerunning that one
    // test gives a real failure:
    //   assertion `left == right` failed
    //     left: PostNow
    //    right: WaitUntil(1.5s)
    // Reverted; not committed.

    #[test]
    fn every_part_kind_has_its_own_catalog_id() {
        let ids = [
            batch_part_catalog_id(BatchPartKind::Different),
            batch_part_catalog_id(BatchPartKind::Identical),
            batch_part_catalog_id(BatchPartKind::Failed),
        ];
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len());
    }
}
