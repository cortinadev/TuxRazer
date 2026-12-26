// SPDX-License-Identifier: GPL-3.0-or-later
//! TuxRazer native UI (Slint) over `tuxrazer-app`, with no IPC.

pub mod controller;
pub mod diagnostics;
pub mod format;
pub mod forms;
pub mod image_prompt;
pub mod lifecycle;
pub mod pages;
pub mod photo;
pub mod profiles;
pub mod state;
pub mod view;

pub mod ui {
    slint::include_modules!();
}

pub use controller::{Controller, Renderer, attach, render_now};
