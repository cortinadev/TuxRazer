// SPDX-License-Identifier: GPL-3.0-or-later
//! The Buttons tab's state (ButtonsSection.tsx).

use crate::state::{AppState, Effect};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ButtonsState {
    pub device_id: Option<String>,
}

impl AppState {
    pub(crate) fn remap_effect(&mut self) -> Vec<Effect> {
        vec![]
    }

    pub(crate) fn remap_replugged(&mut self, _id: &str) -> Vec<Effect> {
        vec![]
    }
}
