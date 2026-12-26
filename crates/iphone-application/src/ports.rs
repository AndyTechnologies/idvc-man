//! Port definitions (traits) implemented by adapters.
//!
//! Ports expose typed results, progress, and classified failures — never
//! raw `std::process::Output` or strings parsed inside the domain.

use iphone_domain::{Device, OperationId};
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
}

pub trait DeviceDiscoveryPort {
    fn discover_devices(&self) -> Result<Vec<Device>, PortError>;
}

pub trait DeviceInfoPort {
    fn identify_device(&self, device_id: &iphone_domain::DeviceId) -> Result<Device, PortError>;
}

pub trait PairingPort {
    fn request_pairing(&self, device_id: &iphone_domain::DeviceId) -> Result<(), PortError>;
    fn pairing_status(&self, device_id: &iphone_domain::DeviceId) -> Result<bool, PortError>;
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
}

pub trait FileSystemPort {
    fn read_bytes(&self, path: &std::path::Path) -> Result<Vec<u8>, PortError>;
    fn write_bytes(&self, path: &std::path::Path, bytes: &[u8]) -> Result<(), PortError>;
    fn create_dir_all(&self, path: &std::path::Path) -> Result<(), PortError>;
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
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Event {
        DeviceAdded,
        DeviceRemoved,
        DeviceReenumerated,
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
