// SPDX-License-Identifier: GPL-3.0-or-later
//! "All LEDs" coverage and per-device lighting overrides.
//!
//! On devices with extra zones (e.g. mice with a logo), a write to `main`
//! addresses every LED, so `main` really means "All LEDs" and repaints the
//! other zones too. Each covered zone either follows All LEDs (the default) or
//! keeps its own configuration, which TuxRazer re-applies after every write
//! to `main`. That per-device choice is stored locally in
//! `$XDG_CONFIG_HOME/tuxrazer/lighting.json`.

use crate::profiles::atomic_write;
use crate::types::*;
use crate::validate::{validate_device_id, validate_effect_params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// Version of `lighting.json`. Bump and add a migration on breaking changes.
pub const LIGHTING_PREFS_SCHEMA_VERSION: u32 = 1;
/// Larger preference files are rejected on read.
pub const MAX_LIGHTING_PREFS_BYTES: u64 = 256 * 1024;
/// More zones than any device has; bounds IPC input.
pub const MAX_ZONE_OVERRIDES: usize = 16;

/// Zones other than `main` that a `main` write also repaints. Empty when
/// `main` is the only usable zone or the device has no `main` zone.
/// Mirrors `zonesCoveredByMain` in `ui/src/lib/capabilities.ts`.
pub fn zones_covered_by_main(caps: &Capabilities) -> Vec<LightingZone> {
    let usable: Vec<LightingZone> = caps
        .lighting
        .iter()
        .filter(|z| !z.effects.is_empty() || z.brightness)
        .map(|z| z.zone)
        .collect();
    if !usable.contains(&LightingZone::Main) {
        return vec![];
    }
    usable
        .into_iter()
        .filter(|z| *z != LightingZone::Main)
        .collect()
}

/// How one zone covered by All LEDs behaves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ZoneOverride {
    pub zone: LightingZone,
    /// True: the zone shows whatever All LEDs shows. False: it keeps
    /// `effect` / `brightness`, re-applied after every All LEDs write.
    pub follow_main: bool,
    /// The zone's own effect, last applied by the user in TuxRazer.
    pub effect: Option<Effect>,
    /// The zone's own brightness (0–100).
    pub brightness: Option<f64>,
}

/// A device's lighting overrides. Zones not listed follow All LEDs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeviceLightingPrefs {
    pub zones: Vec<ZoneOverride>,
}

impl DeviceLightingPrefs {
    pub fn zone(&self, zone: LightingZone) -> Option<&ZoneOverride> {
        self.zones.iter().find(|z| z.zone == zone)
    }

    /// Whether `zone` follows All LEDs (true unless stored otherwise).
    pub fn follows_main(&self, zone: LightingZone) -> bool {
        self.zone(zone).is_none_or(|z| z.follow_main)
    }
}

/// Structural checks for preferences crossing the IPC boundary or read from disk.
pub fn check_device_prefs(prefs: &DeviceLightingPrefs) -> TuxResult<()> {
    let invalid = |m: &str| TuxError::new(ErrorKind::Invalid, m);
    if prefs.zones.len() > MAX_ZONE_OVERRIDES {
        return Err(invalid("Too many lighting zone overrides"));
    }
    for (i, z) in prefs.zones.iter().enumerate() {
        if z.zone == LightingZone::Main {
            return Err(invalid("All LEDs cannot override itself"));
        }
        if prefs.zones[..i].iter().any(|o| o.zone == z.zone) {
            return Err(invalid("A lighting zone is listed twice"));
        }
        if let Some(e) = &z.effect {
            validate_effect_params(e)?;
        }
        if let Some(b) = z.brightness
            && (!b.is_finite() || !(0.0..=100.0).contains(&b))
        {
            return Err(invalid("Brightness must be between 0 and 100"));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrefsFile {
    schema_version: u32,
    #[serde(default)]
    devices: BTreeMap<DeviceId, DeviceLightingPrefs>,
}

impl Default for PrefsFile {
    fn default() -> Self {
        Self {
            schema_version: LIGHTING_PREFS_SCHEMA_VERSION,
            devices: BTreeMap::new(),
        }
    }
}

fn parse_prefs_file(json: &str) -> TuxResult<PrefsFile> {
    let doc: serde_json::Value = serde_json::from_str(json).map_err(|e| {
        TuxError::new(
            ErrorKind::Invalid,
            "Lighting preferences are not valid JSON",
        )
        .with_detail(e.to_string())
    })?;
    let version = doc
        .get("schemaVersion")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| {
            TuxError::new(
                ErrorKind::Invalid,
                "Lighting preferences have no schemaVersion",
            )
        })?;
    if version != u64::from(LIGHTING_PREFS_SCHEMA_VERSION) {
        return Err(TuxError::new(
            ErrorKind::Unsupported,
            format!(
                "Lighting preferences use schema version {version}; this version of TuxRazer \
                 supports {LIGHTING_PREFS_SCHEMA_VERSION}"
            ),
        ));
    }
    let file: PrefsFile = serde_json::from_value(doc).map_err(|e| {
        TuxError::new(
            ErrorKind::Invalid,
            "Lighting preferences have an invalid structure",
        )
        .with_detail(e.to_string())
    })?;
    for (id, p) in &file.devices {
        validate_device_id(id)?;
        check_device_prefs(p)?;
    }
    Ok(file)
}

/// `lighting.json`: one small document holding every device's overrides.
/// Only read or written on request; never touches a device.
#[derive(Debug, Clone)]
pub struct LightingPrefsStore {
    path: PathBuf,
}

impl LightingPrefsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `$XDG_CONFIG_HOME/tuxrazer/lighting.json` (or `~/.config/...`).
    pub fn default_path() -> TuxResult<PathBuf> {
        dirs::config_dir()
            .map(|d| d.join("tuxrazer").join("lighting.json"))
            .ok_or_else(|| TuxError::new(ErrorKind::Io, "Cannot determine the config directory"))
    }

    pub fn open_default() -> TuxResult<Self> {
        Ok(Self::new(Self::default_path()?))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read(&self) -> TuxResult<PrefsFile> {
        let io = |e: std::io::Error| {
            TuxError::new(ErrorKind::Io, "Cannot read lighting preferences")
                .with_detail(e.to_string())
        };
        let f = match fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(PrefsFile::default()),
            Err(e) => return Err(io(e)),
        };
        let mut buf = String::new();
        f.take(MAX_LIGHTING_PREFS_BYTES + 1)
            .read_to_string(&mut buf)
            .map_err(io)?;
        if buf.len() as u64 > MAX_LIGHTING_PREFS_BYTES {
            return Err(TuxError::new(
                ErrorKind::Invalid,
                "Lighting preferences file is too large",
            ));
        }
        parse_prefs_file(&buf)
    }

    /// The device's overrides; empty (every zone follows All LEDs) if none are stored.
    pub fn get(&self, device_id: &str) -> TuxResult<DeviceLightingPrefs> {
        validate_device_id(device_id)?;
        Ok(self.read()?.devices.remove(device_id).unwrap_or_default())
    }

    /// Replaces the device's overrides. A file written by a newer TuxRazer is
    /// never overwritten; an unreadable one is replaced.
    pub fn set(
        &self,
        device_id: &str,
        prefs: &DeviceLightingPrefs,
    ) -> TuxResult<DeviceLightingPrefs> {
        validate_device_id(device_id)?;
        check_device_prefs(prefs)?;
        let mut file = match self.read() {
            Ok(f) => f,
            Err(e) if e.kind == ErrorKind::Unsupported => return Err(e),
            Err(_) => PrefsFile::default(),
        };
        if prefs.zones.is_empty() {
            file.devices.remove(device_id);
        } else {
            file.devices.insert(device_id.to_owned(), prefs.clone());
        }
        let dir = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir).map_err(|e| {
            TuxError::new(ErrorKind::Io, "Cannot create the config directory")
                .with_detail(e.to_string())
        })?;
        let json = serde_json::to_vec_pretty(&file).map_err(|e| {
            TuxError::new(ErrorKind::Internal, "Cannot serialize lighting preferences")
                .with_detail(e.to_string())
        })?;
        atomic_write(dir, &self.path, &json)?;
        Ok(prefs.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    fn caps(zones: &[(LightingZone, bool)]) -> Capabilities {
        Capabilities {
            dpi: None,
            poll_rates: vec![],
            battery: false,
            charging_status: false,
            idle_time: None,
            low_battery_threshold: None,
            lighting: zones
                .iter()
                .map(|&(zone, usable)| LightingZoneCaps {
                    zone,
                    effects: if usable {
                        vec![EffectKind::Static]
                    } else {
                        vec![]
                    },
                    brightness: false,
                })
                .collect(),
        }
    }

    fn custom_logo() -> DeviceLightingPrefs {
        DeviceLightingPrefs {
            zones: vec![ZoneOverride {
                zone: LightingZone::Logo,
                follow_main: false,
                effect: Some(Effect::Static { color: RED }),
                brightness: Some(40.0),
            }],
        }
    }

    #[test]
    fn coverage() {
        use LightingZone::*;
        assert_eq!(
            zones_covered_by_main(&caps(&[(Main, true), (Logo, true), (Scroll, false)])),
            vec![Logo]
        );
        assert!(zones_covered_by_main(&caps(&[(Main, true)])).is_empty());
        assert!(zones_covered_by_main(&caps(&[(Logo, true), (Scroll, true)])).is_empty());
        assert!(zones_covered_by_main(&caps(&[(Main, false), (Logo, true)])).is_empty());
    }

    #[test]
    fn follows_main_by_default() {
        let p = DeviceLightingPrefs::default();
        assert!(p.follows_main(LightingZone::Logo));
        assert!(!custom_logo().follows_main(LightingZone::Logo));
        assert!(custom_logo().follows_main(LightingZone::Scroll));
    }

    #[test]
    fn validation() {
        assert!(check_device_prefs(&custom_logo()).is_ok());
        let mut p = custom_logo();
        p.zones[0].zone = LightingZone::Main;
        assert_eq!(check_device_prefs(&p).unwrap_err().kind, ErrorKind::Invalid);
        let mut p = custom_logo();
        p.zones.push(p.zones[0].clone());
        assert_eq!(check_device_prefs(&p).unwrap_err().kind, ErrorKind::Invalid);
        for b in [f64::NAN, -1.0, 100.5] {
            let mut p = custom_logo();
            p.zones[0].brightness = Some(b);
            assert_eq!(check_device_prefs(&p).unwrap_err().kind, ErrorKind::Invalid);
        }
        let mut p = custom_logo();
        p.zones[0].effect = Some(Effect::Reactive {
            color: RED,
            speed: 9,
        });
        assert_eq!(check_device_prefs(&p).unwrap_err().kind, ErrorKind::Invalid);
        let p = DeviceLightingPrefs {
            zones: vec![custom_logo().zones[0].clone(); MAX_ZONE_OVERRIDES + 1],
        };
        assert!(check_device_prefs(&p).is_err());
    }

    #[test]
    fn store_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = LightingPrefsStore::new(dir.path().join("sub").join("lighting.json"));
        // Missing file: defaults, and nothing is created by reading.
        assert_eq!(store.get("DEV1").unwrap(), DeviceLightingPrefs::default());
        assert!(!store.path().exists());

        store.set("DEV1", &custom_logo()).unwrap();
        store.set("DEV2", &DeviceLightingPrefs::default()).unwrap();
        assert_eq!(store.get("DEV1").unwrap(), custom_logo());
        assert_eq!(store.get("DEV2").unwrap(), DeviceLightingPrefs::default());

        let raw = fs::read_to_string(store.path()).unwrap();
        assert!(raw.contains("\"schemaVersion\": 1"));
        assert!(raw.contains("\"followMain\": false"));
        assert!(!raw.contains("DEV2"));

        // Clearing removes the entry.
        store.set("DEV1", &DeviceLightingPrefs::default()).unwrap();
        assert!(!fs::read_to_string(store.path()).unwrap().contains("DEV1"));

        assert_eq!(
            store.get("../x").unwrap_err().kind,
            ErrorKind::Invalid,
            "ids are validated"
        );
        assert!(store.set("../x", &custom_logo()).is_err());
    }

    #[test]
    fn store_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lighting.json");
        let store = LightingPrefsStore::new(&path);

        fs::write(&path, "not json").unwrap();
        assert_eq!(store.get("DEV1").unwrap_err().kind, ErrorKind::Invalid);
        // A corrupt file is replaced on save.
        store.set("DEV1", &custom_logo()).unwrap();
        assert_eq!(store.get("DEV1").unwrap(), custom_logo());

        // A newer schema is reported and never overwritten.
        fs::write(&path, r#"{"schemaVersion": 99, "devices": {}}"#).unwrap();
        assert_eq!(store.get("DEV1").unwrap_err().kind, ErrorKind::Unsupported);
        assert_eq!(
            store.set("DEV1", &custom_logo()).unwrap_err().kind,
            ErrorKind::Unsupported
        );
        assert!(fs::read_to_string(&path).unwrap().contains("99"));

        // Invalid content inside a well-formed file.
        fs::write(
            &path,
            r#"{"schemaVersion":1,"devices":{"DEV1":{"zones":[{"zone":"main","followMain":true,"effect":null,"brightness":null}]}}}"#,
        )
        .unwrap();
        assert_eq!(store.get("DEV1").unwrap_err().kind, ErrorKind::Invalid);

        fs::write(&path, vec![b' '; MAX_LIGHTING_PREFS_BYTES as usize + 1]).unwrap();
        assert_eq!(store.get("DEV1").unwrap_err().kind, ErrorKind::Invalid);
    }
}
