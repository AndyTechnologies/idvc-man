//! idvc-man — iPhone manager for Linux.
//!
//! Composition root: wires adapters into use cases and presents them
//! through GPUI. No safety logic lives here exclusively.

use iphone_adapters::{
    BackupAdapter, BackupCatalogAdapter, BackupInspectionAdapter, DestructiveApprovalAdapter,
    DeviceAdapter, DeviceInfoAdapter, FilesystemAdapter, FirmwareCatalogAdapter,
    FirmwareDownloader, HostIntegration, IpswInspector, NetworkConsentAdapter,
    OperationJournalAdapter, PairingAdapter, ProcessRunner, RestoreAdapter, SystemClock,
    TrustedExecutableRegistry, UsbEventsAdapter,
};
use iphone_application::coordinator::Coordinator;
use iphone_domain::{OperationId, OperationRisk};

fn main() {
    let clock = SystemClock;
    let operation_journal = OperationJournalAdapter;
    let registry = TrustedExecutableRegistry::new();
    let coordinator = Coordinator::new(
        DeviceAdapter,
        DeviceInfoAdapter,
        PairingAdapter,
        BackupAdapter,
        BackupInspectionAdapter,
        BackupCatalogAdapter,
        FirmwareCatalogAdapter,
        FirmwareDownloader::new(std::path::PathBuf::from("cache/firmware")),
        IpswInspector,
        RestoreAdapter,
        ProcessRunner::new(registry),
        FilesystemAdapter,
        UsbEventsAdapter,
        NetworkConsentAdapter,
        DestructiveApprovalAdapter,
        clock,
        operation_journal,
    );
    let _ = coordinator;
    let _op = OperationId::new();
    let _risk = OperationRisk::ReadOnly;
    let _host = HostIntegration;
    println!("idvc-man composition root initialized (stub).");
}
