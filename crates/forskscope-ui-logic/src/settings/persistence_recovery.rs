//! Settings-persistence recovery view-model (RFC-076 §"User-facing
//! behavior").
//!
//! [`SettingsRecoveryView::from_resolution`] maps a core
//! [`SettingsRuntimeResolution`] — the decision about what value this run
//! uses — into what a settings-recovery dialog needs to render: a blocking
//! incompatibility/corruption dialog with ordered recovery actions. Same
//! "core decides, ui-logic renders" split as
//! [`crate::compare::save_error::SaveErrorView`].
//!
//! F248 (RFC-076's 2026-12-28 amendment) removed the one-time migration
//! notice this view used to also carry: a v0 file is `CorruptPreserved`
//! now, like any other unversioned file, never silently migrated.

use forskscope_desktop::persist::schema::PersistenceError;
use forskscope_desktop::persist::schema::settings::runtime::{
    SettingsRuntimeOutcome, SettingsRuntimeResolution,
};

/// Ordered actions for a blocking recovery dialog. `ChooseAnotherLocation`
/// is not offered: RFC-076 lists it only "if that capability is later
/// approved", and it is not implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryDialogAction {
    Exit,
    /// Proceed using `resolution.value`, which is temporary defaults for
    /// `Incompatible`/`CorruptPreserved` (review 038: the file is preserved
    /// unread/unparsed).
    ContinueWithTemporaryDefaults,
    ResetAndBackupOriginal,
}

/// Catalog id for a [`RecoveryDialogAction`]'s button label (review 239
/// §2.2/F238: this used to return the English text directly, and the
/// call site wrapped it in `t()` as if it already were an id — a silent
/// fallback-to-English bug, not a working translation). Shares its ids
/// with [`crate::session::persistence_recovery::action_label`] — same
/// actions, same English text, so one catalog entry each rather than two
/// identical ones.
pub fn action_label(action: RecoveryDialogAction) -> &'static str {
    match action {
        RecoveryDialogAction::Exit => "recovery-dialog-action-exit",
        RecoveryDialogAction::ContinueWithTemporaryDefaults => {
            "recovery-dialog-action-continue-with-defaults"
        }
        RecoveryDialogAction::ResetAndBackupOriginal => "recovery-dialog-action-reset-and-back-up",
    }
}

/// A blocking dialog for a future-version, corrupt, or unwritable settings
/// file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryDialogView {
    pub title: String,
    pub body: String,
    pub actions: Vec<RecoveryDialogAction>,
}

/// Everything the settings-recovery UI needs, derived from one
/// [`SettingsRuntimeResolution`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsRecoveryView {
    pub dialog: Option<RecoveryDialogView>,
}

impl SettingsRecoveryView {
    pub fn from_resolution(resolution: &SettingsRuntimeResolution) -> Self {
        match &resolution.outcome {
            SettingsRuntimeOutcome::Fresh | SettingsRuntimeOutcome::Current => {
                Self { dialog: None }
            }
            SettingsRuntimeOutcome::Incompatible { schema, version } => Self {
                dialog: Some(RecoveryDialogView {
                    title: "Settings file is from a newer version".into(),
                    body: format!(
                        "This settings file uses \"{schema}\" schema version {version}, which this version of ForskScope does not understand. The file has not been modified. Changes you make this session will not be saved."
                    ),
                    actions: vec![
                        RecoveryDialogAction::Exit,
                        RecoveryDialogAction::ContinueWithTemporaryDefaults,
                    ],
                }),
            },
            SettingsRuntimeOutcome::CorruptPreserved {
                detail: PersistenceError::Unversioned,
            } => Self {
                dialog: Some(RecoveryDialogView {
                    title: "Settings file could not be read".into(),
                    body: "This settings file was written by ForskScope 0.165.0 or earlier, \
                           which this version no longer reads. It is kept unchanged. Changes \
                           you make this session will not be saved unless you reset it."
                        .into(),
                    actions: vec![
                        RecoveryDialogAction::ContinueWithTemporaryDefaults,
                        RecoveryDialogAction::ResetAndBackupOriginal,
                    ],
                }),
            },
            SettingsRuntimeOutcome::CorruptPreserved { detail } => Self {
                dialog: Some(RecoveryDialogView {
                    title: "Settings file could not be read".into(),
                    body: format!(
                        "The settings file is preserved but could not be parsed: {detail}. Changes you make this session will not be saved unless you reset it."
                    ),
                    actions: vec![
                        RecoveryDialogAction::ContinueWithTemporaryDefaults,
                        RecoveryDialogAction::ResetAndBackupOriginal,
                    ],
                }),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forskscope_desktop::persist::schema::settings::PersistedSettings;

    #[test]
    fn all_recovery_dialog_actions_have_non_empty_labels() {
        for action in [
            RecoveryDialogAction::Exit,
            RecoveryDialogAction::ContinueWithTemporaryDefaults,
            RecoveryDialogAction::ResetAndBackupOriginal,
        ] {
            assert!(!action_label(action).is_empty());
        }
    }

    fn resolution(
        outcome: SettingsRuntimeOutcome,
        write_disabled: bool,
    ) -> SettingsRuntimeResolution {
        SettingsRuntimeResolution {
            value: PersistedSettings::default(),
            write_disabled,
            outcome,
            raw_bytes: None,
        }
    }

    #[test]
    fn fresh_has_no_dialog() {
        let view = SettingsRecoveryView::from_resolution(&resolution(
            SettingsRuntimeOutcome::Fresh,
            false,
        ));
        assert!(view.dialog.is_none());
    }

    #[test]
    fn current_has_no_dialog() {
        let view = SettingsRecoveryView::from_resolution(&resolution(
            SettingsRuntimeOutcome::Current,
            false,
        ));
        assert!(view.dialog.is_none());
    }

    /// F248 (RFC-076's 2026-12-28 amendment): an unversioned file (a v0
    /// fixture included) gets its own wording, distinct from every other
    /// `CorruptPreserved` reason, but the same title and action set as the
    /// generic case below.
    #[test]
    fn unversioned_shows_its_own_wording_with_the_generic_corrupt_actions() {
        let view = SettingsRecoveryView::from_resolution(&resolution(
            SettingsRuntimeOutcome::CorruptPreserved {
                detail: PersistenceError::Unversioned,
            },
            true,
        ));
        let dialog = view.dialog.expect("must produce a dialog");
        assert_eq!(dialog.title, "Settings file could not be read");
        assert!(dialog.body.contains("0.165.0"));
        assert!(
            dialog
                .actions
                .contains(&RecoveryDialogAction::ContinueWithTemporaryDefaults)
        );
        assert!(
            dialog
                .actions
                .contains(&RecoveryDialogAction::ResetAndBackupOriginal)
        );
        assert!(!dialog.actions.contains(&RecoveryDialogAction::Exit));
    }

    #[test]
    fn incompatible_shows_exit_and_continue_but_not_reset() {
        let view = SettingsRecoveryView::from_resolution(&resolution(
            SettingsRuntimeOutcome::Incompatible {
                schema: "settings".into(),
                version: 99,
            },
            true,
        ));
        let dialog = view.dialog.expect("must produce a dialog");
        assert!(dialog.actions.contains(&RecoveryDialogAction::Exit));
        assert!(
            dialog
                .actions
                .contains(&RecoveryDialogAction::ContinueWithTemporaryDefaults)
        );
        assert!(
            !dialog
                .actions
                .contains(&RecoveryDialogAction::ResetAndBackupOriginal),
            "a future file must never be offered for reset — it may be valid to a newer build"
        );
        assert!(dialog.body.contains("99"));
        assert!(
            dialog.body.to_lowercase().contains("will not be saved"),
            "F28: the dialog must state that changes will not persist"
        );
    }

    #[test]
    fn corrupt_shows_continue_and_reset_but_not_exit() {
        let view = SettingsRecoveryView::from_resolution(&resolution(
            SettingsRuntimeOutcome::CorruptPreserved {
                detail: PersistenceError::MalformedJson,
            },
            true,
        ));
        let dialog = view.dialog.expect("must produce a dialog");
        assert!(
            dialog
                .actions
                .contains(&RecoveryDialogAction::ContinueWithTemporaryDefaults)
        );
        assert!(
            dialog
                .actions
                .contains(&RecoveryDialogAction::ResetAndBackupOriginal)
        );
        assert!(!dialog.actions.contains(&RecoveryDialogAction::Exit));
        assert!(
            dialog.body.to_lowercase().contains("will not be saved"),
            "F28: the dialog must state that changes will not persist"
        );
    }
}
