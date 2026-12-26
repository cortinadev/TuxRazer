// SPDX-License-Identifier: GPL-3.0-or-later
//! Remap actions for the Buttons tab.

use crate::controller::Controller;

impl Controller {
    pub async fn load_remap(&self, _id: &str) {}
}

use crate::ui::AppWindow;
use std::sync::Arc;

pub struct RemapModels {}

impl RemapModels {
    pub fn new(_ui: &AppWindow) -> Self {
        Self {}
    }

    pub fn render(&self, _ui: &AppWindow, _ctrl: &Arc<Controller>) {}
}

pub fn wire(_ui: &AppWindow, _ctrl: &Arc<Controller>) {}
