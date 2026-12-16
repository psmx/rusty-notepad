#![forbid(unsafe_code)]
//! Authoritative cross-module contracts (`N-01`, v1.0.0) for Rusty Notepad.
//!
//! Zero internal workspace dependencies and zero Win32 UI dependencies.
//! All modules (`notepad-core`, `notepad-features`, `notepad-ui`, `notepad-app`)
//! communicate strictly through the strongly typed units and traits defined here.

pub mod async_diag;
pub mod commands;
pub mod document;
pub mod features;
pub mod localization;
pub mod settings;
pub mod text;

pub use async_diag::*;
pub use commands::*;
pub use document::*;
pub use features::*;
pub use localization::*;
pub use settings::*;
pub use text::*;
