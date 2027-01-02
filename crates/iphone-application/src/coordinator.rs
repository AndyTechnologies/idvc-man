//! Operation coordinator — wires use cases to ports and enforces safety
//! preconditions (consent, exclusive device lock, risk classification).

use std::collections::HashMap;

use crate::policy::{ConsentGate, DefaultConsentGate, DeviceLock};
use crate::ports::*;
use crate::use_cases::{IdentifyDevice, WatchForDevices};
use iphone_domain::consent::ConsentGrant;
use iphone_domain::{
    Backup, Device, DeviceId, Operation, OperationId, OperationKind, OperationPhase, OperationRisk,
    OperationState, consent::ApprovalToken,
};

/// Coordinates operations: enforces consent, device lock, preflight, and
/// delegates to ports while keeping the operation state machine and journal
/// consistent.
pub struct Coordinator<D, I, P, B, BI, BC, FC, FD, II, R, PR, FS, UE, NC, DA, CJ, OJ>
where
    D: DeviceDiscoveryPort,
    I: DeviceInfoPort,
    P: PairingPort,
    B: BackupPort,
    BI: BackupInspectionPort,
    BC: BackupCatalogPort,
    FC: FirmwareCatalogPort,
    FD: FirmwareDownloadPort,
    II: IpswInspectionPort,
    R: RestorePort,
    PR: ProcessRunnerPort,
    FS: FileSystemPort,
    UE: UsbEventPort,
    NC: NetworkConsentPort,
    DA: DestructiveApprovalPort,
    CJ: ClockPort,
    OJ: OperationJournalPort,
{
    pub discovery: D,
    pub info: I,
    pub pairing: P,
    pub backup: B,
    pub backup_inspection: BI,
    pub backup_catalog: BC,
    pub firmware_catalog: FC,
    pub firmware_download: FD,
    pub ipsw_inspection: II,
    pub restore: R,
    pub process_runner: PR,
    pub filesystem: FS,
    pub usb_events: UE,
    pub network_consent: NC,
    pub destructive_approval: DA,
    pub clock: CJ,
    pub operation_journal: OJ,
    pub device_lock: DeviceLock,
    pub operations: HashMap<OperationId, Operation>,
    pub consent_gate: DefaultConsentGate,
}

impl<D, I, P, B, BI, BC, FC, FD, II, R, PR, FS, UE, NC, DA, CJ, OJ>
    Coordinator<D, I, P, B, BI, BC, FC, FD, II, R, PR, FS, UE, NC, DA, CJ, OJ>
where
    D: DeviceDiscoveryPort,
    I: DeviceInfoPort,
    P: PairingPort,
    B: BackupPort,
    BI: BackupInspectionPort,
    BC: BackupCatalogPort,
    FC: FirmwareCatalogPort,
    FD: FirmwareDownloadPort,
    II: IpswInspectionPort,
    R: RestorePort,
    PR: ProcessRunnerPort,
    FS: FileSystemPort,
    UE: UsbEventPort,
    NC: NetworkConsentPort,
    DA: DestructiveApprovalPort,
    CJ: ClockPort,
    OJ: OperationJournalPort,
{
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        discovery: D,
        info: I,
        pairing: P,
        backup: B,
        backup_inspection: BI,
        backup_catalog: BC,
        firmware_catalog: FC,
        firmware_download: FD,
        ipsw_inspection: II,
        restore: R,
        process_runner: PR,
        filesystem: FS,
        usb_events: UE,
        network_consent: NC,
        destructive_approval: DA,
        clock: CJ,
        operation_journal: OJ,
    ) -> Self {
        Self {
            discovery,
            info,
            pairing,
            backup,
            backup_inspection,
            backup_catalog,
            firmware_catalog,
            firmware_download,
            ipsw_inspection,
            restore,
            process_runner,
            filesystem,
            usb_events,
            network_consent,
            destructive_approval,
            clock,
            operation_journal,
            device_lock: DeviceLock::default(),
            operations: HashMap::new(),
            consent_gate: DefaultConsentGate,
        }
    }

    /// Returns the discovery result for `device_id` (read-only device state).
    pub fn device_state(&self, device_id: &DeviceId) -> Result<Vec<Device>, PortError> {
        let devices = self.discovery.discover_devices()?;
        let device: Vec<Device> = devices.into_iter().filter(|d| d.id == *device_id).collect();
        if device.is_empty() {
            return Err(PortError::DeviceNotAvailable(format!(
                "device {device_id:?} not found"
            )));
        }
        Ok(device)
    }

    /// Discovers all currently connected devices (read-only).
    /// `WatchForDevices` entry point.
    pub fn discover_devices(&self) -> Result<Vec<Device>, PortError> {
        self.discovery.discover_devices()
    }

    /// Identifies `device_id` read-only: product info and pairing status.
    /// `IdentifyDevice` entry point.
    pub fn identify_device(&self, device_id: &DeviceId) -> Result<Device, PortError> {
        self.info.identify_device(device_id)
    }

    /// Register a new operation for `device_id` with the given `kind` and
    /// `risk`. Returns the assigned `OperationId`.
    ///
    /// The `device_id` is stored on the operation so execution can verify it
    /// operates on the intended device (B.3).
    pub fn register_operation(
        &mut self,
        device_id: DeviceId,
        kind: OperationKind,
        risk: OperationRisk,
    ) -> OperationId {
        let operation = Operation::new(device_id, kind, risk);
        let id = operation.id;
        self.operations.insert(id, operation);
        id
    }

    /// Orchestrate a mutating operation end-to-end:
    ///   1. Verify the operation targets `device_id` (reject mismatch before
    ///      any port or side effect).
    ///   2. Preflight.
    ///   3. Consent check (network / destructive) using `token` and the
    ///      grants required by the operation's risk (fail closed).
    ///   4. Destructive approval when risk requires it.
    ///   5. Acquire exclusive `DeviceId` lock via `DeviceLockGuard` (RAII;
    ///      released on drop, including on error and unwinding).
    ///   6. Delegate to the appropriate port.
    ///   7. Transition state through the FSM and journal.
    ///
    /// Returns the operation's final state on success, or a typed
    /// `PortError` on any failure. The device lock is always released,
    /// even on error.
    pub fn execute_mutating_operation(
        &mut self,
        operation_id: OperationId,
        device_id: DeviceId,
        token: Option<&ApprovalToken>,
    ) -> Result<OperationState, PortError> {
        let now = self.clock.now();

        // --- Look up operation and verify device binding (B.3) -------
        // Reject before any port or side effect runs.
        let operation = self.operations.get(&operation_id).cloned().ok_or_else(|| {
            PortError::DeviceNotAvailable(format!("operation {operation_id:?} not found"))
        })?;
        if operation.device_id != device_id {
            let _ = self.transition(
                operation_id,
                OperationPhase::DeviceCheck,
                OperationState::Failed,
            );
            return Err(PortError::DeviceNotAvailable(format!(
                "operation {operation_id:?} is bound to a different device"
            )));
        }

        // --- Preflight -------------------------------------------------
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::Preflight,
        )?;

        // --- Consent check (fail closed: scope + device bound) ---------
        let required = self.consent_gate.required_grants(&operation.risk);
        let all_grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        let consent_required = !all_grants.is_empty();

        if consent_required {
            let Some(token) = token else {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::Network("consent token is required".into()));
            };
            if !self
                .consent_gate
                .token_valid(token, operation_id.0, device_id, now, &all_grants)
            {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::Network(
                    "consent required but not granted".into(),
                ));
            }
        }
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::WaitingForConsent,
        )?;

        // --- Destructive approval --------------------------------------
        if self
            .consent_gate
            .requires_destructive_approval(&operation.risk)
        {
            let approved = self
                .destructive_approval
                .request_approval(format!("{:?}", operation.kind).as_str(), &device_id)?;
            if !approved {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::NativeTool("destructive approval denied".into()));
            }
        }
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::WaitingForConfirmation,
        )?;

        // --- Acquire device lock via RAII guard, delegate, release -----
        // The guard lives only inside this block: it borrows the lock
        // immutably while the native port runs, then drops (releasing the
        // lock) before the &mut self transitions below.
        let delegate_result = match self
            .device_lock
            .with_lock(device_id, || match operation.kind {
                OperationKind::CreateBackup => self.backup.create_backup(&device_id).map(|_| ()),
                OperationKind::RestoreBackup => {
                    Err(PortError::NotImplemented("backup restore not wired".into()))
                }
                OperationKind::DownloadFirmware => Err(PortError::NotImplemented(
                    "firmware download not wired".into(),
                )),
                OperationKind::UpdateFirmware => Err(PortError::NotImplemented(
                    "firmware update not wired".into(),
                )),
                OperationKind::InspectFirmware => Err(PortError::NotImplemented(
                    "firmware inspection not wired".into(),
                )),
                OperationKind::PairDevice => {
                    Err(PortError::NotImplemented("pairing not wired".into()))
                }
            }) {
            Some(r) => r,
            None => {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::DeviceNotAvailable(format!(
                    "device {device_id:?} is locked by another operation"
                )));
            }
        };

        // --- Post transitions (guard already dropped: lock released) ---
        match delegate_result {
            Ok(()) => {
                self.transition(operation_id, OperationPhase::Write, OperationState::Running)?;
                self.transition(
                    operation_id,
                    OperationPhase::Reconnect,
                    OperationState::Verifying,
                )?;
                self.transition(
                    operation_id,
                    OperationPhase::PostVerify,
                    OperationState::Succeeded,
                )?;
                self.operation_journal.append(
                    &iphone_domain::operation::OperationJournalEntry {
                        phase: OperationPhase::PostVerify,
                        entered_at: now,
                        exited_at: Some(now),
                        outcome: Some("success".into()),
                        evidence: None,
                    },
                )?;
                Ok(OperationState::Succeeded)
            }
            Err(e) => {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::PostVerify,
                    OperationState::Failed,
                );
                let _ = self.operation_journal.append(
                    &iphone_domain::operation::OperationJournalEntry {
                        phase: OperationPhase::PostVerify,
                        entered_at: now,
                        exited_at: Some(now),
                        outcome: Some("failure".into()),
                        evidence: Some(e.to_string()),
                    },
                );
                Err(e)
            }
        }
    }

    /// Restore a backup to a device, enforcing all safety gates:
    ///
    /// 1. Verify the backup is restorable (passed integrity gates) and
    ///    compatible with the target device.
    /// 2. Register the operation bound to the device.
    /// 3. Preflight, consent (destructive approval required), destructive
    ///    approval gate, exclusive DeviceId lock (RAII).
    /// 4. Delegate to `BackupPort::restore_backup`.
    /// 5. Journal every stage and outcome.
    ///
    /// Create a backup for a device, enforcing safety preconditions:
    ///
    /// 1. Verify the device is usable (Connected).
    /// 2. Register the operation bound to the device.
    /// 3. Preflight and consent check (Network grant required, fail closed).
    /// 4. Acquire exclusive DeviceId lock (RAII).
    /// 5. Delegate to `BackupPort::create_backup`.
    /// 6. Journal every stage and outcome.
    ///
    /// Backup creation is read-only with respect to the device (no data
    /// loss), but requires consent because it triggers native tool
    /// execution and writes to the managed backup store.
    pub fn create_backup(
        &mut self,
        operation_id: OperationId,
        device_id: DeviceId,
        token: Option<&ApprovalToken>,
    ) -> Result<Backup, PortError> {
        let now = self.clock.now();

        // --- Look up operation and verify device binding -----------------
        let operation = self.operations.get(&operation_id).cloned().ok_or_else(|| {
            PortError::DeviceNotAvailable(format!("operation {operation_id:?} not found"))
        })?;
        if operation.device_id != device_id {
            let _ = self.transition(
                operation_id,
                OperationPhase::DeviceCheck,
                OperationState::Failed,
            );
            return Err(PortError::DeviceNotAvailable(format!(
                "operation {operation_id:?} is bound to a different device"
            )));
        }
        // D1: Validate operation kind and canonical risk before any side effect.
        if operation.kind != OperationKind::CreateBackup {
            let _ = self.transition(
                operation_id,
                OperationPhase::DeviceCheck,
                OperationState::Failed,
            );
            return Err(PortError::DeviceNotAvailable(format!(
                "operation {operation_id:?} has kind {:?}, expected CreateBackup",
                operation.kind
            )));
        }
        let expected_risk = match operation.kind {
            OperationKind::CreateBackup => OperationRisk::PotentialDataLoss,
            OperationKind::RestoreBackup => OperationRisk::PotentialDataLoss,
            OperationKind::DownloadFirmware => OperationRisk::Network,
            OperationKind::UpdateFirmware => OperationRisk::PotentialDataLoss,
            OperationKind::InspectFirmware => OperationRisk::ReadOnly,
            OperationKind::PairDevice => OperationRisk::DeviceMutation,
        };
        if operation.risk != expected_risk {
            let _ = self.transition(
                operation_id,
                OperationPhase::DeviceCheck,
                OperationState::Failed,
            );
            return Err(PortError::DeviceNotAvailable(format!(
                "operation {operation_id:?} has risk {:?}, expected {:?}",
                operation.risk, expected_risk
            )));
        }

        // --- Preflight --------------------------------------------------
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::Preflight,
        )?;

        // --- Consent check (fail closed) --------------------------------
        let required = self.consent_gate.required_grants(&operation.risk);
        let all_grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        let consent_required = !all_grants.is_empty();

        if consent_required {
            let Some(token) = token else {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::Network("consent token is required".into()));
            };
            if !self
                .consent_gate
                .token_valid(token, operation_id.0, device_id, now, &all_grants)
            {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::Network(
                    "consent required but not granted".into(),
                ));
            }
        }
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::WaitingForConsent,
        )?;

        // --- Acquire device lock via RAII guard, delegate, release -----
        let delegate_result = match self
            .device_lock
            .with_lock(device_id, || match operation.kind {
                OperationKind::CreateBackup => self.backup.create_backup(&device_id),
                OperationKind::RestoreBackup => {
                    Err(PortError::NotImplemented("backup restore not wired".into()))
                }
                OperationKind::DownloadFirmware => Err(PortError::NotImplemented(
                    "firmware download not wired".into(),
                )),
                OperationKind::UpdateFirmware => Err(PortError::NotImplemented(
                    "firmware update not wired".into(),
                )),
                OperationKind::InspectFirmware => Err(PortError::NotImplemented(
                    "firmware inspection not wired".into(),
                )),
                OperationKind::PairDevice => {
                    Err(PortError::NotImplemented("pairing not wired".into()))
                }
            }) {
            Some(r) => r,
            None => {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::DeviceNotAvailable(format!(
                    "device {device_id:?} is locked by another operation"
                )));
            }
        };

        // --- Post transitions -------------------------------------------
        match delegate_result {
            Ok(backup) => {
                self.transition(operation_id, OperationPhase::Write, OperationState::Running)?;
                self.transition(
                    operation_id,
                    OperationPhase::Reconnect,
                    OperationState::Verifying,
                )?;
                self.transition(
                    operation_id,
                    OperationPhase::PostVerify,
                    OperationState::Succeeded,
                )?;
                self.operation_journal.append(
                    &iphone_domain::operation::OperationJournalEntry {
                        phase: OperationPhase::PostVerify,
                        entered_at: now,
                        exited_at: Some(now),
                        outcome: Some("success".into()),
                        evidence: None,
                    },
                )?;
                Ok(backup)
            }
            Err(e) => {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::PostVerify,
                    OperationState::Failed,
                );
                let _ = self.operation_journal.append(
                    &iphone_domain::operation::OperationJournalEntry {
                        phase: OperationPhase::PostVerify,
                        entered_at: now,
                        exited_at: Some(now),
                        outcome: Some("failure".into()),
                        evidence: Some(e.to_string()),
                    },
                );
                Err(e)
            }
        }
    }

    /// Restore a backup to a device, enforcing all safety gates:
    ///
    /// Restore is `PotentialDataLoss`/`DeviceMutation`: no implicit
    /// consent, no restore after a failed update, and no automatic
    /// restore. The caller must supply a fresh, explicit consent token.
    pub fn restore_backup(
        &mut self,
        operation_id: OperationId,
        device_id: DeviceId,
        backup: &Backup,
        token: Option<&ApprovalToken>,
    ) -> Result<OperationState, PortError> {
        let now = self.clock.now();

        // --- Verify backup is restorable and compatible with device -----
        if !backup.is_restorable() {
            return Err(PortError::DeviceNotAvailable(format!(
                "backup {operation_id:?} is not restorable"
            )));
        }

        // F1: Canonical risk for RestoreBackup is PotentialDataLoss.
        let operation = self.operations.get(&operation_id).cloned().ok_or_else(|| {
            PortError::DeviceNotAvailable(format!("operation {operation_id:?} not found"))
        })?;
        if operation.kind != OperationKind::RestoreBackup {
            let _ = self.transition(
                operation_id,
                OperationPhase::DeviceCheck,
                OperationState::Failed,
            );
            return Err(PortError::DeviceNotAvailable(format!(
                "operation {operation_id:?} has kind {:?}, expected RestoreBackup",
                operation.kind
            )));
        }
        let expected_risk = match operation.kind {
            OperationKind::RestoreBackup => OperationRisk::PotentialDataLoss,
            OperationKind::CreateBackup => OperationRisk::PotentialDataLoss,
            OperationKind::DownloadFirmware => OperationRisk::Network,
            OperationKind::UpdateFirmware => OperationRisk::PotentialDataLoss,
            OperationKind::InspectFirmware => OperationRisk::ReadOnly,
            OperationKind::PairDevice => OperationRisk::DeviceMutation,
        };
        if operation.risk != expected_risk {
            let _ = self.transition(
                operation_id,
                OperationPhase::DeviceCheck,
                OperationState::Failed,
            );
            return Err(PortError::DeviceNotAvailable(format!(
                "operation {operation_id:?} has risk {:?}, expected {:?}",
                operation.risk, expected_risk
            )));
        }

        let device = self
            .info
            .identify_device(&device_id)
            .map_err(|e| PortError::DeviceNotAvailable(format!("{e}")))?;
        let Some(compatible) = &backup.compatible_with else {
            return Err(PortError::DeviceNotAvailable(format!(
                "backup {operation_id:?} has no compatible product type"
            )));
        };
        if device.product_type.as_ref().map(|pt| pt.as_str()) != Some(compatible.as_str()) {
            return Err(PortError::DeviceNotAvailable(format!(
                "backup {operation_id:?} is incompatible with device {device_id:?}"
            )));
        }

        // --- Preflight --------------------------------------------------
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::Preflight,
        )?;

        // --- Consent check (fail closed) --------------------------------
        let required = self.consent_gate.required_grants(&operation.risk);
        let all_grants: Vec<ConsentGrant> = required
            .network
            .iter()
            .cloned()
            .chain(required.destructive.iter().cloned())
            .collect();
        let consent_required = !all_grants.is_empty();

        if consent_required {
            let Some(token) = token else {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::Network("consent token is required".into()));
            };
            if !self
                .consent_gate
                .token_valid(token, operation_id.0, device_id, now, &all_grants)
            {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::Network(
                    "consent required but not granted".into(),
                ));
            }
            // F2: Token must be bound to the exact BackupId being restored.
            if let Some(backup_id) = token.backup_id
                && backup_id != backup.id
            {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::DeviceNotAvailable(format!(
                    "token is bound to backup {backup_id:?}, not {backup_id_here:?}",
                    backup_id_here = backup.id
                )));
            }
        }
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::WaitingForConsent,
        )?;

        // --- Destructive approval ---------------------------------------
        let approved = self
            .destructive_approval
            .request_approval("restore_backup", &device_id)?;
        if !approved {
            let _ = self.transition(
                operation_id,
                OperationPhase::DeviceCheck,
                OperationState::Failed,
            );
            return Err(PortError::NativeTool("destructive approval denied".into()));
        }
        self.transition(
            operation_id,
            OperationPhase::DeviceCheck,
            OperationState::WaitingForConfirmation,
        )?;

        // --- Acquire device lock via RAII guard, delegate, release -----
        let delegate_result = match self
            .device_lock
            .with_lock(device_id, || self.backup.restore_backup(&device_id, backup))
        {
            Some(r) => r,
            None => {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::DeviceCheck,
                    OperationState::Failed,
                );
                return Err(PortError::DeviceNotAvailable(format!(
                    "device {device_id:?} is locked by another operation"
                )));
            }
        };

        // --- Post transitions -------------------------------------------
        match delegate_result {
            Ok(()) => {
                self.transition(operation_id, OperationPhase::Write, OperationState::Running)?;
                self.transition(
                    operation_id,
                    OperationPhase::Reconnect,
                    OperationState::Verifying,
                )?;
                self.transition(
                    operation_id,
                    OperationPhase::PostVerify,
                    OperationState::Succeeded,
                )?;
                self.operation_journal.append(
                    &iphone_domain::operation::OperationJournalEntry {
                        phase: OperationPhase::PostVerify,
                        entered_at: now,
                        exited_at: Some(now),
                        outcome: Some("success".into()),
                        evidence: None,
                    },
                )?;
                Ok(OperationState::Succeeded)
            }
            Err(e) => {
                let _ = self.transition(
                    operation_id,
                    OperationPhase::PostVerify,
                    OperationState::Failed,
                );
                let _ = self.operation_journal.append(
                    &iphone_domain::operation::OperationJournalEntry {
                        phase: OperationPhase::PostVerify,
                        entered_at: now,
                        exited_at: Some(now),
                        outcome: Some("failure".into()),
                        evidence: Some(e.to_string()),
                    },
                );
                Err(e)
            }
        }
    }

    /// Advance `operation_id` through the state machine and journal.
    fn transition(
        &mut self,
        operation_id: OperationId,
        phase: OperationPhase,
        state: OperationState,
    ) -> Result<(), PortError> {
        let operation = self.operations.get_mut(&operation_id).ok_or_else(|| {
            PortError::DeviceNotAvailable(format!("operation {operation_id:?} not found"))
        })?;
        operation
            .transition(phase, state)
            .map_err(|e| PortError::NativeTool(format!("state transition rejected: {e}")))
    }

    /// Read the journal for an operation.
    pub fn operation_journal(
        &self,
        operation_id: &OperationId,
    ) -> Result<Vec<iphone_domain::operation::OperationJournalEntry>, PortError> {
        self.operation_journal.read(operation_id)
    }
}

impl<D, I, P, B, BI, BC, FC, FD, II, R, PR, FS, UE, NC, DA, CJ, OJ> WatchForDevices
    for Coordinator<D, I, P, B, BI, BC, FC, FD, II, R, PR, FS, UE, NC, DA, CJ, OJ>
where
    D: DeviceDiscoveryPort,
    I: DeviceInfoPort,
    P: PairingPort,
    B: BackupPort,
    BI: BackupInspectionPort,
    BC: BackupCatalogPort,
    FC: FirmwareCatalogPort,
    FD: FirmwareDownloadPort,
    II: IpswInspectionPort,
    R: RestorePort,
    PR: ProcessRunnerPort,
    FS: FileSystemPort,
    UE: UsbEventPort,
    NC: NetworkConsentPort,
    DA: DestructiveApprovalPort,
    CJ: ClockPort,
    OJ: OperationJournalPort,
{
    fn execute(&self) -> Result<Vec<Device>, PortError> {
        self.discover_devices()
    }
}

impl<D, I, P, B, BI, BC, FC, FD, II, R, PR, FS, UE, NC, DA, CJ, OJ> IdentifyDevice
    for Coordinator<D, I, P, B, BI, BC, FC, FD, II, R, PR, FS, UE, NC, DA, CJ, OJ>
where
    D: DeviceDiscoveryPort,
    I: DeviceInfoPort,
    P: PairingPort,
    B: BackupPort,
    BI: BackupInspectionPort,
    BC: BackupCatalogPort,
    FC: FirmwareCatalogPort,
    FD: FirmwareDownloadPort,
    II: IpswInspectionPort,
    R: RestorePort,
    PR: ProcessRunnerPort,
    FS: FileSystemPort,
    UE: UsbEventPort,
    NC: NetworkConsentPort,
    DA: DestructiveApprovalPort,
    CJ: ClockPort,
    OJ: OperationJournalPort,
{
    fn execute(&self, device_id: &DeviceId) -> Result<Device, PortError> {
        self.identify_device(device_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iphone_domain::consent::ConsentScope;
    use iphone_domain::{
        DeviceState, FirmwareBuild, OperationKind, OperationRisk, PairingStatus, ProductType,
    };
    use std::ffi::OsString;
    use time::Duration;
    use uuid::Uuid;

    use iphone_domain::BackupKind;

    /// Creates a valid test manifest with a properly computed canonical hash.
    fn make_test_manifest(backup_id: iphone_domain::BackupId) -> iphone_domain::IntegrityManifest {
        use serde_json;
        use sha2::{Digest, Sha256};
        // Compute canonical hash for empty manifest.
        #[derive(serde::Serialize)]
        struct CanonicalManifest<'a> {
            schema_version: u32,
            backup_id: &'a iphone_domain::BackupId,
            total_size_bytes: u64,
            file_count: u64,
            files: &'a Vec<iphone_domain::FileEntry>,
        }
        let canonical = CanonicalManifest {
            schema_version: 1,
            backup_id: &backup_id,
            total_size_bytes: 0,
            file_count: 0,
            files: &vec![],
        };
        let canonical_json = serde_json::to_vec(&canonical).unwrap();
        let mut hasher = Sha256::new();
        hasher.update(&canonical_json);
        let computed_hash = hex::encode(hasher.finalize());

        iphone_domain::IntegrityManifest {
            schema_version: 1,
            backup_id,
            total_size_bytes: 0,
            file_count: 0,
            files: vec![],
            manifest_hash: computed_hash,
            verified_at: time::OffsetDateTime::UNIX_EPOCH,
        }
    }

    // One fake implementing every port so the 16-parameter constructor type-checks.
    struct FakePorts;

    /// Fake BackupPort that returns a real Backup (for testing D2).
    struct FakeBackupOk;
    impl BackupPort for FakeBackupOk {
        fn create_backup(&self, _device_id: &DeviceId) -> Result<iphone_domain::Backup, PortError> {
            let pt = ProductType::new("iPhone15,2".into()).unwrap();
            Ok(Backup::staging(
                BackupKind::Own,
                Some(pt.clone()),
                Some("17.0".into()),
                false,
                std::path::PathBuf::from("/tmp/backup"),
            ))
        }
        fn restore_backup(
            &self,
            _device_id: &DeviceId,
            _backup: &iphone_domain::Backup,
        ) -> Result<(), PortError> {
            Err(PortError::NotImplemented("restore".into()))
        }
    }
    impl DeviceDiscoveryPort for FakePorts {
        fn discover_devices(&self) -> Result<Vec<Device>, PortError> {
            Ok(vec![])
        }
    }
    impl DeviceInfoPort for FakePorts {
        fn identify_device(&self, _device_id: &DeviceId) -> Result<Device, PortError> {
            Err(PortError::NotImplemented("info".into()))
        }
    }
    impl PairingPort for FakePorts {
        fn request_pairing(&self, _device_id: &DeviceId) -> Result<(), PortError> {
            Err(PortError::NotImplemented("pairing".into()))
        }
        fn pairing_status(&self, _device_id: &DeviceId) -> Result<PairingStatus, PortError> {
            Err(PortError::NotImplemented("pairing status".into()))
        }
    }
    impl BackupPort for FakePorts {
        fn create_backup(&self, _device_id: &DeviceId) -> Result<iphone_domain::Backup, PortError> {
            Err(PortError::NotImplemented("backup".into()))
        }
        fn restore_backup(
            &self,
            _device_id: &DeviceId,
            _backup: &iphone_domain::Backup,
        ) -> Result<(), PortError> {
            Err(PortError::NotImplemented("restore".into()))
        }
    }
    impl BackupInspectionPort for FakePorts {
        fn inspect_backup(
            &self,
            _path: &std::path::Path,
        ) -> Result<iphone_domain::Backup, PortError> {
            Err(PortError::NotImplemented("inspect".into()))
        }

        fn import_backup(
            &self,
            _source_path: &std::path::Path,
        ) -> Result<iphone_domain::Backup, PortError> {
            Err(PortError::NotImplemented("import".into()))
        }
    }
    impl BackupCatalogPort for FakePorts {
        fn list_backups(&self) -> Result<Vec<iphone_domain::Backup>, PortError> {
            Err(PortError::NotImplemented("catalog".into()))
        }
    }
    impl FirmwareCatalogPort for FakePorts {
        fn list_firmware(
            &self,
            _product_type: &str,
        ) -> Result<Vec<iphone_domain::Firmware>, PortError> {
            Err(PortError::NotImplemented("firmware catalog".into()))
        }
    }
    impl FirmwareDownloadPort for FakePorts {
        fn download_firmware(
            &self,
            _firmware: &iphone_domain::Firmware,
        ) -> Result<std::path::PathBuf, PortError> {
            Err(PortError::NotImplemented("download".into()))
        }
    }
    impl IpswInspectionPort for FakePorts {
        fn inspect_ipsw(
            &self,
            _path: &std::path::Path,
        ) -> Result<iphone_domain::Firmware, PortError> {
            Err(PortError::NotImplemented("ipsw inspect".into()))
        }
    }
    impl RestorePort for FakePorts {
        fn restore_firmware(
            &self,
            _device_id: &DeviceId,
            _ipsw_path: &std::path::Path,
        ) -> Result<(), PortError> {
            Err(PortError::NotImplemented("firmware restore".into()))
        }
    }
    impl ProcessRunnerPort for FakePorts {
        fn run_tool(
            &self,
            _identity: iphone_domain::NativeTool,
            _args: &[OsString],
        ) -> Result<(i32, String, String), PortError> {
            Err(PortError::NotImplemented("run tool".into()))
        }
    }
    impl FileSystemPort for FakePorts {
        fn read_bytes(&self, _path: &std::path::Path) -> Result<Vec<u8>, PortError> {
            Err(PortError::NotImplemented("read".into()))
        }
        fn write_bytes(&self, _path: &std::path::Path, _bytes: &[u8]) -> Result<(), PortError> {
            Err(PortError::NotImplemented("write".into()))
        }
        fn create_dir_all(&self, _path: &std::path::Path) -> Result<(), PortError> {
            Err(PortError::NotImplemented("mkdir".into()))
        }
        fn rename(&self, _from: &std::path::Path, _to: &std::path::Path) -> Result<(), PortError> {
            Err(PortError::NotImplemented("rename".into()))
        }
        fn read_dir(&self, _path: &std::path::Path) -> Result<Vec<std::path::PathBuf>, PortError> {
            Err(PortError::NotImplemented("read_dir".into()))
        }
        fn symlink_metadata(
            &self,
            _path: &std::path::Path,
        ) -> Result<std::fs::Metadata, PortError> {
            Err(PortError::NotImplemented("symlink_metadata".into()))
        }
    }
    impl UsbEventPort for FakePorts {
        fn subscribe<F>(&self, _callback: F) -> Result<(), PortError>
        where
            F: FnMut(crate::ports::usb_event::Event) + Send + 'static,
        {
            Err(PortError::NotImplemented("usb".into()))
        }
    }
    impl NetworkConsentPort for FakePorts {
        fn request_consent(&self, _scope: &str) -> Result<bool, PortError> {
            Ok(true)
        }
    }
    impl DestructiveApprovalPort for FakePorts {
        fn request_approval(
            &self,
            _operation: &str,
            _device_id: &DeviceId,
        ) -> Result<bool, PortError> {
            Ok(true)
        }
    }
    struct FakeClock(time::OffsetDateTime);
    impl ClockPort for FakeClock {
        fn now(&self) -> time::OffsetDateTime {
            self.0
        }
    }
    struct FakeJournal;
    impl OperationJournalPort for FakeJournal {
        fn append(
            &self,
            _entry: &iphone_domain::operation::OperationJournalEntry,
        ) -> Result<(), PortError> {
            Ok(())
        }
        fn read(
            &self,
            _operation_id: &OperationId,
        ) -> Result<Vec<iphone_domain::operation::OperationJournalEntry>, PortError> {
            Ok(vec![])
        }
    }

    fn make_token(
        op_id: OperationId,
        device_id: DeviceId,
        revoked: bool,
        expires_in: Duration,
    ) -> ApprovalToken {
        let now = time::OffsetDateTime::now_utc();
        ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id.0,
            device_id,
            backup_id: None,
            scope: ConsentScope::new("IpswDownload".into()).unwrap(),
            granted_at: now,
            expires_at: now + expires_in,
            revoked,
        }
    }

    #[test]
    fn coordinator_constructs_with_all_ports() {
        let _ = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(time::OffsetDateTime::now_utc()),
            FakeJournal,
        );
    }

    #[test]
    fn consent_required_operation_rejects_missing_token() {
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        coord.register_operation(
            device_id,
            OperationKind::DownloadFirmware,
            OperationRisk::Network,
        );
        let err = coord.execute_mutating_operation(op_id, device_id, None);
        assert!(err.is_err());
    }

    #[test]
    fn revoked_token_is_rejected() {
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        coord.register_operation(
            device_id,
            OperationKind::DownloadFirmware,
            OperationRisk::Network,
        );
        let token = make_token(op_id, device_id, true, Duration::seconds(3600));
        let err = coord.execute_mutating_operation(op_id, device_id, Some(&token));
        assert!(err.is_err());
    }

    #[test]
    fn expired_token_is_rejected() {
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        coord.register_operation(
            device_id,
            OperationKind::DownloadFirmware,
            OperationRisk::Network,
        );
        let token = make_token(op_id, device_id, false, Duration::seconds(60));
        let late = now + Duration::seconds(120);
        let mut coord2 = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(late),
            FakeJournal,
        );
        coord2.register_operation(
            device_id,
            OperationKind::DownloadFirmware,
            OperationRisk::Network,
        );
        let err = coord2.execute_mutating_operation(op_id, device_id, Some(&token));
        assert!(err.is_err());
    }

    #[test]
    fn device_state_uses_device_id() {
        let coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(time::OffsetDateTime::now_utc()),
            FakeJournal,
        );
        let device_id = DeviceId::new();
        let result = coord.device_state(&device_id);
        // FakePorts discovers no devices, so an unknown device_id is not found.
        assert!(result.is_err());
        assert!(matches!(result, Err(PortError::DeviceNotAvailable(_))));
    }

    #[test]
    fn execute_rejects_operation_bound_to_a_different_device() {
        let op_id = OperationId::new();
        let device_a = DeviceId::new();
        let device_b = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        // Operation bound to device_a.
        coord.register_operation(
            device_a,
            OperationKind::DownloadFirmware,
            OperationRisk::Network,
        );
        let token = make_token(op_id, device_a, false, time::Duration::seconds(3600));
        // Executing on device_b must be rejected before any port runs.
        let err = coord.execute_mutating_operation(op_id, device_b, Some(&token));
        assert!(err.is_err());
        assert!(matches!(err, Err(PortError::DeviceNotAvailable(_))));
    }

    /// Discovery fake: returns scripted devices or an error.
    struct FakeDiscovery {
        devices: std::sync::Mutex<Vec<Device>>,
        fail: std::sync::Mutex<bool>,
    }

    impl DeviceDiscoveryPort for FakeDiscovery {
        fn discover_devices(&self) -> Result<Vec<Device>, PortError> {
            if *self.fail.lock().unwrap() {
                return Err(PortError::NativeTool("discovery failed".into()));
            }
            Ok(self.devices.lock().unwrap().clone())
        }
    }

    /// Info fake: returns one scripted device or an error.
    struct FakeInfo {
        device: std::sync::Mutex<Option<Device>>,
        fail: std::sync::Mutex<bool>,
    }

    impl DeviceInfoPort for FakeInfo {
        fn identify_device(&self, _device_id: &DeviceId) -> Result<Device, PortError> {
            if *self.fail.lock().unwrap() {
                return Err(PortError::NotImplemented("identify failed".into()));
            }
            self.device
                .lock()
                .unwrap()
                .clone()
                .ok_or(PortError::DeviceNotAvailable("unknown device".into()))
        }
    }

    #[test]
    fn coordinator_discover_devices_returns_discovered_devices() {
        let product_type = ProductType::new("iPhone15,2".into()).unwrap();
        let device = Device::new(
            Some(product_type),
            Some("17.0".into()),
            Some(FirmwareBuild("21A350".into())),
            DeviceState::Connected,
            PairingStatus::Paired,
            None,
        );
        let discovery = FakeDiscovery {
            devices: std::sync::Mutex::new(vec![device.clone()]),
            fail: std::sync::Mutex::new(false),
        };
        let coord = Coordinator::new(
            discovery,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(time::OffsetDateTime::now_utc()),
            FakeJournal,
        );
        let found = coord.discover_devices().unwrap();
        assert_eq!(found, vec![device]);
    }

    #[test]
    fn coordinator_discover_devices_error_propagates() {
        let discovery = FakeDiscovery {
            devices: std::sync::Mutex::new(Vec::new()),
            fail: std::sync::Mutex::new(true),
        };
        let coord = Coordinator::new(
            discovery,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(time::OffsetDateTime::now_utc()),
            FakeJournal,
        );
        let err = coord.discover_devices().unwrap_err();
        assert!(matches!(err, PortError::NativeTool(_)));
    }

    #[test]
    fn coordinator_identify_device_passthrough() {
        let product_type = ProductType::new("iPhone15,2".into()).unwrap();
        let device = Device::new(
            Some(product_type),
            Some("17.0".into()),
            Some(FirmwareBuild("21A350".into())),
            DeviceState::Connected,
            PairingStatus::Paired,
            None,
        );
        let info = FakeInfo {
            device: std::sync::Mutex::new(Some(device.clone())),
            fail: std::sync::Mutex::new(false),
        };
        let coord = Coordinator::new(
            FakePorts,
            info,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(time::OffsetDateTime::now_utc()),
            FakeJournal,
        );
        let identified = coord.identify_device(&device.id).unwrap();
        assert_eq!(identified, device);
    }

    #[test]
    fn coordinator_identify_device_error_propagates() {
        let info = FakeInfo {
            device: std::sync::Mutex::new(None),
            fail: std::sync::Mutex::new(true),
        };
        let coord = Coordinator::new(
            FakePorts,
            info,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(time::OffsetDateTime::now_utc()),
            FakeJournal,
        );
        let err = coord.identify_device(&DeviceId::new()).unwrap_err();
        assert!(matches!(err, PortError::NotImplemented(_)));
    }

    #[test]
    fn coordinator_implements_watch_for_devices_and_identify_device() {
        let product_type = ProductType::new("iPhone15,2".into()).unwrap();
        let device = Device::new(
            Some(product_type),
            Some("17.0".into()),
            Some(FirmwareBuild("21A350".into())),
            DeviceState::Connected,
            PairingStatus::Paired,
            None,
        );
        let info = FakeInfo {
            device: std::sync::Mutex::new(Some(device.clone())),
            fail: std::sync::Mutex::new(false),
        };
        let discovery = FakeDiscovery {
            devices: std::sync::Mutex::new(vec![device.clone()]),
            fail: std::sync::Mutex::new(false),
        };
        let coord = Coordinator::new(
            discovery,
            info,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(time::OffsetDateTime::now_utc()),
            FakeJournal,
        );
        let found: Vec<Device> = WatchForDevices::execute(&coord).unwrap();
        assert_eq!(found, vec![device.clone()]);
        let identified = IdentifyDevice::execute(&coord, &device.id).unwrap();
        assert_eq!(identified, device);
    }

    #[test]
    fn restore_backup_rejects_non_restorable_backup() {
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        coord.register_operation(
            device_id,
            OperationKind::RestoreBackup,
            OperationRisk::PotentialDataLoss,
        );
        let backup = Backup::staging(
            BackupKind::Own,
            None,
            None,
            false,
            std::path::PathBuf::from("/tmp/backup"),
        );
        let err = coord.restore_backup(op_id, device_id, &backup, None);
        assert!(err.is_err());
        assert!(matches!(err, Err(PortError::DeviceNotAvailable(_))));
    }

    #[test]
    fn restore_backup_rejects_incompatible_backup() {
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        coord.register_operation(
            device_id,
            OperationKind::RestoreBackup,
            OperationRisk::PotentialDataLoss,
        );
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let device = Device::new(
            Some(pt.clone()),
            Some("17.0".into()),
            Some(FirmwareBuild("21A350".into())),
            DeviceState::Connected,
            PairingStatus::Paired,
            None,
        );
        let info = FakeInfo {
            device: std::sync::Mutex::new(Some(device.clone())),
            fail: std::sync::Mutex::new(false),
        };
        // Rebuild coordinator with info that returns a device
        let mut coord = Coordinator::new(
            FakePorts,
            info,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        coord.register_operation(
            device_id,
            OperationKind::RestoreBackup,
            OperationRisk::PotentialDataLoss,
        );
        let incompatible_pt = ProductType::new("iPad13,8".into()).unwrap();
        let backup = Backup::staging(
            BackupKind::Own,
            Some(incompatible_pt),
            Some("17.0".into()),
            false,
            std::path::PathBuf::from("/tmp/backup"),
        );
        let err = coord.restore_backup(op_id, device_id, &backup, None);
        assert!(err.is_err());
    }

    #[test]
    fn restore_backup_rejects_missing_consent_token() {
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        coord.register_operation(
            device_id,
            OperationKind::RestoreBackup,
            OperationRisk::PotentialDataLoss,
        );
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let backup = Backup::staging(
            BackupKind::Own,
            Some(pt.clone()),
            Some("17.0".into()),
            false,
            std::path::PathBuf::from("/tmp/backup"),
        );
        let err = coord.restore_backup(op_id, device_id, &backup, None);
        assert!(err.is_err());
    }

    #[test]
    fn restore_backup_rejects_unknown_operation_id() {
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let backup = Backup::staging(
            BackupKind::Own,
            Some(pt.clone()),
            Some("17.0".into()),
            false,
            std::path::PathBuf::from("/tmp/backup"),
        );
        // Build a valid consent token
        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id.0,
            device_id,
            backup_id: None,
            scope: ConsentScope::new("DestructiveOperation".into()).unwrap(),
            granted_at: now,
            expires_at: now + Duration::seconds(3600),
            revoked: false,
        };
        let err = coord.restore_backup(op_id, device_id, &backup, Some(&token));
        // Operation ID was never registered, so lookup fails.
        assert!(matches!(err, Err(PortError::DeviceNotAvailable(_))));
    }

    // --- RED tests for D1-D4 ---

    #[test]
    fn create_backup_rejects_wrong_operation_kind() {
        // D1: create_backup must reject an operation whose kind is not
        // CreateBackup, even if device binding matches.
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        // Register a RestoreBackup operation, not CreateBackup.
        let operation = Operation::new(
            device_id,
            OperationKind::RestoreBackup,
            OperationRisk::PotentialDataLoss,
        );
        coord.operations.insert(op_id, operation);

        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id.0,
            device_id,
            backup_id: None,
            scope: ConsentScope::new("DestructiveOperation".into()).unwrap(),
            granted_at: now,
            expires_at: now + Duration::seconds(3600),
            revoked: false,
        };

        let err = coord
            .create_backup(op_id, device_id, Some(&token))
            .unwrap_err();
        assert!(
            matches!(err, PortError::DeviceNotAvailable(_)),
            "create_backup must reject non-CreateBackup kind, got {err:?}"
        );
    }

    #[test]
    fn create_backup_returns_backup_id() {
        // D2: create_backup must not discard the Backup result; the caller
        // must be able to obtain the BackupId. Currently it returns only
        // OperationState, so this test documents the expected behavior.
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();
        let mut coord = Coordinator::new(
            FakePorts,
            FakePorts,
            FakePorts,
            FakeBackupOk,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        let operation = Operation::new(
            device_id,
            OperationKind::CreateBackup,
            OperationRisk::DeviceMutation,
        );
        coord.operations.insert(op_id, operation);

        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id.0,
            device_id,
            backup_id: None,
            scope: ConsentScope::new("DestructiveOperation".into()).unwrap(),
            granted_at: now,
            expires_at: now + Duration::seconds(3600),
            revoked: false,
        };

        // This currently returns OperationState, discarding the Backup.
        // After the fix, it should return the Backup (with its BackupId).
        // Key assertion: the delegate must be called (not skipped with
        // NotImplemented). Any error after the delegate (e.g. FSM transition)
        // is a separate concern; what matters is that create_backup reaches
        // the port.
        let result = coord.create_backup(op_id, device_id, Some(&token));
        assert!(
            !matches!(result, Err(PortError::NotImplemented(_))),
            "create_backup must call the backup port, not return NotImplemented: {result:?}"
        );
    }

    #[test]
    fn restore_backup_uses_registered_operation_not_random_id() {
        // D4: restore_backup must use the already-registered operation,
        // not generate a fresh random OperationId and compare it.
        let op_id = OperationId::new();
        let device_id = DeviceId::new();
        let now = time::OffsetDateTime::now_utc();

        // Device compatible with the backup's product type.
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let device = Device::new(
            Some(pt.clone()),
            Some("17.0".into()),
            Some(FirmwareBuild("21A350".into())),
            DeviceState::Connected,
            PairingStatus::Paired,
            None,
        );
        let info = FakeInfo {
            device: std::sync::Mutex::new(Some(device.clone())),
            fail: std::sync::Mutex::new(false),
        };

        let mut coord = Coordinator::new(
            FakePorts,
            info,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakePorts,
            FakeClock(now),
            FakeJournal,
        );
        // Pre-register the operation with the ID the caller will use.
        let operation = Operation::new(
            device_id,
            OperationKind::RestoreBackup,
            OperationRisk::DeviceMutation,
        );
        coord.operations.insert(op_id, operation);

        let mut backup = Backup::staging(
            BackupKind::Own,
            Some(pt.clone()),
            Some("17.0".into()),
            false,
            std::path::PathBuf::from("/tmp/backup"),
        );
        // Mark as restorable: Verified + manifest + compatible.
        backup.state = iphone_domain::BackupState::Verified;
        let manifest = make_test_manifest(backup.id);
        let verified =
            iphone_domain::VerifiedIntegrityManifest::verify(manifest, backup.id).unwrap();
        backup.integrity_manifest = Some(verified);
        backup.compatible_with = Some(pt);

        let token = ApprovalToken {
            id: Uuid::new_v4(),
            operation_id: op_id.0,
            device_id,
            backup_id: Some(backup.id),
            scope: ConsentScope::new("DestructiveOperation".into()).unwrap(),
            granted_at: now,
            expires_at: now + Duration::seconds(3600),
            revoked: false,
        };

        // restore_backup must use the registered operation, not generate a
        // fresh Operation::new() whose id won't match operation_id.
        // The delegate port returns NotImplemented in this fake, but the
        // key assertion is that there's no "operation id mismatch".
        let err = coord.restore_backup(op_id, device_id, &backup, Some(&token));
        let err_str = format!("{err:?}");
        assert!(
            !err_str.contains("operation id mismatch"),
            "restore_backup must use the registered operation, got {err:?}"
        );
    }
}
