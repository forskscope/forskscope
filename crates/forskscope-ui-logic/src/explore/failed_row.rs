//! A failed comparison row's status label (F259, RFC-080's amendment,
//! "A failed comparison says why").
//!
//! `forskscope-ui-logic` keeps no i18n of its own (RFC-093 crate
//! boundaries, the same reason [`crate::compare::save_error`] returns
//! catalog ids rather than text) — these functions name *which* catalog
//! message and *which* side word, never the label text itself; the
//! caller looks both up with `t`/`tf`.

use std::path::Path;

use forskscope_compare::CoreError;
use forskscope_compare::dir::ErrorSide;
use forskscope_compare::error::IoErrorKind;

/// F259 point 2: which side an error happened on, found by comparing the
/// error's own path against the pair's two paths — never guessed. Only
/// `CoreError::Io` carries a path; every other variant has none to
/// compare, so it is `NotKnown` by construction, not a special case here.
pub fn classify_error_side(error: &CoreError, left: &Path, right: &Path) -> ErrorSide {
    let CoreError::Io { path: Some(p), .. } = error else {
        return ErrorSide::NotKnown;
    };
    if p == left {
        ErrorSide::Left
    } else if p == right {
        ErrorSide::Right
    } else {
        ErrorSide::NotKnown
    }
}

/// F259 point 3: the I/O error's kind, or `Other` when `error` isn't
/// `CoreError::Io` at all (nothing to classify — e.g. a task panic, which
/// carries no `std::io::Error` to begin with).
pub fn classify_error_kind(error: &CoreError) -> IoErrorKind {
    match error {
        CoreError::Io { kind, .. } => *kind,
        _ => IoErrorKind::Other,
    }
}

/// The catalog id for a failed row's status label, by kind and side
/// (handoff 145 round 2, review 378's decision). `NotKnown` always
/// returns the existing `"comparison-failed"` id, whatever the kind — the
/// amendment names no text for an unknown side, so the label must not
/// guess one; folder rows already use this same id, so this adds no new
/// text. Otherwise, F259's table: five kinds, each one message
/// parameterized by `{ $side }`.
pub fn failed_row_catalog_id(kind: IoErrorKind, side: ErrorSide) -> &'static str {
    if side == ErrorSide::NotKnown {
        return "comparison-failed";
    }
    match kind {
        IoErrorKind::PermissionDenied => "failed-row-no-permission",
        IoErrorKind::NotFound => "failed-row-gone",
        IoErrorKind::InUse => "failed-row-in-use",
        IoErrorKind::LocationUnavailable => "failed-row-location-unavailable",
        IoErrorKind::Other => "failed-row-other",
    }
}

/// The catalog id for `{ $side }`'s own value — its own words, round 2's
/// decision: the amendment says "the same words" the column header uses,
/// not the same ids, so this doesn't share `"left"`/`"right"` (those are
/// title case, for a header) with this label's lowercase, mid-sentence
/// use. `NotKnown` has nothing to fill, since `failed_row_catalog_id`
/// never returns an id with a `{ $side }` placeholder for it.
pub fn side_catalog_id(side: ErrorSide) -> Option<&'static str> {
    match side {
        ErrorSide::Left => Some("failed-row-side-left"),
        ErrorSide::Right => Some("failed-row-side-right"),
        ErrorSide::NotKnown => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forskscope_compare::IoOperation;
    use std::path::PathBuf;

    fn io_err(path: &str, kind: IoErrorKind) -> CoreError {
        CoreError::Io {
            path: Some(PathBuf::from(path)),
            operation: IoOperation::Read,
            kind,
            message: "x".into(),
        }
    }

    // ── side, by comparing the error's path against the pair ──────────────────

    #[test]
    fn side_is_left_when_the_error_path_is_the_left_path() {
        let left = Path::new("/a/left.txt");
        let right = Path::new("/a/right.txt");
        let e = io_err("/a/left.txt", IoErrorKind::Other);
        assert_eq!(classify_error_side(&e, left, right), ErrorSide::Left);
    }

    #[test]
    fn side_is_right_when_the_error_path_is_the_right_path() {
        let left = Path::new("/a/left.txt");
        let right = Path::new("/a/right.txt");
        let e = io_err("/a/right.txt", IoErrorKind::Other);
        assert_eq!(classify_error_side(&e, left, right), ErrorSide::Right);
    }

    #[test]
    fn side_is_not_known_when_the_error_path_matches_neither_side() {
        let left = Path::new("/a/left.txt");
        let right = Path::new("/a/right.txt");
        let e = io_err("/somewhere/else.txt", IoErrorKind::Other);
        assert_eq!(classify_error_side(&e, left, right), ErrorSide::NotKnown);
    }

    #[test]
    fn side_is_not_known_when_the_error_carries_no_path() {
        let left = Path::new("/a/left.txt");
        let right = Path::new("/a/right.txt");
        let e = CoreError::Io {
            path: None,
            operation: IoOperation::Read,
            kind: IoErrorKind::Other,
            message: "x".into(),
        };
        assert_eq!(classify_error_side(&e, left, right), ErrorSide::NotKnown);
    }

    #[test]
    fn side_is_not_known_for_a_non_io_error() {
        let left = Path::new("/a/left.txt");
        let right = Path::new("/a/right.txt");
        let e = CoreError::Unsupported {
            message: "x".into(),
        };
        assert_eq!(classify_error_side(&e, left, right), ErrorSide::NotKnown);
    }

    // ── kind ────────────────────────────────────────────────────────────────

    #[test]
    fn kind_is_read_straight_from_a_real_io_error() {
        let e = io_err("/a/left.txt", IoErrorKind::PermissionDenied);
        assert_eq!(classify_error_kind(&e), IoErrorKind::PermissionDenied);
    }

    #[test]
    fn kind_is_other_for_a_non_io_error() {
        let e = CoreError::Unsupported {
            message: "x".into(),
        };
        assert_eq!(classify_error_kind(&e), IoErrorKind::Other);
    }

    // ── catalog ids, one per kind ──────────────────────────────────────────

    #[test]
    fn every_kind_has_its_own_catalog_id() {
        let ids = [
            failed_row_catalog_id(IoErrorKind::PermissionDenied, ErrorSide::Left),
            failed_row_catalog_id(IoErrorKind::NotFound, ErrorSide::Left),
            failed_row_catalog_id(IoErrorKind::InUse, ErrorSide::Left),
            failed_row_catalog_id(IoErrorKind::LocationUnavailable, ErrorSide::Left),
            failed_row_catalog_id(IoErrorKind::Other, ErrorSide::Left),
        ];
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(
            unique.len(),
            ids.len(),
            "every kind must have a distinct id"
        );
    }

    #[test]
    fn a_not_known_side_always_gives_comparison_failed_whatever_the_kind() {
        for kind in [
            IoErrorKind::PermissionDenied,
            IoErrorKind::NotFound,
            IoErrorKind::InUse,
            IoErrorKind::LocationUnavailable,
            IoErrorKind::Other,
        ] {
            assert_eq!(
                failed_row_catalog_id(kind, ErrorSide::NotKnown),
                "comparison-failed",
                "{kind:?}"
            );
        }
    }

    #[test]
    fn side_known_cases_have_an_id_side_not_known_has_none() {
        assert_eq!(
            side_catalog_id(ErrorSide::Left),
            Some("failed-row-side-left")
        );
        assert_eq!(
            side_catalog_id(ErrorSide::Right),
            Some("failed-row-side-right")
        );
        assert_eq!(side_catalog_id(ErrorSide::NotKnown), None);
    }
}
