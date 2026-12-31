//! idvc-man — iPhone manager for Linux.
//!
//! Composition root: wires adapters into use cases and presents them
//! through GPUI. No safety logic lives here exclusively.

use std::sync::Arc;

#[cfg(feature = "udev-backend")]
use iphone_adapters::usb_monitor::UsbMonitor;
use iphone_adapters::{
    BackupAdapter, BackupCatalogAdapter, BackupInspectionAdapter, DestructiveApprovalAdapter,
    DeviceSubsystem, FirmwareCatalogAdapter, FirmwareDownloader, HostIntegration, IpswInspector,
    NativeToolIdentity, NetworkConsentAdapter, OperationJournalAdapter, PairingAdapter,
    ProcessRunner, RestoreAdapter, SystemClock, TrustedExecutableRegistry, UdidDeviceIdRegistry,
};
use iphone_adapters::filesystem_adapter::FilesystemAdapter as RealFilesystemAdapter;
use iphone_application::coordinator::Coordinator;
use iphone_application::ports::{FileSystemPort, ProcessRunnerPort};
use iphone_domain::{OperationId, OperationRisk};

fn main() {
    let clock = SystemClock;
    let operation_journal = OperationJournalAdapter;

    // Trusted executable registry: populated once at startup from a trusted
    // source. idvc-man never launches usbmuxd, so it is intentionally absent.
    let mut registry = TrustedExecutableRegistry::new();
    register_native_tools(&mut registry);
    let runner = ProcessRunner::new(registry);

    // Shared UDID -> DeviceId registry: discovery, identification, backup
    // and restore all agree on which DeviceId belongs to which device.
    let udid_registry = Arc::new(UdidDeviceIdRegistry::new());

    // The device subsystem implements both discovery and identification
    // through a single shared DeviceAdapter: both ports share the same
    // runner, the same trusted registry, and the same UDID -> DeviceId
    // mapping.
    let subsystem =
        DeviceSubsystem::new(Arc::new(runner.clone()), Arc::clone(&udid_registry));

    // Backup adapter factory: creates a BackupAdapter backed by a real
    // FilesystemAdapter (not the stub). The filesystem adapter shares the
    // same backup_root as the BackupAdapter so both operate on the same
    // managed store. Returns both the adapter and the filesystem so the
    // coordinator can reuse the same real filesystem port.
    let make_backup = || {
        let backup_root = BackupAdapter::default_backup_root(
            std::env::var("XDG_DATA_HOME").ok().as_deref(),
            std::env::var("HOME").ok().as_deref(),
        )
        .expect("backup root must be determinable from XDG_DATA_HOME or HOME");
        let filesystem: Arc<dyn FileSystemPort> = Arc::new(
            RealFilesystemAdapter::new(&backup_root)
                .expect("backup root must be a valid directory"),
        );
        let runner_dyn: Arc<dyn ProcessRunnerPort> = Arc::new(runner.clone());
        let backup = BackupAdapter::new(
            runner_dyn,
            filesystem.clone(),
            Arc::new(SystemClock),
            Arc::clone(&udid_registry),
        )
        .expect("backup root must be determinable from XDG_DATA_HOME or HOME");
        (backup, filesystem)
    };

    #[cfg(feature = "udev-backend")]
    {
        let usb_events = UsbMonitor::new();
        let (backup, filesystem) = make_backup();
        let coordinator = Coordinator::new(
            subsystem.clone(),
            subsystem.clone(),
            PairingAdapter,
            backup,
            BackupInspectionAdapter,
            BackupCatalogAdapter,
            FirmwareCatalogAdapter,
            FirmwareDownloader::new(std::path::PathBuf::from("cache/firmware")),
            IpswInspector,
            RestoreAdapter,
            runner,
            filesystem,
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
        let (backup, filesystem) = make_backup();
        let coordinator = Coordinator::new(
            subsystem.clone(),
            subsystem.clone(),
            PairingAdapter,
            backup,
            BackupInspectionAdapter,
            BackupCatalogAdapter,
            FirmwareCatalogAdapter,
            FirmwareDownloader::new(std::path::PathBuf::from("cache/firmware")),
            IpswInspector,
            RestoreAdapter,
            runner,
            filesystem,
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
    use std::path::Path;

    let tools = [
        (NativeToolIdentity::IdeviceId, "idevice_id"),
        (NativeToolIdentity::IdeviceInfo, "ideviceinfo"),
        (NativeToolIdentity::IdevicePair, "idevicepair"),
        (NativeToolIdentity::IdeviceBackup2, "idevicebackup2"),
        (NativeToolIdentity::Idevicerestore, "idevicerestore"),
        (
            NativeToolIdentity::IdeviceEnterRecovery,
            "ideviceenterrecovery",
        ),
        (NativeToolIdentity::Irecovery, "irecovery"),
    ];

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            for (identity, name) in &tools {
                let candidate = Path::new(dir).join(name);
                if candidate.is_file()
                    && let Ok(canonical) = candidate.canonicalize()
                {
                    let _ = registry.register(*identity, canonical);
                }
            }
        }
    }
}
