// SPDX-License-Identifier: GPL-3.0-or-later
//! The Cobra HyperSpeed's DPI button: detection of TuxRazer's patched
//! OpenRazer driver, compilation, and the driver-mode lifecycle against a
//! fake OpenRazer daemon and a fake input-remapper on a private bus.
//! Nothing here touches real hardware.

mod support;

use std::path::Path;
use std::time::Duration;
use support::bus::{FakeControl, FakeRazer, with_private_bus};
use support::sysfs::*;
use tuxrazer_core::remap::*;
use tuxrazer_core::{Device, ErrorKind};
use tuxrazer_remap::compile::compile;
use tuxrazer_remap::devices::{DeviceNodes, match_device};
use tuxrazer_remap::files::IrConfigDir;
use tuxrazer_remap::sysfs::Sysfs;
use tuxrazer_remap::{
    ControlClient, DeviceModeClient, RemapConfig, RemapService, RemapStore, service::DpiCycleTarget,
};

const SHORT: Duration = Duration::from_millis(400);

fn nodes(fake: &FakeSys, dev: &Device, all: &[Device]) -> Option<DeviceNodes> {
    match_device(&Sysfs::new(fake.root()), dev, all).unwrap()
}

fn codes(n: &DeviceNodes) -> Vec<&str> {
    n.inputs.iter().map(|i| i.code.as_str()).collect()
}

#[test]
fn docked_cobra_on_the_patched_driver_has_dpi_inputs() {
    let fake = FakeSys::desk_patched();
    let devs = devices_cobra();
    let n = nodes(&fake, find(&devs, COBRA_ID), &devs).unwrap();
    assert_eq!(
        codes(&n),
        [
            "BTN_LEFT",
            "BTN_RIGHT",
            "BTN_MIDDLE",
            "BTN_SIDE",
            "BTN_EXTRA",
            "KEY_F23",
            "KEY_F24"
        ]
    );
    let click = n.input("KEY_F23").unwrap();
    assert_eq!(click.label, "DPI button (click)");
    assert!(click.requires_driver_mode && !click.gesture_capable);
    assert_eq!(click.kind, InputKind::Key);
    let hold = n.input("KEY_F24").unwrap();
    assert_eq!(hold.label, "DPI button (hold)");
    assert!(hold.requires_driver_mode && hold.gesture_capable);
    assert!(
        n.inputs
            .iter()
            .filter(|i| i.code.starts_with("BTN_"))
            .all(|i| !i.requires_driver_mode)
    );
    // Interface 1 reports the keys; its hidraw node is the dock's second.
    let dpi = n.dpi.as_ref().unwrap();
    assert_eq!(dpi.source, "event21");
    assert!(!dpi.wired);
    assert_eq!(
        dpi.hidraw.as_deref(),
        Some(fake.root().join("dev/hidraw2").as_path())
    );
}

#[test]
fn no_dpi_inputs_without_the_signal_or_on_other_mice() {
    // Unpatched driver: interface 0 has no F23/F24.
    let fake = FakeSys::desk();
    let devs = devices_cobra();
    let n = nodes(&fake, find(&devs, COBRA_ID), &devs).unwrap();
    assert_eq!(n.inputs.len(), 5);
    assert!(n.dpi.is_none());
    // Patched driver, but another docked mouse.
    let fake = FakeSys::desk_patched();
    let devs = devices();
    let n = nodes(&fake, find(&devs, COBRA_ID), &devs).unwrap();
    assert!(n.dpi.is_none() && n.inputs.len() == 5);
    // The dock itself (no docked child listed) never gets them.
    let mut devs = devices_cobra();
    devs.retain(|d| d.id != COBRA_ID);
    let n = nodes(&fake, find(&devs, DOCK_ID), &devs).unwrap();
    assert!(n.dpi.is_none());
    assert!(n.inputs.iter().all(|i| !i.requires_driver_mode));
}

fn wired_fake(module: Option<bool>) -> FakeSys {
    let mut fake = FakeSys::new();
    fake.add_usb(
        "1-3",
        ("1532", "00da"),
        &wired_cobra_nodes(),
        Some(WIRED_COBRA_ID),
    );
    if let Some(patched) = module {
        fake.add_razermouse("3.12.1", patched);
    }
    fake
}

#[test]
fn wired_cobra_needs_the_patched_razermouse() {
    let dev = wired_cobra_device();
    let all = vec![dev.clone()];
    for module in [None, Some(false)] {
        let n = nodes(&wired_fake(module), &dev, &all).unwrap();
        assert!(n.dpi.is_none(), "{module:?}");
        assert!(n.input("KEY_F23").is_none());
    }
    let fake = wired_fake(Some(true));
    let n = nodes(&fake, &dev, &all).unwrap();
    let dpi = n.dpi.as_ref().unwrap();
    assert_eq!(dpi.source, "event31");
    assert!(dpi.wired);
    assert!(n.input("KEY_F23").unwrap().requires_driver_mode);
    assert!(n.input("KEY_F24").unwrap().gesture_capable);
}

fn binding(input: &str, action: RemapAction) -> Binding {
    Binding {
        input: input.into(),
        action,
    }
}

fn keys(k: &[&str]) -> RemapAction {
    RemapAction::Keys {
        combo: k.iter().map(|s| s.to_string()).collect(),
    }
}

fn hold_gesture() -> RemapAction {
    RemapAction::Gesture {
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
    }
}

fn profile(id: &str, bindings: Vec<Binding>) -> RemapProfile {
    RemapProfile {
        schema_version: REMAP_SCHEMA_VERSION,
        id: id.into(),
        name: id.into(),
        device_id: COBRA_ID.into(),
        bindings,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

#[test]
fn dpi_inputs_compile_from_the_reporting_node_only() {
    let fake = FakeSys::desk_patched();
    let devs = devices_cobra();
    let n = nodes(&fake, find(&devs, COBRA_ID), &devs).unwrap();
    let source = n.nodes.iter().find(|x| x.event == "event21").unwrap();
    // F23/F24 are advertised by all three dock interfaces.
    assert_eq!(n.nodes_with(193).count(), 3);
    let p = profile(
        "rdpi",
        vec![
            binding("KEY_F23", keys(&["KEY_A"])),
            binding("KEY_F24", hold_gesture()),
        ],
    );
    tuxrazer_remap::validate::validate_profile(&p, &n.inputs).unwrap();
    let m = compile(&p, &n, None).unwrap();
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].name, "TuxRazer: DPI button (click)");
    assert_eq!(m[0].output_symbol, "KEY_A");
    assert_eq!(m[0].target_uinput, "keyboard");
    assert_eq!(m[0].input_combination[0].code, 193);
    assert_eq!(m[0].input_combination[0].origin_hash, source.device_hash());
    assert_eq!(m[1].input_combination[0].code, 194);
    assert_eq!(m[1].input_combination[0].origin_hash, source.device_hash());
    assert_eq!(
        m[1].output_symbol,
        "gesture(threshold=50, up=modify(KEY_LEFTMETA, key(KEY_UP)), click=key(KEY_F24))"
    );
    // A gesture on DPI click is refused: it is only a 40 ms pulse.
    let bad = profile("rbad", vec![binding("KEY_F23", hold_gesture())]);
    let e = tuxrazer_remap::validate::validate_profile(&bad, &n.inputs).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Invalid);
}

// ------------------------------------------------------------- lifecycle

struct Env {
    fake_sys: FakeSys,
    home: tempfile::TempDir,
    service: RemapService,
}

fn install(root: &Path) {
    let pkg = root.join("usr/lib/python3.14/site-packages/inputremapper");
    std::fs::create_dir_all(pkg.join("injection/macros/tasks")).unwrap();
    std::fs::write(pkg.join("installation_info.py"), "VERSION = \"2.2.1\"\n").unwrap();
    std::fs::write(pkg.join("injection/macros/tasks/gesture.py"), "").unwrap();
}

fn env(addr: &str, fake_sys: FakeSys) -> Env {
    let home = tempfile::tempdir().unwrap();
    install(home.path());
    let service = RemapService::with_config(RemapConfig {
        store: Ok(RemapStore::new(home.path().join("tuxrazer/remaps"))),
        ir_dir: Ok(IrConfigDir::new(home.path().join("input-remapper-2"))),
        sysfs: Sysfs::new(fake_sys.root()),
        install_root: home.path().to_path_buf(),
        path_env: None,
        client: ControlClient::with_address(addr).with_timeouts(SHORT, SHORT),
        device_mode: DeviceModeClient::with_address(addr).with_timeout(SHORT),
        layout_override: Some("es".into()),
    });
    Env {
        fake_sys,
        home,
        service,
    }
}

fn save(e: &Env, p: &RemapProfile) -> RemapProfile {
    e.service.save(p, None).unwrap()
}

#[test]
fn apply_with_dpi_inputs_sets_driver_mode_first_and_stop_restores_it() {
    with_private_bus(|addr| async move {
        let control = FakeControl::start(&addr).await;
        let razer = FakeRazer::start(&addr, &[COBRA_ID, DOCK_ID]).await;
        let e = env(&addr, FakeSys::desk_patched());
        let devs = devices_cobra();
        let cobra = find(&devs, COBRA_ID);

        // Reading the state reads the mode, and writes nothing.
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.driver_mode, Some(false));
        assert!(!st.preset_stale);
        assert!(razer.sets().is_empty());

        let p = save(
            &e,
            &profile("rhold", vec![binding("KEY_F24", keys(&["KEY_B"]))]),
        );
        let st = e.service.apply(&p, cobra, &devs).await.unwrap();
        assert_eq!(razer.sets(), [format!("{COBRA_ID} 3:0")]);
        assert_eq!(razer.mode(COBRA_ID), Some((3, 0)));
        assert_eq!(razer.mode(DOCK_ID), Some((0, 0)));
        // Set, then read back, then inject.
        let set = razer.first_seq("setDeviceMode").unwrap();
        let start = control.call("start_injecting").unwrap().seq;
        let get_after_set = razer
            .st()
            .calls
            .iter()
            .any(|c| c.member == "getDeviceMode" && c.seq > set && c.seq < start);
        assert!(set < start && get_after_set);
        assert_eq!(st.driver_mode, Some(true));
        assert_eq!(st.active_profile_id.as_deref(), Some("rhold"));
        assert_eq!(st.injection_state.as_deref(), Some("RUNNING"));
        assert!(!st.preset_stale);
        assert_eq!(st.dpi_cycle_note, None);
        // DPI click unassigned: TuxRazer cycles DPI from the hidraw node.
        assert_eq!(
            e.service.dpi_cycle_targets(),
            [DpiCycleTarget {
                device_id: COBRA_ID.into(),
                hidraw: e.fake_sys.root().join("dev/hidraw2"),
            }]
        );

        let st = e.service.stop(cobra, &devs).await.unwrap();
        assert_eq!(
            razer.sets(),
            [format!("{COBRA_ID} 3:0"), format!("{COBRA_ID} 0:0")]
        );
        assert_eq!(st.driver_mode, Some(false));
        assert_eq!(st.active_profile_id, None);
        assert!(e.service.dpi_cycle_targets().is_empty());

        // Stopping again (nothing applied by TuxRazer) leaves the mode alone.
        e.service.stop(cobra, &devs).await.unwrap();
        assert_eq!(razer.sets().len(), 2);

        // A later TuxRazer session (nothing remembered) still gives the
        // button back when the mouse was left in driver mode.
        e.service.apply(&p, cobra, &devs).await.unwrap();
        let later = env(&addr, FakeSys::desk_patched());
        later.service.stop(cobra, &devs).await.unwrap();
        assert_eq!(razer.mode(COBRA_ID), Some((0, 0)));
        assert_eq!(razer.sets().len(), 4);
    });
}

#[test]
fn profiles_without_dpi_inputs_never_touch_the_mode() {
    with_private_bus(|addr| async move {
        let _control = FakeControl::start(&addr).await;
        let razer = FakeRazer::start(&addr, &[COBRA_ID, DOCK_ID]).await;
        let e = env(&addr, FakeSys::desk_patched());
        let devs = devices_cobra();
        let cobra = find(&devs, COBRA_ID);
        let p = save(
            &e,
            &profile("rside", vec![binding("BTN_SIDE", keys(&["KEY_BACK"]))]),
        );
        e.service.apply(&p, cobra, &devs).await.unwrap();
        e.service.stop(cobra, &devs).await.unwrap();
        e.service.apply(&p, cobra, &devs).await.unwrap();
        assert!(!e.service.device_added(cobra, &devs).await.unwrap());
        e.service.delete(&p.id).await.unwrap();
        assert!(razer.sets().is_empty());
        assert!(e.service.dpi_cycle_targets().is_empty());

        // A device without DPI inputs is not even asked for its mode.
        let calls = razer.st().calls.len();
        let e = env(&addr, FakeSys::desk());
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert_eq!(st.driver_mode, None);
        assert_eq!(razer.st().calls.len(), calls);
    });
}

#[test]
fn switching_to_a_profile_without_dpi_inputs_restores_normal_mode() {
    with_private_bus(|addr| async move {
        let _control = FakeControl::start(&addr).await;
        let razer = FakeRazer::start(&addr, &[COBRA_ID, DOCK_ID]).await;
        let e = env(&addr, FakeSys::desk_patched());
        let devs = devices_cobra();
        let cobra = find(&devs, COBRA_ID);
        let dpi = save(
            &e,
            &profile(
                "rclick",
                vec![binding("KEY_F23", keys(&["KEY_LEFTCTRL", "KEY_C"]))],
            ),
        );
        let side = save(
            &e,
            &profile("rside", vec![binding("BTN_SIDE", keys(&["KEY_BACK"]))]),
        );
        e.service.apply(&dpi, cobra, &devs).await.unwrap();
        // DPI click bound: TuxRazer does not cycle DPI.
        assert!(e.service.dpi_cycle_targets().is_empty());
        let st = e.service.apply(&side, cobra, &devs).await.unwrap();
        assert_eq!(
            razer.sets(),
            [format!("{COBRA_ID} 3:0"), format!("{COBRA_ID} 0:0")]
        );
        assert_eq!(st.driver_mode, Some(false));
        // Stopping the second profile does not touch the mode again.
        e.service.stop(cobra, &devs).await.unwrap();
        assert_eq!(razer.sets().len(), 2);
    });
}

#[test]
fn re_added_device_gets_driver_mode_again_and_delete_restores_it() {
    with_private_bus(|addr| async move {
        let _control = FakeControl::start(&addr).await;
        let razer = FakeRazer::start(&addr, &[COBRA_ID, DOCK_ID]).await;
        let e = env(&addr, FakeSys::desk_patched());
        let devs = devices_cobra();
        let cobra = find(&devs, COBRA_ID);
        let p = save(
            &e,
            &profile("rgest", vec![binding("KEY_F24", hold_gesture())]),
        );
        e.service.apply(&p, cobra, &devs).await.unwrap();
        // The driver reloads and forgets the mode.
        razer.st().modes.insert(COBRA_ID.into(), (0, 0));
        // Other devices are not touched.
        assert!(
            !e.service
                .device_added(find(&devs, DOCK_ID), &devs)
                .await
                .unwrap()
        );
        assert!(e.service.device_added(cobra, &devs).await.unwrap());
        assert_eq!(razer.mode(COBRA_ID), Some((3, 0)));
        assert_eq!(razer.sets().len(), 2);

        e.service.delete(&p.id).await.unwrap();
        assert_eq!(razer.mode(COBRA_ID), Some((0, 0)));
        assert_eq!(razer.sets().last().unwrap(), &format!("{COBRA_ID} 0:0"));
        assert!(!e.service.device_added(cobra, &devs).await.unwrap());
    });
}

#[test]
fn driver_mode_failures_are_typed_and_nothing_is_left_behind() {
    with_private_bus(|addr| async move {
        let control = FakeControl::start(&addr).await;
        let razer = FakeRazer::start(&addr, &[COBRA_ID, DOCK_ID]).await;
        let e = env(&addr, FakeSys::desk_patched());
        let devs = devices_cobra();
        let cobra = find(&devs, COBRA_ID);
        let p = save(
            &e,
            &profile("rhold", vec![binding("KEY_F24", keys(&["KEY_B"]))]),
        );

        // The read-back does not match: refused before injecting.
        razer.st().ignore_set = true;
        let err = e.service.apply(&p, cobra, &devs).await.unwrap_err();
        assert_eq!(err.kind, ErrorKind::Internal);
        assert!(err.message.contains("driver mode"), "{}", err.message);
        assert!(control.call("start_injecting").is_none());
        razer.st().ignore_set = false;

        // OpenRazer refuses.
        razer.st().errors.insert(
            "setDeviceMode".into(),
            (
                "org.freedesktop.DBus.Error.AccessDenied".into(),
                "no".into(),
            ),
        );
        let err = e.service.apply(&p, cobra, &devs).await.unwrap_err();
        assert_eq!(err.kind, ErrorKind::PermissionDenied);
        assert!(control.call("start_injecting").is_none());
        razer.st().errors.clear();

        // input-remapper fails after the switch: back to normal mode.
        control.st().states = ["FAILED"].map(String::from).into();
        let err = e.service.apply(&p, cobra, &devs).await.unwrap_err();
        assert_eq!(err.kind, ErrorKind::Internal);
        assert_eq!(razer.mode(COBRA_ID), Some((0, 0)));
        assert_eq!(razer.sets().last().unwrap(), &format!("{COBRA_ID} 0:0"));
        assert!(e.service.dpi_cycle_targets().is_empty());
    });
}

#[test]
fn changed_node_capabilities_make_the_preset_stale() {
    with_private_bus(|addr| async move {
        let _control = FakeControl::start(&addr).await;
        let _razer = FakeRazer::start(&addr, &[COBRA_ID, DOCK_ID]).await;
        let e = env(&addr, FakeSys::desk_patched());
        let devs = devices_cobra();
        let cobra = find(&devs, COBRA_ID);
        let p = save(
            &e,
            &profile("rside", vec![binding("BTN_SIDE", keys(&["KEY_BACK"]))]),
        );
        e.service.apply(&p, cobra, &devs).await.unwrap();
        assert!(
            !e.service
                .device_state(cobra, &devs)
                .await
                .unwrap()
                .preset_stale
        );

        // A driver change alters interface 0's capabilities, so its
        // origin_hash; the applied preset no longer matches.
        let key = std::fs::read_dir(e.fake_sys.root().join("sys/class/input"))
            .unwrap()
            .flatten()
            .find(|d| d.file_name() == "event2")
            .map(|d| std::fs::canonicalize(d.path()).unwrap())
            .unwrap()
            .join("device/capabilities/key");
        std::fs::write(&key, "1f0000 0 100000 0 0\n").unwrap();
        let st = e.service.device_state(cobra, &devs).await.unwrap();
        assert!(st.preset_stale);
        assert_eq!(st.active_profile_id.as_deref(), Some("rside"));

        // Re-applying writes a matching preset.
        e.service.apply(&p, cobra, &devs).await.unwrap();
        assert!(
            !e.service
                .device_state(cobra, &devs)
                .await
                .unwrap()
                .preset_stale
        );

        // Editing the applied profile also needs a re-apply.
        let mut edited = p.clone();
        edited.bindings[0].action = keys(&["KEY_FORWARD"]);
        save(&e, &edited);
        assert!(
            e.service
                .device_state(cobra, &devs)
                .await
                .unwrap()
                .preset_stale
        );
        let _ = &e.home;
    });
}

#[test]
fn wired_cobra_notes_that_dpi_cannot_be_cycled() {
    with_private_bus(|addr| async move {
        let _control = FakeControl::start(&addr).await;
        let razer = FakeRazer::start(&addr, &[WIRED_COBRA_ID]).await;
        let e = env(&addr, wired_fake(Some(true)));
        let dev = wired_cobra_device();
        let all = vec![dev.clone()];
        let mut p = profile("rwired", vec![binding("KEY_F24", keys(&["KEY_B"]))]);
        p.device_id = WIRED_COBRA_ID.into();
        let p = save(&e, &p);
        let st = e.service.apply(&p, &dev, &all).await.unwrap();
        assert_eq!(razer.sets(), [format!("{WIRED_COBRA_ID} 3:0")]);
        assert_eq!(st.driver_mode, Some(true));
        assert!(st.dpi_cycle_note.unwrap().contains("wired"));
        assert!(e.service.dpi_cycle_targets().is_empty());
    });
}
