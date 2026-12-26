// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 2: remap backend edge cases against the fake
//! `inputremapper.Control` on a private dbus-daemon (never the real one),
//! plus store edge cases.

mod support;

use std::path::Path;
use std::time::{Duration, Instant};
use support::bus::{FakeControl, with_private_bus};
use support::sysfs::*;
use tuxrazer_core::ErrorKind;
use tuxrazer_core::remap::*;
use tuxrazer_remap::files::IrConfigDir;
use tuxrazer_remap::store::RemapStore;
use tuxrazer_remap::sysfs::Sysfs;
use tuxrazer_remap::{ControlClient, RemapConfig, RemapService};

const SHORT: Duration = Duration::from_millis(400);

struct Env {
    _fake_sys: FakeSys,
    home: tempfile::TempDir,
    service: RemapService,
}

fn install(root: &Path, gestures: bool) {
    let pkg = root.join("usr/lib/python3.14/site-packages/inputremapper");
    std::fs::create_dir_all(pkg.join("injection/macros/tasks")).unwrap();
    std::fs::write(pkg.join("installation_info.py"), "VERSION = \"2.2.1\"\n").unwrap();
    if gestures {
        std::fs::write(pkg.join("injection/macros/tasks/gesture.py"), "").unwrap();
    }
}

fn env(addr: &str, gestures: bool) -> Env {
    let fake_sys = FakeSys::desk();
    let home = tempfile::tempdir().unwrap();
    install(home.path(), gestures);
    let service = RemapService::with_config(RemapConfig {
        store: Ok(RemapStore::new(home.path().join("tuxrazer/remaps"))),
        ir_dir: Ok(IrConfigDir::new(home.path().join("input-remapper-2"))),
        sysfs: Sysfs::new(fake_sys.root()),
        install_root: home.path().to_path_buf(),
        path_env: None,
        client: ControlClient::with_address(addr).with_timeouts(SHORT, SHORT),
        device_mode: tuxrazer_remap::DeviceModeClient::with_address(addr).with_timeout(SHORT),
        layout_override: Some("es".into()),
    });
    Env {
        _fake_sys: fake_sys,
        home,
        service,
    }
}

fn profile(id: &str, device: &str, input: &str, out: &str) -> RemapProfile {
    RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: id.into(),
        name: id.into(),
        device_id: device.into(),
        bindings: vec![Binding {
            input: input.into(),
            action: RemapAction::Keys {
                combo: vec![out.into()],
            },
        }],
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn gesture_profile() -> RemapProfile {
    let mut p = profile("g1", COBRA_ID, "BTN_SIDE", "KEY_A");
    p.bindings[0].action = RemapAction::Gesture {
        gesture: Gesture {
            threshold: 50,
            up: GestureAction::Keys {
                combo: vec![
                    "KEY_LEFTMETA".into(),
                    "KEY_LEFTCTRL".into(),
                    "KEY_UP".into(),
                ],
            },
            down: GestureAction::Nothing,
            left: GestureAction::Nothing,
            right: GestureAction::Nothing,
            click: GestureAction::Original,
        },
    };
    p
}

#[test]
fn apply_stop_apply_again_and_restart_daemon() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        let e = env(&addr, true);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);
        let p = gesture_profile();
        let st = e.service.apply(&p, cobra, &devs).await.unwrap();
        assert_eq!(st.injection_state.as_deref(), Some("RUNNING"));
        let preset = e
            .home
            .path()
            .join("input-remapper-2/presets")
            .join(DOCK)
            .join("TuxRazer - g1.json");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&preset).unwrap()).unwrap();
        assert_eq!(v[0]["target_uinput"], "keyboard + mouse");
        assert!(
            v[0]["output_symbol"]
                .as_str()
                .unwrap()
                .ends_with("click=key(BTN_SIDE))")
        );

        fake.st().states = ["STOPPED"].map(String::from).into();
        e.service.stop(cobra, &devs).await.unwrap();
        // Applying again sets the config dir again (daemon-global).
        fake.st().calls.clear();
        fake.st().states = ["RUNNING"].map(String::from).into();
        e.service.apply(&p, cobra, &devs).await.unwrap();
        let m = fake.members();
        let pos = |x: &str| m.iter().position(|c| c == x).unwrap();
        assert!(pos("set_config_dir") < pos("start_injecting"));

        // The daemon goes away: stop and state report it, nothing panics.
        zbus::fdo::DBusProxy::new(&fake.conn)
            .await
            .unwrap()
            .release_name("inputremapper.Control".try_into().unwrap())
            .await
            .unwrap();
        let err = e.service.stop(cobra, &devs).await.unwrap_err();
        assert!(
            matches!(err.kind, ErrorKind::BackendUnavailable | ErrorKind::Timeout),
            "{err:?}"
        );
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.injection_state, None);
        assert!(!e.service.status().await.daemon_running);
    });
}

#[test]
fn starting_forever_is_reported_as_success() {
    // QA note: if the injector never leaves STARTING, apply returns Ok with
    // state STARTING after STATE_WAIT (3 s) and marks the profile active.
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        fake.st().states = ["STARTING"].map(String::from).into();
        let e = env(&addr, true);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);
        let t = Instant::now();
        let st = e
            .service
            .apply(
                &profile("p1", COBRA_ID, "BTN_SIDE", "KEY_BACK"),
                cobra,
                &devs,
            )
            .await
            .unwrap();
        assert!(t.elapsed() >= Duration::from_secs(3));
        assert_eq!(st.injection_state.as_deref(), Some("STARTING"));
        assert_eq!(st.active_profile_id.as_deref(), Some("p1"));
    });
}

#[test]
fn set_config_dir_denied_by_hardened_policy() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        fake.st().errors.insert(
            "set_config_dir".into(),
            (
                "org.freedesktop.DBus.Error.AccessDenied".into(),
                "Rejected send message".into(),
            ),
        );
        let e = env(&addr, true);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);
        let err = e
            .service
            .apply(
                &profile("p1", COBRA_ID, "BTN_SIDE", "KEY_BACK"),
                cobra,
                &devs,
            )
            .await
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::PermissionDenied);
        assert!(!fake.members().contains(&"start_injecting".to_string()));
    });
}

/// Was a bug (low): with the README's hardened D-Bus policy, a user outside
/// `wheel` gets AccessDenied on `hello`; `status()` swallowed the error and
/// said the service was not running, with a "systemctl enable" hint.
#[test]
fn status_explains_access_denied() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        fake.st().errors.insert(
            "hello".into(),
            (
                "org.freedesktop.DBus.Error.AccessDenied".into(),
                "Rejected send message".into(),
            ),
        );
        let e = env(&addr, true);
        let status = e.service.status().await;
        let detail = status.detail.unwrap_or_default();
        assert!(
            !detail.contains("not running"),
            "misleading detail: {detail}"
        );
        assert!(detail.contains("restricted"), "{detail}");
        assert!(status.installed);
    });
}

/// Was a bug (medium): the dock and the docked mouse are two TuxRazer
/// devices mapped to one input-remapper group, and both offered the same
/// buttons. Applying a profile to the dock silently replaced the mouse's
/// injection, yet the mouse still claimed its profile was active.
///
/// Decision: a dock with a docked child exposes no inputs and refuses
/// apply/stop (the mouse owns the group); active profiles are tracked per
/// group, so the state stays consistent.
#[test]
fn dock_and_docked_mouse_share_one_injection() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        let e = env(&addr, true);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);
        let dock = find(&devs, DOCK_ID);
        let dock_state = e.service.device_state(dock, &devs).await.unwrap();
        assert!(dock_state.inputs.is_empty(), "the docked mouse owns them");
        assert_eq!(dock_state.active_profile_id, None);
        let cobra_state = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(cobra_state.group.as_deref(), Some(DOCK));
        assert!(!cobra_state.inputs.is_empty());

        e.service
            .apply(
                &profile("mouse", COBRA_ID, "BTN_SIDE", "KEY_BACK"),
                cobra,
                &devs,
            )
            .await
            .unwrap();
        let err = e
            .service
            .apply(
                &profile("dock", DOCK_ID, "BTN_EXTRA", "KEY_FORWARD"),
                dock,
                &devs,
            )
            .await
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::Unsupported);
        assert!(err.message.contains("docked mouse"), "{}", err.message);
        assert_eq!(
            e.service.stop(dock, &devs).await.unwrap_err().kind,
            ErrorKind::Unsupported
        );
        let starts: Vec<_> = fake
            .st()
            .calls
            .iter()
            .filter(|c| c.member == "start_injecting")
            .map(|c| c.args.clone())
            .collect();
        // No silent replacement: the mouse's injection is the only one.
        assert_eq!(starts.len(), 1);
        assert!(!fake.members().contains(&"stop_injecting".to_string()));
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.active_profile_id.as_deref(), Some("mouse"));
        let dock_state = e.service.device_state(dock, &devs).await.unwrap();
        assert_eq!(dock_state.active_profile_id, None);
        assert_eq!(dock_state.injection_state, None);
    });
}

/// Without a docked child (the mouse on the dock is not one OpenRazer
/// knows), the dock's nodes still carry the mouse's buttons, so the dock
/// offers them. The active profile belongs to the group: once the mouse is
/// listed as docked, it shows the profile applied through the dock.
#[test]
fn dock_without_docked_child_keeps_its_inputs() {
    with_private_bus(|addr| async move {
        let _fake = FakeControl::start(&addr).await;
        let e = env(&addr, true);
        let all = devices();
        let alone: Vec<_> = all.iter().filter(|d| d.id != COBRA_ID).cloned().collect();
        let dock = find(&alone, DOCK_ID);
        let st = e.service.device_state(dock, &alone).await.unwrap();
        assert_eq!(st.group.as_deref(), Some(DOCK));
        assert!(!st.inputs.is_empty());
        let st = e
            .service
            .apply(
                &profile("dock", DOCK_ID, "BTN_EXTRA", "KEY_FORWARD"),
                dock,
                &alone,
            )
            .await
            .unwrap();
        assert_eq!(st.active_profile_id.as_deref(), Some("dock"));
        let cobra = find(&all, COBRA_ID);
        let st = e.service.device_state(cobra, &all).await.unwrap();
        assert_eq!(st.active_profile_id.as_deref(), Some("dock"));
    });
}

#[test]
fn store_rejects_traversal_ids_and_keeps_unicode_names() {
    let dir = tempfile::tempdir().unwrap();
    let store = RemapStore::new(dir.path().join("remaps"));
    for id in [
        "../x",
        "..",
        "a/b",
        "a\\b",
        "a.json",
        "",
        "ñ",
        "x\0",
        &"a".repeat(200),
    ] {
        let p = profile(id, COBRA_ID, "BTN_SIDE", "KEY_BACK");
        assert_eq!(
            store.save(&p).unwrap_err().kind,
            ErrorKind::Invalid,
            "save {id:?}"
        );
        assert!(store.load(id).is_err(), "load {id:?}");
        assert!(store.delete(id).is_err(), "delete {id:?}");
    }
    assert!(!dir.path().join("x.json").exists());

    // Unicode names are kept verbatim; the preset name is sanitized.
    let mut p = profile("", COBRA_ID, "BTN_SIDE", "KEY_BACK");
    p.name = "Juegos ñandú 🎮 / «Begoña»".into();
    let saved = store.save(&p).unwrap();
    assert_eq!(store.load(&saved.id).unwrap().name, p.name);
    let preset = tuxrazer_remap::files::preset_name(&p.name);
    assert!(preset.is_ascii(), "{preset}");
    assert!(!preset.contains('/'));

    // 128 characters (not bytes) is the limit.
    p.name = "ñ".repeat(128);
    assert!(store.save(&p).is_ok());
    p.name = "ñ".repeat(129);
    assert_eq!(store.save(&p).unwrap_err().kind, ErrorKind::Invalid);
}

#[test]
fn store_survives_corrupt_and_foreign_files() {
    let dir = tempfile::tempdir().unwrap();
    let rdir = dir.path().join("remaps");
    let store = RemapStore::new(&rdir);
    let mut p = profile("", COBRA_ID, "BTN_SIDE", "KEY_BACK");
    p.name = "Good".into();
    let good = store.save(&p).unwrap();
    std::fs::write(rdir.join("rbroken.json"), "{ not json").unwrap();
    std::fs::write(rdir.join("rempty.json"), "").unwrap();
    std::fs::write(rdir.join("rarray.json"), "[]").unwrap();
    std::fs::write(
        rdir.join("rnewer.json"),
        r#"{"schemaVersion": 99, "id": "rnewer"}"#,
    )
    .unwrap();
    std::fs::write(rdir.join("..hidden.json"), "{}").unwrap();
    std::fs::write(rdir.join("notes.txt"), "hi").unwrap();
    std::fs::create_dir(rdir.join("rdir.json")).unwrap();
    // A big file is refused without being parsed.
    std::fs::write(
        rdir.join("rhuge.json"),
        vec![b' '; (tuxrazer_remap::store::MAX_REMAP_BYTES + 1) as usize],
    )
    .unwrap();
    let (ok, bad) = store.list_detailed(None).unwrap();
    assert_eq!(ok.len(), 1);
    assert_eq!(ok[0].id, good.id);
    let bad_names: Vec<String> = bad
        .iter()
        .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    for n in [
        "rbroken.json",
        "rempty.json",
        "rarray.json",
        "rnewer.json",
        "rhuge.json",
    ] {
        assert!(bad_names.contains(&n.to_string()), "{n} in {bad_names:?}");
    }
    let newer = bad
        .iter()
        .find(|(p, _)| p.ends_with("rnewer.json"))
        .unwrap();
    assert_eq!(newer.1.kind, ErrorKind::Unsupported);
    assert_eq!(store.load("rbroken").unwrap_err().kind, ErrorKind::Invalid);
}

/// Was a bug (medium): deleting the applied profile only forgot it. The UI's
/// delete dialog says "It is applied now, so remapping stops", but
/// input-remapper keeps injecting the deleted preset until Stop or reboot
/// (and the Stop button then shows "Running" with no profile).
#[test]
fn deleting_the_applied_profile_stops_remapping() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        let e = env(&addr, true);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);
        let p = profile("p1", COBRA_ID, "BTN_SIDE", "KEY_BACK");
        e.service.save(&p, None).unwrap();
        e.service.apply(&p, cobra, &devs).await.unwrap();
        fake.st().calls.clear();
        e.service.delete("p1").await.unwrap();
        assert!(
            fake.members().contains(&"stop_injecting".to_string()),
            "calls after delete: {:?}",
            fake.members()
        );
    });
}

/// If stopping fails, the profile is still deleted and the error says so.
#[test]
fn deleting_the_applied_profile_when_stop_fails() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        let e = env(&addr, true);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);
        let p = profile("p1", COBRA_ID, "BTN_SIDE", "KEY_BACK");
        e.service.save(&p, None).unwrap();
        e.service.apply(&p, cobra, &devs).await.unwrap();
        fake.st().errors.insert(
            "stop_injecting".into(),
            (
                "org.freedesktop.DBus.Error.AccessDenied".into(),
                "Rejected send message".into(),
            ),
        );
        let err = e.service.delete("p1").await.unwrap_err();
        assert_eq!(err.kind, ErrorKind::PermissionDenied);
        assert!(err.message.contains("was deleted"), "{}", err.message);
        assert_eq!(e.service.load("p1").unwrap_err().kind, ErrorKind::NotFound);
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.active_profile_id, None);
    });
}
