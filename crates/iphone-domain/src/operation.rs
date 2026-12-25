/// Operation state machine and coordination model.
use crate::device::DeviceId;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OperationId(pub Uuid);

#[allow(clippy::new_without_default)]
impl OperationId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationState {
    Created,
    Preflight,
    WaitingForConsent,
    WaitingForConfirmation,
    Running,
    Verifying,
    Succeeded,
    Failed,
    Interrupted,
    RecoveryRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationPhase {
    DeviceCheck,
    BackupCheck,
    FirmwareCheck,
    TssAuthorization,
    Prepare,
    Write,
    Reboot,
    Reconnect,
    PostVerify,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationKind {
    CreateBackup,
    RestoreBackup,
    DownloadFirmware,
    UpdateFirmware,
    InspectFirmware,
    PairDevice,
}

/// Identity of a trusted native tool that an operation may need.
/// Application references tools by this identity, never by an arbitrary
/// filesystem path. The adapter layer maps each identity to a verified,
/// trusted executable path (see `TrustedExecutableRegistry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NativeTool {
    IdeviceId,
    IdeviceInfo,
    IdevicePair,
    IdeviceBackup2,
    Idevicerestore,
    IdeviceEnterRecovery,
    Irecovery,
}

/// Risk classification of an operation. Determines required consent level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationRisk {
    ReadOnly,
    Network,
    LocalWrite,
    DeviceMutation,
    PotentialDataLoss,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub id: OperationId,
    pub device_id: DeviceId,
    pub kind: OperationKind,
    pub risk: OperationRisk,
    pub state: OperationState,
    pub current_phase: Option<OperationPhase>,
    pub created_at: OffsetDateTime,
    pub completed_at: Option<OffsetDateTime>,
    /// Journal of phase transitions and evidence.
    pub journal: Vec<OperationJournalEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationJournalEntry {
    pub phase: OperationPhase,
    pub entered_at: OffsetDateTime,
    pub exited_at: Option<OffsetDateTime>,
    pub outcome: Option<String>,
    pub evidence: Option<String>,
}

impl Operation {
    pub fn new(device_id: DeviceId, kind: OperationKind, risk: OperationRisk) -> Self {
        Self {
            id: OperationId::new(),
            device_id,
            kind,
            risk,
            state: OperationState::Created,
            current_phase: None,
            created_at: OffsetDateTime::now_utc(),
            completed_at: None,
            journal: Vec::new(),
        }
    }

    /// Validates and performs a state transition.
    /// - Checks `allowed_transition(from, to)`; returns `OperationNotAllowed` if prohibited.
    /// - Closes the previous journal phase (sets `exited_at` + `outcome`) before recording the new phase.
    /// - Sets `completed_at` for terminal states: `Succeeded`, `Failed`, `Interrupted`, `RecoveryRequired`.
    /// - On success, pushes a new journal entry for the new phase.
    /// - Does NOT modify state on a prohibited transition.
    pub fn transition(
        &mut self,
        phase: OperationPhase,
        state: OperationState,
    ) -> Result<(), DomainError> {
        // Validate transition via the state machine
        if !Operation::allowed_transition(self.state, state) {
            return Err(DomainError::OperationNotAllowed(format!(
                "Transition from {:?} to {:?} not allowed",
                self.state, state
            )));
        }

        // Close previous phase in journal: set exited_at + outcome if still open
        if let Some(last) = self.journal.last_mut()
            && last.exited_at.is_none()
        {
            last.exited_at = Some(OffsetDateTime::now_utc());
            match state {
                OperationState::Succeeded => {
                    last.outcome = Some("success".into());
                }
                OperationState::Failed => {
                    last.outcome = Some("failure".into());
                }
                OperationState::Interrupted => {
                    last.outcome = Some("interrupted".into());
                }
                OperationState::RecoveryRequired => {
                    last.outcome = Some("recovery_required".into());
                }
                _ => {
                    last.outcome = Some("transition".into());
                }
            }
        }

        // Set completed_at for terminal states
        let new_completed_at = match state {
            OperationState::Succeeded
            | OperationState::Failed
            | OperationState::Interrupted
            | OperationState::RecoveryRequired => Some(OffsetDateTime::now_utc()),
            _ => self.completed_at,
        };

        // Apply the transition
        self.current_phase = Some(phase);
        self.state = state;
        self.completed_at = new_completed_at;

        // Add new journal entry for the new phase
        self.journal.push(OperationJournalEntry {
            phase,
            entered_at: OffsetDateTime::now_utc(),
            exited_at: None,
            outcome: None,
            evidence: None,
        });

        Ok(())
    }

    /// Returns true if the state transition `from` -> `to` is allowed by the
    /// operation state machine.
    pub fn allowed_transition(from: OperationState, to: OperationState) -> bool {
        matches!(
            (from, to),
            (OperationState::Created, OperationState::Preflight)
                | (OperationState::Created, OperationState::WaitingForConsent)
                | (OperationState::Preflight, OperationState::WaitingForConsent)
                | (
                    OperationState::Preflight,
                    OperationState::WaitingForConfirmation
                )
                | (OperationState::Preflight, OperationState::Failed)
                | (
                    OperationState::WaitingForConsent,
                    OperationState::WaitingForConfirmation
                )
                | (OperationState::WaitingForConsent, OperationState::Preflight)
                | (OperationState::WaitingForConsent, OperationState::Failed)
                | (
                    OperationState::WaitingForConfirmation,
                    OperationState::Running
                )
                | (
                    OperationState::WaitingForConfirmation,
                    OperationState::Failed
                )
                | (OperationState::Running, OperationState::Verifying)
                | (OperationState::Running, OperationState::Failed)
                | (OperationState::Running, OperationState::Interrupted)
                | (OperationState::Running, OperationState::RecoveryRequired)
                | (OperationState::Verifying, OperationState::Succeeded)
                | (OperationState::Verifying, OperationState::Failed)
                | (OperationState::RecoveryRequired, OperationState::Preflight)
                | (OperationState::RecoveryRequired, OperationState::Failed)
                | (OperationState::Interrupted, OperationState::Preflight)
                | (OperationState::Interrupted, OperationState::Failed)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn created_can_go_to_preflight() {
        assert!(Operation::allowed_transition(
            OperationState::Created,
            OperationState::Preflight
        ));
    }

    #[test]
    fn created_can_go_to_waiting_for_consent() {
        assert!(Operation::allowed_transition(
            OperationState::Created,
            OperationState::WaitingForConsent
        ));
    }

    #[test]
    fn running_cannot_go_back_to_created() {
        assert!(!Operation::allowed_transition(
            OperationState::Running,
            OperationState::Created
        ));
    }

    #[test]
    fn running_cannot_go_to_succeeded_directly() {
        assert!(!Operation::allowed_transition(
            OperationState::Running,
            OperationState::Succeeded
        ));
    }

    #[test]
    fn verifying_can_go_to_succeeded() {
        assert!(Operation::allowed_transition(
            OperationState::Verifying,
            OperationState::Succeeded
        ));
    }

    #[test]
    fn recovery_required_can_go_to_preflight() {
        assert!(Operation::allowed_transition(
            OperationState::RecoveryRequired,
            OperationState::Preflight
        ));
    }

    #[test]
    fn terminal_states_have_no_outgoing() {
        assert!(!Operation::allowed_transition(
            OperationState::Succeeded,
            OperationState::Preflight
        ));
        assert!(!Operation::allowed_transition(
            OperationState::Failed,
            OperationState::Preflight
        ));
    }

    #[test]
    fn transition_valid_successfully() {
        let mut op = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op.transition(OperationPhase::DeviceCheck, OperationState::Preflight)
            .unwrap();
        assert_eq!(op.state, OperationState::Preflight);
        assert!(op.completed_at.is_none());
    }

    #[test]
    fn transition_prohibited_returns_error_and_unchanged_state() {
        let mut op = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op.state = OperationState::Running;
        let result = op.transition(OperationPhase::Write, OperationState::Succeeded);
        assert!(result.is_err());
        assert_eq!(op.state, OperationState::Running);
        assert!(op.journal.is_empty());
    }

    #[test]
    fn transition_sets_completed_at_on_terminal_states() {
        // Valid path: Created → Preflight → WaitingForConsent → WaitingForConfirmation → Running → Verifying → Succeeded
        let mut op = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op.transition(OperationPhase::DeviceCheck, OperationState::Preflight)
            .unwrap();
        op.transition(
            OperationPhase::BackupCheck,
            OperationState::WaitingForConsent,
        )
        .unwrap();
        op.transition(
            OperationPhase::FirmwareCheck,
            OperationState::WaitingForConfirmation,
        )
        .unwrap();
        op.transition(OperationPhase::Write, OperationState::Running)
            .unwrap();
        op.transition(OperationPhase::PostVerify, OperationState::Verifying)
            .unwrap();
        op.transition(OperationPhase::PostVerify, OperationState::Succeeded)
            .unwrap();
        assert!(op.completed_at.is_some());

        // Valid path to Failed (through Verifying)
        let mut op2 = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op2.transition(OperationPhase::DeviceCheck, OperationState::Preflight)
            .unwrap();
        op2.transition(
            OperationPhase::BackupCheck,
            OperationState::WaitingForConsent,
        )
        .unwrap();
        op2.transition(
            OperationPhase::FirmwareCheck,
            OperationState::WaitingForConfirmation,
        )
        .unwrap();
        op2.transition(OperationPhase::Write, OperationState::Running)
            .unwrap();
        op2.transition(OperationPhase::PostVerify, OperationState::Verifying)
            .unwrap();
        op2.transition(OperationPhase::PostVerify, OperationState::Failed)
            .unwrap();
        assert!(op2.completed_at.is_some());

        // Valid path to Interrupted (through Running)
        let mut op3 = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op3.transition(OperationPhase::DeviceCheck, OperationState::Preflight)
            .unwrap();
        op3.transition(
            OperationPhase::BackupCheck,
            OperationState::WaitingForConsent,
        )
        .unwrap();
        op3.transition(
            OperationPhase::FirmwareCheck,
            OperationState::WaitingForConfirmation,
        )
        .unwrap();
        op3.transition(OperationPhase::Write, OperationState::Running)
            .unwrap();
        op3.transition(OperationPhase::PostVerify, OperationState::Interrupted)
            .unwrap();
        assert!(op3.completed_at.is_some());

        // Valid path to RecoveryRequired (through Running)
        let mut op4 = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op4.transition(OperationPhase::DeviceCheck, OperationState::Preflight)
            .unwrap();
        op4.transition(
            OperationPhase::BackupCheck,
            OperationState::WaitingForConsent,
        )
        .unwrap();
        op4.transition(
            OperationPhase::FirmwareCheck,
            OperationState::WaitingForConfirmation,
        )
        .unwrap();
        op4.transition(OperationPhase::Write, OperationState::Running)
            .unwrap();
        op4.transition(OperationPhase::PostVerify, OperationState::RecoveryRequired)
            .unwrap();
        assert!(op4.completed_at.is_some());
    }

    #[test]
    fn transition_journal_closes_previous_phase() {
        let mut op = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op.transition(OperationPhase::DeviceCheck, OperationState::Preflight)
            .unwrap();
        op.transition(
            OperationPhase::BackupCheck,
            OperationState::WaitingForConsent,
        )
        .unwrap();

        assert!(op.journal[0].exited_at.is_some());
        assert_eq!(op.journal[0].outcome.as_deref(), Some("transition"));
        assert!(op.journal[1].exited_at.is_none());
    }

    #[test]
    fn transition_prohibited_does_not_modify_journal() {
        let mut op = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op.state = OperationState::Running;
        let result = op.transition(OperationPhase::Write, OperationState::Succeeded);
        assert!(result.is_err());
        assert!(op.journal.is_empty());
    }

    #[test]
    fn transition_idempotent_terminal() {
        // Valid path: Created → Preflight → WaitingForConsent → WaitingForConfirmation → Running → Verifying → Succeeded
        let mut op = Operation::new(
            DeviceId::new(),
            OperationKind::CreateBackup,
            OperationRisk::ReadOnly,
        );
        op.transition(OperationPhase::DeviceCheck, OperationState::Preflight)
            .unwrap();
        op.transition(
            OperationPhase::BackupCheck,
            OperationState::WaitingForConsent,
        )
        .unwrap();
        op.transition(
            OperationPhase::FirmwareCheck,
            OperationState::WaitingForConfirmation,
        )
        .unwrap();
        op.transition(OperationPhase::Write, OperationState::Running)
            .unwrap();
        op.transition(OperationPhase::PostVerify, OperationState::Verifying)
            .unwrap();
        op.transition(OperationPhase::PostVerify, OperationState::Succeeded)
            .unwrap();
        // Attempting an invalid transition from Succeeded should fail
        let result = op.transition(OperationPhase::Write, OperationState::Failed);
        assert!(result.is_err());
        assert_eq!(op.state, OperationState::Succeeded);
    }
}
