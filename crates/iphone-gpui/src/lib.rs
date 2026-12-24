//! # iphone-gpui
//!
//! Presentation layer of `idvc-man`.
//!
//! Owns presentation, view state, user interaction, explicit confirmation UX,
//! and operation progress.
//!
//! Dependency rule: depends on `iphone-application` + `iphone-domain` only.
//! Never place authoritative safety logic exclusively in the UI.

#![allow(dead_code)]
#![allow(unused_imports)]

pub mod components;
pub mod views;

pub use components::*;
pub use views::*;
