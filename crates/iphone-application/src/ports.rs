//! Port definitions (traits) implemented by adapters.
//!
//! Ports expose typed results, progress, and classified failures — never
//! raw `std::process::Output` or strings parsed inside the domain.

use iphone_domain::{Device, OperationId, PairingStatus};
use std::sync::Arc;
use thiserror::Error;

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum PortError {
    #[error("port not implemented: {0}")]
    NotImplemented(String),
    #[error("device not available: {0}")]
    DeviceNotAvailable(String),
    #[error("native tool error: {0}")]
    NativeTool(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("filesystem error: {0}")]
    Filesystem(String),
    #[error("timeout: {0}")]
    Timeout(String),
    #[error("native tool output exceeded limit of {0} bytes")]
    OutputExceeded(usize),
}

pub trait DeviceDiscoveryPort {
    fn discover_devices(&self) -> Result<Vec<Device>, PortError>;
}

/// Read-only device identification: reports `ProductType`,
/// `ProductVersion` and `BuildVersion` per `DeviceId`. The fields are
/// `Option` when the device reports none (Recovery/DFU, or not yet
/// identified). This is the port the adapter implements to identify a
/// device by client-side `DeviceId`; raw UDIDs never cross it.
pub trait DeviceInfoPort {
    fn identify_device(&self, device_id: &iphone_domain::DeviceId) -> Result<Device, PortError>;
}

pub trait PairingPort {
    fn request_pairing(&self, device_id: &iphone_domain::DeviceId) -> Result<(), PortError>;
    /// Read-only pairing validation via `idevicepair validate` (or
    /// equivalent). Distinguishes `Paired` from `NotPaired`; tool or
    /// transport failures yield `Unknown` rather than collapsing every
    /// error into `NotPaired`.
    fn pairing_status(
        &self,
        device_id: &iphone_domain::DeviceId,
    ) -> Result<PairingStatus, PortError>;
}

pub trait BackupPort {
    fn create_backup(
        &self,
        device_id: &iphone_domain::DeviceId,
    ) -> Result<iphone_domain::Backup, PortError>;
    fn restore_backup(
        &self,
        device_id: &iphone_domain::DeviceId,
        backup: &iphone_domain::Backup,
    ) -> Result<(), PortError>;
}

pub trait BackupInspectionPort {
    fn inspect_backup(&self, path: &std::path::Path) -> Result<iphone_domain::Backup, PortError>;

    /// Import an external backup into the managed storage.
    ///
    /// Validates the external backup structure, copies it incrementally to a
    /// staging directory, computes and verifies hashes, writes metadata and
    /// manifest, then publishes atomically. Rejects symlinks, traversal,
    /// encrypted backups, and paths outside the managed root.
    ///
    /// Returns the imported `Backup` record with `BackupKind::External`
    /// and `BackupState::Verified` if successful.
    fn import_backup(
        &self,
        source_path: &std::path::Path,
    ) -> Result<iphone_domain::Backup, PortError>;
}

pub trait BackupCatalogPort {
    fn list_backups(&self) -> Result<Vec<iphone_domain::Backup>, PortError>;
}

pub trait FirmwareCatalogPort {
    fn list_firmware(&self, product_type: &str) -> Result<Vec<iphone_domain::Firmware>, PortError>;
}

pub trait FirmwareDownloadPort {
    fn download_firmware(
        &self,
        firmware: &iphone_domain::Firmware,
    ) -> Result<std::path::PathBuf, PortError>;
}

pub trait IpswInspectionPort {
    fn inspect_ipsw(&self, path: &std::path::Path) -> Result<iphone_domain::Firmware, PortError>;
}

pub trait RestorePort {
    fn restore_firmware(
        &self,
        device_id: &iphone_domain::DeviceId,
        ipsw_path: &std::path::Path,
    ) -> Result<(), PortError>;
}

/// Run a trusted native tool by identity, never by an arbitrary path.
/// The adapter resolves `identity` to a verified executable via
/// `TrustedExecutableRegistry` and invokes it with structured arguments.
pub trait ProcessRunnerPort {
    fn run_tool(
        &self,
        identity: iphone_domain::NativeTool,
        args: &[std::ffi::OsString],
    ) -> Result<(i32, String, String), PortError>;

    /// Run `identity` with `args` bounded by `timeout`. Returns
    /// `PortError::Timeout` and terminates the tool when it does not finish
    /// before the deadline. Captures stdout/stderr up to `max_output_size`.
    /// The default implementation delegates to `run_tool`; overrides should
    /// provide real cancellation.
    fn run_tool_with_timeout(
        &self,
        identity: iphone_domain::NativeTool,
        args: &[std::ffi::OsString],
        timeout: std::time::Duration,
        max_output_size: usize,
    ) -> Result<(i32, String, String), PortError> {
        let _ = (identity, args, timeout, max_output_size);
        self.run_tool(identity, args)
    }
}

pub trait FileSystemPort {
    fn read_bytes(&self, path: &std::path::Path) -> Result<Vec<u8>, PortError>;
    fn write_bytes(&self, path: &std::path::Path, bytes: &[u8]) -> Result<(), PortError>;
    fn create_dir_all(&self, path: &std::path::Path) -> Result<(), PortError>;
    /// Atomically rename `from` to `to`. Both paths must be on the same
    /// filesystem.
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> Result<(), PortError>;
    /// List the entries of a directory, returning their paths relative to
    /// the directory itself. Used for recursive manifest calculation.
    fn read_dir(&self, path: &std::path::Path) -> Result<Vec<std::path::PathBuf>, PortError>;
    /// Symlink metadata without following symlinks. Used to distinguish
    /// regular files from directories and special files during manifest
    /// calculation.
    fn symlink_metadata(&self, path: &std::path::Path) -> Result<std::fs::Metadata, PortError>;
    /// Read a chunk of `size` bytes starting at `offset` from `path`.
    /// Implementations should avoid loading the entire file into memory.
    /// Default implementation reads the whole file and slices (safe but not
    /// memory-bounded); override for incremental reading.
    fn read_chunk(
        &self,
        path: &std::path::Path,
        offset: u64,
        size: usize,
    ) -> Result<Vec<u8>, PortError> {
        let bytes = self.read_bytes(path)?;
        Ok(bytes
            .get(offset as usize..(offset as usize).saturating_add(size))
            .unwrap_or_default()
            .to_vec())
    }
}

impl<T: FileSystemPort + ?Sized> FileSystemPort for Arc<T> {
    fn read_bytes(&self, path: &std::path::Path) -> Result<Vec<u8>, PortError> {
        (**self).read_bytes(path)
    }
    fn write_bytes(&self, path: &std::path::Path, bytes: &[u8]) -> Result<(), PortError> {
        (**self).write_bytes(path, bytes)
    }
    fn create_dir_all(&self, path: &std::path::Path) -> Result<(), PortError> {
        (**self).create_dir_all(path)
    }
    fn rename(&self, from: &std::path::Path, to: &std::path::Path) -> Result<(), PortError> {
        (**self).rename(from, to)
    }
    fn read_dir(&self, path: &std::path::Path) -> Result<Vec<std::path::PathBuf>, PortError> {
        (**self).read_dir(path)
    }
    fn symlink_metadata(&self, path: &std::path::Path) -> Result<std::fs::Metadata, PortError> {
        (**self).symlink_metadata(path)
    }
    fn read_chunk(
        &self,
        path: &std::path::Path,
        offset: u64,
        size: usize,
    ) -> Result<Vec<u8>, PortError> {
        (**self).read_chunk(path, offset, size)
    }
}

pub trait UsbEventPort {
    fn subscribe<F>(&self, callback: F) -> Result<(), PortError>
    where
        F: FnMut(usb_event::Event) + Send + 'static;
}

pub trait NetworkConsentPort {
    fn request_consent(&self, scope: &str) -> Result<bool, PortError>;
}

pub trait DestructiveApprovalPort {
    fn request_approval(
        &self,
        operation: &str,
        device_id: &iphone_domain::DeviceId,
    ) -> Result<bool, PortError>;
}

pub trait ClockPort {
    fn now(&self) -> time::OffsetDateTime;
}

pub trait OperationJournalPort {
    fn append(
        &self,
        entry: &iphone_domain::operation::OperationJournalEntry,
    ) -> Result<(), PortError>;
    fn read(
        &self,
        operation_id: &OperationId,
    ) -> Result<Vec<iphone_domain::operation::OperationJournalEntry>, PortError>;
}

// Re-exported so adapters can build synthetic usb events in tests.
pub mod usb_event {
    use iphone_domain::DeviceId;

    /// USB device event reported by the discovery subsystem.
    ///
    /// Events carry `DeviceId` when the adapter has identified the device.
    /// Raw UDIDs/serials never appear in USB events.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Event {
        /// A device was connected on the USB bus; `device_id` is `None`
        /// until the adapter identifies the device.
        DeviceConnected { device_id: Option<DeviceId> },
        /// A device was disconnected from the USB bus.
        DeviceDisconnected { device_id: Option<DeviceId> },
        /// A connected device was re-identified (for example new product
        /// information after a reconnect).
        DeviceUpdated { device_id: DeviceId },
        /// A device was re-enumerated on the bus without identity change.
        DeviceReenumerated { device_id: Option<DeviceId> },
        /// Device discovery became unavailable (native tools missing).
        DiscoveryUnavailable,
        /// Device discovery is available again.
        DiscoveryRecovered,
    }
}

#[cfg(test)]
mod tests {
    use crate::ports::PortError;

    #[test]
    fn port_error_variants_are_distinct() {
        let a = PortError::DeviceNotAvailable("x".into());
        let b = PortError::Network("y".into());
        assert_ne!(a, b);
    }
}
