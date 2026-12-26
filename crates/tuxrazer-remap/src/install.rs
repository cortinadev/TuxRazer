// SPDX-License-Identifier: GPL-3.0-or-later
//! Whether input-remapper is installed, its version and whether it has the
//! `gesture()` macro task. Reads files only.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

pub const SERVICE_BIN: &str = "input-remapper-service";
/// Relative to the `inputremapper` package directory.
pub const GESTURE_TASK: &str = "injection/macros/tasks/gesture.py";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Install {
    pub installed: bool,
    pub version: Option<String>,
    pub gestures_supported: bool,
    /// The `inputremapper` package directory, if found.
    pub package_dir: Option<PathBuf>,
}

/// `.../site-packages/inputremapper` (and Debian's `dist-packages`) under `root`.
pub fn package_dirs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for lib in ["usr/lib", "usr/local/lib"] {
        let Ok(entries) = fs::read_dir(root.join(lib)) else {
            continue;
        };
        let mut pys: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("python3"))
            .map(|e| e.path())
            .collect();
        pys.sort();
        // Newest Python first.
        pys.reverse();
        for py in pys {
            for sub in ["site-packages", "dist-packages"] {
                let d = py.join(sub).join("inputremapper");
                if d.is_dir() {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// `VERSION = "x.y.z"` from `installation_info.py`.
pub fn parse_installation_info(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "VERSION")
            .then(|| v.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
            .filter(|v| !v.is_empty())
    })
}

/// `Version:` from a dist-info `METADATA` / egg-info `PKG-INFO`.
fn metadata_version(site: &Path) -> Option<String> {
    let entries = fs::read_dir(site).ok()?;
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if !n.starts_with("input_remapper") && !n.starts_with("input-remapper") {
            continue;
        }
        for f in ["METADATA", "PKG-INFO"] {
            if let Ok(text) = fs::read_to_string(e.path().join(f))
                && let Some(v) = text
                    .lines()
                    .find_map(|l| l.strip_prefix("Version:").map(|v| v.trim().to_owned()))
            {
                return Some(v);
            }
        }
    }
    None
}

fn in_path(path_env: Option<&OsStr>, program: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path_env.is_some_and(|p| {
        std::env::split_paths(p).any(|d| {
            fs::metadata(d.join(program))
                .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        })
    })
}

/// Detects the installation below `root` (`/` in production), also
/// looking up the service binary in `path_env`.
pub fn detect(root: &Path, path_env: Option<&OsStr>) -> Install {
    let pkgs = package_dirs(root);
    let bin = in_path(path_env, SERVICE_BIN)
        || ["usr/bin", "usr/local/bin"]
            .iter()
            .any(|d| root.join(d).join(SERVICE_BIN).exists());
    let pkg = pkgs.first().cloned();
    let version = pkg.as_ref().and_then(|p| {
        fs::read_to_string(p.join("installation_info.py"))
            .ok()
            .and_then(|t| parse_installation_info(&t))
            .or_else(|| p.parent().and_then(metadata_version))
    });
    Install {
        installed: bin || pkg.is_some(),
        version,
        gestures_supported: pkgs.iter().any(|p| p.join(GESTURE_TASK).is_file()),
        package_dir: pkg,
    }
}

/// [`detect`] on the real system.
pub fn detect_system() -> Install {
    detect(Path::new("/"), std::env::var_os("PATH").as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(detect(d.path(), None), Install::default());
        let pkg = d
            .path()
            .join("usr/lib/python3.14/site-packages/inputremapper");
        fs::create_dir_all(pkg.join("injection/macros/tasks")).unwrap();
        fs::write(
            pkg.join("installation_info.py"),
            "COMMIT_HASH = \"unknown\"\nVERSION = \"2.2.1\"\n",
        )
        .unwrap();
        let i = detect(d.path(), None);
        assert!(i.installed);
        assert_eq!(i.version.as_deref(), Some("2.2.1"));
        assert!(!i.gestures_supported);
        fs::write(pkg.join(GESTURE_TASK), "").unwrap();
        assert!(detect(d.path(), None).gestures_supported);

        fs::remove_file(pkg.join("installation_info.py")).unwrap();
        let meta = d
            .path()
            .join("usr/lib/python3.14/site-packages/input_remapper-2.2.1.dist-info");
        fs::create_dir_all(&meta).unwrap();
        fs::write(
            meta.join("METADATA"),
            "Name: input-remapper\nVersion: 2.2.1\n",
        )
        .unwrap();
        assert_eq!(detect(d.path(), None).version.as_deref(), Some("2.2.1"));
    }

    #[test]
    fn binary_only() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("usr/bin")).unwrap();
        fs::write(d.path().join("usr/bin").join(SERVICE_BIN), "").unwrap();
        let i = detect(d.path(), None);
        assert!(i.installed && i.version.is_none() && !i.gestures_supported);
    }
}
