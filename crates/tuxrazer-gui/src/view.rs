// SPDX-License-Identifier: GPL-3.0-or-later
//! Maps `AppState` to the structs the Slint UI shows. Pure; the controller
//! pushes the result into the window.

use crate::format::*;
use crate::forms::{Axis, DpiForm, idle_step};
use crate::state::{AppState, DeviceEntry, Phase, Tab, View};
use crate::ui::*;
use std::collections::{HashMap, HashSet};
use tuxrazer_core::{Capabilities, ConnectionKind, ErrorKind, TuxError};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewData {
    pub view: i32,
    pub simulated: bool,
    pub daemon: DaemonView,
    pub banner: BannerView,
    pub devices: Vec<DeviceRow>,
    pub devices_loading: bool,
    pub backend_down: bool,
    pub device_count: i32,
    pub page: PageView,
    pub header: HeaderView,
    pub children: Vec<ChildLink>,
    pub body: BodyView,
    pub tabs: Vec<TabItem>,
    pub dpi: DpiView,
    pub dpi_stages: Vec<StageChip>,
    pub poll: PollView,
    pub poll_options: Vec<PollOption>,
    pub battery: BatteryView,
    pub power: PowerView,
    /// Device whose photo the header shows, if any.
    pub photo_id: Option<String>,
}

/// DPI, polling rate, battery or power settings (deviceTabs.ts).
pub fn has_performance(caps: &Capabilities) -> bool {
    caps.dpi.is_some()
        || !caps.poll_rates.is_empty()
        || caps.battery
        || caps.idle_time.is_some()
        || caps.low_battery_threshold.is_some()
}

fn has_lighting(caps: &Capabilities) -> bool {
    caps.lighting
        .iter()
        .any(|z| z.brightness || !z.effects.is_empty())
}

pub fn has_any_feature(caps: &Capabilities) -> bool {
    has_performance(caps) || has_lighting(caps)
}

/// Device tabs in order. Buttons is listed for a dock with a docked mouse,
/// or once the remap state has loaded with inputs (or a load error).
/// The preferred tab if the device has it, else its first.
fn current_tab(tabs: &[Tab], preferred: Tab) -> Tab {
    if tabs.contains(&preferred) {
        preferred
    } else {
        tabs.first().copied().unwrap_or_default()
    }
}

/// The device whose DPI is on screen (Performance tab), for the fast DPI
/// poll; `None` when no DPI is shown.
pub fn dpi_poll_target(state: &AppState) -> Option<String> {
    let e = state.selected().filter(|e| e.connected)?;
    let caps = &e.device.capabilities;
    let shown = state.view == View::Devices
        && caps.dpi.is_some()
        && e.state.is_some()
        && current_tab(&device_tabs(caps, state.buttons_tab()), state.tab) == Tab::Performance;
    shown.then(|| e.device.id.clone())
}

pub fn device_tabs(caps: &Capabilities, buttons: bool) -> Vec<Tab> {
    let mut tabs = Vec::new();
    if has_performance(caps) {
        tabs.push(Tab::Performance);
    }
    if has_lighting(caps) {
        tabs.push(Tab::Lighting);
    }
    if buttons {
        tabs.push(Tab::Buttons);
    }
    tabs
}

/// Orders devices with each child right after its parent (groupByParent in
/// connection.ts), returning (entry, depth). Self-references and cycles
/// are tolerated: every entry appears once.
pub fn grouped(devices: &[DeviceEntry]) -> Vec<(&DeviceEntry, i32)> {
    let ids: HashSet<&str> = devices.iter().map(|e| e.device.id.as_str()).collect();
    let is_root = |e: &DeviceEntry| match e.device.parent_id.as_deref() {
        None => true,
        Some(p) => p == e.device.id || !ids.contains(p),
    };
    let mut children: HashMap<&str, Vec<&DeviceEntry>> = HashMap::new();
    for e in devices.iter().filter(|e| !is_root(e)) {
        if let Some(p) = e.device.parent_id.as_deref() {
            children.entry(p).or_default().push(e);
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    fn walk<'a>(
        e: &'a DeviceEntry,
        depth: i32,
        children: &HashMap<&str, Vec<&'a DeviceEntry>>,
        seen: &mut HashSet<&'a str>,
        out: &mut Vec<(&'a DeviceEntry, i32)>,
    ) {
        if !seen.insert(e.device.id.as_str()) {
            return;
        }
        out.push((e, depth.min(1)));
        for c in children.get(e.device.id.as_str()).into_iter().flatten() {
            walk(c, depth + 1, children, seen, out);
        }
    }
    for e in devices.iter().filter(|e| is_root(e)) {
        walk(e, 0, &children, &mut seen, &mut out);
    }
    for e in devices {
        walk(e, 0, &children, &mut seen, &mut out);
    }
    out
}

fn name_of(state: &AppState, id: Option<&str>) -> Option<String> {
    id.and_then(|id| state.entry(id))
        .map(|e| display_name(&e.device.name))
}

fn device_row(state: &AppState, e: &DeviceEntry, depth: i32) -> DeviceRow {
    let d = &e.device;
    let name = display_name(&d.name);
    let battery = d
        .capabilities
        .battery
        .then(|| e.state.as_ref().and_then(|s| s.battery))
        .flatten();
    let pct = battery.map(|b| b.percent.round() as i32).unwrap_or(0);
    let charging = battery.and_then(|b| b.charging) == Some(true);
    let parent = name_of(state, d.parent_id.as_deref());
    let conn = connection_description(d, parent.as_deref()).unwrap_or_default();
    let sub = if e.connected {
        kind_label(d.kind)
    } else {
        "Disconnected"
    };
    let mut a11y = format!("{name}, {sub}");
    if e.connected && !conn.is_empty() {
        a11y.push_str(&format!(", {conn}"));
    }
    if battery.is_some() {
        a11y.push_str(&format!(
            ", battery {pct}%{}",
            if charging { ", charging" } else { "" }
        ));
    }
    DeviceRow {
        id: d.id.as_str().into(),
        name: name.into(),
        kind: kind_icon(d.kind).into(),
        sub: sub.into(),
        connected: e.connected,
        selected: state.view == View::Devices && state.selected_id.as_deref() == Some(&d.id),
        depth,
        connection_icon: connection_icon(d.connection).into(),
        connection_label: conn.into(),
        has_battery: battery.is_some(),
        battery_text: format!("{pct}%").into(),
        battery_low: battery.is_some() && pct <= 15,
        charging,
        accessible_text: a11y.into(),
    }
}

fn daemon(state: &AppState) -> DaemonView {
    let simulated = state.simulated || state.backend.as_ref().is_some_and(|b| b.backend == "mock");
    let name = if simulated {
        "Simulated backend"
    } else {
        "OpenRazer daemon"
    };
    let (tone, text) = if state.backend_down || state.backend.as_ref().is_some_and(|b| !b.available)
    {
        ("off", format!("{name} unavailable"))
    } else if state.backend.is_some() {
        ("on", format!("{name} active"))
    } else {
        let what = if simulated {
            "the simulated backend"
        } else {
            "the OpenRazer daemon"
        };
        ("pending", format!("Connecting to {what}…"))
    };
    DaemonView {
        tone: tone.into(),
        text: text.into(),
    }
}

fn error_page(kind: &str, e: &TuxError) -> PageView {
    PageView {
        kind: kind.into(),
        title: error_title(e.kind).into(),
        message: error_message(e).into(),
        detail: error_detail(e).into(),
    }
}

fn page_kind(kind: &str) -> PageView {
    PageView {
        kind: kind.into(),
        ..Default::default()
    }
}

fn card_error(e: &Option<TuxError>) -> (slint::SharedString, slint::SharedString) {
    match e {
        Some(e) => (error_title(e.kind).into(), error_message(e).into()),
        None => Default::default(),
    }
}

pub fn build(state: &AppState) -> ViewData {
    let mut v = ViewData {
        view: state.view.index(),
        simulated: state.simulated,
        daemon: daemon(state),
        devices_loading: state.phase == Phase::Loading && state.devices.is_empty(),
        backend_down: state.backend_down,
        device_count: if state.backend_down {
            0
        } else {
            state.devices.len() as i32
        },
        ..Default::default()
    };
    v.banner = BannerView {
        shown: state.backend_down,
        detail: state
            .backend
            .as_ref()
            .and_then(|b| b.detail.clone())
            .unwrap_or_else(|| "The daemon is not running or not reachable on D-Bus.".into())
            .into(),
    };
    v.devices = grouped(&state.devices)
        .into_iter()
        .map(|(e, depth)| device_row(state, e, depth))
        .collect();

    v.page = match state.view {
        View::Profiles => page_kind("profiles"),
        View::Diagnostics => page_kind("diagnostics"),
        View::Devices => {
            if state.phase == Phase::Loading && state.devices.is_empty() {
                page_kind("loading")
            } else if state.backend_down {
                page_kind("backend-down")
            } else if let Some(e) = &state.list_error {
                if e.kind == ErrorKind::PermissionDenied {
                    error_page("permission", e)
                } else {
                    error_page("error", e)
                }
            } else if state.devices.is_empty() {
                page_kind("empty")
            } else if state.selected().is_none() {
                page_kind("select")
            } else {
                page_kind("device")
            }
        }
    };
    if &*v.page.kind == "device"
        && let Some(entry) = state.selected()
    {
        device_page(state, entry, &mut v);
    }
    v
}

fn device_page(state: &AppState, entry: &DeviceEntry, v: &mut ViewData) {
    let d = &entry.device;
    let caps = &d.capabilities;
    let name = display_name(&d.name);
    let parent = d
        .parent_id
        .as_deref()
        .filter(|p| *p != d.id)
        .and_then(|p| state.entry(p));
    let children: Vec<&DeviceEntry> = state
        .devices
        .iter()
        .filter(|e| e.device.parent_id.as_deref() == Some(&d.id) && e.device.id != d.id)
        .filter(|e| e.connected)
        .collect();

    let (connection, parent_id, parent_name) = match (d.connection, parent) {
        (ConnectionKind::Docked, Some(p)) => (
            "Docked on".to_owned(),
            p.device.id.clone(),
            display_name(&p.device.name),
        ),
        (kind, _) => (
            connection_label(kind).unwrap_or_default().to_owned(),
            String::new(),
            String::new(),
        ),
    };
    let mut meta = String::new();
    if let Some(vp) = format_vid_pid(d.vid_pid) {
        meta.push_str(&format!("{vp} · "));
    }
    if let Some(fw) = &d.firmware {
        meta.push_str(&format!("Firmware {fw} · "));
    }
    meta.push_str(&format!("via {}", d.backend));

    let photo = state.photos.get(&d.id).and_then(Option::as_ref);
    v.photo_id = photo.map(|_| d.id.clone());
    v.header = HeaderView {
        name: name.into(),
        full_name: d.name.as_str().into(),
        kind: kind_icon(d.kind).into(),
        kind_label: kind_label(d.kind).into(),
        connected: entry.connected,
        connection: connection.into(),
        parent_id: parent_id.into(),
        parent_name: parent_name.into(),
        meta: meta.into(),
        has_photo: photo.is_some(),
    };
    v.children = children
        .iter()
        .enumerate()
        .map(|(i, c)| ChildLink {
            id: c.device.id.as_str().into(),
            name: display_name(&c.device.name).into(),
            separator: list_separator(i, children.len()).into(),
        })
        .collect();

    let err = entry.state_error.as_ref();
    let unsupported = !has_any_feature(caps)
        || (err.is_some_and(|e| e.kind == ErrorKind::Unsupported) && entry.state.is_none());
    v.body = if unsupported {
        BodyView {
            kind: "unsupported".into(),
            ..Default::default()
        }
    } else if let Some(e) = err.filter(|e| e.kind == ErrorKind::PermissionDenied) {
        BodyView {
            kind: "permission".into(),
            message: error_message(e).into(),
            ..Default::default()
        }
    } else if entry.state.is_none() && entry.loading_state {
        BodyView {
            kind: "loading".into(),
            ..Default::default()
        }
    } else if let Some(e) =
        err.filter(|e| entry.state.is_none() && e.kind != ErrorKind::Disconnected)
    {
        BodyView {
            kind: "error".into(),
            title: error_title(e.kind).into(),
            message: error_message(e).into(),
            detail: error_detail(e).into(),
            ..Default::default()
        }
    } else {
        let tabs = device_tabs(caps, state.buttons_tab());
        let current = current_tab(&tabs, state.tab);
        v.tabs = tabs
            .iter()
            .map(|t| TabItem {
                id: t.id().into(),
                label: match t {
                    Tab::Performance => "Performance",
                    Tab::Lighting => "Lighting",
                    Tab::Buttons => "Buttons",
                }
                .into(),
                icon: match t {
                    Tab::Performance => "gauge",
                    Tab::Lighting => "sun",
                    Tab::Buttons => "pointer",
                }
                .into(),
            })
            .collect();
        performance(state, entry, v);
        BodyView {
            kind: "tabs".into(),
            current_tab: current.id().into(),
            ..Default::default()
        }
    };
}

fn performance(state: &AppState, entry: &DeviceEntry, v: &mut ViewData) {
    let caps = &entry.device.capabilities;
    let st = entry.state.clone().unwrap_or_default();
    let forms = &state.forms;
    // Edits are blocked while the device is gone (the overlay explains why).
    let live = entry.connected;

    if let Some(dc) = &caps.dpi {
        let f = &forms.dpi;
        let stages = st.dpi_stages.as_ref();
        let shown = f.shown(dc, st.dpi);
        let active = f.active_shown(stages);
        let (et, em) = card_error(&f.card.error);
        let dirty = live && f.dirty(dc, st.dpi, stages);
        let text = |axis: Axis, value: u32| {
            match axis {
                Axis::X => f.text_x.clone(),
                Axis::Y => f.text_y.clone(),
            }
            .unwrap_or_else(|| value.to_string())
        };
        v.dpi = DpiView {
            visible: true,
            unreadable: st.dpi.is_none(),
            stages_supported: DpiForm::stages_supported(dc, stages),
            separate_xy: dc.separate_xy,
            locked: f.locked(st.dpi),
            xy_independent: f.xy_independent(dc, st.dpi),
            min: dc.min as f32,
            max: dc.max as f32,
            step: dc.step.max(1) as f32,
            x: shown.x as f32,
            y: shown.y as f32,
            x_text: text(Axis::X, shown.x).into(),
            y_text: text(Axis::Y, shown.y).into(),
            x_message: f.text_message(Axis::X, dc).unwrap_or_default().into(),
            y_message: f.text_message(Axis::Y, dc).unwrap_or_default().into(),
            dirty,
            status: f.card.badge(dirty).into(),
            error_title: et,
            error_message: em,
        };
        if v.dpi.stages_supported {
            v.dpi_stages = stages
                .into_iter()
                .flat_map(|s| s.stages.iter())
                .enumerate()
                .map(|(i, s)| StageChip {
                    index: i as i32 + 1,
                    label: if s.x == s.y {
                        s.x.to_string()
                    } else {
                        format!("{}×{}", s.x, s.y)
                    }
                    .into(),
                    selected: active == Some(i as u8 + 1),
                })
                .collect();
        }
    }

    if !caps.poll_rates.is_empty() {
        let f = &forms.poll;
        let shown = f.shown(st.poll_rate);
        let dirty = live && f.dirty(st.poll_rate);
        let (et, em) = card_error(&f.card.error);
        v.poll = PollView {
            visible: true,
            unreadable: st.poll_rate.is_none(),
            dirty,
            status: f.card.badge(dirty).into(),
            error_title: et,
            error_message: em,
        };
        v.poll_options = caps
            .poll_rates
            .iter()
            .map(|&hz| PollOption {
                hz: hz as i32,
                label: format_hz(hz).into(),
                selected: shown == Some(hz),
            })
            .collect();
    }

    if caps.battery {
        v.battery = match st.battery {
            None => BatteryView {
                visible: true,
                ..Default::default()
            },
            Some(b) => {
                let pct = b.percent.round() as i32;
                BatteryView {
                    visible: true,
                    readable: true,
                    percent: pct,
                    level: if pct <= 15 {
                        "low"
                    } else if pct <= 35 {
                        "mid"
                    } else {
                        "ok"
                    }
                    .into(),
                    charging_supported: caps.charging_status,
                    charging: match b.charging {
                        Some(true) => "charging",
                        Some(false) => "battery",
                        None => "unknown",
                    }
                    .into(),
                }
            }
        };
    }

    if caps.idle_time.is_some() || caps.low_battery_threshold.is_some() {
        let f = &forms.power;
        let dirty = live && f.dirty(st.idle_time, st.low_battery_threshold);
        let (et, em) = card_error(&f.card.error);
        let mut p = PowerView {
            visible: true,
            dirty,
            status: f.card.badge(dirty).into(),
            error_title: et,
            error_message: em,
            ..Default::default()
        };
        if let Some(r) = &caps.idle_time {
            let value = f.draft_idle.or(st.idle_time).unwrap_or(r.max);
            p.idle_visible = true;
            p.idle_unreadable = st.idle_time.is_none();
            p.idle_min = r.min as f32;
            p.idle_max = r.max as f32;
            p.idle_step = idle_step(r) as f32;
            p.idle_value = value as f32;
            p.idle_text = format_duration(value).into();
        }
        if let Some(r) = &caps.low_battery_threshold {
            let value = f
                .draft_threshold
                .or(st.low_battery_threshold)
                .unwrap_or(r.min);
            p.threshold_visible = true;
            p.threshold_unreadable = st.low_battery_threshold.is_none();
            p.threshold_min = r.min as f32;
            p.threshold_max = r.max as f32;
            p.threshold_value = value as f32;
            p.threshold_text = format!("{value}%").into();
        }
        v.power = p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::LoadOutcome;
    use tuxrazer_core::{BackendStatus, DeviceEvent, DeviceState};
    use tuxrazer_mock::fixtures;

    fn status(available: bool) -> BackendStatus {
        BackendStatus {
            backend: "mock".into(),
            available,
            version: None,
            detail: None,
        }
    }

    fn loaded() -> AppState {
        let mut s = AppState::new(true);
        let g = s.begin_load();
        let devices = fixtures::all().into_iter().map(|d| d.device).collect();
        s.finish_load(g, LoadOutcome::Listed(status(true), devices));
        s
    }

    fn with_states(mut s: AppState) -> AppState {
        for m in fixtures::all() {
            s.finish_refresh(&m.device.id, Ok(m.state));
        }
        s
    }

    #[test]
    fn loading_and_empty_states() {
        let mut s = AppState::new(true);
        let v = build(&s);
        assert_eq!(&*v.page.kind, "loading");
        assert!(v.devices_loading);
        assert_eq!(&*v.daemon.tone, "pending");
        assert_eq!(&*v.daemon.text, "Connecting to the simulated backend…");
        let g = s.begin_load();
        s.finish_load(g, LoadOutcome::Listed(status(true), vec![]));
        let v = build(&s);
        assert_eq!(&*v.page.kind, "empty");
        assert_eq!(&*v.daemon.text, "Simulated backend active");
    }

    #[test]
    fn daemon_missing() {
        let mut s = AppState::new(false);
        let g = s.begin_load();
        s.finish_load(
            g,
            LoadOutcome::Unavailable(BackendStatus {
                backend: "openrazer".into(),
                available: false,
                version: None,
                detail: Some("org.razer is not on the bus".into()),
            }),
        );
        let v = build(&s);
        assert_eq!(&*v.page.kind, "backend-down");
        assert!(v.banner.shown);
        assert_eq!(&*v.banner.detail, "org.razer is not on the bus");
        assert_eq!(&*v.daemon.tone, "off");
        assert_eq!(&*v.daemon.text, "OpenRazer daemon unavailable");
        assert_eq!(v.device_count, 0);
    }

    #[test]
    fn permission_denied_list() {
        let mut s = AppState::new(false);
        let g = s.begin_load();
        s.finish_load(
            g,
            LoadOutcome::ListFailed(
                status(true),
                TuxError::new(ErrorKind::PermissionDenied, "No access"),
            ),
        );
        let v = build(&s);
        assert_eq!(&*v.page.kind, "permission");
        assert_eq!(&*v.page.message, "No access");
    }

    #[test]
    fn sidebar_nests_docked_mouse_under_dock() {
        let s = with_states(loaded());
        let v = build(&s);
        let ids: Vec<(&str, i32)> = v.devices.iter().map(|r| (r.id.as_str(), r.depth)).collect();
        let dock = ids
            .iter()
            .position(|(id, _)| *id == fixtures::DOCK_ID)
            .unwrap();
        let child = &v.devices[dock + 1];
        assert_eq!(child.depth, 1);
        assert_eq!(child.id.as_str(), fixtures::COBRA_DOCKED_ID);
        assert_eq!(&*child.connection_icon, "dock");
        assert!(child.connection_label.contains("Mouse Dock Pro"));
        assert!(child.has_battery);
        assert_eq!(v.device_count as usize, s.devices.len());
        assert_eq!(v.devices.iter().filter(|r| r.selected).count(), 1);
    }

    #[test]
    fn grouping_tolerates_cycles() {
        let mut s = loaded();
        let a = s.devices[0].device.id.clone();
        let b = s.devices[1].device.id.clone();
        s.devices[0].device.parent_id = Some(b);
        s.devices[1].device.parent_id = Some(a);
        let g = grouped(&s.devices);
        assert_eq!(g.len(), s.devices.len());
    }

    #[test]
    fn device_page_for_mouse() {
        let mut s = with_states(loaded());
        s.select(fixtures::COBRA_ID);
        let v = build(&s);
        assert_eq!(&*v.page.kind, "device");
        assert_eq!(&*v.body.kind, "tabs");
        assert_eq!(&*v.body.current_tab, "performance");
        let tabs: Vec<&str> = v.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(tabs, ["performance", "lighting"]);
        assert!(v.dpi.visible && v.poll.visible && v.battery.visible && v.power.visible);
        assert!(!v.dpi.dirty);
        assert_eq!(v.poll_options.iter().filter(|o| o.selected).count(), 1);
        assert!(!v.header.has_photo);
        assert!(v.header.meta.contains("via mock"));
    }

    #[test]
    fn dock_with_mouse_lists_buttons_tab_and_children() {
        let mut s = with_states(loaded());
        s.select(fixtures::DOCK_ID);
        s.select_tab(Tab::Performance);
        let v = build(&s);
        let tabs: Vec<&str> = v.tabs.iter().map(|t| t.id.as_str()).collect();
        assert!(!tabs.contains(&"performance"));
        assert!(tabs.contains(&"buttons"));
        assert_eq!(&*v.body.current_tab, tabs[0], "falls back to the first tab");
        assert_eq!(v.children.len(), 1);
        // The docked mouse links back to its dock.
        s.select(fixtures::COBRA_DOCKED_ID);
        let v = build(&s);
        assert_eq!(&*v.header.connection, "Docked on");
        assert_eq!(v.header.parent_id.as_str(), fixtures::DOCK_ID);
    }

    #[test]
    fn disconnected_device_keeps_values_but_blocks_apply() {
        let mut s = with_states(loaded());
        s.select(fixtures::COBRA_ID);
        s.forms.poll.select(125);
        assert!(build(&s).poll.dirty);
        s.handle_event(DeviceEvent::Removed {
            id: fixtures::COBRA_ID.into(),
        });
        let v = build(&s);
        assert!(!v.header.connected);
        assert_eq!(&*v.body.kind, "tabs");
        assert!(!v.poll.dirty);
        assert!(
            !v.devices
                .iter()
                .find(|r| r.id == fixtures::COBRA_ID)
                .unwrap()
                .connected
        );
    }

    #[test]
    fn device_states() {
        let mut s = loaded();
        s.select(fixtures::COBRA_ID);
        assert_eq!(&*build(&s).body.kind, "loading");
        s.finish_refresh(
            fixtures::COBRA_ID,
            Err(TuxError::new(ErrorKind::PermissionDenied, "Denied")),
        );
        let v = build(&s);
        assert_eq!(&*v.body.kind, "permission");
        assert_eq!(&*v.body.message, "Denied");
        s.finish_refresh(
            fixtures::COBRA_ID,
            Err(TuxError::new(ErrorKind::Timeout, "late")),
        );
        let v = build(&s);
        assert_eq!(&*v.body.kind, "error");
        assert_eq!(&*v.body.title, "No acknowledgement");
        assert_eq!(&*v.body.message, TIMEOUT_MESSAGE);
    }

    #[test]
    fn dpi_poll_targets_only_dpi_on_screen() {
        let mut s = loaded();
        s.select(fixtures::COBRA_ID);
        assert_eq!(dpi_poll_target(&s), None, "no state yet");
        let mut s = with_states(s);
        assert_eq!(dpi_poll_target(&s).as_deref(), Some(fixtures::COBRA_ID));
        s.select_tab(Tab::Lighting);
        assert_eq!(dpi_poll_target(&s), None);
        s.select_tab(Tab::Performance);
        s.set_view(View::Profiles);
        assert_eq!(dpi_poll_target(&s), None);
        s.set_view(View::Devices);
        s.select(fixtures::HUNTSMAN_ID);
        assert_eq!(dpi_poll_target(&s), None, "keyboard: no DPI");
        s.select(fixtures::COBRA_ID);
        s.handle_event(DeviceEvent::Removed {
            id: fixtures::COBRA_ID.into(),
        });
        assert_eq!(dpi_poll_target(&s), None);
    }

    /// A DPI change from the fast poll updates the state under an unsaved
    /// draft and keeps the draft.
    #[test]
    fn dpi_change_keeps_the_draft() {
        let mut s = with_states(loaded());
        s.select(fixtures::COBRA_ID);
        let entry = s.entry(fixtures::COBRA_ID).unwrap().clone();
        let caps = entry.device.capabilities.dpi.unwrap();
        let mut st = entry.state.clone().unwrap();
        s.forms
            .dpi
            .slide(Axis::X, f64::from(caps.min), &caps, st.dpi);
        let drafted = build(&s).dpi;
        assert!(drafted.dirty);
        let stages = st.dpi_stages.as_mut().unwrap();
        stages.active = stages.active % stages.stages.len() as u8 + 1;
        st.dpi = Some(stages.stages[usize::from(stages.active) - 1]);
        s.handle_event(DeviceEvent::StateChanged {
            id: fixtures::COBRA_ID.into(),
            state: st.clone(),
        });
        assert_eq!(s.entry(fixtures::COBRA_ID).unwrap().state, Some(st));
        let v = build(&s).dpi;
        assert!(v.dirty);
        assert_eq!((v.x, v.y), (drafted.x, drafted.y));
    }

    #[test]
    fn dpi_draft_shows_in_view() {
        let mut s = with_states(loaded());
        s.select(fixtures::COBRA_ID);
        let entry = s.entry(fixtures::COBRA_ID).unwrap().clone();
        let caps = entry.device.capabilities.dpi.unwrap();
        let cur = entry.state.as_ref().unwrap().dpi;
        s.forms
            .dpi
            .slide(Axis::X, f64::from(caps.min) + 1.0, &caps, cur);
        let v = build(&s);
        assert!(v.dpi.dirty);
        assert_eq!(&*v.dpi.status, "pending");
        assert_eq!(v.dpi.x, caps.min as f32);
        s.forms.dpi.text_edited(Axis::X, "abc", &caps, cur);
        assert_eq!(&*build(&s).dpi.x_message, "Enter a whole number.");
    }

    #[test]
    fn battery_view_levels() {
        let mut s = with_states(loaded());
        s.select(fixtures::COBRA_ID);
        s.handle_event(DeviceEvent::StateChanged {
            id: fixtures::COBRA_ID.into(),
            state: DeviceState {
                battery: Some(tuxrazer_core::BatteryState {
                    percent: 12.4,
                    charging: Some(true),
                }),
                ..s.entry(fixtures::COBRA_ID).unwrap().state.clone().unwrap()
            },
        });
        let v = build(&s);
        assert_eq!(v.battery.percent, 12);
        assert_eq!(&*v.battery.level, "low");
        let row = v
            .devices
            .iter()
            .find(|r| r.id == fixtures::COBRA_ID)
            .unwrap();
        assert!(row.battery_low && row.charging);
        assert!(row.accessible_text.contains("battery 12%, charging"));
    }
}
