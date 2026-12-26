// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer native UI (Slint) over `tuxrazer-app`, with no IPC.

pub mod controller;
pub mod format;
pub mod forms;
pub mod photo;
pub mod state;
pub mod view;

pub mod ui {
    slint::include_modules!();
}

pub use controller::{Controller, Renderer, attach, render_now};
