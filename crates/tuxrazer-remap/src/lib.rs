// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer button/key remapping through input-remapper 2.2.1.
//!
//! TuxRazer stays unprivileged: it stores its own [`RemapProfile`]s
//! (`store`), checks them against the inputs the device really reports
//! (`devices`, read from sysfs), compiles them into input-remapper presets
//! (`compile`) and asks input-remapper's root daemon over the system bus to
//! apply them (`client`). [`service::RemapService`] wires it together.
//!
//! [`RemapProfile`]: tuxrazer_core::remap::RemapProfile

pub mod client;
pub mod codes;
pub mod compile;
pub mod devices;
pub mod devmode;
pub mod files;
pub mod install;
pub mod layout;
pub mod service;
pub mod store;
pub mod sysfs;
pub mod validate;

pub use client::ControlClient;
pub use devmode::DeviceModeClient;
pub use service::{RemapConfig, RemapService};
pub use store::RemapStore;
