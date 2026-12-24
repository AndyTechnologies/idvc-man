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
}
