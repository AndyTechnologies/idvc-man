//! # iphone-adapters
//!
//! Infrastructure adapters of `idvc-man`.
//!
//! Owns native process integration, HTTP clients, device discovery,
//! backup filesystem operations, IPSW validation, and host integration.
//!
//! Adapters implement the ports defined in `iphone-application` and depend
//! only on `iphone-domain` plus runtime crates — never the other way round.
//!
//! Many adapters are stubs pending the ODD-01 integration spikes; dead code,
//! unused imports, and `new_without_default` are allowed here until real
//! wiring lands.

#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(clippy::new_without_default)]

pub mod backup_adapter;
pub mod device_adapter;
pub mod firmware_downloader;
pub mod host_integration;
pub mod http_client;
pub mod ipsw_inspector;
pub mod packaging_metadata;
pub mod process_runner;
pub mod stub_adapters;

pub use backup_adapter::*;
pub use device_adapter::*;
pub use firmware_downloader::*;
pub use host_integration::*;
pub use http_client::*;
pub use ipsw_inspector::*;
pub use packaging_metadata::*;
pub use process_runner::*;
pub use stub_adapters::*;
