//! # iphone-domain
//!
//! Core domain layer of `idvc-man`.
//!
//! This crate owns the core entities, value objects, domain invariants,
//! operation states, typed errors, and safety policies.
//!
//! ## Dependency rule
//!
//! This crate MUST NOT depend on:
//!   - GPUI / presentation code
//!   - libimobiledevice / usbmuxd / idevicerestore
//!   - HTTP implementations
//!   - Linux-specific APIs
//!   - Concrete filesystem implementations
//!
//! All external concerns are expressed through ports (traits) defined here
//! and implemented in `iphone-adapters`.

pub mod backup;
pub mod consent;
pub mod device;
pub mod error;
pub mod firmware;
pub mod operation;

pub use backup::{
    Backup, BackupId, BackupKind, BackupState, FileEntry, IntegrityManifest,
    VerifiedIntegrityManifest,
};
pub use consent::{ApprovalToken, ConsentGrant, ConsentScope};
pub use device::{Device, DeviceId, DeviceState, PairingStatus, ProductType};
pub use error::DomainError;
pub use firmware::{Firmware, FirmwareBuild, FirmwareId, SignedState};
pub use operation::{
    NativeTool, Operation, OperationId, OperationKind, OperationPhase, OperationRisk,
    OperationState,
};
