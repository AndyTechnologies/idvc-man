//! Backup domain model.
//!
//! Domain model for backup creation, inspection, inventory, import and
//! restore (ODD-04). Raw UDIDs/serials are never stored here; devices are
//! referenced by client-side `DeviceId` only.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::device::ProductType;

/// Unique identifier for a backup record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BackupId(pub Uuid);

#[allow(clippy::new_without_default)]
impl BackupId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

/// Origin kind of a backup record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackupKind {
    /// Created by this application through a verified creation flow.
    Own,
    /// Imported from an external source (Finder, iTunes, libimobiledevice).
    External,
}

/// Verification state of a backup record.
///
/// `Complete` is intentionally NOT a terminal "restorable" state by itself:
/// a backup is restorable only when it has passed all structural and
/// integrity gates (`is_restorable()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BackupState {
    /// Staging: being created atomically in a `.partial` directory; not yet
    /// published and never restorable.
    Partial,
    /// Integrity verified locally (structure + hashes + manifest). May still
    /// be incompatible with a given target device.
    Verified,
    /// Hash mismatch or structural corruption detected.
    Corrupt,
    /// Model/iOS version incompatible with any known target device.
    Incompatible,
    /// State could not be determined.
    Unknown,
}

/// Local integrity information recorded at verification time.
///
/// Versioned and per-file so any modification (content, path, addition,
/// removal, rename) is detectable. All hashes are SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrityManifest {
    /// Schema version of the manifest format.
    pub schema_version: u32,
    /// Total size in bytes of the backup payload.
    pub total_size_bytes: u64,
    /// Number of files included in the manifest.
    pub file_count: u64,
    /// Per-file hashes: relative path -> SHA-256 hex digest, sorted by path.
    pub files: Vec<FileEntry>,
    /// SHA-256 of the canonical manifest content (self-reference).
    pub manifest_hash: String,
    /// Timestamp when the integrity was verified.
    pub verified_at: OffsetDateTime,
}

/// A single file entry in the integrity manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Path relative to the backup root, with forward slashes.
    pub path: String,
    /// SHA-256 hex digest of the file content.
    pub sha256: String,
    /// File size in bytes.
    pub size: u64,
}

/// A backup record. All fields are read-only for consumers; raw UDIDs and
/// serials are never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub id: BackupId,
    pub kind: BackupKind,
    pub state: BackupState,
    /// ProductType of the source device (if known).
    pub source_product_type: Option<ProductType>,
    /// iOS version of the source device (if known).
    pub source_version: Option<String>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Whether the backup is encrypted (password handling out of v1 scope).
    pub encrypted: bool,
    /// Path to the on-disk backup directory (read-only, owned by this app).
    pub path: std::path::PathBuf,
    /// Local integrity manifest recorded at verification time.
    pub integrity_manifest: Option<IntegrityManifest>,
    /// ProductType this backup is compatible with for restore, if known.
    pub compatible_with: Option<ProductType>,
}

impl Backup {
    /// Creates a new staging (`Partial`) backup record.
    pub fn staging(
        kind: BackupKind,
        source_product_type: Option<ProductType>,
        source_version: Option<String>,
        encrypted: bool,
        path: std::path::PathBuf,
    ) -> Self {
        Self {
            id: BackupId::new(),
            kind,
            state: BackupState::Partial,
            source_product_type,
            source_version,
            created_at: OffsetDateTime::now_utc(),
            encrypted,
            path,
            integrity_manifest: None,
            compatible_with: None,
        }
    }

    /// True only when the backup has passed all local integrity gates and
    /// is compatible with a target device. `Complete` alone is not enough.
    /// Encrypted backups are not restorable in v1 because the password
    /// cannot be handled securely.
    pub fn is_restorable(&self) -> bool {
        !self.encrypted
            && matches!(self.state, BackupState::Verified)
            && self.integrity_manifest.is_some()
            && self.compatible_with.is_some()
    }

    /// True when the backup is encrypted and thus requires a password that
    /// v1 cannot handle securely.
    pub fn is_encrypted(&self) -> bool {
        self.encrypted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_staging_is_partial_and_not_restorable() {
        let backup = Backup::staging(
            BackupKind::Own,
            Some(ProductType::new("iPhone15,2".into()).unwrap()),
            Some("17.0".into()),
            false,
            std::path::PathBuf::from("/tmp/partial"),
        );
        assert_eq!(backup.state, BackupState::Partial);
        assert!(!backup.is_restorable());
        assert!(backup.integrity_manifest.is_none());
        assert!(backup.compatible_with.is_none());
    }

    #[test]
    fn backup_complete_without_manifest_is_not_restorable() {
        let mut backup = Backup::staging(
            BackupKind::Own,
            None,
            None,
            false,
            std::path::PathBuf::from("/tmp/x"),
        );
        backup.state = BackupState::Verified;
        // No integrity manifest and no compatible_with: not restorable yet.
        assert!(!backup.is_restorable());
    }

    #[test]
    fn backup_verified_with_manifest_and_compatible_is_restorable() {
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let mut backup = Backup::staging(
            BackupKind::Own,
            Some(pt.clone()),
            Some("17.0".into()),
            false,
            std::path::PathBuf::from("/tmp/x"),
        );
        backup.state = BackupState::Verified;
        backup.integrity_manifest = Some(IntegrityManifest {
            schema_version: 1,
            total_size_bytes: 1024,
            file_count: 5,
            files: vec![],
            manifest_hash: "abc".into(),
            verified_at: OffsetDateTime::now_utc(),
        });
        backup.compatible_with = Some(pt);
        assert!(backup.is_restorable());
    }

    #[test]
    fn backup_corrupt_is_not_restorable() {
        let mut backup = Backup::staging(
            BackupKind::Own,
            None,
            None,
            false,
            std::path::PathBuf::from("/tmp/x"),
        );
        backup.state = BackupState::Corrupt;
        assert!(!backup.is_restorable());
    }

    #[test]
    fn backup_incompatible_is_not_restorable() {
        let mut backup = Backup::staging(
            BackupKind::Own,
            None,
            None,
            false,
            std::path::PathBuf::from("/tmp/x"),
        );
        backup.state = BackupState::Incompatible;
        assert!(!backup.is_restorable());
    }

    #[test]
    fn encrypted_backup_is_not_restorable_in_v1() {
        let mut backup = Backup::staging(
            BackupKind::Own,
            Some(ProductType::new("iPhone15,2".into()).unwrap()),
            Some("17.0".into()),
            true, // encrypted
            std::path::PathBuf::from("/tmp/x"),
        );
        backup.state = BackupState::Verified;
        backup.integrity_manifest = Some(IntegrityManifest {
            schema_version: 1,
            total_size_bytes: 100,
            file_count: 1,
            files: vec![],
            manifest_hash: "x".into(),
            verified_at: OffsetDateTime::now_utc(),
        });
        backup.compatible_with = Some(ProductType::new("iPhone15,2".into()).unwrap());
        // Even with all gates, encrypted backups are not restorable in v1
        // because the password cannot be handled securely.
        assert!(backup.is_encrypted());
        assert!(!backup.is_restorable());
    }
}
