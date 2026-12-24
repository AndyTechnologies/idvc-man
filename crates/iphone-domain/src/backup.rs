//! Backup domain model.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::device::ProductType;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BackupId(pub Uuid);

#[allow(clippy::new_without_default)]
impl BackupId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

/// Kind of backup: one created by this app, or one imported from outside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackupKind {
    Own,
    External,
}

/// Verification state of a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackupState {
    /// Staging: being created, not yet published.
    Partial,
    /// Integrity verified against recorded hashes and structure.
    Complete,
    /// Hash mismatch or structural corruption detected.
    Corrupt,
    /// Model/iOS version incompatible with any target device.
    Incompatible,
    /// Backup is encrypted; password handling is out of v1 scope.
    Encrypted,
    /// State could not be determined.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub id: BackupId,
    pub kind: BackupKind,
    pub state: BackupState,
    pub source_product_type: Option<ProductType>,
    pub source_version: Option<String>,
    pub created_at: OffsetDateTime,
    pub encrypted: bool,
    /// Path to the on-disk backup directory (read-only for consumers).
    pub path: std::path::PathBuf,
    /// Local file hashes recorded at verification time.
    pub integrity_manifest: Option<serde_json::Value>,
}

impl Backup {
    pub fn is_restorable(&self) -> bool {
        matches!(self.state, BackupState::Complete)
    }
}
