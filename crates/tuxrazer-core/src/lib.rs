// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer core: data contract and provider trait shared by all backends
//! and exported to the TypeScript UI.

pub mod images;
pub mod ipc;
pub mod lighting;
pub mod profiles;
pub mod provider;
pub mod remap;
pub mod types;
pub mod validate;

pub use provider::{DeviceProvider, DpiReading};
pub use types::*;
