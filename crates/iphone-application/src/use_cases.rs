//! Use case declarations.
//!
//! Each use case is a trait so application logic stays independent of
//! concrete adapters. Implementations live in `coordinator`.

use iphone_domain::{Backup, Device, Firmware, OperationId};

pub trait WatchForDevices {
    fn execute(&self) -> Result<Vec<Device>, crate::ports::PortError>;
}

pub trait IdentifyDevice {
    fn execute(&self, device_id: &OperationId) -> Result<Device, crate::ports::PortError>;
}

pub trait PairDevice {
    fn execute(&self, device_id: &OperationId) -> Result<(), crate::ports::PortError>;
}

pub trait CreateBackup {
    fn execute(&self, device_id: &OperationId) -> Result<Backup, crate::ports::PortError>;
}

pub trait ListManagedBackups {
    fn execute(&self) -> Result<Vec<Backup>, crate::ports::PortError>;
}

pub trait InspectExternalBackup {
    fn execute(&self, path: &std::path::Path) -> Result<Backup, crate::ports::PortError>;
}

pub trait RestoreBackup {
    fn execute(
        &self,
        device_id: &OperationId,
        backup: &Backup,
    ) -> Result<(), crate::ports::PortError>;
}

pub trait ListFirmwareForDevice {
    fn execute(&self, product_type: &str) -> Result<Vec<Firmware>, crate::ports::PortError>;
}

pub trait InspectLocalIpsw {
    fn execute(&self, path: &std::path::Path) -> Result<Firmware, crate::ports::PortError>;
}

pub trait DownloadAndVerifyIpsw {
    fn execute(&self, firmware: &Firmware) -> Result<std::path::PathBuf, crate::ports::PortError>;
}

pub trait PreflightFirmwareUpdate {
    fn execute(
        &self,
        device_id: &OperationId,
        firmware: &Firmware,
    ) -> Result<(), crate::ports::PortError>;
}

pub trait ExecuteNonErasingUpdate {
    fn execute(
        &self,
        device_id: &OperationId,
        firmware: &Firmware,
    ) -> Result<(), crate::ports::PortError>;
}

pub trait RecoverFailedUpdate {
    fn execute(&self, device_id: &OperationId) -> Result<(), crate::ports::PortError>;
}

pub trait GetOperationHistory {
    fn execute(
        &self,
        operation_id: &OperationId,
    ) -> Result<iphone_domain::Operation, crate::ports::PortError>;
}
