//! Device domain model.

use serde::{Deserialize, Deserializer, Serialize, de};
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
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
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

/// Validated deserialization: a `ProductType` loaded from serialized data
/// must pass the same validation as one constructed via `ProductType::new()`.
impl<'de> Deserialize<'de> for ProductType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        ProductType::new(s).map_err(de::Error::custom)
    }
}

/// Pairing/trust status of a device with this host.
///
/// Distinguishes a confirmed trusted device from one that is known not to
/// be trusted, and from one whose status could not be determined (tool
// error, transport failure, or device in a mode where pairing cannot be
// checked). Failures of `idevicepair validate` are therefore not collapsed
/// into `NotPaired`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PairingStatus {
    Paired,
    NotPaired,
    Unknown,
}

/// Observed device connection/bus state only. Pairing is an orthogonal
/// concern tracked by `Device::pairing`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeviceState {
    Disconnected,
    Connected,
    Locked,
    Recovery,
    Dfu,
    Unknown,
}

/// Hardware/build identification of a connected device.
///
/// `product_type`, `product_version` and `build_version` are `Option`: a
/// device in Recovery or DFU mode, or not yet identified, may not report
/// them. `pairing` is orthogonal to `state`. Raw UDIDs/serials are never
/// stored here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub product_type: Option<ProductType>,
    pub product_version: Option<String>,
    pub build_version: Option<FirmwareBuild>,
    pub state: DeviceState,
    /// Pairing/trust status with this host. Orthogonal to `state`: a
    /// `Connected` device may be paired, not paired, or unknown.
    pub pairing: PairingStatus,
    /// Last successful reconciliation timestamp. Never log UDID/serial here.
    pub last_seen: Option<OffsetDateTime>,
    /// Diagnostic message when the device could not be fully identified.
    /// Populated when a port error prevented complete identification;
    /// never contains UDID or other sensitive device identifiers.
    pub diagnostic: Option<String>,
}

impl Device {
    pub fn new(
        product_type: Option<ProductType>,
        product_version: Option<String>,
        build_version: Option<FirmwareBuild>,
        state: DeviceState,
        pairing: PairingStatus,
        diagnostic: Option<String>,
    ) -> Self {
        Self {
            id: DeviceId::new(),
            product_type,
            product_version,
            build_version,
            state,
            pairing,
            last_seen: None,
            diagnostic,
        }
    }

    /// True when the device can accept user operations (connected, regardless
    /// of pairing status). Locked, Recovery, DFU, Disconnected and Unknown
    /// are not usable.
    pub fn is_usable(&self) -> bool {
        matches!(self.state, DeviceState::Connected)
    }

    /// True when the device is trusted (paired) with this host.
    pub fn is_paired(&self) -> bool {
        self.pairing == PairingStatus::Paired
    }

    /// True when the pairing status could not be determined.
    pub fn pairing_unknown(&self) -> bool {
        self.pairing == PairingStatus::Unknown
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
    fn product_type_cannot_be_constructed_via_serde_when_invalid() {
        let invalid = r#""!!invalid!!""#;
        let pt: Result<ProductType, _> = serde_json::from_str(invalid);
        assert!(pt.is_err(), "invalid ProductType must not deserialize");
    }

    #[test]
    fn product_type_deserializes_valid_via_serde() {
        let valid = r#""iPhone15,2""#;
        let pt: ProductType = serde_json::from_str(valid).expect("valid ProductType");
        assert_eq!(pt.as_str(), "iPhone15,2");
    }

    #[test]
    fn device_unknown_state_without_product_info_is_representable() {
        // Recovery/DFU/unidentified devices report no product information.
        let device = Device::new(
            None,
            None,
            None,
            DeviceState::Unknown,
            PairingStatus::Unknown,
            None,
        );
        assert_eq!(device.state, DeviceState::Unknown);
        assert!(device.product_type.is_none());
        assert!(device.product_version.is_none());
        assert!(device.build_version.is_none());
        assert_eq!(device.pairing, PairingStatus::Unknown);
        assert!(!device.is_usable());
        assert!(device.pairing_unknown());
    }

    #[test]
    fn device_connected_and_paired_is_representable() {
        let pt = ProductType::new("iPhone15,2".into()).unwrap();
        let device = Device::new(
            Some(pt.clone()),
            Some("17.0".into()),
            Some(FirmwareBuild("21A350".into())),
            DeviceState::Connected,
            PairingStatus::Paired,
            None,
        );
        assert!(matches!(device.state, DeviceState::Connected));
        assert!(device.is_paired());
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
            PairingStatus::NotPaired,
            None,
        );
        let paired = Device::new(
            Some(pt.clone()),
            Some("18.0".into()),
            Some(build.clone()),
            DeviceState::Connected,
            PairingStatus::Paired,
            None,
        );
        let disconnected = Device::new(
            Some(pt),
            Some("18.0".into()),
            Some(build),
            DeviceState::Disconnected,
            PairingStatus::NotPaired,
            None,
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
            let device = Device::new(
                None,
                None,
                None,
                (*state).clone(),
                PairingStatus::Unknown,
                None,
            );
            assert!(!device.is_usable(), "{state:?} must not be usable");
        }
    }

    #[test]
    fn pairing_status_is_orthogonal_to_state() {
        let disconnected_but_paired = Device::new(
            None,
            None,
            None,
            DeviceState::Disconnected,
            PairingStatus::Paired,
            None,
        );
        assert!(!disconnected_but_paired.is_usable());
        assert!(disconnected_but_paired.is_paired());

        let connected_but_not_paired = Device::new(
            None,
            None,
            None,
            DeviceState::Connected,
            PairingStatus::NotPaired,
            None,
        );
        assert!(connected_but_not_paired.is_usable());
        assert!(!connected_but_not_paired.is_paired());
    }

    #[test]
    fn pairing_unknown_is_not_paired() {
        let device = Device::new(
            None,
            None,
            None,
            DeviceState::Connected,
            PairingStatus::Unknown,
            None,
        );
        assert!(device.is_usable());
        assert!(!device.is_paired());
        assert!(device.pairing_unknown());
    }
}
