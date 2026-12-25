// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer core: data contract and provider trait shared by all backends
//! and exported to the TypeScript UI.

pub mod ipc;
pub mod provider;
pub mod types;

pub use provider::DeviceProvider;
pub use types::*;
