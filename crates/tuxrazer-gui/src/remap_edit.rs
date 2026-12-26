// SPDX-License-Identifier: GPL-3.0-or-later
//! The binding editor's draft (BindingEditor.tsx and its sub-editors).

use tuxrazer_core::remap::{RemapAction, RemapInput};

#[derive(Debug, Clone, PartialEq)]
pub struct EditorState {
    pub input: RemapInput,
    pub action: Option<RemapAction>,
}

impl EditorState {
    pub fn new(input: &RemapInput, action: Option<&RemapAction>) -> Self {
        Self {
            input: input.clone(),
            action: action.cloned(),
        }
    }
}
