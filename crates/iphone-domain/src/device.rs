//! Device domain model.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::DomainError;
use crate::firmware::FirmwareBuild;

/// Unique, client-side identifier for a device. Never the raw UDID/serial.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub Uuid);

#[allow(clippy::new_without_default)]
impl DeviceId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

/// ProductType, e.g. `iPhone15,2`. The key used to query the IPSW catalog.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProductType(pub String);

impl ProductType {
    pub fn new(value: String) -> Result<Self, DomainError> {
        if value.is_empty() {
            return Err(DomainError::UnsupportedDeviceState(
                "ProductType must not be empty".into(),
            ));
        }
        Ok(Self(value))
    }
}

/// Observed device connection/pairing state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceState {
    Disconnected,
    Connected,
    Paired,
    Locked,
    Recovery,
    Dfu,
    Unknown,
}

/// Hardware/build identification of a connected device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub product_type: ProductType,
    pub product_version: String,
    pub build_version: FirmwareBuild,
    pub state: DeviceState,
    /// Last successful reconciliation timestamp. Never log UDID/serial here.
    pub last_seen: Option<OffsetDateTime>,
}

impl Device {
    pub fn new(
        product_type: ProductType,
        product_version: String,
        build_version: FirmwareBuild,
        state: DeviceState,
    ) -> Self {
        Self {
            id: DeviceId::new(),
            product_type,
            product_version,
            build_version,
            state,
            last_seen: None,
        }
    }

    pub fn is_usable(&self) -> bool {
        matches!(self.state, DeviceState::Connected | DeviceState::Paired)
    }
}
