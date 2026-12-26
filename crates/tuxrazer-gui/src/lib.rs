// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer native UI (Slint) over `tuxrazer-app`, with no IPC.

pub mod art;
pub mod bridge;
pub mod controller;
pub mod diagnostics;
pub mod editor_ctl;
pub mod editor_view;
pub mod evdev;
pub mod format;
pub mod forms;
pub mod image_prompt;
pub mod lifecycle;
pub mod lighting;
pub mod lighting_ctl;
pub mod lighting_view;
pub mod pages;
pub mod photo;
pub mod profiles;
pub mod remap;
pub mod remap_ctl;
pub mod remap_edit;
pub mod remap_state;
pub mod remap_view;
pub mod state;
pub mod view;

pub mod ui {
    slint::include_modules!();
}

pub use controller::{Controller, Renderer, attach, render_now};
