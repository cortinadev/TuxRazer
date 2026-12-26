// SPDX-License-Identifier: GPL-3.0-or-later
//! The remap commands' logic: store, device matching, validation,
//! compilation and the input-remapper daemon, wired together.
//!
//! Nothing is applied unless `apply` is called; TuxRazer never autoloads.

use crate::client::{self, ControlClient};
use crate::compile::{compile, preset_json};
use crate::devices::{DeviceNodes, match_device};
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
    /// Fixed xkb layout (tests); `None` = detect from Hyprland/localectl.
    pub layout_override: Option<String>,
}

pub struct RemapService {
    cfg: RemapConfig,
    /// input-remapper group key → profile id applied by TuxRazer this
    /// session. Keyed by group, not device: input-remapper runs one preset
    /// per group, and a dock and its docked mouse share one.
    active: Mutex<HashMap<String, String>>,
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

    fn active(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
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
            });
        }
        let nodes = self.nodes(device, all).await?;
        let group = nodes.as_ref().map(|n| n.group.key.clone());
        let injection_state = match &group {
            Some(key) => self.cfg.client.get_state(key).await.ok(),
            None => None,
        };
        let active_profile_id = group
            .as_ref()
            .and_then(|key| self.active().get(key).cloned());
        Ok(DeviceRemapState {
            device_id: device.id.clone(),
            group,
            inputs: nodes.map(|n| n.inputs).unwrap_or_default(),
            active_profile_id,
            injection_state,
        })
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
        let groups: Vec<String> = self
            .active()
            .iter()
            .filter(|(_, p)| p.as_str() == id)
            .map(|(k, _)| k.clone())
            .collect();
        let mut stop_err = None;
        for key in &groups {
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
        }
        self.store()?.delete(id)?;
        self.active().retain(|_, p| p != id);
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

        let dir = ir.path().to_string_lossy().into_owned();
        let client = &self.cfg.client;
        // The config dir is daemon-global; always set it right before starting.
        client.set_config_dir(&dir).await?;
        let key = &nodes.group.key;
        if !client.start_injecting(key, &preset).await? {
            return Err(TuxError::new(
                ErrorKind::Internal,
                "input-remapper refused to start remapping this device",
            )
            .with_detail("See: journalctl -u input-remapper"));
        }
        let state = self.wait_state(key).await?;
        match state.as_str() {
            client::STATE_FAILED => {
                return Err(TuxError::new(
                    ErrorKind::Internal,
                    "input-remapper could not apply the remap profile",
                )
                .with_detail("See: journalctl -u input-remapper"));
            }
            client::STATE_NO_GRAB => {
                return Err(TuxError::new(
                    ErrorKind::PermissionDenied,
                    "input-remapper could not take over the device; another program may be \
                     using it exclusively",
                ));
            }
            _ => {}
        }
        // Replaces whatever ran on this group (one preset per group).
        self.active().insert(key.clone(), profile.id.clone());
        Ok(DeviceRemapState {
            device_id: device.id.clone(),
            group: Some(key.clone()),
            inputs: nodes.inputs,
            active_profile_id: Some(profile.id.clone()),
            injection_state: Some(state),
        })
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
        self.active().remove(&nodes.group.key);
        self.device_state(device, all).await
    }
}
