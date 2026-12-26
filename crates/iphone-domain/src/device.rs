//! Device domain model.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::DomainError;
use crate::firmware::FirmwareBuild;

/// Unique, client-side identifier for a device. Never the raw UDID/serial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub Uuid);

#[allow(clippy::new_without_default)]
impl DeviceId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

/// ProductType, e.g. `iPhone15,2`. The key used to query the IPSW catalog.
///
/// The inner value is private so callers cannot bypass `ProductType::new()`
/// validation and construct malformed identifiers directly.
///
/// Valid format: starts with a letter, followed by alphanumeric characters,
/// commas, or hyphens (e.g. `iPhone15,2`, `iPad13,8`). This is intentionally
/// permissive enough to accept future Apple product identifiers while
/// rejecting empty or clearly malformed values.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProductType(String);

impl ProductType {
    pub fn new(value: String) -> Result<Self, DomainError> {
        if value.is_empty() {
            return Err(DomainError::UnsupportedDeviceState(
                "ProductType must not be empty".into(),
            ));
        }
        let mut chars = value.chars();
        match chars.next() {
            Some(c) if c.is_ascii_alphabetic() => {}
            _ => {
                return Err(DomainError::UnsupportedDeviceState(
                    "ProductType must start with a letter".into(),
                ));
            }
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == ',' || c == '-') {
            return Err(DomainError::UnsupportedDeviceState(
                "ProductType contains invalid characters".into(),
            ));
        }
        Ok(Self(value))
    }

    /// Returns the product type string (e.g. `iPhone15,2`).
    pub fn as_str(&self) -> &str {
        &self.0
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_type_rejects_empty() {
        assert!(ProductType::new(String::new()).is_err());
    }

    #[test]
    fn product_type_accepts_valid() {
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        assert_eq!(pt.as_str(), "iPhone15,2");
    }

    #[test]
    fn device_is_usable_when_connected_or_paired() {
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let build = FirmwareBuild("22A339".into());
        let connected = Device::new(
            pt.clone(),
            "18.0".into(),
            build.clone(),
            DeviceState::Connected,
        );
        let paired = Device::new(
            pt.clone(),
            "18.0".into(),
            build.clone(),
            DeviceState::Paired,
        );
        let disconnected = Device::new(pt, "18.0".into(), build, DeviceState::Disconnected);
        assert!(connected.is_usable());
        assert!(paired.is_usable());
        assert!(!disconnected.is_usable());
    }
}
