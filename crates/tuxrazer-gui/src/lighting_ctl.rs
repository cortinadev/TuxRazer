// SPDX-License-Identifier: GPL-3.0-or-later
//! Lighting actions (appStore.ts applyChanges, reapplyOverrides,
//! setFollowMain) and the Lighting card callbacks.

use crate::controller::Controller;
use crate::lighting::*;
use crate::state::AppState;
use std::sync::Arc;
use tuxrazer_core::validate::{effect_kind, validate_change};
use tuxrazer_core::{
    Capabilities, DeviceState, ErrorKind, LightingZone, Rgb, SettingChange, TuxError, WaveDirection,
};

// ------------------------------------------------------------- state side

impl AppState {
    /// Drops stale marks a fresh report contradicts.
    pub(crate) fn prune_stale(&mut self, id: &str, state: &DeviceState) {
        if let Some(dl) = self.lighting.get_mut(id) {
            dl.prune(state);
        }
    }

    /// One lighting-aware write succeeded (appStore.applySetting).
    pub fn lighting_applied(&mut self, id: &str, change: &SettingChange, state: DeviceState) {
        let Some(e) = self.entry(id).filter(|e| e.connected) else {
            return;
        };
        let caps = e.device.capabilities.clone();
        self.lighting
            .entry(id.to_owned())
            .or_default()
            .after_apply(&caps, change, &state);
        self.applied(id, state);
    }

    pub fn set_lighting_loaded(
        &mut self,
        id: &str,
        prefs: Option<tuxrazer_core::lighting::DeviceLightingPrefs>,
        image_url: Option<String>,
    ) {
        let dl = self.lighting.entry(id.to_owned()).or_default();
        if let Some(p) = prefs {
            dl.prefs = p;
        }
        dl.image_url = image_url;
    }

    /// Keeps the Lighting drafts with the device on screen.
    pub(crate) fn sync_lighting_forms(&mut self) {
        let id = self.selected_id.clone();
        self.lighting_forms.sync(id.as_deref());
    }

    /// Caps, effective zone state and draft of `zone` on the selected,
    /// connected device.
    fn zone_ctx(
        &mut self,
        zone: LightingZone,
    ) -> Option<(Capabilities, Option<tuxrazer_core::ZoneState>)> {
        self.sync_lighting_forms();
        let entry = self.selected().filter(|e| e.connected)?;
        let caps = entry.device.capabilities.clone();
        caps.lighting.iter().find(|z| z.zone == zone)?;
        let covered = zones_covered_by_main(&caps);
        let dl = self
            .lighting
            .get(&entry.device.id)
            .cloned()
            .unwrap_or_default();
        let shown = dl.effective_zone(entry.state.as_ref(), &covered, zone);
        Some((caps, shown))
    }

    /// Edits the zone's draft effect from the shown one.
    pub fn lighting_edit(
        &mut self,
        zone: LightingZone,
        f: impl FnOnce(
            Option<&tuxrazer_core::Effect>,
            &tuxrazer_core::LightingZoneCaps,
            &mut ZoneForm,
        ) -> Option<tuxrazer_core::Effect>,
    ) {
        let Some((caps, shown)) = self.zone_ctx(zone) else {
            return;
        };
        let Some(zc) = caps.lighting.iter().find(|z| z.zone == zone) else {
            return;
        };
        let form = self.lighting_forms.zone_mut(zone);
        let applied = shown.as_ref().and_then(|s| s.effect.clone());
        let current = form.effect(applied.as_ref()).cloned();
        let mut f2 = form.clone();
        if let Some(next) = f(current.as_ref(), zc, &mut f2) {
            *form = f2;
            form.edit_effect(next);
        }
    }

    pub fn lighting_set_brightness(&mut self, zone: LightingZone, v: f64) {
        if self.zone_ctx(zone).is_some() {
            self.lighting_forms.zone_mut(zone).set_brightness(v);
        }
    }

    pub fn lighting_revert(&mut self, zone: LightingZone) {
        self.sync_lighting_forms();
        self.lighting_forms.zone_mut(zone).revert();
    }

    /// Starts Apply on a card: the checked writes, or `None`.
    pub fn lighting_begin_apply(
        &mut self,
        zone: LightingZone,
    ) -> Option<(String, Vec<SettingChange>)> {
        let (caps, shown) = self.zone_ctx(zone)?;
        let id = self.selected_id.clone()?;
        let form = self.lighting_forms.zone_mut(zone);
        if form.card.applying() || form.switching {
            return None;
        }
        let changes = form.changes(zone, shown.as_ref());
        if changes.is_empty() {
            return None;
        }
        if let Err(e) = changes.iter().try_for_each(|c| validate_change(&caps, c)) {
            form.card.settle(Err(e));
            return None;
        }
        form.card.begin();
        Some((id, changes))
    }

    pub fn lighting_finish_apply(&mut self, id: &str, zone: LightingZone, r: Result<(), TuxError>) {
        if self.lighting_forms.device_id.as_deref() != Some(id) {
            return;
        }
        let form = self.lighting_forms.zone_mut(zone);
        form.card.settle(r);
        form.revert();
    }

    /// Flips "Same as All LEDs" and returns the writes that make the LEDs
    /// match (appStore.setFollowMain), or `None` if not possible now.
    pub fn lighting_begin_follow(
        &mut self,
        zone: LightingZone,
        follow: bool,
    ) -> Option<(String, Vec<SettingChange>)> {
        if zone == LightingZone::Main {
            return None;
        }
        let (caps, _) = self.zone_ctx(zone)?;
        if !zones_covered_by_main(&caps).contains(&zone) {
            return None;
        }
        let entry = self.selected()?;
        let id = entry.device.id.clone();
        let state = entry.state.clone().unwrap_or_default();
        {
            let form = self.lighting_forms.zone_mut(zone);
            if form.switching || form.card.applying() {
                return None;
            }
            form.revert();
            form.card.touch();
            form.switching = true;
        }
        let dl = self.lighting.entry(id.clone()).or_default();
        let reported = state.lighting.iter().find(|z| z.zone == zone);
        let own = own_zone_config(&dl.prefs, zone, reported);
        dl.prefs = with_zone_override(
            &dl.prefs,
            tuxrazer_core::lighting::ZoneOverride {
                zone,
                follow_main: follow,
                effect: own.effect.clone(),
                brightness: own.brightness,
            },
        );
        dl.set_zone_error(zone, None);
        let main = state.lighting.iter().find(|z| z.zone == LightingZone::Main);
        let target = if follow {
            ZoneConfig {
                effect: main.and_then(|m| m.effect.clone()),
                brightness: main.and_then(|m| m.brightness),
            }
        } else {
            own
        };
        Some((id, zone_config_changes(&caps, zone, &target)))
    }

    pub fn lighting_finish_follow(&mut self, id: &str, zone: LightingZone) {
        if self.lighting_forms.device_id.as_deref() == Some(id) {
            self.lighting_forms.zone_mut(zone).switching = false;
        }
    }
}

fn stops_writes(e: &TuxError) -> bool {
    matches!(
        e.kind,
        ErrorKind::Disconnected | ErrorKind::BackendUnavailable
    )
}

// -------------------------------------------------------------- I/O side

impl Controller {
    /// Stored overrides and the image URL; neither writes anything.
    pub async fn load_lighting(&self, id: &str) {
        let prefs = match self.core.lighting_prefs(id) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::warn!("Cannot read lighting preferences: {}", e.message);
                None
            }
        };
        let url = self
            .images
            .device_image_url(self.core.provider.as_ref(), id)
            .await
            .ok()
            .flatten();
        self.state().set_lighting_loaded(id, prefs, url);
        self.request_render();
    }

    /// Writes one change like appStore.applySetting.
    async fn apply_lighting_setting(
        &self,
        id: &str,
        change: &SettingChange,
    ) -> Result<(), TuxError> {
        match self.core.apply_setting(id, change).await {
            Ok(st) => {
                self.state().lighting_applied(id, change, st);
                self.request_render();
                Ok(())
            }
            Err(e) => {
                let reread = self.state().apply_failed(id, &e);
                if reread {
                    self.refresh(id).await;
                }
                Err(e)
            }
        }
    }

    /// Writes in order and re-applies the overrides after a write to All
    /// LEDs (appStore.applyChanges).
    pub async fn apply_lighting_changes(
        &self,
        id: &str,
        changes: &[SettingChange],
    ) -> Result<(), TuxError> {
        let mut main_written = false;
        let mut failure = None;
        for change in changes {
            if let Err(e) = self.apply_lighting_setting(id, change).await {
                failure = Some(e);
                break;
            }
            match lighting_zone_of(change) {
                Some(LightingZone::Main) => main_written = true,
                Some(zone) => {
                    let mut s = self.state();
                    if let Some(caps) = s.entry(id).map(|e| e.device.capabilities.clone()) {
                        s.lighting
                            .entry(id.to_owned())
                            .or_default()
                            .remember_own_config(&caps, zone, change);
                    }
                }
                None => {}
            }
        }
        if main_written {
            self.reapply_overrides(id).await;
        } else {
            self.save_lighting_prefs(id, false);
        }
        self.request_render();
        failure.map_or(Ok(()), Err)
    }

    /// Persists the overrides if a direct write changed them (or `force`).
    fn save_lighting_prefs(&self, id: &str, force: bool) -> Option<TuxError> {
        let prefs = {
            let mut s = self.state();
            let dl = s.lighting.entry(id.to_owned()).or_default();
            if !force && !dl.prefs_dirty {
                return None;
            }
            dl.prefs_dirty = false;
            dl.prefs.clone()
        };
        self.core.save_lighting_prefs(id, &prefs).err()
    }

    async fn write_all(&self, id: &str, writes: &[SettingChange]) -> Option<TuxError> {
        for w in writes {
            if let Err(e) = self.apply_lighting_setting(id, w).await {
                return Some(e);
            }
        }
        None
    }

    async fn reapply_overrides(&self, id: &str) {
        let save_error = self.save_lighting_prefs(id, false);
        let (caps, prefs, state) = {
            let s = self.state();
            let Some(e) = s.entry(id).filter(|e| e.connected) else {
                return;
            };
            (
                e.device.capabilities.clone(),
                s.lighting
                    .get(id)
                    .map(|d| d.prefs.clone())
                    .unwrap_or_default(),
                e.state.clone().unwrap_or_default(),
            )
        };
        for zone in zones_covered_by_main(&caps) {
            if prefs.follows_main(zone) {
                continue;
            }
            // The daemon still reports the zone as before the main write.
            let reported = state.lighting.iter().find(|z| z.zone == zone);
            let writes = zone_config_changes(&caps, zone, &own_zone_config(&prefs, zone, reported));
            let error = self.write_all(id, &writes).await;
            let stop = error.as_ref().is_some_and(stops_writes);
            self.state()
                .lighting
                .entry(id.to_owned())
                .or_default()
                .set_zone_error(zone, error.or_else(|| save_error.clone()));
            if stop {
                return;
            }
        }
    }

    // ------------------------------------------------ UI-thread entry points

    pub fn lighting_effect(&self, zone: &str, index: i32) {
        let Some(zone) = zone_from_id(zone) else {
            return;
        };
        self.state().lighting_edit(zone, |cur, zc, _| {
            let kind = *zc.effects.get(usize::try_from(index).ok()?)?;
            if cur.is_some_and(|c| effect_kind(c) == kind) {
                return None;
            }
            Some(make_effect(kind, cur))
        });
    }

    pub fn lighting_effect_label(&self, zone: &str, label: &str) {
        let Some(z) = zone_from_id(zone) else { return };
        let index = {
            let s = self.state();
            s.selected()
                .and_then(|e| {
                    e.device
                        .capabilities
                        .lighting
                        .iter()
                        .find(|c| c.zone == z)
                        .cloned()
                })
                .and_then(|zc| {
                    zc.effects
                        .iter()
                        .position(|k| effect_label(*k).eq_ignore_ascii_case(label))
                })
        };
        if let Some(i) = index {
            self.lighting_effect(zone, i as i32);
        }
    }

    fn lighting_color(&self, zone: &str, slot: i32, rgb: Rgb, hsv: Option<(f32, f32, f32)>) {
        let Some(zone) = zone_from_id(zone) else {
            return;
        };
        let Ok(slot) = usize::try_from(slot) else {
            return;
        };
        self.state().lighting_edit(zone, |cur, _, form| {
            let cur = cur?;
            if effect_colors(Some(cur)).len() <= slot {
                return None;
            }
            match hsv {
                Some(h) => form.remember_hsv(slot, h, rgb),
                None => form.hsv.retain(|h| h.slot != slot),
            }
            Some(with_color(cur, slot, rgb))
        });
    }

    pub fn lighting_color_hex(&self, zone: &str, slot: i32, text: &str) {
        if let Some(rgb) = hex_to_rgb(text) {
            self.lighting_color(zone, slot, rgb, None);
        }
    }

    pub fn lighting_color_hsv(&self, zone: &str, slot: i32, h: f32, s: f32, v: f32) {
        let hsv = (h.clamp(0.0, 360.0), s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
        self.lighting_color(zone, slot, hsv_to_rgb(hsv.0, hsv.1, hsv.2), Some(hsv));
    }

    pub fn lighting_color_swatch(&self, zone: &str, slot: i32, index: i32) {
        if let Some(c) = usize::try_from(index).ok().and_then(|i| SWATCHES.get(i)) {
            self.lighting_color(zone, slot, *c, None);
        }
    }

    pub fn lighting_wave(&self, zone: &str, left: bool) {
        let Some(zone) = zone_from_id(zone) else {
            return;
        };
        let d = if left {
            WaveDirection::Left
        } else {
            WaveDirection::Right
        };
        self.state()
            .lighting_edit(zone, |cur, _, _| Some(with_direction(cur?, d)));
    }

    pub fn lighting_speed(&self, zone: &str, speed: i32) {
        let Some(zone) = zone_from_id(zone) else {
            return;
        };
        let Ok(speed) = u8::try_from(speed) else {
            return;
        };
        self.state().lighting_edit(zone, |cur, _, _| {
            let cur = cur?;
            let (lo, hi) = speed_range(effect_kind(cur))?;
            (lo..=hi).contains(&speed).then(|| with_speed(cur, speed))
        });
    }

    pub fn lighting_brightness(&self, zone: &str, v: f32) {
        if let Some(zone) = zone_from_id(zone) {
            self.state().lighting_set_brightness(zone, f64::from(v));
        }
    }

    pub fn lighting_revert(&self, zone: &str) {
        if let Some(zone) = zone_from_id(zone) {
            self.state().lighting_revert(zone);
        }
    }

    pub fn lighting_apply(self: &Arc<Self>, zone: &str) {
        let Some(zone) = zone_from_id(zone) else {
            return;
        };
        let Some((id, changes)) = self.state().lighting_begin_apply(zone) else {
            return;
        };
        let me = self.clone();
        self.rt.spawn(async move {
            let r = me.apply_lighting_changes(&id, &changes).await;
            me.state().lighting_finish_apply(&id, zone, r);
            me.request_render();
        });
    }

    pub fn lighting_follow(self: &Arc<Self>, zone: &str, follow: bool) {
        let Some(zone) = zone_from_id(zone) else {
            return;
        };
        let Some((id, writes)) = self.state().lighting_begin_follow(zone, follow) else {
            return;
        };
        let me = self.clone();
        self.rt.spawn(async move {
            let save_error = me.save_lighting_prefs(&id, true);
            let error = me.write_all(&id, &writes).await;
            let mut s = me.state();
            s.lighting
                .entry(id.clone())
                .or_default()
                .set_zone_error(zone, error.or(save_error));
            s.lighting_finish_follow(&id, zone);
            drop(s);
            me.request_render();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LoadOutcome;
    use tuxrazer_core::{BackendStatus, Effect};
    use tuxrazer_mock::fixtures;

    fn loaded() -> AppState {
        let mut s = AppState::new(true);
        let g = s.begin_load();
        let devices = fixtures::all().into_iter().map(|d| d.device).collect();
        s.finish_load(
            g,
            LoadOutcome::Listed(
                BackendStatus {
                    backend: "mock".into(),
                    available: true,
                    version: None,
                    detail: None,
                },
                devices,
            ),
        );
        for m in fixtures::all() {
            s.finish_refresh(&m.device.id, Ok(m.state));
        }
        s.select(fixtures::COBRA_ID);
        s
    }

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    #[test]
    fn apply_sends_effect_then_brightness_and_settles() {
        let mut s = loaded();
        s.lighting_edit(LightingZone::Main, |_, _, _| {
            Some(Effect::Static { color: RED })
        });
        s.lighting_set_brightness(LightingZone::Main, 42.4);
        let (id, changes) = s.lighting_begin_apply(LightingZone::Main).unwrap();
        assert_eq!(id, fixtures::COBRA_ID);
        assert_eq!(
            changes,
            vec![
                SettingChange::Effect {
                    zone: LightingZone::Main,
                    effect: Effect::Static { color: RED }
                },
                SettingChange::Brightness {
                    zone: LightingZone::Main,
                    value: 42.0
                },
            ]
        );
        // A second Apply while applying is ignored.
        assert!(s.lighting_begin_apply(LightingZone::Main).is_none());
        s.lighting_finish_apply(&id, LightingZone::Main, Ok(()));
        let f = s.lighting_forms.zone(LightingZone::Main).unwrap();
        assert_eq!(f.card.badge(false), "applied");
        assert!(f.draft_effect.is_none());
    }

    #[test]
    fn invalid_drafts_do_not_apply() {
        let mut s = loaded();
        // Breathing is not offered on the Cobra's logo.
        s.lighting_forms.sync(Some(fixtures::COBRA_ID));
        s.lighting_forms
            .zone_mut(LightingZone::Logo)
            .edit_effect(Effect::BreathSingle { color: RED });
        assert!(s.lighting_begin_apply(LightingZone::Logo).is_none());
        let f = s.lighting_forms.zone(LightingZone::Logo).unwrap();
        assert_eq!(f.card.badge(false), "error");
    }

    #[test]
    fn follow_off_restores_own_config_and_on_copies_main() {
        let mut s = loaded();
        let (id, writes) = s.lighting_begin_follow(LightingZone::Logo, false).unwrap();
        let dl = &s.lighting[&id];
        assert!(!dl.prefs.follows_main(LightingZone::Logo));
        assert!(
            writes
                .iter()
                .all(|w| lighting_zone_of(w) == Some(LightingZone::Logo))
        );
        assert!(s.lighting_forms.zone(LightingZone::Logo).unwrap().switching);
        // Busy until finished.
        assert!(s.lighting_begin_follow(LightingZone::Logo, true).is_none());
        s.lighting_finish_follow(&id, LightingZone::Logo);
        let (_, writes) = s.lighting_begin_follow(LightingZone::Logo, true).unwrap();
        assert!(s.lighting[&id].prefs.follows_main(LightingZone::Logo));
        let main = s
            .entry(&id)
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .lighting
            .iter()
            .find(|z| z.zone == LightingZone::Main)
            .and_then(|z| z.effect.clone());
        if let Some(e) = main {
            assert!(writes.contains(&SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: e
            }));
        }
        // Never for All LEDs itself.
        assert!(s.lighting_begin_follow(LightingZone::Main, false).is_none());
    }

    #[test]
    fn a_main_write_marks_covered_zones_stale_until_reported() {
        let mut s = loaded();
        let id = fixtures::COBRA_ID;
        let mut st = s.entry(id).unwrap().state.clone().unwrap();
        let change = SettingChange::Effect {
            zone: LightingZone::Main,
            effect: Effect::Static { color: RED },
        };
        s.lighting_applied(id, &change, st.clone());
        assert_eq!(s.lighting[id].stale_zones.len(), 1);
        // A new report for the logo prunes the mark.
        for z in &mut st.lighting {
            if z.zone == LightingZone::Logo {
                z.effect = Some(Effect::Static { color: RED });
            }
        }
        s.finish_refresh(id, Ok(st));
        assert!(s.lighting[id].stale_zones.is_empty());
    }
}
