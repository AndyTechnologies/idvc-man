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
///
/// `DeviceState` expresses the bus/connection state only. Pairing is an
/// orthogonal concern tracked by `Device::paired`, because a device can be
/// `Connected` and paired at the same time, which a single enum variant
/// cannot express.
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
///
/// `product_type`, `product_version` and `build_version` are `Option`: a
/// device in Recovery or DFU mode, or not yet identified, may not report
/// them. `paired` is orthogonal to `state`: a `Connected` device may or may
/// not be trusted. Raw UDIDs/serials are never stored here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub product_type: Option<ProductType>,
    pub product_version: Option<String>,
    pub build_version: Option<FirmwareBuild>,
    pub state: DeviceState,
    /// True when the device is trusted/paired with this host. Orthogonal to
    /// `state`: a `Connected` device can be paired or not.
    pub paired: bool,
    /// Last successful reconciliation timestamp. Never log UDID/serial here.
    pub last_seen: Option<OffsetDateTime>,
}

impl Device {
    pub fn new(
        product_type: Option<ProductType>,
        product_version: Option<String>,
        build_version: Option<FirmwareBuild>,
        state: DeviceState,
        paired: bool,
    ) -> Self {
        Self {
            id: DeviceId::new(),
            product_type,
            product_version,
            build_version,
            state,
            paired,
            last_seen: None,
        }
    }

    /// True when the device can accept user operations (connected or paired,
    /// regardless of whether product information is available).
    pub fn is_usable(&self) -> bool {
        matches!(self.state, DeviceState::Connected | DeviceState::Paired)
    }

    /// True when the device is trusted (paired) with this host.
    pub fn is_paired(&self) -> bool {
        self.paired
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
    fn product_type_rejects_not_starting_with_letter() {
        assert!(ProductType::new("15iPhone".into()).is_err());
    }

    #[test]
    fn product_type_rejects_invalid_characters() {
        assert!(ProductType::new("iPhone 15".into()).is_err());
        assert!(ProductType::new("iPhone!15".into()).is_err());
    }

    #[test]
    fn product_type_accepts_valid_formats() {
        for value in ["iPhone15,2", "iPad13,8", "iPhone-15", "iPhone,15"] {
            ProductType::new(value.into()).expect("valid product type rejected");
        }
    }

    #[test]
    fn product_type_roundtrips_via_as_str() {
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        assert_eq!(pt.as_str(), "iPhone15,2");
    }

    #[test]
    fn device_unknown_state_without_product_info_is_representable() {
        // Recovery/DFU/unidentified devices report no product information.
        let device = Device::new(None, None, None, DeviceState::Unknown, false);
        assert_eq!(device.state, DeviceState::Unknown);
        assert!(device.product_type.is_none());
        assert!(device.product_version.is_none());
        assert!(device.build_version.is_none());
        assert!(!device.paired);
        assert!(!device.is_usable());
    }

    #[test]
    fn device_connected_and_paired_is_representable() {
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let device = Device::new(
            Some(pt.clone()),
            Some("17.0".into()),
            Some(FirmwareBuild("21A350".into())),
            DeviceState::Connected,
            true,
        );
        assert!(matches!(device.state, DeviceState::Connected));
        assert!(device.paired);
        assert_eq!(
            device.product_type.as_ref().map(ProductType::as_str),
            Some("iPhone15,2")
        );
        assert_eq!(device.product_version.as_deref(), Some("17.0"));
        assert_eq!(device.build_version, Some(FirmwareBuild("21A350".into())));
        assert!(device.is_usable());
    }

    #[test]
    fn device_is_usable_when_connected_or_paired() {
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let build = FirmwareBuild("22A339".into());
        let connected = Device::new(
            Some(pt.clone()),
            Some("18.0".into()),
            Some(build.clone()),
            DeviceState::Connected,
            false,
        );
        let paired = Device::new(
            Some(pt.clone()),
            Some("18.0".into()),
            Some(build.clone()),
            DeviceState::Paired,
            true,
        );
        let disconnected = Device::new(
            Some(pt),
            Some("18.0".into()),
            Some(build),
            DeviceState::Disconnected,
            false,
        );
        assert!(connected.is_usable());
        assert!(paired.is_usable());
        assert!(!disconnected.is_usable());
    }

    #[test]
    fn device_is_not_usable_in_locked_recovery_dfu_or_unknown_state() {
        for state in [
            &DeviceState::Disconnected,
            &DeviceState::Locked,
            &DeviceState::Recovery,
            &DeviceState::Dfu,
            &DeviceState::Unknown,
        ] {
            let device = Device::new(None, None, None, (*state).clone(), false);
            assert!(!device.is_usable(), "{state:?} must not be usable");
        }
    }

    #[test]
    fn pairing_flag_is_orthogonal_to_state() {
        let disconnected_but_paired =
            Device::new(None, None, None, DeviceState::Disconnected, true);
        assert!(!disconnected_but_paired.is_usable());
        assert!(disconnected_but_paired.is_paired());
    }
}
