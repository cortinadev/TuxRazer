// SPDX-License-Identifier: GPL-3.0-or-later
//! Pushes the Lighting and Buttons tabs into their Slint globals and wires
//! their callbacks. UI thread only.

use crate::art::tint_photo;
use crate::controller::{Controller, render_now, sync_rows};
use crate::lighting::SWATCHES;
use crate::lighting_view::{self, LightingViewData, PhotoTint, SWATCH_NAMES};
use crate::ui::*;
use slint::{ComponentHandle, Image, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

type PhotoKey = (
    String,
    usize,
    Vec<(tuxrazer_core::LightingZone, crate::art::ZonePaint)>,
);

pub struct Bridge {
    cards: Rc<VecModel<ZoneCard>>,
    overrides: Rc<VecModel<ZoneCard>>,
    options: RefCell<HashMap<Vec<SharedString>, ModelRc<SharedString>>>,
    last_lighting: RefCell<Option<LightingViewData>>,
    photo_key: RefCell<Option<PhotoKey>>,
    pub(crate) remap: crate::remap_ctl::RemapModels,
    editor: crate::editor_ctl::EditorModels,
}

impl Bridge {
    pub fn new(ui: &AppWindow) -> Self {
        let b = Self {
            cards: Rc::new(VecModel::default()),
            overrides: Rc::new(VecModel::default()),
            options: RefCell::default(),
            last_lighting: RefCell::default(),
            photo_key: RefCell::default(),
            remap: crate::remap_ctl::RemapModels::new(ui),
            editor: crate::editor_ctl::EditorModels::new(ui),
        };
        let g = ui.global::<LightingBridge>();
        g.set_cards(ModelRc::from(b.cards.clone()));
        g.set_overrides(ModelRc::from(b.overrides.clone()));
        g.set_overrides_note(lighting_view::overrides_note().into());
        g.set_keyboard_keys(crate::art::keyboard_keys_path().into());
        g.set_keypad_keys(crate::art::keypad_keys_path().into());
        g.set_swatches(ModelRc::new(VecModel::from(
            SWATCHES
                .iter()
                .map(|c| lighting_view::color(*c))
                .collect::<Vec<_>>(),
        )));
        g.set_swatch_names(ModelRc::new(VecModel::from(
            SWATCH_NAMES
                .iter()
                .map(|s| SharedString::from(*s))
                .collect::<Vec<_>>(),
        )));
        b
    }

    fn options(&self, labels: &[SharedString]) -> ModelRc<SharedString> {
        self.options
            .borrow_mut()
            .entry(labels.to_vec())
            .or_insert_with(|| ModelRc::new(VecModel::from(labels.to_vec())))
            .clone()
    }

    pub fn render(&self, ui: &AppWindow, ctrl: &Arc<Controller>) {
        let (v, photo) = {
            let s = ctrl.state();
            match s.selected() {
                Some(e) => {
                    let v = lighting_view::build(&s, e);
                    let photo = s.photos.get(&e.device.id).cloned().flatten();
                    (v, photo)
                }
                None => (LightingViewData::default(), None),
            }
        };
        let g = ui.global::<LightingBridge>();
        let mut last = self.last_lighting.borrow_mut();
        if last.as_ref() != Some(&v) {
            if last.as_ref().map(|l| &l.art) != Some(&v.art) {
                g.set_art(v.art.clone());
            }
            let rows = |cards: &[lighting_view::CardData]| -> Vec<ZoneCard> {
                cards
                    .iter()
                    .map(|c| ZoneCard {
                        effect_options: self.options(&c.options),
                        ..c.card.clone()
                    })
                    .collect()
            };
            sync_rows(&self.cards, &rows(&v.cards));
            sync_rows(&self.overrides, &rows(&v.overrides));
        }
        self.render_photo(&g, &v, photo);
        *last = Some(v);
        drop(last);
        self.remap.render(ui, ctrl);
        self.editor.render(ui, ctrl);
    }

    fn render_photo(
        &self,
        g: &LightingBridge<'_>,
        v: &LightingViewData,
        photo: Option<crate::state::Photo>,
    ) {
        let Some(p) = photo else {
            if self.photo_key.borrow_mut().take().is_some() {
                g.set_photo(Image::default());
            }
            return;
        };
        let tint = v.tint.clone().unwrap_or(PhotoTint {
            device_id: String::new(),
            calibration: None,
            zones: vec![],
        });
        let key = (
            tint.device_id.clone(),
            p.pixels.as_bytes().as_ptr() as usize,
            tint.zones.clone(),
        );
        if self.photo_key.borrow().as_ref() == Some(&key) {
            return;
        }
        let mut pixels = p.pixels.clone();
        if let Some(cal) = &tint.calibration
            && !tint.zones.is_empty()
        {
            let (w, h) = (pixels.width() as usize, pixels.height() as usize);
            // Copy on write: the cached photo stays untinted.
            let mut own = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                pixels.as_bytes(),
                pixels.width(),
                pixels.height(),
            );
            tint_photo(own.make_mut_bytes(), w, h, cal, &tint.zones);
            pixels = own;
        }
        g.set_photo(Image::from_rgba8(pixels));
        *self.photo_key.borrow_mut() = Some(key);
    }
}

/// Wires the Lighting and Buttons callbacks.
pub fn wire(ui: &AppWindow, ctrl: &Arc<Controller>) {
    let g = ui.global::<LightingBridge>();
    macro_rules! on {
        ($setter:ident, |$c:ident $(, $arg:ident : $t:ty)*| $body:expr) => {{
            let $c = ctrl.clone();
            g.$setter(move |$($arg: $t),*| {
                $body;
                render_now();
            });
        }};
    }
    on!(on_effect, |c, z: SharedString, i: i32| c
        .lighting_effect(&z, i));
    on!(on_effect_label, |c, z: SharedString, l: SharedString| c
        .lighting_effect_label(&z, &l));
    on!(on_color_hex, |c,
                       z: SharedString,
                       slot: i32,
                       t: SharedString| c
        .lighting_color_hex(&z, slot, &t));
    on!(on_color_hsv, |c,
                       z: SharedString,
                       slot: i32,
                       h: f32,
                       s: f32,
                       v: f32| c
        .lighting_color_hsv(&z, slot, h, s, v));
    on!(on_color_swatch, |c, z: SharedString, slot: i32, i: i32| c
        .lighting_color_swatch(&z, slot, i));
    on!(on_wave, |c, z: SharedString, left: bool| c
        .lighting_wave(&z, left));
    on!(on_speed, |c, z: SharedString, v: i32| c
        .lighting_speed(&z, v));
    on!(on_brightness, |c, z: SharedString, v: f32| c
        .lighting_brightness(&z, v));
    on!(on_follow, |c, z: SharedString, on: bool| c
        .lighting_follow(&z, on));
    on!(on_apply, |c, z: SharedString| c.lighting_apply(&z));
    on!(on_revert, |c, z: SharedString| c.lighting_revert(&z));
    crate::remap_ctl::wire(ui, ctrl);
    crate::editor_ctl::wire(ui, ctrl);
}
