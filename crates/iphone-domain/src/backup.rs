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
///
/// The manifest is cryptographically bound to the backup it describes via
/// `backup_id` and `manifest_hash`. A manifest that has not passed the
/// adapter's verification gate must not be treated as proof of integrity:
/// `is_restorable()` only trusts manifests constructed through
/// `IntegrityManifest::verify()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrityManifest {
    /// Schema version of the manifest format.
    pub schema_version: u32,
    /// The `BackupId` this manifest belongs to. Prevents manifest replay
    /// across different backups.
    pub backup_id: BackupId,
    /// Total size in bytes of the backup payload.
    pub total_size_bytes: u64,
    /// Number of files included in the manifest.
    pub file_count: u64,
    /// Per-file hashes: relative path -> SHA-256 hex digest, sorted by path.
    pub files: Vec<FileEntry>,
    /// SHA-256 of the canonical manifest content (self-reference, includes
    /// `backup_id` so a manifest cannot be reused for another backup).
    pub manifest_hash: String,
    /// Timestamp when the integrity was verified.
    pub verified_at: OffsetDateTime,
}

/// Error produced when an integrity manifest fails internal validation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IntegrityManifestError {
    #[error("unknown manifest schema version {0}")]
    UnknownSchemaVersion(u32),
    #[error("manifest_hash is empty or not a valid SHA-256 hex digest")]
    InvalidManifestHash,
    #[error("file_count does not match number of file entries")]
    FileCountMismatch,
    #[error("total_size_bytes does not match sum of file sizes")]
    TotalSizeMismatch,
    #[error("backup_id mismatch: manifest belongs to a different backup")]
    BackupIdMismatch,
    #[error("manifest hash mismatch: computed {computed}, expected {expected}")]
    ManifestHashMismatch { computed: String, expected: String },
    #[error("overflow computing total size")]
    TotalSizeOverflow,
    #[error("file path is not a valid relative path: {0}")]
    InvalidFilePath(String),
    #[error("duplicate file path in manifest: {0}")]
    DuplicateFilePath(String),
    #[error("files not in canonical order")]
    FilesNotCanonicalOrder,
}

/// Canonical fields that participate in the manifest hash calculation.
/// Excludes `manifest_hash` (self-reference) and `verified_at` (time-dependent).
#[derive(Serialize)]
struct CanonicalManifest<'a> {
    schema_version: u32,
    backup_id: &'a BackupId,
    total_size_bytes: u64,
    file_count: u64,
    files: &'a Vec<FileEntry>,
}

/// A manifest that has passed internal validation. Only instances built
/// through `verify()` should be considered proof of integrity.
///
/// This type is NOT Deserialize directly - deserialization must go through
/// `IntegrityManifest` and then be validated via `verify()`. This prevents
/// bypassing validation by constructing a `VerifiedIntegrityManifest`
/// directly from serialized data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifiedIntegrityManifest {
    inner: IntegrityManifest,
}

impl VerifiedIntegrityManifest {
    /// Validates internal consistency and wraps the manifest.
    ///
    /// Checks:
    /// - known schema version (must be 1)
    /// - non-empty SHA-256 manifest_hash (64 hex chars)
    /// - `file_count == files.len()`
    /// - `total_size_bytes == sum(file.size)` with checked arithmetic
    /// - `manifest.backup_id` matches `expected_backup_id`
    /// - canonical manifest hash matches the provided `manifest_hash`
    /// - file paths are valid relative paths (no `..`, no absolute, no empty)
    /// - no duplicate file paths
    /// - files are in canonical (sorted by path) order
    pub fn verify(
        manifest: IntegrityManifest,
        expected_backup_id: BackupId,
    ) -> Result<Self, IntegrityManifestError> {
        if manifest.schema_version != 1 {
            return Err(IntegrityManifestError::UnknownSchemaVersion(
                manifest.schema_version,
            ));
        }
        if manifest.manifest_hash.is_empty()
            || manifest.manifest_hash.len() != 64
            || !manifest
                .manifest_hash
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        {
            return Err(IntegrityManifestError::InvalidManifestHash);
        }
        if manifest.file_count != manifest.files.len() as u64 {
            return Err(IntegrityManifestError::FileCountMismatch);
        }
        // Checked sum of file sizes to prevent overflow.
        let total = manifest
            .files
            .iter()
            .try_fold(0u64, |acc, f| acc.checked_add(f.size))
            .ok_or(IntegrityManifestError::TotalSizeOverflow)?;
        if manifest.total_size_bytes != total {
            return Err(IntegrityManifestError::TotalSizeMismatch);
        }
        if manifest.backup_id != expected_backup_id {
            return Err(IntegrityManifestError::BackupIdMismatch);
        }

        // Validate file paths: must be valid relative paths, no duplicates,
        // and in canonical order.
        let mut seen_paths = std::collections::HashSet::new();
        for (i, entry) in manifest.files.iter().enumerate() {
            // Path must not be empty, absolute, or contain traversal.
            if entry.path.is_empty() {
                return Err(IntegrityManifestError::InvalidFilePath(
                    "file path cannot be empty".to_string(),
                ));
            }
            if entry.path.starts_with('/') || entry.path.starts_with("\\") {
                return Err(IntegrityManifestError::InvalidFilePath(format!(
                    "file path must be relative: {}",
                    entry.path
                )));
            }
            if entry.path.contains("..") {
                return Err(IntegrityManifestError::InvalidFilePath(format!(
                    "file path must not contain '..': {}",
                    entry.path
                )));
            }
            // Check for duplicates.
            if !seen_paths.insert(&entry.path) {
                return Err(IntegrityManifestError::DuplicateFilePath(
                    entry.path.clone(),
                ));
            }
            // Check canonical order (sorted by path).
            if i > 0 && manifest.files[i - 1].path > entry.path {
                return Err(IntegrityManifestError::FilesNotCanonicalOrder);
            }
            // SHA-256 must be valid.
            if entry.sha256.len() != 64 || !entry.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(IntegrityManifestError::InvalidManifestHash);
            }
        }

        // Recompute canonical manifest hash and compare.
        let canonical = CanonicalManifest {
            schema_version: manifest.schema_version,
            backup_id: &manifest.backup_id,
            total_size_bytes: manifest.total_size_bytes,
            file_count: manifest.file_count,
            files: &manifest.files,
        };
        let canonical_json = serde_json::to_vec(&canonical)
            .map_err(|_| IntegrityManifestError::InvalidManifestHash)?;
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&canonical_json);
        let computed_hash = hex::encode(hasher.finalize());

        if computed_hash != manifest.manifest_hash {
            return Err(IntegrityManifestError::ManifestHashMismatch {
                computed: computed_hash,
                expected: manifest.manifest_hash,
            });
        }

        Ok(Self { inner: manifest })
    }

    /// Returns the underlying manifest (read-only).
    pub fn inner(&self) -> &IntegrityManifest {
        &self.inner
    }
}

impl<'de> serde::Deserialize<'de> for VerifiedIntegrityManifest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // Deserialize through IntegrityManifest, then validate.
        let _manifest = IntegrityManifest::deserialize(deserializer)?;
        // We cannot validate the backup_id binding here because we don't
        // have the expected_backup_id. This is by design: deserialization
        // without validation is not permitted. We return an error to force
        // callers to use `verify()` explicitly with the expected backup_id.
        Err(serde::de::Error::custom(
            "VerifiedIntegrityManifest must be constructed via IntegrityManifest::verify(expected_backup_id)",
        ))
    }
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
    /// Local integrity manifest recorded at verification time. Only
    /// `VerifiedIntegrityManifest` instances (built via `IntegrityManifest::verify`)
    /// count as proof of integrity; arbitrary manifests are rejected.
    pub integrity_manifest: Option<VerifiedIntegrityManifest>,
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
    /// is compatible with a target device. `Verified` state alone is not
    /// enough: the integrity manifest must have been built through
    /// `IntegrityManifest::verify()` (which validates schema version,
    /// hashes, sizes, and binds it to this backup's `BackupId`).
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
    use serde_json;
    use sha2::{Digest, Sha256};

    fn make_verified_manifest(backup_id: BackupId) -> IntegrityManifest {
        // Compute canonical hash for empty manifest.
        let canonical = CanonicalManifest {
            schema_version: 1,
            backup_id: &backup_id,
            total_size_bytes: 0,
            file_count: 0,
            files: &vec![],
        };
        let canonical_json = serde_json::to_vec(&canonical).unwrap();
        let mut hasher = Sha256::new();
        hasher.update(&canonical_json);
        let computed_hash = hex::encode(hasher.finalize());

        IntegrityManifest {
            schema_version: 1,
            backup_id,
            total_size_bytes: 0,
            file_count: 0,
            files: vec![],
            manifest_hash: computed_hash,
            verified_at: OffsetDateTime::now_utc(),
        }
    }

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
        let manifest = make_verified_manifest(backup.id);
        let verified = VerifiedIntegrityManifest::verify(manifest, backup.id).unwrap();
        backup.integrity_manifest = Some(verified);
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
        let manifest = make_verified_manifest(backup.id);
        let verified = VerifiedIntegrityManifest::verify(manifest, backup.id).unwrap();
        backup.integrity_manifest = Some(verified);
        backup.compatible_with = Some(ProductType::new("iPhone15,2".into()).unwrap());
        // Even with all gates, encrypted backups are not restorable in v1
        // because the password cannot be handled securely.
        assert!(backup.is_encrypted());
        assert!(!backup.is_restorable());
    }

    #[test]
    fn manifest_rejects_invalid_schema_version() {
        // D4.12: Unknown schema version must be rejected.
        let backup_id = BackupId::new();
        let manifest = IntegrityManifest {
            schema_version: 999,
            backup_id,
            total_size_bytes: 0,
            file_count: 0,
            files: vec![],
            manifest_hash: "0000000000000000000000000000000000000000000000000000000000000000"
                .into(),
            verified_at: OffsetDateTime::now_utc(),
        };
        let err = VerifiedIntegrityManifest::verify(manifest, backup_id).unwrap_err();
        assert!(
            matches!(err, IntegrityManifestError::UnknownSchemaVersion(999)),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn manifest_rejects_invalid_hash() {
        // D4.15: manifest_hash "abc" must be rejected (not a valid SHA-256).
        let backup_id = BackupId::new();
        let manifest = IntegrityManifest {
            schema_version: 1,
            backup_id,
            total_size_bytes: 0,
            file_count: 0,
            files: vec![],
            manifest_hash: "abc".into(),
            verified_at: OffsetDateTime::now_utc(),
        };
        let err = VerifiedIntegrityManifest::verify(manifest, backup_id).unwrap_err();
        assert!(
            matches!(err, IntegrityManifestError::InvalidManifestHash),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn manifest_rejects_backup_id_mismatch() {
        // D4.11: A manifest belonging to another backup must be rejected.
        let backup_id_a = BackupId::new();
        let backup_id_b = BackupId::new();
        let manifest = IntegrityManifest {
            schema_version: 1,
            backup_id: backup_id_a,
            total_size_bytes: 0,
            file_count: 0,
            files: vec![],
            manifest_hash: make_verified_manifest(backup_id_a).manifest_hash,
            verified_at: OffsetDateTime::now_utc(),
        };
        let err = VerifiedIntegrityManifest::verify(manifest, backup_id_b).unwrap_err();
        assert!(
            matches!(err, IntegrityManifestError::BackupIdMismatch),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn manifest_rejects_file_count_mismatch() {
        // D4.16: file_count must match number of file entries.
        let backup_id = BackupId::new();
        let manifest = IntegrityManifest {
            schema_version: 1,
            backup_id,
            total_size_bytes: 0,
            file_count: 3,
            files: vec![],
            manifest_hash: make_verified_manifest(backup_id).manifest_hash,
            verified_at: OffsetDateTime::now_utc(),
        };
        let err = VerifiedIntegrityManifest::verify(manifest, backup_id).unwrap_err();
        assert!(
            matches!(err, IntegrityManifestError::FileCountMismatch),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn manifest_rejects_total_size_mismatch() {
        // D4.8: total_size_bytes must match sum of file sizes.
        let backup_id = BackupId::new();
        let manifest = IntegrityManifest {
            schema_version: 1,
            backup_id,
            total_size_bytes: 9999,
            file_count: 0,
            files: vec![],
            manifest_hash: make_verified_manifest(backup_id).manifest_hash,
            verified_at: OffsetDateTime::now_utc(),
        };
        let err = VerifiedIntegrityManifest::verify(manifest, backup_id).unwrap_err();
        assert!(
            matches!(err, IntegrityManifestError::TotalSizeMismatch),
            "unexpected error: {err:?}"
        );
    }

    #[test]
    fn manifest_valid_passes_verification() {
        // D4.1: A valid manifest must pass verification.
        let backup_id = BackupId::new();
        let manifest = make_verified_manifest(backup_id);
        let verified = VerifiedIntegrityManifest::verify(manifest, backup_id).unwrap();
        assert_eq!(verified.inner().backup_id, backup_id);
    }
}
