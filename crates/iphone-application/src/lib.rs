//! # iphone-application
//!
//! Application layer of `idvc-man`.
//!
//! Owns use cases, operation orchestration, consent coordination, safety
//! preconditions, port definitions, and progress/cancellation contracts.
//!
//! Dependencies: only `iphone-domain` plus standard-library-friendly crates.
//! Never GPUI or native iOS tooling.

pub mod coordinator;
pub mod policy;
pub mod ports;
pub mod use_cases;

pub use coordinator::*;
pub use policy::*;
pub use ports::*;
pub use use_cases::*;
