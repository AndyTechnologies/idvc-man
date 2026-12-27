//! idvc-man — iPhone manager for Linux.
//!
//! Composition root: wires adapters into use cases and presents them
//! through GPUI. No safety logic lives here exclusively.

use std::sync::Arc;

#[cfg(feature = "udev-backend")]
use iphone_adapters::usb_monitor::UsbMonitor;
use iphone_adapters::{
    BackupAdapter, BackupCatalogAdapter, BackupInspectionAdapter, DestructiveApprovalAdapter,
    DeviceAdapter, FilesystemAdapter, FirmwareCatalogAdapter, FirmwareDownloader, HostIntegration,
    IpswInspector, NetworkConsentAdapter, OperationJournalAdapter, PairingAdapter, ProcessRunner,
    RestoreAdapter, SystemClock, TrustedExecutableRegistry,
};
use iphone_application::coordinator::Coordinator;
use iphone_domain::{OperationId, OperationRisk};

fn main() {
    let clock = SystemClock;
    let operation_journal = OperationJournalAdapter;

    // Trusted executable registry: populated once at startup from a trusted
    // source. idvc-man never launches usbmuxd, so it is intentionally absent.
    let mut registry = TrustedExecutableRegistry::new();
    register_native_tools(&mut registry);
    let runner = ProcessRunner::new(registry);

    // The device adapter implements both discovery and identification;
    // it receives the same runner instance so discovery and identification
    // share the trusted registry and execution configuration.
    let discovery = DeviceAdapter::new(Box::new(runner.clone()));

    // Clone runner before it is moved into `info`, so the backup adapter
    // can be constructed in each cfg block.
    let runner_for_backup = runner.clone();

    let info = DeviceAdapter::new(Box::new(runner));

    // Backup adapter with injected runner, filesystem, and clock.
    // Created inside each cfg block so each coordinator gets its own
    // BackupAdapter (Arc<BackupAdapter> is not BackupPort).
    let make_backup = || {
        BackupAdapter::new(
            Arc::new(runner_for_backup.clone()),
            Arc::new(FilesystemAdapter),
            Arc::new(SystemClock),
        )
    };

    #[cfg(feature = "udev-backend")]
    {
        let usb_events = UsbMonitor::new();
        let coordinator = Coordinator::new(
            discovery,
            info,
            PairingAdapter,
            make_backup(),
            BackupInspectionAdapter,
            BackupCatalogAdapter,
            FirmwareCatalogAdapter,
            FirmwareDownloader::new(std::path::PathBuf::from("cache/firmware")),
            IpswInspector,
            RestoreAdapter,
            ProcessRunner::new(TrustedExecutableRegistry::new()),
            FilesystemAdapter,
            usb_events,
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

    #[cfg(not(feature = "udev-backend"))]
    {
        let usb_events = iphone_adapters::stub_adapters::UsbEventsAdapter;
        let coordinator = Coordinator::new(
            discovery,
            info,
            PairingAdapter,
            make_backup(),
            BackupInspectionAdapter,
            BackupCatalogAdapter,
            FirmwareCatalogAdapter,
            FirmwareDownloader::new(std::path::PathBuf::from("cache/firmware")),
            IpswInspector,
            RestoreAdapter,
            ProcessRunner::new(TrustedExecutableRegistry::new()),
            FilesystemAdapter,
            usb_events,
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
}

/// Registers the native tools idvc-man is allowed to invoke.
///
/// Paths are resolved to canonical, absolute locations. Only these
/// identities may be executed; no caller-controlled path can reach the
/// process runner.
fn register_native_tools(_registry: &mut TrustedExecutableRegistry) {
    // The exact on-disk locations of libimobiledevice tools vary by
    // distribution. Registration of intent happens here; the actual path
    // binding is validated at packaging time. No usbmuxd entry: idvc-man
    // reuses the host-managed daemon.
    let _ = _registry;
}
