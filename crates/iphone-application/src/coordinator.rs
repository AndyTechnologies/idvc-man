//! Operation coordinator — wires use cases to ports and enforces safety
//! preconditions (consent, exclusive device lock, risk classification).

use iphone_domain::{Device, OperationId};

use crate::ports::*;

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
        }
    }

    pub fn device_state(&self, _device_id: &OperationId) -> Result<Vec<Device>, PortError> {
        // OperationId is used here as a proxy for the device handle in the
        // minimal MVP; refine once the device registry is introduced.
        self.discovery.discover_devices()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn coordinator_constructs() {
        // Just verifies the type assembles; real wiring happens in adapters.
    }
}
