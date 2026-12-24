//! Backup adapter: staging -> validation -> publish, hashes external to the
//! native apple-backup folder, `.partial` for interrupted operations.

use iphone_application::ports::{BackupPort, PortError};
use iphone_domain::{Backup, BackupId, BackupState, DeviceId};
use std::path::Path;

pub struct BackupAdapter;

impl BackupAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl BackupPort for BackupAdapter {
    fn create_backup(&self, _device_id: &DeviceId) -> Result<Backup, PortError> {
        Err(PortError::NotImplemented(
            "native backup requires idevicebackup2 integration spike".into(),
        ))
    }

    fn restore_backup(&self, _device_id: &DeviceId, _backup: &Backup) -> Result<(), PortError> {
        Err(PortError::NotImplemented(
            "restore requires explicit destructive approval gate".into(),
        ))
    }
}

pub fn new_backup_id() -> BackupId {
    BackupId::new()
}

pub fn default_backup_state() -> BackupState {
    BackupState::Partial
}

#[cfg(test)]
mod tests {
    use crate::{default_backup_state, new_backup_id};
    use iphone_domain::BackupState;

    #[test]
    fn new_backup_id_is_unique() {
        let a = new_backup_id();
        let b = new_backup_id();
        assert_ne!(a, b);
    }

    #[test]
    fn default_state_is_partial() {
        assert_eq!(default_backup_state(), BackupState::Partial);
    }
}
