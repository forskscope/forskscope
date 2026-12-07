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
