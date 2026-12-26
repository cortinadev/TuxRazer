// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 1: profile store (ids, corrupt files, schema versions, atomic
//! writes, upsert) and `diff`.

use std::fs;
use tuxrazer_core::profiles::*;
use tuxrazer_core::*;

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

fn profile(id: &str) -> Profile {
    Profile {
        schema_version: PROFILE_SCHEMA_VERSION,
        id: id.into(),
        name: "Test".into(),
        device_id: None,
        vid_pid: None,
        settings: vec![SettingChange::PollRate { hz: 500 }],
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn store() -> (tempfile::TempDir, ProfileStore) {
    let dir = tempfile::tempdir().unwrap();
    let s = ProfileStore::new(dir.path().join("profiles"));
    (dir, s)
}

fn kind<T: std::fmt::Debug>(r: TuxResult<T>) -> ErrorKind {
    r.expect_err("expected an error").kind
}

#[test]
fn traversal_and_bad_ids_never_touch_the_fs() {
    let (dir, s) = store();
    // A file outside the store that traversal would hit.
    fs::write(dir.path().join("x.json"), "{}").unwrap();
    let long = "a".repeat(65);
    let bad: Vec<&str> = vec![
        "../x",
        "../../x",
        "a/b",
        "/etc/passwd",
        "..",
        "x.json",
        "ünïcödé",
        "名前",
        "a b",
        &long,
    ];
    for id in &bad {
        assert_eq!(kind(s.load(id)), ErrorKind::Invalid, "load {id:?}");
        assert_eq!(kind(s.delete(id)), ErrorKind::Invalid, "delete {id:?}");
        assert_eq!(
            kind(s.save(&profile(id))),
            ErrorKind::Invalid,
            "save {id:?}"
        );
        assert_eq!(kind(validate_profile_id(id)), ErrorKind::Invalid);
    }
    // Empty: rejected on load/delete; on save it means "generate one".
    assert_eq!(kind(s.load("")), ErrorKind::Invalid);
    assert_eq!(kind(s.delete("")), ErrorKind::Invalid);
    let saved = s.save(&profile("")).unwrap();
    assert!(validate_profile_id(&saved.id).is_ok());
    // Nothing was written outside the store and the decoy is intact.
    assert_eq!(fs::read_to_string(dir.path().join("x.json")).unwrap(), "{}");
    let entries: Vec<_> = fs::read_dir(dir.path()).unwrap().flatten().collect();
    assert_eq!(entries.len(), 2, "only x.json and profiles/");
    // Max-length id is fine.
    let max = "b".repeat(64);
    s.save(&profile(&max)).unwrap();
    assert_eq!(s.load(&max).unwrap().id, max);
}

#[test]
fn unicode_names_are_fine() {
    let (_d, s) = store();
    let mut p = profile("uni");
    p.name = "  Perfil — juego 🎮 ñ  ".into();
    let saved = s.save(&p).unwrap();
    assert_eq!(saved.name, "Perfil — juego 🎮 ñ");
    assert_eq!(s.load("uni").unwrap().name, saved.name);
    // 128 chars (not bytes) is the limit.
    p.name = "é".repeat(MAX_PROFILE_NAME_LEN);
    assert!(s.save(&p).is_ok());
    p.name = "é".repeat(MAX_PROFILE_NAME_LEN + 1);
    assert_eq!(kind(s.save(&p)), ErrorKind::Invalid);
    p.name = "   ".into();
    assert_eq!(kind(s.save(&p)), ErrorKind::Invalid);
}

#[test]
fn corrupt_and_foreign_files_are_skipped() {
    let (_d, s) = store();
    s.save(&profile("good")).unwrap();
    let dir = s.dir().to_path_buf();
    fs::write(dir.join("corrupt.json"), "{ not json").unwrap();
    fs::write(dir.join("empty.json"), "").unwrap();
    fs::write(
        dir.join("wrongshape.json"),
        r#"{"schemaVersion":1,"id":"wrongshape"}"#,
    )
    .unwrap();
    let mut mismatched = profile("other");
    mismatched.created_at = "2026-01-01T00:00:00Z".into();
    mismatched.updated_at = mismatched.created_at.clone();
    fs::write(
        dir.join("mismatch.json"),
        serde_json::to_string(&mismatched).unwrap(),
    )
    .unwrap();
    fs::write(dir.join("notes.txt"), "ignored").unwrap();
    fs::write(dir.join("bad id.json"), "ignored").unwrap();
    fs::create_dir(dir.join("subdir.json")).unwrap();

    let (ok, bad) = s.list_detailed().unwrap();
    assert_eq!(ok.len(), 1);
    assert_eq!(ok[0].id, "good");
    let bad_names: Vec<String> = bad
        .iter()
        .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    for n in [
        "corrupt.json",
        "empty.json",
        "wrongshape.json",
        "mismatch.json",
    ] {
        assert!(
            bad_names.contains(&n.to_string()),
            "{n} not reported: {bad_names:?}"
        );
    }
    assert!(!bad_names.contains(&"notes.txt".to_string()));
    assert!(!bad_names.contains(&"bad id.json".to_string()));
    // `list` keeps working despite the junk.
    assert_eq!(s.list().unwrap().len(), 1);
    assert_eq!(kind(s.load("corrupt")), ErrorKind::Invalid);
    assert_eq!(kind(s.load("mismatch")), ErrorKind::Invalid);
    assert_eq!(kind(s.load("missing")), ErrorKind::NotFound);
}

#[test]
fn missing_dir_lists_empty() {
    let (_d, s) = store();
    assert!(s.list().unwrap().is_empty());
}

#[test]
fn newer_schema_is_rejected() {
    let (_d, s) = store();
    let mut p = profile("future");
    p.created_at = "2026-01-01T00:00:00Z".into();
    p.updated_at = p.created_at.clone();
    let mut v = serde_json::to_value(&p).unwrap();
    v["schemaVersion"] = serde_json::json!(PROFILE_SCHEMA_VERSION + 1);
    v["someFutureField"] = serde_json::json!(true);
    let json = serde_json::to_string(&v).unwrap();
    let e = parse_profile(&json).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unsupported);
    assert!(e.message.contains("newer"), "{}", e.message);

    fs::create_dir_all(s.dir()).unwrap();
    fs::write(s.dir().join("future.json"), &json).unwrap();
    assert_eq!(kind(s.load("future")), ErrorKind::Unsupported);
    let (ok, bad) = s.list_detailed().unwrap();
    assert!(ok.is_empty());
    assert_eq!(bad[0].1.kind, ErrorKind::Unsupported);

    // Huge versions don't wrap around.
    v["schemaVersion"] = serde_json::json!(u64::from(u32::MAX) + 1);
    assert_eq!(
        parse_profile(&v.to_string()).unwrap_err().kind,
        ErrorKind::Unsupported
    );
    // Version 0 and missing version are invalid.
    v["schemaVersion"] = serde_json::json!(0);
    assert_eq!(
        parse_profile(&v.to_string()).unwrap_err().kind,
        ErrorKind::Invalid
    );
    v.as_object_mut().unwrap().remove("schemaVersion");
    assert_eq!(
        parse_profile(&v.to_string()).unwrap_err().kind,
        ErrorKind::Invalid
    );
}

#[test]
fn atomic_write_leaves_no_temp_files_and_replaces_content() {
    let (_d, s) = store();
    let mut p = profile("atomic");
    s.save(&p).unwrap();
    for i in 0..20 {
        p.name = format!("Name {i}");
        s.save(&p).unwrap();
    }
    let names: Vec<String> = fs::read_dir(s.dir())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec!["atomic.json".to_string()],
        "leftovers: {names:?}"
    );
    assert_eq!(s.load("atomic").unwrap().name, "Name 19");
    // The file is complete, pretty JSON parseable on its own.
    let raw = fs::read_to_string(s.dir().join("atomic.json")).unwrap();
    assert!(parse_profile(&raw).is_ok());
}

#[cfg(unix)]
#[test]
fn failed_write_keeps_previous_file() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, s) = store();
    let mut p = profile("keep");
    s.save(&p).unwrap();
    let before = fs::read_to_string(s.dir().join("keep.json")).unwrap();
    // Read-only directory: the temp file cannot be created.
    fs::set_permissions(s.dir(), fs::Permissions::from_mode(0o555)).unwrap();
    p.name = "Changed".into();
    let r = s.save(&p);
    fs::set_permissions(s.dir(), fs::Permissions::from_mode(0o755)).unwrap();
    if nix_is_root() {
        return; // root ignores directory permissions
    }
    assert_eq!(r.unwrap_err().kind, ErrorKind::Io);
    assert_eq!(
        fs::read_to_string(s.dir().join("keep.json")).unwrap(),
        before
    );
    assert_eq!(fs::read_dir(s.dir()).unwrap().count(), 1);
}

#[cfg(unix)]
fn nix_is_root() -> bool {
    fs::metadata("/proc/self")
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0)
        .unwrap_or(false)
}

#[test]
fn upsert_keeps_created_at() {
    let (_d, s) = store();
    let first = s.save(&profile("up")).unwrap();
    assert!(!first.created_at.is_empty());
    assert_eq!(first.created_at, first.updated_at);
    // A client sending a different createdAt cannot rewrite history.
    let mut edited = first.clone();
    edited.created_at = "1999-01-01T00:00:00Z".into();
    edited.name = "Renamed".into();
    let second = s.save(&edited).unwrap();
    assert_eq!(second.created_at, first.created_at);
    assert_eq!(second.name, "Renamed");
    assert_eq!(s.load("up").unwrap().created_at, first.created_at);
    // A brand-new profile with a client createdAt keeps it.
    let mut imported = profile("imported");
    imported.created_at = "2020-05-05T05:05:05Z".into();
    assert_eq!(
        s.save(&imported).unwrap().created_at,
        "2020-05-05T05:05:05Z"
    );
    // schemaVersion is forced to the current one on save.
    let mut old = profile("forced");
    old.schema_version = 0;
    assert_eq!(s.save(&old).unwrap().schema_version, PROFILE_SCHEMA_VERSION);
}

#[test]
fn delete_then_load_is_not_found() {
    let (_d, s) = store();
    s.save(&profile("gone")).unwrap();
    s.delete("gone").unwrap();
    assert_eq!(kind(s.load("gone")), ErrorKind::NotFound);
    assert_eq!(kind(s.delete("gone")), ErrorKind::NotFound);
}

#[test]
fn oversized_settings_rejected() {
    let (_d, s) = store();
    let mut p = profile("big");
    p.settings = vec![SettingChange::PollRate { hz: 500 }; MAX_PROFILE_SETTINGS + 1];
    assert_eq!(kind(s.save(&p)), ErrorKind::Invalid);
}

// ---------------------------------------------------------------- diff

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
        lighting: vec![
            LightingZoneCaps {
                zone: LightingZone::Main,
                effects: vec![EffectKind::Static, EffectKind::Spectrum, EffectKind::None],
                brightness: true,
            },
            LightingZoneCaps {
                zone: LightingZone::Logo,
                effects: vec![EffectKind::Static],
                brightness: true,
            },
        ],
    }
}

fn state() -> DeviceState {
    DeviceState {
        dpi: Some(Dpi { x: 1600, y: 1600 }),
        dpi_stages: Some(DpiStages {
            active: 2,
            stages: vec![Dpi { x: 800, y: 800 }, Dpi { x: 1600, y: 1600 }],
        }),
        poll_rate: Some(1000),
        battery: Some(BatteryState {
            percent: 80.0,
            charging: Some(false),
        }),
        idle_time: Some(300),
        low_battery_threshold: Some(10),
        lighting: vec![
            ZoneState {
                zone: LightingZone::Main,
                brightness: Some(39.6),
                effect: Some(Effect::Spectrum),
            },
            ZoneState {
                zone: LightingZone::Logo,
                brightness: Some(100.0),
                effect: Some(Effect::Static { color: RED }),
            },
        ],
    }
}

#[test]
fn diff_no_writes_when_state_matches() {
    let c = caps();
    let st = state();
    let desired = settings_from_state(&c, &st);
    assert!(!desired.is_empty());
    let (write, same) = diff(&c, &st, &desired);
    assert!(write.is_empty(), "unexpected writes: {write:?}");
    assert_eq!(same.len(), desired.len());
    // Brightness within the 0.5 epsilon (0–255 scaling round-trip) is unchanged.
    let (write, _) = diff(
        &c,
        &st,
        &[SettingChange::Brightness {
            zone: LightingZone::Main,
            value: 40.0,
        }],
    );
    assert!(write.is_empty());
    // Duplicates collapse; last value wins and matches.
    let (write, same) = diff(
        &c,
        &st,
        &[
            SettingChange::PollRate { hz: 125 },
            SettingChange::PollRate { hz: 1000 },
        ],
    );
    assert!(write.is_empty());
    assert_eq!(same, vec![SettingChange::PollRate { hz: 1000 }]);
}

#[test]
fn diff_writes_on_difference_or_unknown_state() {
    let c = caps();
    let st = state();
    let (write, same) = diff(
        &c,
        &st,
        &[
            SettingChange::PollRate { hz: 500 },
            SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: Effect::Static {
                    color: Rgb { r: 254, g: 0, b: 0 },
                },
            },
            SettingChange::IdleTime { seconds: 300 },
        ],
    );
    assert_eq!(write.len(), 2);
    assert_eq!(same, vec![SettingChange::IdleTime { seconds: 300 }]);
    // Unreadable state => must write.
    let unknown = DeviceState::default();
    let (write, same) = diff(&c, &unknown, &[SettingChange::IdleTime { seconds: 300 }]);
    assert_eq!(write.len(), 1);
    assert!(same.is_empty());
    // Invalid (unsupported) change that "matches" is still reported as a write.
    let (write, _) = diff(
        &Capabilities::default(),
        &st,
        &[SettingChange::PollRate { hz: 1000 }],
    );
    assert_eq!(write.len(), 1);
}

#[test]
fn diff_dedupe_keeps_order_of_first_occurrence() {
    let c = caps();
    let st = DeviceState::default();
    let (write, _) = diff(
        &c,
        &st,
        &[
            SettingChange::PollRate { hz: 125 },
            SettingChange::IdleTime { seconds: 60 },
            SettingChange::PollRate { hz: 500 },
        ],
    );
    assert_eq!(
        write,
        vec![
            SettingChange::PollRate { hz: 500 },
            SettingChange::IdleTime { seconds: 60 }
        ]
    );
}

#[test]
fn profile_targeting() {
    let dev = Device {
        id: "XX1".into(),
        name: "d".into(),
        kind: DeviceKind::Keyboard,
        vid_pid: Some(VidPid {
            vid: 0x1532,
            pid: 0x026b,
        }),
        firmware: None,
        backend: "mock".into(),
        capabilities: caps(),
        connection: ConnectionKind::Unknown,
        parent_id: None,
    };
    let mut p = profile("t");
    assert!(profile_targets(&p, &dev));
    p.device_id = Some("XX2".into());
    assert!(!profile_targets(&p, &dev));
    p.vid_pid = dev.vid_pid;
    assert!(profile_targets(&p, &dev), "falls back to model");
    p.device_id = Some("XX1".into());
    p.vid_pid = Some(VidPid { vid: 1, pid: 1 });
    assert!(profile_targets(&p, &dev), "serial wins");
}
