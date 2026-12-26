// SPDX-License-Identifier: GPL-3.0-or-later
//! The remap commands' logic: store, device matching, validation,
//! compilation and the input-remapper daemon, wired together.
//!
//! Nothing is applied unless `apply` is called; TuxRazer never autoloads.

use crate::client::{self, ControlClient};
use crate::compile::{compile, preset_json};
use crate::devices::{DeviceNodes, KEY_DPI_CLICK, match_device};
use crate::devmode::{DeviceModeClient, MODE_DRIVER, MODE_NORMAL};
use crate::files::{IrConfigDir, preset_name};
use crate::install::{self, Install};
use crate::layout::{Layout, detect_xkb_layout};
use crate::store::RemapStore;
use crate::sysfs::Sysfs;
use crate::validate::{check_profile, has_gestures, validate_profile};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tuxrazer_core::remap::*;
use tuxrazer_core::{Device, ErrorKind, TuxError, TuxResult};

/// How long `apply` waits for the injector to reach a final state.
pub const STATE_WAIT: Duration = Duration::from_secs(3);
const STATE_POLL: Duration = Duration::from_millis(150);

pub const INSTALL_HINT: &str = "Install TuxRazer's patched input-remapper (packaging/input-remapper, \
     see docs/remapping.md), or the AUR input-remapper 2.2.1 for remapping without gestures, \
     then run: sudo systemctl enable --now input-remapper";

/// Where the service reads and writes. Production uses [`RemapService::new`].
pub struct RemapConfig {
    pub store: TuxResult<RemapStore>,
    pub ir_dir: TuxResult<IrConfigDir>,
    pub sysfs: Sysfs,
    /// Root for the installation probe (`/` in production).
    pub install_root: PathBuf,
    /// `PATH` used to find `input-remapper-service`.
    pub path_env: Option<OsString>,
    pub client: ControlClient,
    /// OpenRazer's device mode, for devices whose DPI button is remapped.
    pub device_mode: DeviceModeClient,
    /// Fixed xkb layout (tests); `None` = detect from Hyprland/localectl.
    pub layout_override: Option<String>,
}

/// A profile TuxRazer applied this session.
#[derive(Debug, Clone)]
struct Applied {
    profile_id: String,
    device_id: String,
    /// input-remapper group name and preset name it was written as.
    group_name: String,
    preset: String,
    /// Layout the profile was compiled with, to recompile it the same way.
    layout: Option<Layout>,
    /// TuxRazer switched the device to driver mode for this profile.
    driver_mode: bool,
    /// The profile binds DPI click (so TuxRazer does not cycle DPI).
    dpi_click_bound: bool,
    /// The DPI button's hidraw node and whether the device is the wired
    /// Cobra (whose driver hides the button from hidraw).
    hidraw: Option<PathBuf>,
    wired: bool,
}

/// A device whose DPI stages TuxRazer cycles on a short DPI-button press:
/// in driver mode for a profile that leaves DPI click unassigned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DpiCycleTarget {
    pub device_id: String,
    pub hidraw: PathBuf,
}

pub const DPI_CYCLE_WIRED_NOTE: &str = "TuxRazer cannot see DPI button presses on the wired Cobra \
     HyperSpeed, so it cannot cycle DPI stages while this profile runs. Assign DPI click, or stop \
     remapping to give the button back to the mouse.";
pub const DPI_CYCLE_NO_HIDRAW_NOTE: &str = "TuxRazer cannot find the DPI button's hidraw node, so \
     it cannot cycle DPI stages while this profile runs.";

pub struct RemapService {
    cfg: RemapConfig,
    /// input-remapper group key → what TuxRazer applied there this
    /// session. Keyed by group, not device: input-remapper runs one preset
    /// per group, and a dock and its docked mouse share one.
    active: Mutex<HashMap<String, Applied>>,
}

fn blocking_err(e: tokio::task::JoinError) -> TuxError {
    TuxError::new(ErrorKind::Internal, "Background task failed").with_detail(e.to_string())
}

fn not_installed() -> TuxError {
    TuxError::new(
        ErrorKind::BackendUnavailable,
        "input-remapper is not installed",
    )
    .with_detail(INSTALL_HINT)
}

/// A dock whose mouse is listed as docked (`parent_id`): the dock's evdev
/// nodes carry the mouse's inputs, so the docked mouse owns the group.
fn has_docked_child(device: &Device, all: &[Device]) -> bool {
    all.iter()
        .any(|d| d.id != device.id && d.parent_id.as_ref() == Some(&device.id))
}

fn docked_child_err() -> TuxError {
    TuxError::new(
        ErrorKind::Unsupported,
        "This dock's buttons belong to the docked mouse: remap the docked mouse instead",
    )
}

impl Default for RemapService {
    fn default() -> Self {
        Self::new()
    }
}

impl RemapService {
    /// The real system: XDG dirs, `/sys`, the system bus.
    pub fn new() -> Self {
        Self::with_config(RemapConfig {
            store: RemapStore::open_default(),
            ir_dir: IrConfigDir::default_dir().map(IrConfigDir::new),
            sysfs: Sysfs::default(),
            install_root: PathBuf::from("/"),
            path_env: std::env::var_os("PATH"),
            client: ControlClient::new(),
            device_mode: DeviceModeClient::new(),
            layout_override: None,
        })
    }

    pub fn with_config(cfg: RemapConfig) -> Self {
        Self {
            cfg,
            active: Mutex::new(HashMap::new()),
        }
    }

    fn store(&self) -> TuxResult<&RemapStore> {
        self.cfg.store.as_ref().map_err(Clone::clone)
    }

    fn active(&self) -> std::sync::MutexGuard<'_, HashMap<String, Applied>> {
        self.active.lock().unwrap_or_else(|e| e.into_inner())
    }

    async fn install(&self) -> Install {
        let root = self.cfg.install_root.clone();
        let path = self.cfg.path_env.clone();
        tokio::task::spawn_blocking(move || install::detect(&root, path.as_deref()))
            .await
            .unwrap_or_default()
    }

    /// Finds the device's nodes (blocking sysfs reads off the async threads).
    pub async fn nodes(&self, device: &Device, all: &[Device]) -> TuxResult<Option<DeviceNodes>> {
        let sysfs = self.cfg.sysfs.clone();
        let device = device.clone();
        let all = all.to_vec();
        tokio::task::spawn_blocking(move || match_device(&sysfs, &device, &all))
            .await
            .map_err(blocking_err)?
    }

    pub async fn status(&self) -> RemapStatus {
        let inst = self.install().await;
        let hello = self.cfg.client.hello("tuxrazer").await;
        // A hardened D-Bus policy that does not list this user: the daemon
        // may well run, but TuxRazer cannot use it.
        let denied = matches!(&hello, Err(e) if e.kind == ErrorKind::PermissionDenied);
        let daemon_running = matches!(&hello, Ok(s) if s == "tuxrazer");
        let detail = if denied {
            Some(format!(
                "{}. {}.",
                client::ACCESS_DENIED_MSG,
                client::ACCESS_DENIED_HINT
            ))
        } else if !inst.installed && !daemon_running {
            Some(format!("input-remapper is not installed. {INSTALL_HINT}"))
        } else if !daemon_running {
            Some(format!(
                "input-remapper's service is not running. {}",
                client::START_HINT
            ))
        } else if !inst.gestures_supported {
            Some(
                "Gestures need TuxRazer's patched input-remapper (with the gesture() macro)."
                    .into(),
            )
        } else {
            None
        };
        RemapStatus {
            installed: inst.installed || daemon_running || denied,
            daemon_running,
            version: inst.version,
            gestures_supported: inst.gestures_supported,
            detail,
        }
    }

    pub async fn device_state(
        &self,
        device: &Device,
        all: &[Device],
    ) -> TuxResult<DeviceRemapState> {
        if has_docked_child(device, all) {
            // The docked mouse owns the group; showing it here too would
            // offer the same buttons and the mouse's injection twice.
            return Ok(DeviceRemapState {
                device_id: device.id.clone(),
                group: None,
                inputs: Vec::new(),
                active_profile_id: None,
                injection_state: None,
                driver_mode: None,
                preset_stale: false,
                dpi_cycle_note: None,
            });
        }
        let nodes = self.nodes(device, all).await?;
        let group = nodes.as_ref().map(|n| n.group.key.clone());
        let injection_state = match &group {
            Some(key) => self.cfg.client.get_state(key).await.ok(),
            None => None,
        };
        let applied = group
            .as_ref()
            .and_then(|key| self.active().get(key).cloned());
        let driver_mode = match nodes.as_ref().and_then(|n| n.dpi.as_ref()) {
            Some(_) => self
                .cfg
                .device_mode
                .get(&device.id)
                .await
                .ok()
                .map(|m| m == MODE_DRIVER),
            None => None,
        };
        let preset_stale = match (&applied, &nodes) {
            (Some(a), Some(n)) => self.preset_stale(a, n),
            _ => false,
        };
        let dpi_cycle_note = applied
            .as_ref()
            .filter(|a| a.driver_mode && !a.dpi_click_bound && driver_mode == Some(true))
            .and_then(|a| {
                if a.wired {
                    Some(DPI_CYCLE_WIRED_NOTE.to_owned())
                } else if a.hidraw.is_none() {
                    Some(DPI_CYCLE_NO_HIDRAW_NOTE.to_owned())
                } else {
                    None
                }
            });
        Ok(DeviceRemapState {
            device_id: device.id.clone(),
            group,
            inputs: nodes.map(|n| n.inputs).unwrap_or_default(),
            active_profile_id: applied.map(|a| a.profile_id),
            injection_state,
            driver_mode,
            preset_stale,
            dpi_cycle_note,
        })
    }

    /// Whether the applied profile, compiled again for the device's
    /// current nodes and group, differs from the preset on disk: e.g. a
    /// driver update changed a node's capabilities and so its
    /// `origin_hash`, and input-remapper silently stopped matching it.
    fn preset_stale(&self, a: &Applied, nodes: &DeviceNodes) -> bool {
        if nodes.group.name != a.group_name {
            return true;
        }
        let Ok(ir) = self.cfg.ir_dir.as_ref() else {
            return false;
        };
        let fresh = self
            .load(&a.profile_id)
            .and_then(|p| {
                validate_profile(&p, &nodes.inputs)?;
                compile(&p, nodes, a.layout)
            })
            .map(|m| preset_json(&m));
        let on_disk = std::fs::read_to_string(ir.preset_path(&a.group_name, &a.preset));
        !matches!((fresh, on_disk), (Ok(f), Ok(d)) if f == d)
    }

    /// Devices whose DPI stages TuxRazer should cycle on a short
    /// DPI-button press now (driver mode set by TuxRazer, DPI click left
    /// unassigned, the button visible on hidraw).
    pub fn dpi_cycle_targets(&self) -> Vec<DpiCycleTarget> {
        let mut v: Vec<DpiCycleTarget> = self
            .active()
            .values()
            .filter(|a| a.driver_mode && !a.dpi_click_bound && !a.wired)
            .filter_map(|a| {
                Some(DpiCycleTarget {
                    device_id: a.device_id.clone(),
                    hidraw: a.hidraw.clone()?,
                })
            })
            .collect();
        v.sort_by(|a, b| a.device_id.cmp(&b.device_id));
        v
    }

    /// A device (re)appeared (hotplug, OpenRazer restart, driver reload).
    /// If the profile TuxRazer applied to it needs driver mode, sets it
    /// again: the driver forgets it when it reloads. Returns whether it
    /// did. Devices without such a profile are not touched.
    pub async fn device_added(&self, device: &Device, all: &[Device]) -> TuxResult<bool> {
        let keys: Vec<String> = self
            .active()
            .iter()
            .filter(|(_, a)| a.device_id == device.id && a.driver_mode)
            .map(|(k, _)| k.clone())
            .collect();
        if keys.is_empty() {
            return Ok(false);
        }
        self.cfg
            .device_mode
            .set_verified(&device.id, MODE_DRIVER)
            .await?;
        // Its hidraw node may have a new number.
        let dpi = self
            .nodes(device, all)
            .await
            .ok()
            .flatten()
            .and_then(|n| n.dpi);
        let mut active = self.active();
        for k in keys {
            if let Some(a) = active.get_mut(&k) {
                a.hidraw = dpi.as_ref().and_then(|d| d.hidraw.clone());
            }
        }
        Ok(true)
    }

    /// Returns `device_id` to normal mode if TuxRazer put it in driver mode.
    async fn release_driver_mode(&self, a: &Applied) -> TuxResult<()> {
        if !a.driver_mode {
            return Ok(());
        }
        self.cfg
            .device_mode
            .set_verified(&a.device_id, MODE_NORMAL)
            .await
    }

    pub fn list(&self, device_id: Option<&str>) -> TuxResult<Vec<RemapProfile>> {
        let (ok, bad) = self.store()?.list_detailed(device_id)?;
        for (path, e) in bad {
            tracing::warn!("Skipping remap profile {}: {e}", path.display());
        }
        Ok(ok)
    }

    /// Saves after the structural checks, plus the device checks when the
    /// device's inputs are known (`nodes`).
    pub fn save(
        &self,
        profile: &RemapProfile,
        nodes: Option<&DeviceNodes>,
    ) -> TuxResult<RemapProfile> {
        let mut probe = profile.clone();
        if probe.id.is_empty() {
            probe.id = "new".into();
        }
        probe.schema_version = REMAP_SCHEMA_VERSION;
        match nodes {
            Some(n) => validate_profile(&probe, &n.inputs)?,
            None => check_profile(&probe)?,
        }
        self.store()?.save(profile)
    }

    pub fn load(&self, id: &str) -> TuxResult<RemapProfile> {
        self.store()?.load(id)
    }

    /// Deletes a profile. If TuxRazer applied it, its injection is stopped
    /// first. The profile is deleted even if stopping fails; that error is
    /// then returned (or only logged when the daemon is gone, which ends
    /// the injection anyway).
    pub async fn delete(&self, id: &str) -> TuxResult<()> {
        let groups: Vec<(String, Applied)> = self
            .active()
            .iter()
            .filter(|(_, a)| a.profile_id == id)
            .map(|(k, a)| (k.clone(), a.clone()))
            .collect();
        let mut stop_err = None;
        for (key, applied) in &groups {
            match self.cfg.client.stop_injecting(key).await {
                Ok(()) => {}
                Err(e) if e.kind == ErrorKind::BackendUnavailable => {
                    tracing::warn!("Deleting applied remap profile {id}: {}", e.message);
                }
                Err(e) => {
                    tracing::warn!(
                        "Could not stop remapping while deleting profile {id}: {}",
                        e.message
                    );
                    stop_err.get_or_insert(e);
                }
            }
            if let Err(e) = self.release_driver_mode(applied).await {
                tracing::warn!(
                    "Could not return the mouse to normal mode while deleting profile {id}: {}",
                    e.message
                );
                stop_err.get_or_insert(e);
            }
        }
        self.store()?.delete(id)?;
        self.active().retain(|_, a| a.profile_id != id);
        match stop_err {
            None => Ok(()),
            Some(e) => Err(TuxError {
                message: format!(
                    "The remap profile was deleted, but remapping could not be stopped: {}",
                    e.message
                ),
                ..e
            }),
        }
    }

    async fn layout(&self) -> Option<Layout> {
        let xkb = match &self.cfg.layout_override {
            Some(l) => Some(l.clone()),
            None => tokio::task::spawn_blocking(detect_xkb_layout)
                .await
                .ok()
                .flatten(),
        };
        xkb.as_deref().and_then(Layout::from_xkb)
    }

    /// Validates, compiles, writes the preset and asks input-remapper to
    /// inject it. `device` must be the profile's device.
    pub async fn apply(
        &self,
        profile: &RemapProfile,
        device: &Device,
        all: &[Device],
    ) -> TuxResult<DeviceRemapState> {
        if profile.device_id != device.id {
            return Err(TuxError::new(
                ErrorKind::Invalid,
                "This remap profile was made for a different device",
            ));
        }
        if has_docked_child(device, all) {
            return Err(docked_child_err());
        }
        let nodes = self.nodes(device, all).await?.ok_or_else(|| {
            TuxError::new(
                ErrorKind::NotFound,
                "Cannot find this device's input nodes, so it cannot be remapped",
            )
        })?;
        validate_profile(profile, &nodes.inputs)?;
        let inst = self.install().await;
        if !inst.installed {
            return Err(not_installed());
        }
        if has_gestures(profile) && !inst.gestures_supported {
            return Err(TuxError::new(
                ErrorKind::Unsupported,
                "This profile uses gestures, which need TuxRazer's patched input-remapper \
                 (with the gesture() macro). Install it or remove the gestures.",
            ));
        }
        let layout = self.layout().await;
        let mappings = compile(profile, &nodes, layout)?;
        let ir = self.cfg.ir_dir.as_ref().map_err(Clone::clone)?;
        ir.ensure_config(inst.version.as_deref())?;
        let preset = preset_name(&profile.name);
        ir.write_preset(&nodes.group.name, &preset, &preset_json(&mappings))?;

        let key = nodes.group.key.clone();
        let needs_driver_mode = nodes.needs_driver_mode(profile);
        let previous = self.active().get(&key).cloned();
        let was_driver = previous
            .as_ref()
            .is_some_and(|p| p.driver_mode && p.device_id == device.id);
        let modes = &self.cfg.device_mode;
        if needs_driver_mode {
            modes.set_verified(&device.id, MODE_DRIVER).await?;
        } else if was_driver {
            // The previous TuxRazer profile put it there; this one does not
            // use the DPI button, so give it back.
            modes.set_verified(&device.id, MODE_NORMAL).await?;
            if let Some(a) = self.active().get_mut(&key) {
                a.driver_mode = false;
            }
        }
        let injected = self.start(&key, &preset).await;
        let state = match injected {
            Ok(s) => s,
            Err(e) => {
                // Do not leave the mouse without its DPI button for a
                // profile that is not running.
                if needs_driver_mode
                    && !was_driver
                    && let Err(m) = modes.set_verified(&device.id, MODE_NORMAL).await
                {
                    tracing::warn!("Could not return the mouse to normal mode: {}", m.message);
                }
                return Err(e);
            }
        };
        let dpi = nodes.dpi.as_ref();
        // Replaces whatever ran on this group (one preset per group).
        self.active().insert(
            key.clone(),
            Applied {
                profile_id: profile.id.clone(),
                device_id: device.id.clone(),
                group_name: nodes.group.name.clone(),
                preset,
                layout,
                driver_mode: needs_driver_mode,
                dpi_click_bound: profile.bindings.iter().any(|b| b.input == KEY_DPI_CLICK),
                hidraw: dpi.and_then(|d| d.hidraw.clone()),
                wired: dpi.is_some_and(|d| d.wired),
            },
        );
        self.device_state(device, all)
            .await
            .map(|st| DeviceRemapState {
                injection_state: Some(state),
                ..st
            })
    }

    /// Sets the config dir and starts injecting `preset` on `key`, waiting
    /// for a final state.
    async fn start(&self, key: &str, preset: &str) -> TuxResult<String> {
        let ir = self.cfg.ir_dir.as_ref().map_err(Clone::clone)?;
        let dir = ir.path().to_string_lossy().into_owned();
        let client = &self.cfg.client;
        // The config dir is daemon-global; always set it right before starting.
        client.set_config_dir(&dir).await?;
        if !client.start_injecting(key, preset).await? {
            return Err(TuxError::new(
                ErrorKind::Internal,
                "input-remapper refused to start remapping this device",
            )
            .with_detail("See: journalctl -u input-remapper"));
        }
        let state = self.wait_state(key).await?;
        match state.as_str() {
            client::STATE_FAILED => Err(TuxError::new(
                ErrorKind::Internal,
                "input-remapper could not apply the remap profile",
            )
            .with_detail("See: journalctl -u input-remapper")),
            client::STATE_NO_GRAB => Err(TuxError::new(
                ErrorKind::PermissionDenied,
                "input-remapper could not take over the device; another program may be \
                 using it exclusively",
            )),
            _ => Ok(state),
        }
    }

    /// Polls `get_state` until it leaves STARTING/UNKNOWN or [`STATE_WAIT`].
    async fn wait_state(&self, key: &str) -> TuxResult<String> {
        let deadline = tokio::time::Instant::now() + STATE_WAIT;
        loop {
            let s = self.cfg.client.get_state(key).await?;
            let settled = s != client::STATE_STARTING && s != "UNKNOWN";
            if settled || tokio::time::Instant::now() >= deadline {
                return Ok(s);
            }
            tokio::time::sleep(STATE_POLL).await;
        }
    }

    /// Stops input-remapper's injection for the device's group.
    pub async fn stop(&self, device: &Device, all: &[Device]) -> TuxResult<DeviceRemapState> {
        if has_docked_child(device, all) {
            return Err(docked_child_err());
        }
        let nodes = self.nodes(device, all).await?.ok_or_else(|| {
            TuxError::new(ErrorKind::NotFound, "Cannot find this device's input nodes")
        })?;
        self.cfg.client.stop_injecting(&nodes.group.key).await?;
        let applied = self.active().remove(&nodes.group.key);
        let release = match applied {
            Some(a) => self.release_driver_mode(&a).await,
            // Applied by an earlier TuxRazer session: a DPI-button device
            // still in driver mode gets its button back too.
            None if nodes.dpi.is_some() => {
                let modes = &self.cfg.device_mode;
                match modes.get(&device.id).await {
                    Ok(m) if m == MODE_DRIVER => modes.set_verified(&device.id, MODE_NORMAL).await,
                    _ => Ok(()),
                }
            }
            None => Ok(()),
        };
        release.map_err(|e| TuxError {
            message: format!(
                "Remapping stopped, but the mouse could not be returned to normal mode: {}",
                e.message
            ),
            ..e
        })?;
        self.device_state(device, all).await
    }
}
