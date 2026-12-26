// SPDX-License-Identifier: GPL-3.0-or-later
//! Local profile persistence (one JSON file per profile) and profile diffing.

use crate::lighting::{DeviceLightingPrefs, zones_covered_by_main};
use crate::types::*;
use crate::validate::{effect_kind, validate_change, validate_id, zone_caps};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Profiles larger than this are rejected on read.
pub const MAX_PROFILE_BYTES: u64 = 1024 * 1024;
pub const MAX_PROFILE_NAME_LEN: usize = 128;
pub const MAX_PROFILE_SETTINGS: usize = 256;

/// Brightness values closer than this are considered equal (OpenRazer stores
/// brightness as 0–255, so round-trips are not exact).
pub const BRIGHTNESS_EPSILON: f64 = 0.5;

fn io_err(msg: impl Into<String>, e: std::io::Error) -> TuxError {
    TuxError::new(ErrorKind::Io, msg).with_detail(e.to_string())
}

pub fn validate_profile_id(id: &str) -> TuxResult<()> {
    validate_id("Profile id", id)
}

/// Current time as RFC 3339 (UTC, seconds precision).
pub fn now_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_rfc3339(secs)
}

/// Seconds since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ`
/// (civil-from-days, H. Hinnant).
pub fn format_unix_rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// A new, unique-enough profile id (`p` + time + counter, hex).
pub fn new_profile_id() -> String {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("p{nanos:x}{:04x}{n:04x}", std::process::id() & 0xffff)
}

// ------------------------------------------------------------- migration

/// Upgrades a raw profile document to `PROFILE_SCHEMA_VERSION`.
/// Rejects documents written by a newer TuxRazer with `Unsupported`.
pub fn migrate(mut doc: Value) -> TuxResult<Value> {
    let version = doc
        .get("schemaVersion")
        .and_then(Value::as_u64)
        .ok_or_else(|| TuxError::new(ErrorKind::Invalid, "Profile has no schemaVersion"))?;
    if version > u64::from(PROFILE_SCHEMA_VERSION) {
        return Err(TuxError::new(
            ErrorKind::Unsupported,
            format!(
                "Profile uses schema version {version}, which is newer than this version of \
                 TuxRazer supports ({PROFILE_SCHEMA_VERSION}). Please update TuxRazer."
            ),
        ));
    }
    let mut v = version as u32;
    while v < PROFILE_SCHEMA_VERSION {
        doc = migrate_step(v, doc)?;
        v += 1;
        doc["schemaVersion"] = Value::from(v);
    }
    Ok(doc)
}

/// Migration hook: converts a document from `from` to `from + 1`.
fn migrate_step(from: u32, _doc: Value) -> TuxResult<Value> {
    // No released schema predates version 1.
    Err(TuxError::new(
        ErrorKind::Invalid,
        format!("Unknown profile schema version {from}"),
    ))
}

/// Parses and migrates a profile JSON document.
pub fn parse_profile(json: &str) -> TuxResult<Profile> {
    let doc: Value = serde_json::from_str(json).map_err(|e| {
        TuxError::new(ErrorKind::Invalid, "Profile is not valid JSON").with_detail(e.to_string())
    })?;
    let doc = migrate(doc)?;
    let p: Profile = serde_json::from_value(doc).map_err(|e| {
        TuxError::new(ErrorKind::Invalid, "Profile has an invalid structure")
            .with_detail(e.to_string())
    })?;
    check_profile(&p)?;
    Ok(p)
}

/// Structural checks shared by load and save (not device-specific).
pub fn check_profile(p: &Profile) -> TuxResult<()> {
    validate_profile_id(&p.id)?;
    if p.schema_version != PROFILE_SCHEMA_VERSION {
        return Err(TuxError::new(
            ErrorKind::Invalid,
            format!("Profile schema version must be {PROFILE_SCHEMA_VERSION}"),
        ));
    }
    let name = p.name.trim();
    if name.is_empty() || name.chars().count() > MAX_PROFILE_NAME_LEN {
        return Err(TuxError::new(
            ErrorKind::Invalid,
            format!("Profile name must be 1–{MAX_PROFILE_NAME_LEN} characters"),
        ));
    }
    if let Some(d) = &p.device_id {
        validate_id("Device id", d)?;
    }
    if p.settings.len() > MAX_PROFILE_SETTINGS {
        return Err(TuxError::new(
            ErrorKind::Invalid,
            format!("A profile can hold at most {MAX_PROFILE_SETTINGS} settings"),
        ));
    }
    Ok(())
}

// ----------------------------------------------------------------- store

/// A profile file that could not be loaded, with the reason.
pub type SkippedProfile = (PathBuf, TuxError);

/// Directory of `<id>.json` profile files with atomic writes.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    dir: PathBuf,
}

impl ProfileStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `$XDG_CONFIG_HOME/tuxrazer/profiles` (or `~/.config/...`).
    pub fn default_dir() -> TuxResult<PathBuf> {
        dirs::config_dir()
            .map(|d| d.join("tuxrazer").join("profiles"))
            .ok_or_else(|| TuxError::new(ErrorKind::Io, "Cannot determine the config directory"))
    }

    pub fn open_default() -> TuxResult<Self> {
        Ok(Self::new(Self::default_dir()?))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_for(&self, id: &str) -> TuxResult<PathBuf> {
        validate_profile_id(id)?;
        Ok(self.dir.join(format!("{id}.json")))
    }

    /// All readable profiles sorted by name; unreadable files are reported separately.
    pub fn list_detailed(&self) -> TuxResult<(Vec<Profile>, Vec<SkippedProfile>)> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((vec![], vec![])),
            Err(e) => return Err(io_err("Cannot read the profiles directory", e)),
        };
        let mut ok = Vec::new();
        let mut bad = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(stem) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".json"))
            else {
                continue;
            };
            if validate_profile_id(stem).is_err() {
                continue;
            }
            match read_profile_file(&path) {
                Ok(p) if p.id == stem => ok.push(p),
                Ok(_) => bad.push((
                    path,
                    TuxError::new(
                        ErrorKind::Invalid,
                        "Profile id does not match its file name",
                    ),
                )),
                Err(e) => bad.push((path, e)),
            }
        }
        ok.sort_by_key(|p| p.name.to_lowercase());
        Ok((ok, bad))
    }

    pub fn list(&self) -> TuxResult<Vec<Profile>> {
        Ok(self.list_detailed()?.0)
    }

    pub fn load(&self, id: &str) -> TuxResult<Profile> {
        let path = self.path_for(id)?;
        if !path.exists() {
            return Err(TuxError::new(
                ErrorKind::NotFound,
                format!("Profile '{id}' not found"),
            ));
        }
        let p = read_profile_file(&path)?;
        if p.id != id {
            return Err(TuxError::new(
                ErrorKind::Invalid,
                "Profile id does not match its file name",
            ));
        }
        Ok(p)
    }

    /// Saves a profile atomically. An empty id gets a fresh one; timestamps are
    /// maintained. Returns the profile as stored.
    pub fn save(&self, profile: &Profile) -> TuxResult<Profile> {
        let mut p = profile.clone();
        if p.id.is_empty() {
            p.id = new_profile_id();
        }
        validate_profile_id(&p.id)?;
        p.schema_version = PROFILE_SCHEMA_VERSION;
        p.name = p.name.trim().to_string();
        let now = now_rfc3339();
        // Upsert: an existing profile keeps its original creation time.
        if let Ok(existing) = self.load(&p.id) {
            p.created_at = existing.created_at;
        }
        if p.created_at.is_empty() {
            p.created_at = now.clone();
        }
        p.updated_at = now;
        check_profile(&p)?;
        let path = self.path_for(&p.id)?;
        let json = serde_json::to_vec_pretty(&p).map_err(|e| {
            TuxError::new(ErrorKind::Internal, "Cannot serialize profile")
                .with_detail(e.to_string())
        })?;
        fs::create_dir_all(&self.dir)
            .map_err(|e| io_err("Cannot create the profiles directory", e))?;
        atomic_write(&self.dir, &path, &json)?;
        Ok(p)
    }

    pub fn delete(&self, id: &str) -> TuxResult<()> {
        let path = self.path_for(id)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(TuxError::new(
                ErrorKind::NotFound,
                format!("Profile '{id}' not found"),
            )),
            Err(e) => Err(io_err("Cannot delete profile", e)),
        }
    }
}

fn read_profile_file(path: &Path) -> TuxResult<Profile> {
    let meta = fs::metadata(path).map_err(|e| io_err("Cannot read profile", e))?;
    if meta.len() > MAX_PROFILE_BYTES {
        return Err(TuxError::new(
            ErrorKind::Invalid,
            "Profile file is too large",
        ));
    }
    let s = fs::read_to_string(path).map_err(|e| io_err("Cannot read profile", e))?;
    parse_profile(&s)
}

/// Writes `data` to `path` through a temporary file in `dir` and a rename.
pub(crate) fn atomic_write(dir: &Path, path: &Path, data: &[u8]) -> TuxResult<()> {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("profile");
    let tmp = dir.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        // Best effort: persist the rename.
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    result.map_err(|e: std::io::Error| {
        let _ = fs::remove_file(&tmp);
        io_err(format!("Cannot write {file_name}"), e)
    })
}

// ------------------------------------------------------------------ diff

/// Identifies what a change writes to, so later changes to the same target win.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Dpi,
    DpiStages,
    PollRate,
    Brightness(LightingZone),
    Effect(LightingZone),
    IdleTime,
    LowBatteryThreshold,
}

fn target(c: &SettingChange) -> Target {
    match c {
        SettingChange::Dpi { .. } => Target::Dpi,
        SettingChange::DpiStages { .. } => Target::DpiStages,
        SettingChange::PollRate { .. } => Target::PollRate,
        SettingChange::Brightness { zone, .. } => Target::Brightness(*zone),
        SettingChange::Effect { zone, .. } => Target::Effect(*zone),
        SettingChange::IdleTime { .. } => Target::IdleTime,
        SettingChange::LowBatteryThreshold { .. } => Target::LowBatteryThreshold,
    }
}

fn zone_state(state: &DeviceState, zone: LightingZone) -> Option<&ZoneState> {
    state.lighting.iter().find(|z| z.zone == zone)
}

/// True if the device already reports exactly what `change` would write.
fn matches_state(state: &DeviceState, change: &SettingChange) -> bool {
    match change {
        SettingChange::Dpi { dpi } => state.dpi.as_ref() == Some(dpi),
        SettingChange::DpiStages { stages } => state.dpi_stages.as_ref() == Some(stages),
        SettingChange::PollRate { hz } => state.poll_rate == Some(*hz),
        SettingChange::Brightness { zone, value } => zone_state(state, *zone)
            .and_then(|z| z.brightness)
            .is_some_and(|b| (b - value).abs() < BRIGHTNESS_EPSILON),
        SettingChange::Effect { zone, effect } => {
            zone_state(state, *zone).and_then(|z| z.effect.as_ref()) == Some(effect)
        }
        SettingChange::IdleTime { seconds } => state.idle_time == Some(*seconds),
        SettingChange::LowBatteryThreshold { percent } => {
            state.low_battery_threshold == Some(*percent)
        }
    }
}

/// Splits `desired` into changes that must be written and those already in
/// effect. Duplicates for the same target collapse to the last one. A change
/// counts as unchanged only if it is valid for `caps` and matches `current`;
/// invalid changes always land in "to write" so the caller reports them.
pub fn diff(
    caps: &Capabilities,
    current: &DeviceState,
    desired: &[SettingChange],
) -> (Vec<SettingChange>, Vec<SettingChange>) {
    let mut deduped: Vec<&SettingChange> = Vec::with_capacity(desired.len());
    for c in desired {
        let t = target(c);
        if let Some(slot) = deduped.iter_mut().find(|d| target(d) == t) {
            *slot = c;
        } else {
            deduped.push(c);
        }
    }
    let mut write = Vec::new();
    let mut same = Vec::new();
    for c in deduped {
        if validate_change(caps, c).is_ok() && matches_state(current, c) {
            same.push(c.clone());
        } else {
            write.push(c.clone());
        }
    }
    (write, same)
}

/// Builds the settings of a profile from a device's current readable state,
/// keeping only values that are valid for `caps`.
pub fn settings_from_state(caps: &Capabilities, state: &DeviceState) -> Vec<SettingChange> {
    let mut out = Vec::new();
    if let Some(dpi) = state.dpi {
        out.push(SettingChange::Dpi { dpi });
    }
    if let Some(stages) = &state.dpi_stages {
        out.push(SettingChange::DpiStages {
            stages: stages.clone(),
        });
    }
    if let Some(hz) = state.poll_rate {
        out.push(SettingChange::PollRate { hz });
    }
    for z in &state.lighting {
        let Some(zc) = zone_caps(caps, z.zone) else {
            continue;
        };
        if let Some(value) = z.brightness {
            out.push(SettingChange::Brightness {
                zone: z.zone,
                value,
            });
        }
        if let Some(effect) = &z.effect
            && zc.effects.contains(&effect_kind(effect))
        {
            out.push(SettingChange::Effect {
                zone: z.zone,
                effect: effect.clone(),
            });
        }
    }
    if let Some(seconds) = state.idle_time {
        out.push(SettingChange::IdleTime { seconds });
    }
    if let Some(percent) = state.low_battery_threshold {
        out.push(SettingChange::LowBatteryThreshold { percent });
    }
    out.retain(|c| validate_change(caps, c).is_ok());
    out
}

fn is_lighting(c: &SettingChange) -> Option<LightingZone> {
    match c {
        SettingChange::Brightness { zone, .. } | SettingChange::Effect { zone, .. } => Some(*zone),
        _ => None,
    }
}

/// Settings of a profile captured from a device, with the zones covered by
/// All LEDs (`main`) resolved through the device's lighting overrides.
///
/// After a `main` write the daemon keeps reporting a covered zone's previous
/// effect, so its reported state cannot be trusted; `repainted` lists the
/// covered zones written over by `main` since they were last written
/// directly. A zone that follows All LEDs is captured with `main`'s values
/// (where the zone supports them) once repainted, else as reported. A zone
/// with its own configuration is captured with that configuration, falling
/// back to what the daemon reports for it (its state before any `main` write).
pub fn profile_settings(
    caps: &Capabilities,
    state: &DeviceState,
    prefs: &DeviceLightingPrefs,
    repainted: &[LightingZone],
) -> Vec<SettingChange> {
    let covered = zones_covered_by_main(caps);
    let mut out = settings_from_state(caps, state);
    if covered.is_empty() {
        return out;
    }
    out.retain(|c| is_lighting(c).is_none_or(|z| !covered.contains(&z)));
    let main = zone_state(state, LightingZone::Main);
    for zone in covered {
        let reported = zone_state(state, zone);
        let (brightness, effect) = match prefs.zone(zone) {
            Some(o) if !o.follow_main => (
                o.brightness.or(reported.and_then(|z| z.brightness)),
                o.effect.clone().or(reported.and_then(|z| z.effect.clone())),
            ),
            _ if repainted.contains(&zone) => (
                main.and_then(|z| z.brightness),
                main.and_then(|z| z.effect.clone()),
            ),
            _ => (
                reported.and_then(|z| z.brightness),
                reported.and_then(|z| z.effect.clone()),
            ),
        };
        if let Some(value) = brightness {
            out.push(SettingChange::Brightness { zone, value });
        }
        if let Some(effect) = effect {
            out.push(SettingChange::Effect { zone, effect });
        }
    }
    out.retain(|c| validate_change(caps, c).is_ok());
    out
}

/// Like [`diff`], ordered for writing: changes to All LEDs (`main`) come
/// before changes to the zones it covers, so per-zone settings land last.
/// When any `main` lighting change is written, the covered zones' lighting
/// changes are written too even if the daemon reports them as current: the
/// `main` write repaints those zones without updating what the daemon reports.
pub fn plan_apply(
    caps: &Capabilities,
    current: &DeviceState,
    desired: &[SettingChange],
) -> (Vec<SettingChange>, Vec<SettingChange>) {
    let (mut write, mut same) = diff(caps, current, desired);
    let covered = zones_covered_by_main(caps);
    let is_covered = |c: &SettingChange| is_lighting(c).is_some_and(|z| covered.contains(&z));
    if write
        .iter()
        .any(|c| is_lighting(c) == Some(LightingZone::Main))
    {
        let (forced, kept): (Vec<_>, Vec<_>) = same.into_iter().partition(|c| is_covered(c));
        write.extend(forced);
        same = kept;
    }
    // Stable: keeps the profile's order within each group.
    write.sort_by_key(|c| is_covered(c));
    (write, same)
}

/// Whether a profile may be applied to `device`: by serial, else by VID/PID.
/// Profiles with neither target are generic.
pub fn profile_targets(profile: &Profile, device: &Device) -> bool {
    match (&profile.device_id, &profile.vid_pid) {
        (None, None) => true,
        (Some(id), _) if *id == device.id => true,
        (_, Some(vp)) => device.vid_pid.as_ref() == Some(vp),
        (Some(_), None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lighting::ZoneOverride;

    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
    const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };

    fn caps() -> Capabilities {
        Capabilities {
            dpi: Some(DpiCaps {
                min: 100,
                max: 26000,
                step: 50,
                separate_xy: true,
                max_stages: Some(5),
            }),
            poll_rates: vec![125, 500, 1000],
            battery: true,
            charging_status: true,
            idle_time: Some(RangeU32 { min: 60, max: 900 }),
            low_battery_threshold: Some(RangeU32 { min: 5, max: 25 }),
            lighting: vec![LightingZoneCaps {
                zone: LightingZone::Logo,
                effects: vec![EffectKind::Static, EffectKind::Spectrum],
                brightness: true,
            }],
        }
    }

    fn state() -> DeviceState {
        DeviceState {
            dpi: Some(Dpi { x: 1600, y: 1600 }),
            dpi_stages: Some(DpiStages {
                active: 1,
                stages: vec![Dpi { x: 800, y: 800 }, Dpi { x: 1600, y: 1600 }],
            }),
            poll_rate: Some(1000),
            battery: Some(BatteryState {
                percent: 50.0,
                charging: Some(false),
            }),
            idle_time: Some(300),
            low_battery_threshold: Some(10),
            lighting: vec![ZoneState {
                zone: LightingZone::Logo,
                brightness: Some(74.9),
                effect: Some(Effect::Static { color: RED }),
            }],
        }
    }

    fn profile(id: &str, name: &str) -> Profile {
        Profile {
            schema_version: PROFILE_SCHEMA_VERSION,
            id: id.into(),
            name: name.into(),
            device_id: Some("XX123".into()),
            vid_pid: Some(VidPid {
                vid: 0x1532,
                pid: 0x00db,
            }),
            settings: vec![SettingChange::PollRate { hz: 500 }],
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn rfc3339_format() {
        assert_eq!(format_unix_rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_unix_rfc3339(1_798_239_599), "2026-12-25T22:59:59Z");
        assert!(now_rfc3339().ends_with('Z'));
    }

    #[test]
    fn store_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("profiles"));
        assert!(store.list().unwrap().is_empty());
        let saved = store.save(&profile("gaming", "  Gaming ")).unwrap();
        assert_eq!(saved.name, "Gaming");
        assert!(!saved.created_at.is_empty());
        assert_eq!(saved.created_at, saved.updated_at);
        assert_eq!(store.load("gaming").unwrap(), saved);
        let again = store.save(&saved).unwrap();
        assert_eq!(again.created_at, saved.created_at);
        // Rename via upsert: createdAt comes from the stored file.
        let mut renamed = saved.clone();
        renamed.name = "Gaming 2".into();
        renamed.created_at = "1999-01-01T00:00:00Z".into();
        let renamed = store.save(&renamed).unwrap();
        assert_eq!(renamed.created_at, saved.created_at);
        assert_eq!(store.load("gaming").unwrap().name, "Gaming 2");
        assert_eq!(store.list().unwrap().len(), 1);
        store.save(&saved).unwrap();
        store.save(&profile("work", "alpha")).unwrap();
        let names: Vec<_> = store.list().unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["alpha", "Gaming"]);
        store.delete("gaming").unwrap();
        assert_eq!(store.load("gaming").unwrap_err().kind, ErrorKind::NotFound);
        assert_eq!(
            store.delete("gaming").unwrap_err().kind,
            ErrorKind::NotFound
        );
        // No temp files left behind.
        let leftovers: Vec<_> = fs::read_dir(store.dir())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn save_generates_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path());
        let a = store.save(&profile("", "A")).unwrap();
        let b = store.save(&profile("", "B")).unwrap();
        assert!(validate_profile_id(&a.id).is_ok());
        assert_ne!(a.id, b.id);
        assert_eq!(store.list().unwrap().len(), 2);
    }

    #[test]
    fn rejects_traversal_and_bad_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path());
        for id in ["../evil", "a/b", "..", ".hidden", "x y"] {
            assert_eq!(store.load(id).unwrap_err().kind, ErrorKind::Invalid, "{id}");
            assert_eq!(
                store.delete(id).unwrap_err().kind,
                ErrorKind::Invalid,
                "{id}"
            );
            assert_eq!(
                store.save(&profile(id, "n")).unwrap_err().kind,
                ErrorKind::Invalid
            );
        }
        assert_eq!(
            store.save(&profile("ok", "   ")).unwrap_err().kind,
            ErrorKind::Invalid
        );
        assert_eq!(
            store
                .save(&profile("ok", &"n".repeat(MAX_PROFILE_NAME_LEN + 1)))
                .unwrap_err()
                .kind,
            ErrorKind::Invalid
        );
        let mut p = profile("ok", "n");
        p.device_id = Some("../x".into());
        assert_eq!(store.save(&p).unwrap_err().kind, ErrorKind::Invalid);
        let mut p = profile("ok", "n");
        p.settings = vec![SettingChange::PollRate { hz: 1 }; MAX_PROFILE_SETTINGS + 1];
        assert_eq!(store.save(&p).unwrap_err().kind, ErrorKind::Invalid);
        // Schema version is normalized on save.
        let mut p = profile("ok", "n");
        p.schema_version = 99;
        assert_eq!(
            store.save(&p).unwrap().schema_version,
            PROFILE_SCHEMA_VERSION
        );
    }

    #[test]
    fn list_skips_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path());
        store.save(&profile("good", "Good")).unwrap();
        fs::write(dir.path().join("broken.json"), "{not json").unwrap();
        fs::write(dir.path().join("notes.txt"), "hi").unwrap();
        let mut future = serde_json::to_value(profile("future", "F")).unwrap();
        future["schemaVersion"] = Value::from(PROFILE_SCHEMA_VERSION + 1);
        fs::write(dir.path().join("future.json"), future.to_string()).unwrap();
        // Id mismatch with file name.
        let other = serde_json::to_string(&profile("other", "O")).unwrap();
        fs::write(dir.path().join("renamed.json"), other).unwrap();
        let (ok, bad) = store.list_detailed().unwrap();
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].id, "good");
        assert_eq!(bad.len(), 3);
        assert_eq!(
            store.load("future").unwrap_err().kind,
            ErrorKind::Unsupported
        );
        assert_eq!(store.load("renamed").unwrap_err().kind, ErrorKind::Invalid);
    }

    #[test]
    fn oversized_file_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path());
        let big = "x".repeat(MAX_PROFILE_BYTES as usize + 1);
        fs::write(dir.path().join("big.json"), big).unwrap();
        assert_eq!(store.load("big").unwrap_err().kind, ErrorKind::Invalid);
    }

    #[test]
    fn migration() {
        let mut doc = serde_json::to_value(profile("a", "A")).unwrap();
        assert_eq!(migrate(doc.clone()).unwrap(), doc);
        doc["schemaVersion"] = Value::from(PROFILE_SCHEMA_VERSION + 5);
        let e = migrate(doc.clone()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Unsupported);
        assert!(e.message.contains("newer"));
        doc["schemaVersion"] = Value::from(0);
        assert_eq!(migrate(doc.clone()).unwrap_err().kind, ErrorKind::Invalid);
        doc.as_object_mut().unwrap().remove("schemaVersion");
        assert_eq!(migrate(doc).unwrap_err().kind, ErrorKind::Invalid);
        assert_eq!(parse_profile("[]").unwrap_err().kind, ErrorKind::Invalid);
        assert_eq!(
            parse_profile(r#"{"schemaVersion":1,"id":"a"}"#)
                .unwrap_err()
                .kind,
            ErrorKind::Invalid
        );
    }

    #[test]
    fn json_shape_is_camel_case() {
        let s = serde_json::to_string(&profile("a", "A")).unwrap();
        assert!(s.contains("\"schemaVersion\":1"));
        assert!(s.contains("\"deviceId\""));
        assert!(s.contains("\"kind\":\"pollRate\""));
        assert_eq!(parse_profile(&s).unwrap(), profile("a", "A"));
    }

    #[test]
    fn diff_splits_changed_and_unchanged() {
        let desired = vec![
            SettingChange::Dpi {
                dpi: Dpi { x: 1600, y: 1600 },
            },
            SettingChange::PollRate { hz: 500 },
            SettingChange::Brightness {
                zone: LightingZone::Logo,
                value: 75.0,
            },
            SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: Effect::Static { color: RED },
            },
            SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: Effect::Static { color: BLUE },
            },
            SettingChange::IdleTime { seconds: 300 },
            SettingChange::LowBatteryThreshold { percent: 15 },
            SettingChange::DpiStages {
                stages: state().dpi_stages.unwrap(),
            },
        ];
        let (write, same) = diff(&caps(), &state(), &desired);
        assert_eq!(
            write,
            vec![
                SettingChange::PollRate { hz: 500 },
                // Last effect for the zone wins.
                SettingChange::Effect {
                    zone: LightingZone::Logo,
                    effect: Effect::Static { color: BLUE },
                },
                SettingChange::LowBatteryThreshold { percent: 15 },
            ]
        );
        assert_eq!(same.len(), 4);
        assert!(same.contains(&SettingChange::IdleTime { seconds: 300 }));
    }

    #[test]
    fn diff_brightness_tolerance_and_unknown_state() {
        let b = |value| SettingChange::Brightness {
            zone: LightingZone::Logo,
            value,
        };
        let (w, s) = diff(&caps(), &state(), &[b(74.6)]);
        assert!(w.is_empty() && s.len() == 1);
        let (w, _) = diff(&caps(), &state(), &[b(76.0)]);
        assert_eq!(w.len(), 1);
        // Unreadable state: must write.
        let (w, s) = diff(&caps(), &DeviceState::default(), &[b(75.0)]);
        assert_eq!((w.len(), s.len()), (1, 0));
    }

    #[test]
    fn diff_never_marks_invalid_as_unchanged() {
        // Matches current state but is not supported by caps.
        let mut c = caps();
        c.poll_rates.clear();
        let (w, s) = diff(&c, &state(), &[SettingChange::PollRate { hz: 1000 }]);
        assert_eq!((w.len(), s.len()), (1, 0));
        let (w, s) = diff(&caps(), &state(), &[]);
        assert!(w.is_empty() && s.is_empty());
    }

    #[test]
    fn settings_from_state_filters_to_caps() {
        let mut st = state();
        st.lighting.push(ZoneState {
            zone: LightingZone::Scroll,
            brightness: Some(10.0),
            effect: Some(Effect::Spectrum),
        });
        st.lighting[0].effect = Some(Effect::Wave {
            direction: WaveDirection::Left,
        });
        let s = settings_from_state(&caps(), &st);
        assert!(s.contains(&SettingChange::PollRate { hz: 1000 }));
        assert!(s.contains(&SettingChange::IdleTime { seconds: 300 }));
        assert!(s.iter().all(|c| validate_change(&caps(), c).is_ok()));
        assert!(!s.iter().any(|c| matches!(
            c,
            SettingChange::Effect { .. }
                | SettingChange::Brightness {
                    zone: LightingZone::Scroll,
                    ..
                }
        )));
        // Applying the generated settings to the same state is a no-op.
        let (w, _) = diff(&caps(), &st, &s);
        assert!(w.is_empty(), "{w:?}");
    }

    #[test]
    fn targeting() {
        let dev = Device {
            id: "XX123".into(),
            name: "m".into(),
            kind: DeviceKind::Mouse,
            vid_pid: Some(VidPid {
                vid: 0x1532,
                pid: 0x00db,
            }),
            firmware: None,
            backend: "mock".into(),
            capabilities: caps(),
            connection: ConnectionKind::Unknown,
            parent_id: None,
        };
        let mut p = profile("a", "A");
        assert!(profile_targets(&p, &dev));
        p.device_id = Some("OTHER".into());
        assert!(profile_targets(&p, &dev)); // same model
        p.vid_pid = Some(VidPid { vid: 1, pid: 2 });
        assert!(!profile_targets(&p, &dev));
        p.vid_pid = None;
        assert!(!profile_targets(&p, &dev));
        p.device_id = None;
        assert!(profile_targets(&p, &dev));
    }

    /// `caps()` plus an All LEDs zone, like a mouse with a logo.
    fn multi_zone() -> (Capabilities, DeviceState) {
        let mut c = caps();
        c.lighting.insert(
            0,
            LightingZoneCaps {
                zone: LightingZone::Main,
                effects: vec![EffectKind::Static, EffectKind::Spectrum, EffectKind::Wave],
                brightness: true,
            },
        );
        let mut st = state();
        st.lighting.insert(
            0,
            ZoneState {
                zone: LightingZone::Main,
                brightness: Some(30.0),
                effect: Some(Effect::Static { color: BLUE }),
            },
        );
        (c, st)
    }

    fn lighting_of(settings: &[SettingChange], zone: LightingZone) -> Vec<SettingChange> {
        settings
            .iter()
            .filter(|c| is_lighting(c) == Some(zone))
            .cloned()
            .collect()
    }

    #[test]
    fn profile_settings_follow_main_by_default() {
        let (c, st) = multi_zone();
        let none = DeviceLightingPrefs::default();
        // Not repainted by All LEDs yet: the reported logo is real.
        let s = profile_settings(&c, &st, &none, &[]);
        let reported = settings_from_state(&c, &st);
        assert_eq!(s.len(), reported.len());
        assert!(s.iter().all(|c| reported.contains(c)));
        let s = profile_settings(&c, &st, &none, &[LightingZone::Logo]);
        // The stale reported logo (red, 74.9) is replaced by All LEDs' values.
        assert_eq!(
            lighting_of(&s, LightingZone::Logo),
            vec![
                SettingChange::Brightness {
                    zone: LightingZone::Logo,
                    value: 30.0
                },
                SettingChange::Effect {
                    zone: LightingZone::Logo,
                    effect: Effect::Static { color: BLUE }
                },
            ]
        );
        assert_eq!(lighting_of(&s, LightingZone::Main).len(), 2);
        assert!(s.contains(&SettingChange::PollRate { hz: 1000 }));

        // An All LEDs effect the logo cannot show is left out for the logo.
        let mut st = st;
        st.lighting[0].effect = Some(Effect::Wave {
            direction: WaveDirection::Left,
        });
        let s = profile_settings(&c, &st, &none, &[LightingZone::Logo]);
        assert_eq!(
            lighting_of(&s, LightingZone::Logo),
            vec![SettingChange::Brightness {
                zone: LightingZone::Logo,
                value: 30.0
            }]
        );
    }

    #[test]
    fn profile_settings_capture_custom_zones() {
        let (c, st) = multi_zone();
        let green = Effect::Static {
            color: Rgb { r: 0, g: 255, b: 0 },
        };
        let mut prefs = DeviceLightingPrefs {
            zones: vec![ZoneOverride {
                zone: LightingZone::Logo,
                follow_main: false,
                effect: Some(green.clone()),
                brightness: Some(60.0),
            }],
        };
        let s = profile_settings(&c, &st, &prefs, &[LightingZone::Logo]);
        assert_eq!(
            lighting_of(&s, LightingZone::Logo),
            vec![
                SettingChange::Brightness {
                    zone: LightingZone::Logo,
                    value: 60.0
                },
                SettingChange::Effect {
                    zone: LightingZone::Logo,
                    effect: green
                },
            ]
        );
        // Nothing stored: what the daemon reports for the zone.
        prefs.zones[0].effect = None;
        prefs.zones[0].brightness = None;
        let s = profile_settings(&c, &st, &prefs, &[LightingZone::Logo]);
        assert_eq!(
            lighting_of(&s, LightingZone::Logo),
            lighting_of(&settings_from_state(&c, &st), LightingZone::Logo)
        );
        // Single-zone devices are captured as reported.
        assert_eq!(
            profile_settings(&caps(), &state(), &prefs, &[]),
            settings_from_state(&caps(), &state())
        );
    }

    #[test]
    fn plan_apply_writes_main_before_covered_zones() {
        let (c, st) = multi_zone();
        let logo = SettingChange::Effect {
            zone: LightingZone::Logo,
            effect: Effect::Spectrum,
        };
        let main = SettingChange::Effect {
            zone: LightingZone::Main,
            effect: Effect::Spectrum,
        };
        let poll = SettingChange::PollRate { hz: 500 };
        let (write, same) = plan_apply(&c, &st, &[logo.clone(), main.clone(), poll.clone()]);
        assert_eq!(write, vec![main.clone(), poll.clone(), logo.clone()]);
        assert!(same.is_empty());

        // The logo already reports red, but a main write repaints it: still written, last.
        let logo_red = SettingChange::Effect {
            zone: LightingZone::Logo,
            effect: Effect::Static { color: RED },
        };
        let logo_b = SettingChange::Brightness {
            zone: LightingZone::Logo,
            value: 75.0,
        };
        let (write, same) = plan_apply(&c, &st, &[logo_red.clone(), logo_b.clone(), main.clone()]);
        assert_eq!(write, vec![main.clone(), logo_red.clone(), logo_b.clone()]);
        assert!(same.is_empty());

        // Without a main write, matching covered zones stay unchanged.
        let main_same = SettingChange::Effect {
            zone: LightingZone::Main,
            effect: Effect::Static { color: BLUE },
        };
        let (write, same) = plan_apply(
            &c,
            &st,
            &[logo_red.clone(), main_same.clone(), poll.clone()],
        );
        assert_eq!(write, vec![poll]);
        assert_eq!(same, vec![logo_red, main_same]);
    }
}
