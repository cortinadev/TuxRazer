// SPDX-License-Identifier: GPL-3.0-or-later
//! input-remapper's user config directory (`~/.config/input-remapper-2`):
//! presets and `config.json`.

use crate::store::atomic_write;
use serde_json::{Map, Value};
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use tuxrazer_core::{ErrorKind, TuxError, TuxResult};

/// Version written to a new `config.json` when the installed one is unknown.
pub const DEFAULT_IR_VERSION: &str = "2.2.1";
pub const PRESET_PREFIX: &str = "TuxRazer - ";
const MAX_PRESET_NAME: usize = 100;

fn io_err(msg: impl Into<String>, e: std::io::Error) -> TuxError {
    TuxError::new(ErrorKind::Io, msg).with_detail(e.to_string())
}

/// `PathUtils.sanitize_path_component`: reserved characters become `_`.
pub fn sanitize_component(s: &str) -> String {
    s.chars()
        .map(|c| if r#"/\?%*:|"<>"#.contains(c) { '_' } else { c })
        .collect()
}

/// Preset name (file stem) for a profile: `TuxRazer - <name>`, limited to
/// `[A-Za-z0-9 _.-]`, never `.`/`..`-like. The daemon does not sanitize it.
pub fn preset_name(profile_name: &str) -> String {
    let cleaned: String = profile_name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_PRESET_NAME)
        .collect();
    let cleaned = cleaned.trim_matches(|c| c == '.' || c == ' ');
    let cleaned = if cleaned.is_empty() {
        "Profile"
    } else {
        cleaned
    };
    format!("{PRESET_PREFIX}{cleaned}")
}

/// The user's input-remapper config dir.
#[derive(Debug, Clone)]
pub struct IrConfigDir {
    dir: PathBuf,
}

impl IrConfigDir {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// `${XDG_CONFIG_HOME:-~/.config}/input-remapper-2`.
    pub fn default_dir() -> TuxResult<PathBuf> {
        dirs::config_dir()
            .map(|d| d.join("input-remapper-2"))
            .ok_or_else(|| TuxError::new(ErrorKind::Io, "Cannot determine the config directory"))
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    pub fn preset_dir(&self, group_name: &str) -> PathBuf {
        self.dir
            .join("presets")
            .join(sanitize_component(group_name))
    }

    pub fn preset_path(&self, group_name: &str, preset: &str) -> PathBuf {
        self.preset_dir(group_name).join(format!("{preset}.json"))
    }

    fn mkdir(&self, dir: &Path) -> TuxResult<()> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| io_err(format!("Cannot create {}", dir.display()), e))
    }

    /// Writes a preset atomically (0600). Returns its path.
    pub fn write_preset(&self, group_name: &str, preset: &str, json: &str) -> TuxResult<PathBuf> {
        let dir = self.preset_dir(group_name);
        self.mkdir(&dir)?;
        let path = self.preset_path(group_name, preset);
        atomic_write(&path, json.as_bytes(), 0o600)?;
        Ok(path)
    }

    /// Makes sure `config.json` exists (the daemon's `set_config_dir`
    /// ignores a directory without one). An existing file is never
    /// rewritten; a missing one gets `{"version": .., "autoload": {}}`.
    pub fn ensure_config(&self, version: Option<&str>) -> TuxResult<()> {
        let path = self.dir.join("config.json");
        if path.exists() {
            return Ok(());
        }
        self.mkdir(&self.dir)?;
        let mut doc = Map::new();
        doc.insert(
            "version".into(),
            Value::from(version.unwrap_or(DEFAULT_IR_VERSION)),
        );
        doc.insert("autoload".into(), Value::Object(Map::new()));
        let json = serde_json::to_string_pretty(&Value::Object(doc)).unwrap_or_default();
        atomic_write(&path, json.as_bytes(), 0o644)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(sanitize_component("a/b:c?d"), "a_b_c_d");
        assert_eq!(
            sanitize_component("Razer Razer Mouse Dock Pro"),
            "Razer Razer Mouse Dock Pro"
        );
        assert_eq!(preset_name("Gaming"), "TuxRazer - Gaming");
        assert_eq!(preset_name("../../etc"), "TuxRazer - _.._etc");
        assert_eq!(preset_name(".."), "TuxRazer - Profile");
        assert_eq!(preset_name("Juegos ñ/é"), "TuxRazer - Juegos ___");
    }

    #[test]
    fn config_is_created_once_and_never_clobbered() {
        let d = tempfile::tempdir().unwrap();
        let c = IrConfigDir::new(d.path().join("input-remapper-2"));
        c.ensure_config(Some("2.2.1")).unwrap();
        let path = c.path().join("config.json");
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["version"], "2.2.1");
        assert!(v["autoload"].as_object().unwrap().is_empty());
        fs::write(
            &path,
            r#"{"version":"2.0.0","autoload":{"X":"y"},"mine":1}"#,
        )
        .unwrap();
        c.ensure_config(Some("2.2.1")).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["autoload"]["X"], "y");
        assert_eq!(v["mine"], 1);
        let p = c.write_preset("Razer: Dock", "TuxRazer - A", "[]").unwrap();
        assert!(p.ends_with("presets/Razer_ Dock/TuxRazer - A.json"));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
