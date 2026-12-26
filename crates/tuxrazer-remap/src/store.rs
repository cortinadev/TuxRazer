// SPDX-License-Identifier: GPL-3.0-or-later
//! Remap profile persistence: one `<id>.json` per profile in
//! `$XDG_CONFIG_HOME/tuxrazer/remaps/`, written atomically.

use crate::validate::{check_profile, validate_remap_id};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tuxrazer_core::profiles::{new_profile_id, now_rfc3339};
use tuxrazer_core::remap::{REMAP_SCHEMA_VERSION, RemapProfile};
use tuxrazer_core::{ErrorKind, TuxError, TuxResult};

pub const MAX_REMAP_BYTES: u64 = 1024 * 1024;

fn io_err(msg: impl Into<String>, e: std::io::Error) -> TuxError {
    TuxError::new(ErrorKind::Io, msg).with_detail(e.to_string())
}

/// Upgrades a raw remap profile to `REMAP_SCHEMA_VERSION`.
pub fn migrate(mut doc: Value) -> TuxResult<Value> {
    let version = doc
        .get("schemaVersion")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            TuxError::new(ErrorKind::Invalid, "Remap profile has no schemaVersion")
        })?;
    if version > u64::from(REMAP_SCHEMA_VERSION) {
        return Err(TuxError::new(
            ErrorKind::Unsupported,
            format!(
                "Remap profile uses schema version {version}, which is newer than this version \
                 of TuxRazer supports ({REMAP_SCHEMA_VERSION}). Please update TuxRazer."
            ),
        ));
    }
    let mut v = version as u32;
    while v < REMAP_SCHEMA_VERSION {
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
        format!("Unknown remap profile schema version {from}"),
    ))
}

pub fn parse_remap_profile(json: &str) -> TuxResult<RemapProfile> {
    let doc: Value = serde_json::from_str(json).map_err(|e| {
        TuxError::new(ErrorKind::Invalid, "Remap profile is not valid JSON")
            .with_detail(e.to_string())
    })?;
    let doc = migrate(doc)?;
    let p: RemapProfile = serde_json::from_value(doc).map_err(|e| {
        TuxError::new(ErrorKind::Invalid, "Remap profile has an invalid structure")
            .with_detail(e.to_string())
    })?;
    check_profile(&p)?;
    Ok(p)
}

pub type SkippedRemap = (PathBuf, TuxError);

#[derive(Debug, Clone)]
pub struct RemapStore {
    dir: PathBuf,
}

impl RemapStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `$XDG_CONFIG_HOME/tuxrazer/remaps` (or `~/.config/...`).
    pub fn default_dir() -> TuxResult<PathBuf> {
        dirs::config_dir()
            .map(|d| d.join("tuxrazer").join("remaps"))
            .ok_or_else(|| TuxError::new(ErrorKind::Io, "Cannot determine the config directory"))
    }

    pub fn open_default() -> TuxResult<Self> {
        Ok(Self::new(Self::default_dir()?))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_for(&self, id: &str) -> TuxResult<PathBuf> {
        validate_remap_id(id)?;
        Ok(self.dir.join(format!("{id}.json")))
    }

    /// Readable profiles (optionally of one device) sorted by name, plus the
    /// files that could not be loaded.
    pub fn list_detailed(
        &self,
        device_id: Option<&str>,
    ) -> TuxResult<(Vec<RemapProfile>, Vec<SkippedRemap>)> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((vec![], vec![])),
            Err(e) => return Err(io_err("Cannot read the remap profiles directory", e)),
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
            if validate_remap_id(stem).is_err() {
                continue;
            }
            match read_file(&path) {
                Ok(p) if p.id == stem => {
                    if device_id.is_none_or(|d| d == p.device_id) {
                        ok.push(p);
                    }
                }
                Ok(_) => bad.push((
                    path,
                    TuxError::new(
                        ErrorKind::Invalid,
                        "Remap profile id does not match its file name",
                    ),
                )),
                Err(e) => bad.push((path, e)),
            }
        }
        ok.sort_by_key(|p| p.name.to_lowercase());
        Ok((ok, bad))
    }

    pub fn list(&self, device_id: Option<&str>) -> TuxResult<Vec<RemapProfile>> {
        Ok(self.list_detailed(device_id)?.0)
    }

    pub fn load(&self, id: &str) -> TuxResult<RemapProfile> {
        let path = self.path_for(id)?;
        if !path.exists() {
            return Err(TuxError::new(
                ErrorKind::NotFound,
                format!("Remap profile '{id}' not found"),
            ));
        }
        let p = read_file(&path)?;
        if p.id != id {
            return Err(TuxError::new(
                ErrorKind::Invalid,
                "Remap profile id does not match its file name",
            ));
        }
        Ok(p)
    }

    /// Saves atomically. An empty id gets a fresh one; an existing profile
    /// keeps its `createdAt`. Returns the profile as stored.
    pub fn save(&self, profile: &RemapProfile) -> TuxResult<RemapProfile> {
        let mut p = profile.clone();
        if p.id.is_empty() {
            p.id = format!("r{}", &new_profile_id()[1..]);
        }
        validate_remap_id(&p.id)?;
        p.schema_version = REMAP_SCHEMA_VERSION;
        p.name = p.name.trim().to_owned();
        let now = now_rfc3339();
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
            TuxError::new(ErrorKind::Internal, "Cannot serialize remap profile")
                .with_detail(e.to_string())
        })?;
        fs::create_dir_all(&self.dir)
            .map_err(|e| io_err("Cannot create the remap profiles directory", e))?;
        // Macros may type private text: owner-only.
        atomic_write(&path, &json, 0o600)?;
        Ok(p)
    }

    pub fn delete(&self, id: &str) -> TuxResult<()> {
        let path = self.path_for(id)?;
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(TuxError::new(
                ErrorKind::NotFound,
                format!("Remap profile '{id}' not found"),
            )),
            Err(e) => Err(io_err("Cannot delete remap profile", e)),
        }
    }
}

fn read_file(path: &Path) -> TuxResult<RemapProfile> {
    let meta = fs::metadata(path).map_err(|e| io_err("Cannot read remap profile", e))?;
    if meta.len() > MAX_REMAP_BYTES {
        return Err(TuxError::new(
            ErrorKind::Invalid,
            "Remap profile file is too large",
        ));
    }
    let s = fs::read_to_string(path).map_err(|e| io_err("Cannot read remap profile", e))?;
    parse_remap_profile(&s)
}

/// Writes `data` to `path` through a temporary file in the same directory
/// and a rename, with permission bits `mode`.
pub fn atomic_write(path: &Path, data: &[u8], mode: u32) -> TuxResult<()> {
    use std::os::unix::fs::OpenOptionsExt;
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let dir = path.parent().unwrap_or(Path::new("."));
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    result.map_err(|e: std::io::Error| {
        let _ = fs::remove_file(&tmp);
        io_err(format!("Cannot write {}", path.display()), e)
    })
}
