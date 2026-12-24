//! idvc-man — iPhone manager for Linux.
//!
//! Composition root: wires adapters into use cases and presents them
//! through GPUI. No safety logic lives here exclusively.

use iphone_adapters::{
    BackupAdapter, BackupCatalogAdapter, BackupInspectionAdapter,
    DestructiveApprovalAdapter, DeviceAdapter, FirmwareCatalogAdapter,
    FirmwareDownloader, FilesystemAdapter, HostIntegration, IpswInspector,
    NetworkConsentAdapter, OperationJournalAdapter, ProcessRunner,
    RestoreAdapter, SystemClock, UsbEventsAdapter,
};
use iphone_application::coordinator::Coordinator;
use iphone_domain::{OperationId, OperationRisk};

fn main() {
    let clock = SystemClock;
    let operation_journal = OperationJournalAdapter::default();
    let coordinator = Coordinator::new(
        DeviceAdapter::new(),
        DeviceAdapter::new(),
        DeviceAdapter::new(),
        BackupAdapter::new(),
        BackupInspectionAdapter::default(),
        BackupCatalogAdapter::default(),
        FirmwareCatalogAdapter::default(),
        FirmwareDownloader::new(std::path::PathBuf::from("cache/firmware")),
        IpswInspector::new(),
        RestoreAdapter::default(),
        ProcessRunner::new(),
        FilesystemAdapter::default(),
        UsbEventsAdapter::default(),
        NetworkConsentAdapter::default(),
        DestructiveApprovalAdapter::default(),
        clock,
        operation_journal,
    );
    let _ = coordinator;
    let _op = OperationId::new();
    let _risk = OperationRisk::ReadOnly;
    let _host = HostIntegration::new();
    println!("idvc-man composition root initialized (stub).");
}
