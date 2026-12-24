//! Operation state machine and coordination model.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    pub fn new(kind: OperationKind, risk: OperationRisk) -> Self {
        Self {
            id: OperationId::new(),
            kind,
            risk,
            state: OperationState::Created,
            current_phase: None,
            created_at: OffsetDateTime::now_utc(),
            completed_at: None,
            journal: Vec::new(),
        }
    }

    pub fn transition(&mut self, phase: OperationPhase, state: OperationState) {
        self.current_phase = Some(phase);
        self.state = state;
        self.journal.push(OperationJournalEntry {
            phase,
            entered_at: OffsetDateTime::now_utc(),
            exited_at: None,
            outcome: None,
            evidence: None,
        });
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
                | (
                    OperationState::WaitingForConsent,
                    OperationState::WaitingForConfirmation
                )
                | (OperationState::WaitingForConsent, OperationState::Preflight)
                | (
                    OperationState::WaitingForConfirmation,
                    OperationState::Running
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
}
