//! Firmware domain model.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FirmwareId(pub String);

impl FirmwareId {
    pub fn new(value: String) -> Self {
        Self(value)
    }
}

/// Build identifier (e.g. `21A350`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FirmwareBuild(pub String);

/// Observed signature state from the IPSW catalog. Temporary, not authoritative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignedState {
    Signed,
    Unsigned,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Firmware {
    pub id: FirmwareId,
    pub product_type: String,
    pub version: String,
    pub build: FirmwareBuild,
    pub sha256: String,
    pub size: u64,
    pub url: String,
    pub signed: SignedState,
    pub release_date: Option<String>,
}

impl Firmware {
    pub fn is_signed(&self) -> bool {
        matches!(self.signed, SignedState::Signed)
    }
}
