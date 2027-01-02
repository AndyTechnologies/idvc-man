//! Stub adapters pending the native integration spikes (ODD-01).
//!
//! These implement the ports defined in `iphone-application` with
//! `NotImplemented` errors so the workspace compiles and tests can be
//! written against fakes before real native wiring exists.

use iphone_application::ports::*;
use iphone_domain::{Backup, Device, Firmware, OperationId, PairingStatus};
use std::path::{Path, PathBuf};

macro_rules! stub_port {
    ($name:ident) => {
        pub struct $name;
        impl Default for $name {
            fn default() -> Self {
                Self
            }
        }
    };
}

stub_port!(SystemClock);
impl ClockPort for SystemClock {
    fn now(&self) -> time::OffsetDateTime {
        time::OffsetDateTime::now_utc()
    }
}

stub_port!(OperationJournalAdapter);
impl OperationJournalPort for OperationJournalAdapter {
    fn append(
        &self,
        _entry: &iphone_domain::operation::OperationJournalEntry,
    ) -> Result<(), PortError> {
        Err(PortError::NotImplemented("journal not wired".into()))
    }
    fn read(
        &self,
        _operation_id: &OperationId,
    ) -> Result<Vec<iphone_domain::operation::OperationJournalEntry>, PortError> {
        Err(PortError::NotImplemented("journal not wired".into()))
    }
}

stub_port!(BackupCatalogAdapter);
impl BackupCatalogPort for BackupCatalogAdapter {
    fn list_backups(&self) -> Result<Vec<Backup>, PortError> {
        Err(PortError::NotImplemented("backup catalog not wired".into()))
    }
}

stub_port!(BackupInspectionAdapter);
impl BackupInspectionPort for BackupInspectionAdapter {
    fn inspect_backup(&self, _path: &Path) -> Result<Backup, PortError> {
        Err(PortError::NotImplemented(
            "backup inspection not wired".into(),
        ))
    }

    fn import_backup(&self, _source_path: &Path) -> Result<Backup, PortError> {
        Err(PortError::NotImplemented("backup import not wired".into()))
    }
}

stub_port!(FirmwareCatalogAdapter);
impl FirmwareCatalogPort for FirmwareCatalogAdapter {
    fn list_firmware(&self, _product_type: &str) -> Result<Vec<Firmware>, PortError> {
        Err(PortError::NotImplemented(
            "firmware catalog not wired".into(),
        ))
    }
}

stub_port!(NetworkConsentAdapter);
impl NetworkConsentPort for NetworkConsentAdapter {
    fn request_consent(&self, _scope: &str) -> Result<bool, PortError> {
        Err(PortError::NotImplemented(
            "network consent not wired".into(),
        ))
    }
}

stub_port!(DestructiveApprovalAdapter);
impl DestructiveApprovalPort for DestructiveApprovalAdapter {
    fn request_approval(
        &self,
        _operation: &str,
        _device_id: &iphone_domain::DeviceId,
    ) -> Result<bool, PortError> {
        Err(PortError::NotImplemented(
            "destructive approval not wired".into(),
        ))
    }
}

stub_port!(FilesystemAdapter);
impl FileSystemPort for FilesystemAdapter {
    fn read_bytes(&self, _path: &Path) -> Result<Vec<u8>, PortError> {
        Err(PortError::NotImplemented("filesystem not wired".into()))
    }
    fn write_bytes(&self, _path: &Path, _bytes: &[u8]) -> Result<(), PortError> {
        Err(PortError::NotImplemented("filesystem not wired".into()))
    }
    fn create_dir_all(&self, _path: &Path) -> Result<(), PortError> {
        Err(PortError::NotImplemented("filesystem not wired".into()))
    }
    fn rename(&self, _from: &Path, _to: &Path) -> Result<(), PortError> {
        Err(PortError::NotImplemented("filesystem not wired".into()))
    }
    fn read_dir(&self, _path: &Path) -> Result<Vec<PathBuf>, PortError> {
        Err(PortError::NotImplemented("filesystem not wired".into()))
    }
    fn symlink_metadata(&self, _path: &Path) -> Result<std::fs::Metadata, PortError> {
        Err(PortError::NotImplemented("filesystem not wired".into()))
    }
}

stub_port!(UsbEventsAdapter);
impl UsbEventPort for UsbEventsAdapter {
    fn subscribe<F>(&self, _callback: F) -> Result<(), PortError>
    where
        F: FnMut(iphone_application::ports::usb_event::Event) + Send + 'static,
    {
        Err(PortError::NotImplemented("usb events not wired".into()))
    }
}

stub_port!(RestoreAdapter);
impl RestorePort for RestoreAdapter {
    fn restore_firmware(
        &self,
        _device_id: &iphone_domain::DeviceId,
        _ipsw_path: &Path,
    ) -> Result<(), PortError> {
        Err(PortError::NotImplemented(
            "firmware restore not wired".into(),
        ))
    }
}

stub_port!(DeviceInfoAdapter);
impl DeviceInfoPort for DeviceInfoAdapter {
    fn identify_device(&self, _device_id: &iphone_domain::DeviceId) -> Result<Device, PortError> {
        Err(PortError::NotImplemented("device info not wired".into()))
    }
}

stub_port!(PairingAdapter);
impl PairingPort for PairingAdapter {
    fn request_pairing(&self, _device_id: &iphone_domain::DeviceId) -> Result<(), PortError> {
        Err(PortError::NotImplemented("pairing not wired".into()))
    }
    fn pairing_status(
        &self,
        _device_id: &iphone_domain::DeviceId,
    ) -> Result<PairingStatus, PortError> {
        Err(PortError::NotImplemented("pairing status not wired".into()))
    }
}
