// SPDX-License-Identifier: GPL-3.0-or-later
//! The input-remapper client and the apply flow against a fake
//! `inputremapper.Control` on a private dbus-daemon, with a fake sysfs,
//! a fake installation and temporary config dirs.

mod support;

use std::path::Path;
use std::time::{Duration, Instant};
use support::bus::{FakeControl, IFACE, PATH, with_private_bus};
use support::sysfs::*;
use tuxrazer_core::ErrorKind;
use tuxrazer_core::remap::*;
use tuxrazer_remap::files::IrConfigDir;
use tuxrazer_remap::sysfs::Sysfs;
use tuxrazer_remap::{ControlClient, DeviceModeClient, RemapConfig, RemapService, RemapStore};

const SHORT: Duration = Duration::from_millis(400);

fn client(addr: &str) -> ControlClient {
    ControlClient::with_address(addr).with_timeouts(SHORT, SHORT)
}

#[test]
fn client_calls_use_the_2_2_1_api() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        let c = client(&addr);
        assert!(c.has_owner().await.unwrap());
        assert_eq!(c.hello("tuxrazer").await.unwrap(), "tuxrazer");
        c.set_config_dir("/home/u/.config/input-remapper-2")
            .await
            .unwrap();
        assert!(c.start_injecting("Dock", "TuxRazer - A").await.unwrap());
        assert_eq!(c.get_state("Dock").await.unwrap(), "RUNNING");
        c.stop_injecting("Dock").await.unwrap();
        c.autoload().await.unwrap();
        let calls = fake.st().calls.clone();
        assert!(calls.iter().all(|c| c.path == PATH && c.iface == IFACE));
        let start = fake.call("start_injecting").unwrap();
        assert_eq!(start.args, ["Dock", "TuxRazer - A"]);
        assert_eq!(
            fake.members(),
            [
                "hello",
                "set_config_dir",
                "start_injecting",
                "get_state",
                "stop_injecting",
                "autoload"
            ]
        );

        // Errors map to TuxError kinds.
        fake.st().errors.insert(
            "get_state".into(),
            (
                "org.freedesktop.DBus.Error.AccessDenied".into(),
                "policy".into(),
            ),
        );
        assert_eq!(
            c.get_state("Dock").await.unwrap_err().kind,
            ErrorKind::PermissionDenied
        );
        fake.st().errors.insert(
            "get_state".into(),
            ("org.freedesktop.DBus.Python.KeyError".into(), "x".into()),
        );
        assert_eq!(
            c.get_state("Dock").await.unwrap_err().kind,
            ErrorKind::Internal
        );
        fake.st().errors.clear();
        fake.st()
            .delays
            .insert("get_state".into(), Duration::from_secs(2));
        let t = Instant::now();
        assert_eq!(
            c.get_state("Dock").await.unwrap_err().kind,
            ErrorKind::Timeout
        );
        assert!(t.elapsed() < Duration::from_secs(2));
    });
}

#[test]
fn absent_daemon_is_backend_unavailable() {
    with_private_bus(|addr| async move {
        let c = client(&addr);
        assert!(!c.has_owner().await.unwrap());
        let e = c.hello("x").await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::BackendUnavailable);
        assert!(
            e.detail
                .unwrap()
                .contains("systemctl enable --now input-remapper")
        );
        let e = ControlClient::with_address("unix:path=/nonexistent/tuxrazer-bus")
            .with_timeouts(SHORT, SHORT)
            .start_injecting("a", "b")
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::BackendUnavailable);
    });
}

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
        client: client(addr),
        device_mode: DeviceModeClient::with_address(addr).with_timeout(SHORT),
        layout_override: Some("es".into()),
    });
    Env {
        _fake_sys: fake_sys,
        home,
        service,
    }
}

fn profile(bindings: Vec<Binding>) -> RemapProfile {
    RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: "remap-0b6f3c2e-8f1d-4c1a-9e2b-3f4a5b6c7d8e".into(),
        name: "Gaming / test".into(),
        device_id: COBRA_ID.into(),
        bindings,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

fn side_to_back() -> Binding {
    Binding {
        input: "BTN_SIDE".into(),
        action: RemapAction::Keys {
            combo: vec!["KEY_BACK".into()],
        },
    }
}

fn middle_gesture() -> Binding {
    Binding {
        input: "BTN_MIDDLE".into(),
        action: RemapAction::Gesture {
            gesture: Gesture {
                threshold: 50,
                up: GestureAction::Keys {
                    combo: vec!["KEY_LEFTMETA".into(), "KEY_UP".into()],
                },
                down: GestureAction::Nothing,
                left: GestureAction::Nothing,
                right: GestureAction::Nothing,
                click: GestureAction::Original,
            },
        },
    }
}

#[test]
fn save_apply_and_stop() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        fake.st().states = ["STARTING", "RUNNING"].map(String::from).into();
        let e = env(&addr, true);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);

        // Client-provided id is kept; save validates against the device.
        let nodes = e.service.nodes(cobra, &devs).await.unwrap();
        let saved = e
            .service
            .save(
                &profile(vec![side_to_back(), middle_gesture()]),
                nodes.as_ref(),
            )
            .unwrap();
        assert_eq!(saved.id, "remap-0b6f3c2e-8f1d-4c1a-9e2b-3f4a5b6c7d8e");
        let mut bad = saved.clone();
        bad.bindings.push(Binding {
            input: "BTN_TASK".into(),
            action: RemapAction::Disable,
        });
        assert_eq!(
            e.service.save(&bad, nodes.as_ref()).unwrap_err().kind,
            ErrorKind::Invalid
        );

        // Before applying: no active profile, state passed through.
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.group.as_deref(), Some(DOCK));
        assert_eq!(st.inputs.len(), 5);
        assert_eq!(st.active_profile_id, None);
        assert!(fake.members().is_empty() || !fake.members().contains(&"start_injecting".into()));
        fake.st().calls.clear();

        let st = e.service.apply(&saved, cobra, &devs).await.unwrap();
        assert_eq!(st.injection_state.as_deref(), Some("RUNNING"));
        assert_eq!(st.active_profile_id.as_deref(), Some(saved.id.as_str()));
        let ir = e.home.path().join("input-remapper-2");
        assert!(ir.join("config.json").is_file());
        let preset = ir
            .join("presets")
            .join(DOCK)
            .join("TuxRazer - Gaming _ test.json");
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&preset).unwrap()).unwrap();
        assert_eq!(json.as_array().unwrap().len(), 4);
        assert_eq!(
            fake.call("set_config_dir").unwrap().args,
            [ir.to_string_lossy().into_owned()]
        );
        assert_eq!(
            fake.call("start_injecting").unwrap().args,
            [DOCK, "TuxRazer - Gaming _ test"]
        );
        let m = fake.members();
        let pos = |x: &str| m.iter().position(|c| c == x).unwrap();
        assert!(pos("set_config_dir") < pos("start_injecting"));

        // The dock shares the group but did not get the profile.
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.active_profile_id.as_deref(), Some(saved.id.as_str()));
        assert_eq!(st.injection_state.as_deref(), Some("RUNNING"));

        fake.st().states = ["STOPPED"].map(String::from).into();
        let st = e.service.stop(cobra, &devs).await.unwrap();
        assert_eq!(fake.call("stop_injecting").unwrap().args, [DOCK]);
        assert_eq!(st.active_profile_id, None);
        assert_eq!(st.injection_state.as_deref(), Some("STOPPED"));

        let status = e.service.status().await;
        assert!(status.installed && status.daemon_running && status.gestures_supported);
        assert_eq!(status.version.as_deref(), Some("2.2.1"));
        assert_eq!(status.detail, None);
    });
}

#[test]
fn apply_refusals() {
    with_private_bus(|addr| async move {
        let fake = FakeControl::start(&addr).await;
        let e = env(&addr, false);
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);

        // Gestures without the patched input-remapper: refused before D-Bus.
        let p = profile(vec![middle_gesture()]);
        let err = e.service.apply(&p, cobra, &devs).await.unwrap_err();
        assert_eq!(err.kind, ErrorKind::Unsupported);
        assert!(!fake.members().contains(&"start_injecting".to_string()));

        // Wrong device.
        let kbd = find(&devs, HUNTSMAN_ID);
        assert_eq!(
            e.service.apply(&p, kbd, &devs).await.unwrap_err().kind,
            ErrorKind::Invalid
        );

        // Injector failures.
        let p = profile(vec![side_to_back()]);
        fake.st().states = ["FAILED"].map(String::from).into();
        assert_eq!(
            e.service.apply(&p, cobra, &devs).await.unwrap_err().kind,
            ErrorKind::Internal
        );
        fake.st().states = ["NO_GRAB"].map(String::from).into();
        assert_eq!(
            e.service.apply(&p, cobra, &devs).await.unwrap_err().kind,
            ErrorKind::PermissionDenied
        );
        fake.st().start_result = false;
        assert_eq!(
            e.service.apply(&p, cobra, &devs).await.unwrap_err().kind,
            ErrorKind::Internal
        );

        let status = e.service.status().await;
        assert!(!status.gestures_supported);
        assert!(status.detail.unwrap().contains("gesture"));
    });
}

#[test]
fn not_installed_and_no_daemon() {
    with_private_bus(|addr| async move {
        let fake_sys = FakeSys::desk();
        let home = tempfile::tempdir().unwrap();
        let service = RemapService::with_config(RemapConfig {
            store: Ok(RemapStore::new(home.path().join("remaps"))),
            ir_dir: Ok(IrConfigDir::new(home.path().join("input-remapper-2"))),
            sysfs: Sysfs::new(fake_sys.root()),
            install_root: home.path().to_path_buf(),
            path_env: None,
            client: client(&addr),
            device_mode: DeviceModeClient::with_address(&addr).with_timeout(SHORT),
            layout_override: None,
        });
        let status = service.status().await;
        assert!(!status.installed && !status.daemon_running);
        assert!(status.detail.unwrap().contains("not installed"));
        let devs = devices();
        let cobra = find(&devs, COBRA_ID);
        let err = service
            .apply(&profile(vec![side_to_back()]), cobra, &devs)
            .await
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::BackendUnavailable);
        // Nothing was written.
        assert!(!home.path().join("input-remapper-2").exists());
        // Device state still works without input-remapper.
        let st = service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.injection_state, None);
        assert_eq!(st.inputs.len(), 5);
    });
}
