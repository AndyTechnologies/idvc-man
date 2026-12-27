//! idvc-man — iPhone manager for Linux.
//!
//! Composition root: wires adapters into use cases and presents them
//! through GPUI. No safety logic lives here exclusively.

use std::path::Path;
use std::sync::Arc;

#[cfg(feature = "udev-backend")]
use iphone_adapters::usb_monitor::UsbMonitor;
use iphone_adapters::{
    BackupAdapter, BackupCatalogAdapter, BackupInspectionAdapter, DestructiveApprovalAdapter,
    DeviceAdapter, FilesystemAdapter, FirmwareCatalogAdapter, FirmwareDownloader, HostIntegration,
    IpswInspector, NativeToolIdentity, NetworkConsentAdapter, OperationJournalAdapter,
    PairingAdapter, ProcessRunner, RestoreAdapter, SystemClock, TrustedExecutableRegistry,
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

    // All components share the same runner (and therefore the same trusted
    // registry). Clone before each move so no registry is left empty.
    let discovery_runner = runner.clone();
    let info_runner = runner.clone();
    let backup_runner = runner.clone();
    let coordinator_runner = runner.clone();

    // The device adapter implements both discovery and identification;
    // both receive clones of the same runner so they share the trusted
    // registry and execution configuration.
    let discovery = DeviceAdapter::new(Box::new(discovery_runner));
    let info = DeviceAdapter::new(Box::new(info_runner));

    // Backup adapter with injected runner, filesystem, and clock.
    // Created inside each cfg block so each coordinator gets its own
    // BackupAdapter (Arc<BackupAdapter> is not BackupPort).
    let make_backup = || {
        BackupAdapter::new(
            Arc::new(backup_runner.clone()),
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
            coordinator_runner,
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
            coordinator_runner,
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
/// Tools are located on `PATH` at startup and bound to their canonical,
/// absolute paths. Only these identities may be executed; no caller-controlled
/// path can reach the process runner. Tools not found on `PATH` are simply
/// not registered; operations that need them will fail with a typed error
/// rather than executing an untrusted binary.
///
/// No usbmuxd entry: idvc-man reuses the host-managed daemon and never
/// launches or restarts a competing privileged instance.
fn register_native_tools(registry: &mut TrustedExecutableRegistry) {
    let tools = [
        (NativeToolIdentity::IdeviceId, "idevice_id"),
        (NativeToolIdentity::IdeviceInfo, "ideviceinfo"),
        (NativeToolIdentity::IdevicePair, "idevicepair"),
        (NativeToolIdentity::IdeviceBackup2, "idevicebackup2"),
        (NativeToolIdentity::Idevicerestore, "idevicerestore"),
        (NativeToolIdentity::IdeviceEnterRecovery, "ideviceenterrecovery"),
        (NativeToolIdentity::Irecovery, "irecovery"),
    ];

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            for (identity, name) in &tools {
                let candidate = Path::new(dir).join(name);
                if candidate.is_file() {
                    if let Ok(canonical) = candidate.canonicalize() {
                        let _ = registry.register(*identity, canonical);
                    }
                }
            }
        }
    }
}
