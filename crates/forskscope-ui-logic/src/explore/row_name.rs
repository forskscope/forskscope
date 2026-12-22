//! Handoff 141 stage 2 (F257, decision 5): an Explorer row's accessible
//! name, "file name, status label" — one function, so the Explorer's two
//! panes and any test build the exact same name the same way.

use crate::diff_decoration::{BidiMarkedPart, split_bidi_marks};

/// `file_name`'s text, then `status_label`, comma-joined. `file_name` goes
/// through the same control-to-marker substitution `BidiText` renders
/// (`split_bidi_marks`, F235/RFC-100 §2) — each bidi control's marker
/// token (e.g. `"RLO"`) takes its place, so a name carrying one shows up as
/// text in the accessible name rather than reordering it.
pub fn row_accessible_name(file_name: &str, status_label: &str) -> String {
    let safe_name: String = split_bidi_marks(file_name)
        .into_iter()
        .map(|part| match part {
            BidiMarkedPart::Plain(s) => s,
            BidiMarkedPart::Marker { token, .. } => token.to_string(),
        })
        .collect();
    format!("{safe_name}, {status_label}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_the_name_and_the_status_with_a_comma() {
        assert_eq!(
            row_accessible_name("report.txt", "Different"),
            "report.txt, Different"
        );
    }

    /// Falsifies a raw-concatenation shortcut: without the comma/space,
    /// this would read "report.txtDifferent" and the assertion above
    /// would fail — confirmed by temporarily removing the separator.
    #[test]
    fn a_bidi_control_in_the_name_shows_its_marker_token_not_the_control_character() {
        let name_with_rlo = "a\u{202E}b";
        let got = row_accessible_name(name_with_rlo, "Equal");
        assert_eq!(got, "aRLOb, Equal");
        assert!(!got.contains('\u{202E}'));
    }

    #[test]
    fn a_plain_name_with_no_bidi_controls_passes_through_unchanged() {
        assert_eq!(
            row_accessible_name("normal-file.txt", "Only on the left"),
            "normal-file.txt, Only on the left"
        );
    }
}
