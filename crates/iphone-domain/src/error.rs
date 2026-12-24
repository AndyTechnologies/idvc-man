//! Typed domain errors. No secret material is ever embedded in error messages.

use thiserror::Error;

#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("device not found: {0}")]
    DeviceNotFound(String),
    #[error("device already paired: {0}")]
    DeviceAlreadyPaired(String),
    #[error("pairing required: {0}")]
    PairingRequired(String),
    #[error("device locked: {0}")]
    DeviceLocked(String),
    #[error("unsupported device state: {0:?}")]
    UnsupportedDeviceState(String),
    #[error("backup not found: {0}")]
    BackupNotFound(String),
    #[error("backup invalid: {0}")]
    BackupInvalid(String),
    #[error("backup incomplete: {0}")]
    BackupIncomplete(String),
    #[error("backup integrity check failed: {0}")]
    BackupIntegrityFailed(String),
    #[error("firmware not found: {0}")]
    FirmwareNotFound(String),
    #[error("firmware incompatible: {0}")]
    FirmwareIncompatible(String),
    #[error("firmware not verified: {0}")]
    FirmwareNotVerified(String),
    #[error("firmware signature not acceptable: {0}")]
    FirmwareNotSigned(String),
    #[error("consent required: {0}")]
    ConsentRequired(String),
    #[error("consent expired: {0}")]
    ConsentExpired(String),
    #[error("consent revoked: {0}")]
    ConsentRevoked(String),
    #[error("operation already in progress: {0}")]
    OperationInProgress(String),
    #[error("operation not allowed: {0}")]
    OperationNotAllowed(String),
    #[error("preflight check failed: {0}")]
    PreflightFailed(String),
    #[error("safety policy violation: {0}")]
    SafetyPolicyViolation(String),
    #[error("unknown error: {0}")]
    Unknown(String),
}
