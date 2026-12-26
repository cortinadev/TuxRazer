// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 1: `OpenRazerProvider` against a fake `org.razer` service on a
//! private `dbus-daemon`. Never touches the user's session bus.
//!
//! Each test gets its own private bus; the provider and the fake daemon
//! connect to it by address (`OpenRazerProvider::with_address`).

mod support;

use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use std::time::{Duration, Instant};
use support::*;
use tuxrazer_core::*;

const GREEN: Rgb = Rgb { r: 0, g: 255, b: 0 };
const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };
const BLUE: Rgb = Rgb { r: 0, g: 0, b: 255 };

async fn next(s: &mut BoxStream<'static, DeviceEvent>, within: Duration) -> DeviceEvent {
    tokio::time::timeout(within, s.next())
        .await
        .expect("event in time")
        .expect("stream open")
}

async fn two_devices() -> FakeRazer {
    FakeRazer::start(vec![
        (HUNTSMAN_SERIAL, FakeDevice::huntsman()),
        (DOCK_SERIAL, FakeDevice::dock()),
    ])
    .await
}

fn find<'a>(devs: &'a [Device], id: &str) -> &'a Device {
    devs.iter().find(|d| d.id == id).expect("device listed")
}

#[test]
fn enumeration_and_capability_mapping() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let p = provider();
        let status = p.status().await;
        assert!(status.available, "{status:?}");
        assert_eq!(status.version.as_deref(), Some("3.12.5"));
        assert_eq!(status.backend, "openrazer");

        let devs = p.list_devices().await.unwrap();
        assert_eq!(
            devs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
            vec![HUNTSMAN_SERIAL, DOCK_SERIAL],
            "daemon order is kept"
        );
        let h = find(&devs, HUNTSMAN_SERIAL);
        assert_eq!(h.name, "Razer Huntsman V2 Tenkeyless");
        assert_eq!(h.kind, DeviceKind::Keyboard);
        assert_eq!(
            h.vid_pid,
            Some(VidPid {
                vid: 0x1532,
                pid: 0x026b
            })
        );
        assert_eq!(h.firmware.as_deref(), Some("v1.02"));
        assert_eq!(h.backend, "openrazer");
        let c = &h.capabilities;
        assert_eq!(c.dpi, None);
        assert_eq!(c.poll_rates, vec![125, 250, 500, 1000, 2000, 4000, 8000]);
        assert!(!c.battery && !c.charging_status);
        assert_eq!(c.idle_time, None);
        assert_eq!(c.lighting.len(), 1);
        assert_eq!(c.lighting[0].zone, LightingZone::Main);
        assert!(c.lighting[0].brightness);
        assert_eq!(c.lighting[0].effects.len(), 11);

        let d = find(&devs, DOCK_SERIAL);
        assert_eq!(d.kind, DeviceKind::Accessory);
        assert!(d.capabilities.poll_rates.is_empty());
        assert_eq!(
            d.capabilities.lighting[0].effects,
            vec![
                EffectKind::None,
                EffectKind::Static,
                EffectKind::Spectrum,
                EffectKind::Wave,
                EffectKind::BreathSingle,
                EffectKind::BreathDual,
                EffectKind::BreathRandom,
            ]
        );
        // Enumeration is read-only.
        let writes: Vec<_> = fake
            .members()
            .into_iter()
            .filter(|m| m.starts_with("set") || m == "restoreLastEffect")
            .collect();
        assert!(writes.is_empty(), "enumeration wrote: {writes:?}");
        // A second listing reuses the cache (no new Introspect).
        let n = fake.calls("Introspect").len();
        p.list_devices().await.unwrap();
        assert_eq!(fake.calls("Introspect").len(), n);
    });
}

#[test]
fn bad_serials_and_broken_devices_are_skipped() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        {
            let mut st = fake.st();
            st.order.insert(0, "../../evil".into());
            st.order.insert(1, "has space".into());
            st.order.push("XX0000000000009".into()); // no object behind it
        }
        let p = provider();
        let devs = p.list_devices().await.unwrap();
        let ids: Vec<_> = devs.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, vec![HUNTSMAN_SERIAL, DOCK_SERIAL]);
        // The bad serials never reached the bus as object paths.
        assert!(
            fake.st()
                .calls
                .iter()
                .all(|c| !c.path.contains("evil") && !c.path.contains("space"))
        );
    });
}

#[test]
fn reads_map_to_device_state() {
    with_private_bus(|| async {
        let _fake = FakeRazer::start(vec![
            (HUNTSMAN_SERIAL, FakeDevice::huntsman()),
            (DOCK_SERIAL, FakeDevice::dock()),
            (MOUSE_SERIAL, FakeDevice::mouse()),
        ])
        .await;
        let p = provider();
        let h = p.device_state(HUNTSMAN_SERIAL).await.unwrap();
        assert_eq!(h.poll_rate, Some(1000));
        assert_eq!(h.lighting.len(), 1);
        let z = &h.lighting[0];
        assert!((z.brightness.unwrap() - 62.745).abs() < 0.01);
        assert_eq!(z.effect, Some(Effect::Static { color: GREEN }));
        assert_eq!(h.dpi, None);
        assert_eq!(h.battery, None);

        let d = p.device_state(DOCK_SERIAL).await.unwrap();
        assert_eq!(d.lighting[0].effect, Some(Effect::Spectrum));
        assert_eq!(d.lighting[0].brightness, Some(100.0));

        let m = p.device_state(MOUSE_SERIAL).await.unwrap();
        assert_eq!(m.dpi, Some(Dpi { x: 1600, y: 1600 }));
        assert_eq!(
            m.dpi_stages,
            Some(DpiStages {
                active: 2,
                stages: vec![
                    Dpi { x: 800, y: 800 },
                    Dpi { x: 1600, y: 1600 },
                    Dpi { x: 3200, y: 3200 }
                ]
            })
        );
        assert_eq!(
            m.battery,
            Some(BatteryState {
                percent: 77.5,
                charging: Some(true)
            })
        );
        assert_eq!(m.idle_time, Some(300));
        assert_eq!(m.low_battery_threshold, Some(10));
        let logo = m
            .lighting
            .iter()
            .find(|z| z.zone == LightingZone::Logo)
            .unwrap();
        assert_eq!(logo.brightness, Some(50.0));
        assert_eq!(
            logo.effect,
            Some(Effect::Wave {
                direction: WaveDirection::Left
            })
        );
        let dev = p
            .list_devices()
            .await
            .unwrap()
            .into_iter()
            .find(|d| d.id == MOUSE_SERIAL)
            .unwrap();
        let dc = dev.capabilities.dpi.unwrap();
        assert_eq!((dc.min, dc.max, dc.max_stages), (100, 26000, Some(5)));
        assert_eq!(dev.capabilities.poll_rates, vec![125, 500, 1000]);
    });
}

/// OpenRazer declares `getDPIStages` with `out_signature="(ya(qq))"`: one
/// struct argument. The provider deserializes the body as two arguments
/// (`ya(qq)`). This checks the struct form a real daemon sends.
#[test]
fn dpi_stages_struct_reply() {
    with_private_bus(|| async {
        let mut mouse = FakeDevice::mouse();
        mouse.reads.insert(
            "getDPIStages".into(),
            R::StagesStruct(1, vec![(400, 400), (800, 800)]),
        );
        let _fake = FakeRazer::start(vec![(MOUSE_SERIAL, mouse)]).await;
        let p = provider();
        let m = p.device_state(MOUSE_SERIAL).await.unwrap();
        assert_eq!(m.dpi, Some(Dpi { x: 1600, y: 1600 }));
        assert_eq!(
            m.dpi_stages,
            Some(DpiStages {
                active: 1,
                stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 800, y: 800 }]
            }),
            "struct-form getDPIStages reply was not understood"
        );
    });
}

/// The fast DPI poll calls only the two DPI getters.
#[test]
fn dpi_reading_reads_only_dpi() {
    with_private_bus(|| async {
        let mut mouse = FakeDevice::mouse();
        mouse.reads.insert(
            "getDPIStages".into(),
            R::StagesStruct(2, vec![(400, 400), (800, 800)]),
        );
        let fake = FakeRazer::start(vec![(MOUSE_SERIAL, mouse)]).await;
        let p = provider();
        let full = p.device_state(MOUSE_SERIAL).await.unwrap();
        fake.clear_calls();
        let d = p.dpi_reading(MOUSE_SERIAL).await.unwrap();
        assert_eq!(d, DpiReading::of(&full));
        assert_eq!(d.stages.unwrap().active, 2);
        assert_eq!(fake.members(), vec!["getDPI", "getDPIStages"]);
    });
}

#[test]
fn writes_call_the_right_method_with_the_right_args() {
    with_private_bus(|| async {
        let fake = FakeRazer::start(vec![
            (HUNTSMAN_SERIAL, FakeDevice::huntsman()),
            (MOUSE_SERIAL, FakeDevice::mouse()),
        ])
        .await;
        let p = provider();
        let h = HUNTSMAN_SERIAL;
        let main = |effect| SettingChange::Effect {
            zone: LightingZone::Main,
            effect,
        };

        macro_rules! check {
            ($id:expr, $change:expr, $iface:expr, $member:expr, $ty:ty, $expected:expr) => {{
                let before = fake.st().calls.len();
                p.apply($id, &$change).await.unwrap();
                let new_calls: Vec<Call> = fake.st().calls[before..].to_vec();
                let members: Vec<String> = new_calls.iter().map(|c| c.member.clone()).collect();
                let calls: Vec<&Call> = new_calls.iter().filter(|c| c.member == $member).collect();
                assert_eq!(calls.len(), 1, "{} calls: {:?}", $member, members);
                let c = calls[0];
                assert_eq!(c.iface, $iface);
                assert_eq!(c.path, format!("/org/razer/device/{}", $id));
                let got: $ty = c.msg.body().deserialize().unwrap();
                assert_eq!(got, $expected, "{}", $member);
                let writes: Vec<_> = members
                    .into_iter()
                    .filter(|m| m.starts_with("set"))
                    .collect();
                assert_eq!(writes, vec![$member.to_string()], "exactly one write");
            }};
        }

        check!(
            h,
            SettingChange::Brightness {
                zone: LightingZone::Main,
                value: 40.0
            },
            "razer.device.lighting.brightness",
            "setBrightness",
            f64,
            40.0
        );
        check!(
            h,
            main(Effect::Static { color: RED }),
            "razer.device.lighting.chroma",
            "setStatic",
            (u8, u8, u8),
            (255, 0, 0)
        );
        check!(
            h,
            main(Effect::Wave {
                direction: WaveDirection::Left
            }),
            "razer.device.lighting.chroma",
            "setWave",
            i32,
            2
        );
        check!(
            h,
            main(Effect::Wave {
                direction: WaveDirection::Right
            }),
            "razer.device.lighting.chroma",
            "setWave",
            i32,
            1
        );
        check!(
            h,
            main(Effect::Reactive {
                color: BLUE,
                speed: 3
            }),
            "razer.device.lighting.chroma",
            "setReactive",
            (u8, u8, u8, u8),
            (0, 0, 255, 3)
        );
        check!(
            h,
            main(Effect::BreathDual {
                color1: RED,
                color2: BLUE
            }),
            "razer.device.lighting.chroma",
            "setBreathDual",
            (u8, u8, u8, u8, u8, u8),
            (255, 0, 0, 0, 0, 255)
        );
        check!(
            h,
            main(Effect::StarlightDual {
                color1: RED,
                color2: GREEN,
                speed: 2
            }),
            "razer.device.lighting.chroma",
            "setStarlightDual",
            (u8, u8, u8, u8, u8, u8, u8),
            (255, 0, 0, 0, 255, 0, 2)
        );
        check!(
            h,
            main(Effect::StarlightRandom { speed: 1 }),
            "razer.device.lighting.chroma",
            "setStarlightRandom",
            u8,
            1
        );
        check!(
            h,
            main(Effect::Spectrum),
            "razer.device.lighting.chroma",
            "setSpectrum",
            (),
            ()
        );
        check!(
            h,
            main(Effect::None),
            "razer.device.lighting.chroma",
            "setNone",
            (),
            ()
        );
        check!(
            h,
            SettingChange::PollRate { hz: 500 },
            "razer.device.misc",
            "setPollRate",
            u16,
            500
        );

        let m = MOUSE_SERIAL;
        check!(
            m,
            SettingChange::Dpi {
                dpi: Dpi { x: 800, y: 1200 }
            },
            "razer.device.dpi",
            "setDPI",
            (u16, u16),
            (800, 1200)
        );
        check!(
            m,
            SettingChange::DpiStages {
                stages: DpiStages {
                    active: 2,
                    stages: vec![Dpi { x: 400, y: 400 }, Dpi { x: 1600, y: 1600 }]
                }
            },
            "razer.device.dpi",
            "setDPIStages",
            (u8, Vec<(u16, u16)>),
            (2, vec![(400, 400), (1600, 1600)])
        );
        check!(
            m,
            SettingChange::IdleTime { seconds: 600 },
            "razer.device.power",
            "setIdleTime",
            u16,
            600
        );
        check!(
            m,
            SettingChange::LowBatteryThreshold { percent: 15 },
            "razer.device.power",
            "setLowBatteryThreshold",
            u8,
            15
        );
        check!(
            m,
            SettingChange::Brightness {
                zone: LightingZone::Logo,
                value: 12.5
            },
            "razer.device.lighting.logo",
            "setLogoBrightness",
            f64,
            12.5
        );
        check!(
            m,
            SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: Effect::Static { color: BLUE }
            },
            "razer.device.lighting.logo",
            "setLogoStatic",
            (u8, u8, u8),
            (0, 0, 255)
        );
        // Check the body signatures too (the daemon is strict about them).
        // (zbus shows a multi-argument body as a struct; the wire form has no
        // outer parentheses.)
        let sig = |m: &str| {
            fake.calls(m)[0]
                .msg
                .body()
                .signature()
                .to_string_no_parens()
        };
        assert_eq!(sig("setLogoStatic"), "yyy");
        assert_eq!(sig("setDPIStages"), "ya(qq)");
        assert_eq!(sig("setDPI"), "qq");
        assert_eq!(sig("setLowBatteryThreshold"), "y");
        assert_eq!(sig("setIdleTime"), "q");
    });
}

#[test]
fn invalid_or_unsupported_writes_never_reach_the_bus() {
    with_private_bus(|| async {
        let fake = FakeRazer::start(vec![
            (HUNTSMAN_SERIAL, FakeDevice::huntsman()),
            (DOCK_SERIAL, FakeDevice::dock()),
        ])
        .await;
        let p = provider();
        p.list_devices().await.unwrap();
        fake.clear_calls();
        let cases = [
            (
                HUNTSMAN_SERIAL,
                SettingChange::Brightness {
                    zone: LightingZone::Main,
                    value: f64::NAN,
                },
                ErrorKind::Invalid,
            ),
            (
                HUNTSMAN_SERIAL,
                SettingChange::Brightness {
                    zone: LightingZone::Main,
                    value: 100.0001,
                },
                ErrorKind::Invalid,
            ),
            (
                HUNTSMAN_SERIAL,
                SettingChange::PollRate { hz: 333 },
                ErrorKind::Invalid,
            ),
            (
                HUNTSMAN_SERIAL,
                SettingChange::Dpi {
                    dpi: Dpi { x: 800, y: 800 },
                },
                ErrorKind::Unsupported,
            ),
            (
                DOCK_SERIAL,
                SettingChange::PollRate { hz: 1000 },
                ErrorKind::Unsupported,
            ),
            (
                DOCK_SERIAL,
                SettingChange::Effect {
                    zone: LightingZone::Main,
                    effect: Effect::Reactive {
                        color: RED,
                        speed: 1,
                    },
                },
                ErrorKind::Unsupported,
            ),
            (
                HUNTSMAN_SERIAL,
                SettingChange::Effect {
                    zone: LightingZone::Main,
                    effect: Effect::Reactive {
                        color: RED,
                        speed: 9,
                    },
                },
                ErrorKind::Invalid,
            ),
        ];
        for (id, change, kind) in cases {
            let e = p.apply(id, &change).await.unwrap_err();
            assert_eq!(e.kind, kind, "{change:?}");
        }
        let writes: Vec<_> = fake
            .members()
            .into_iter()
            .filter(|m| m.starts_with("set"))
            .collect();
        assert!(writes.is_empty(), "{writes:?}");
    });
}

#[test]
fn daemon_errors_are_mapped_and_tracebacks_kept_out_of_message() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let p = provider();
        p.list_devices().await.unwrap();
        let change = SettingChange::Brightness {
            zone: LightingZone::Main,
            value: 30.0,
        };
        let cases = [
            (
                "org.freedesktop.DBus.Python.PermissionError",
                ErrorKind::PermissionDenied,
            ),
            (
                "org.freedesktop.DBus.Python.TimeoutError",
                ErrorKind::Timeout,
            ),
            (
                "org.freedesktop.DBus.Error.UnknownMethod",
                ErrorKind::Disconnected,
            ),
            (
                "org.freedesktop.DBus.Error.UnknownObject",
                ErrorKind::Disconnected,
            ),
            (
                "org.freedesktop.DBus.Python.RuntimeError",
                ErrorKind::Invalid,
            ),
            ("org.freedesktop.DBus.Python.ValueError", ErrorKind::Invalid),
            ("org.freedesktop.DBus.Python.OSError", ErrorKind::Io),
            (
                "org.freedesktop.DBus.Error.AccessDenied",
                ErrorKind::PermissionDenied,
            ),
            ("org.freedesktop.DBus.Python.KeyError", ErrorKind::Internal),
        ];
        for (name, kind) in cases {
            fake.fail("setBrightness", name, PY_TRACEBACK);
            let e = p.apply(HUNTSMAN_SERIAL, &change).await.unwrap_err();
            assert_eq!(e.kind, kind, "{name}");
            assert!(!e.message.contains("Traceback"), "{name}: {}", e.message);
            assert!(!e.message.contains("/sys/"), "{name}: {}", e.message);
            let detail = e.detail.expect("raw error kept in detail");
            assert!(detail.contains(name) && detail.contains("Traceback"));
        }
        // Huge tracebacks are truncated in detail.
        fake.fail(
            "setBrightness",
            "org.freedesktop.DBus.Python.PermissionError",
            &"x".repeat(100_000),
        );
        let e = p.apply(HUNTSMAN_SERIAL, &change).await.unwrap_err();
        assert!(e.detail.unwrap().len() <= 4096 + 4);
        // The provider keeps working after errors.
        fake.st().errors.clear();
        p.apply(HUNTSMAN_SERIAL, &change).await.unwrap();
    });
}

#[test]
fn read_failures() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let p = provider();
        p.list_devices().await.unwrap();

        // One getter failing: best effort, the rest is still read.
        fake.fail(
            "getEffect",
            "org.freedesktop.DBus.Python.OSError",
            PY_TRACEBACK,
        );
        let st = p.device_state(HUNTSMAN_SERIAL).await.unwrap();
        assert_eq!(st.poll_rate, Some(1000));
        assert_eq!(st.lighting[0].effect, None);
        assert!(st.lighting[0].brightness.is_some());

        // Everything failing with PermissionError surfaces the error.
        for m in ["getPollRate", "getBrightness", "getEffect"] {
            fake.fail(
                m,
                "org.freedesktop.DBus.Python.PermissionError",
                PY_TRACEBACK,
            );
        }
        let e = p.device_state(HUNTSMAN_SERIAL).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::PermissionDenied);
        assert!(!e.message.contains("Traceback"));

        // Device not acknowledging (TimeoutError, e.g. asleep): reading stops
        // after the first failure instead of paying one timeout per getter.
        fake.st().errors.clear();
        fake.fail(
            "getPollRate",
            "org.freedesktop.DBus.Python.TimeoutError",
            "[Errno 110] Connection timed out",
        );
        fake.clear_calls();
        let e = p.device_state(HUNTSMAN_SERIAL).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Timeout);
        assert!(e.message.contains("did not acknowledge"), "{}", e.message);
        assert!(e.detail.unwrap().contains("[Errno 110]"));
        let reads: Vec<_> = fake
            .members()
            .into_iter()
            .filter(|m| m.starts_with("get"))
            .collect();
        assert_eq!(reads, vec!["getPollRate".to_string()]);
    });
}

#[test]
fn daemon_absent_then_started() {
    with_private_bus(|| async {
        let p = provider();
        let t = Instant::now();
        let e = p.list_devices().await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::BackendUnavailable, "{e:?}");
        assert!(!e.message.contains("org.freedesktop"), "{}", e.message);
        let s = p.status().await;
        assert!(!s.available);
        assert!(s.detail.is_some());
        assert_eq!(
            p.device_state(HUNTSMAN_SERIAL).await.unwrap_err().kind,
            ErrorKind::BackendUnavailable
        );
        assert_eq!(
            p.apply(HUNTSMAN_SERIAL, &SettingChange::PollRate { hz: 500 })
                .await
                .unwrap_err()
                .kind,
            ErrorKind::BackendUnavailable
        );
        assert!(t.elapsed() < Duration::from_secs(2), "fast failure");
        // The daemon appears later: the same provider recovers.
        let _fake = two_devices().await;
        assert_eq!(p.list_devices().await.unwrap().len(), 2);
        assert!(p.status().await.available);
    });
}

/// Applies a write whose reply takes 8 s (CALL_TIMEOUT is 5 s). Returns the
/// error, how long it took, and how long the next (fast) call took.
async fn slow_write() -> (TuxError, Duration, Duration) {
    let fake = two_devices().await;
    let p = provider();
    p.list_devices().await.unwrap();
    fake.delay("setBrightness", Duration::from_secs(8));
    let t = Instant::now();
    let e = p
        .apply(
            HUNTSMAN_SERIAL,
            &SettingChange::Brightness {
                zone: LightingZone::Main,
                value: 20.0,
            },
        )
        .await
        .unwrap_err();
    let took = t.elapsed();
    fake.st().delays.clear();
    let t = Instant::now();
    p.device_state(HUNTSMAN_SERIAL).await.unwrap();
    (e, took, t.elapsed())
}

/// The call is cut off after ~5 s and the provider recovers.
#[test]
fn slow_reply_is_cut_off_and_provider_recovers() {
    with_private_bus(|| async {
        let (e, took, next) = slow_write().await;
        assert!(
            matches!(e.kind, ErrorKind::Timeout | ErrorKind::BackendUnavailable),
            "{e:?}"
        );
        assert!(
            took >= Duration::from_millis(4500) && took < Duration::from_secs(7),
            "{took:?}"
        );
        assert!(next < Duration::from_secs(2), "{next:?}");
    });
}

/// Fixed after QA round 1: zbus's `method_timeout` used to fire first and
/// the slow reply came back as `BackendUnavailable` with the connection
/// dropped.
#[test]
fn slow_reply_is_reported_as_timeout() {
    with_private_bus(|| async {
        let (e, _, _) = slow_write().await;
        assert_eq!(e.kind, ErrorKind::Timeout, "{e:?}");
    });
}

/// Waits until the watcher has seeded its device list (first getDevices
/// after `events()`).
async fn wait_seeded(fake: &FakeRazer, before: usize) {
    fake.wait_for_call("getDevices", before + 1, Duration::from_secs(5))
        .await;
    // Let refresh finish introspecting.
    tokio::time::sleep(Duration::from_millis(300)).await;
}

#[test]
fn device_added_and_removed_signals() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let p = provider();
        let mut ev = p.events();
        wait_seeded(&fake, 0).await;

        fake.plug(MOUSE_SERIAL, FakeDevice::mouse()).await;
        match next(&mut ev, Duration::from_secs(5)).await {
            DeviceEvent::Added { device } => {
                assert_eq!(device.id, MOUSE_SERIAL);
                assert_eq!(device.kind, DeviceKind::Mouse);
                assert!(device.capabilities.dpi.is_some());
            }
            e => panic!("{e:?}"),
        }
        fake.unplug(DOCK_SERIAL).await;
        assert_eq!(
            next(&mut ev, Duration::from_secs(5)).await,
            DeviceEvent::Removed {
                id: DOCK_SERIAL.into()
            }
        );
        let ids: Vec<_> = p
            .list_devices()
            .await
            .unwrap()
            .into_iter()
            .map(|d| d.id)
            .collect();
        assert_eq!(ids, vec![HUNTSMAN_SERIAL, MOUSE_SERIAL]);
        // No spurious extra events.
        assert!(
            tokio::time::timeout(Duration::from_millis(300), ev.next())
                .await
                .is_err()
        );
    });
}

/// QA round 2 bug 6: a docked mouse listed before its dock had no parent;
/// when the dock shows up, the changed mouse is emitted again as `Added`
/// (the UI replaces it in place), and nothing is emitted for unchanged ones.
#[test]
fn changed_devices_are_emitted_again() {
    with_private_bus(|| async {
        let fake = FakeRazer::start(vec![
            (HUNTSMAN_SERIAL, FakeDevice::huntsman()),
            (MOUSE_SERIAL, FakeDevice::docked_mouse()),
        ])
        .await;
        let p = provider();
        let before = find(&p.list_devices().await.unwrap(), MOUSE_SERIAL).clone();
        assert_eq!(before.parent_id, None);
        let mut ev = p.events();
        wait_seeded(&fake, 1).await;

        fake.plug(DOCK_SERIAL, FakeDevice::dock()).await;
        let mut added = Vec::new();
        for _ in 0..2 {
            match next(&mut ev, Duration::from_secs(5)).await {
                DeviceEvent::Added { device } => added.push(device),
                e => panic!("unexpected {e:?}"),
            }
        }
        added.sort_by(|a, b| a.id.cmp(&b.id));
        let ids: Vec<_> = added.iter().map(|d| d.id.as_str()).collect();
        let mut want = vec![DOCK_SERIAL, MOUSE_SERIAL];
        want.sort();
        assert_eq!(ids, want);
        let mouse = added.iter().find(|d| d.id == MOUSE_SERIAL).unwrap();
        assert_eq!(mouse.parent_id.as_deref(), Some(DOCK_SERIAL));
        // The Huntsman did not change: no event for it.
        assert!(
            tokio::time::timeout(Duration::from_millis(300), ev.next())
                .await
                .is_err()
        );
    });
}

#[test]
fn name_owner_changed_gives_backend_down_then_up() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let state = fake.state.clone();
        let p = provider();
        let mut ev = p.events();
        wait_seeded(&fake, 0).await;

        fake.stop().await;
        let mut removed = Vec::new();
        loop {
            match next(&mut ev, Duration::from_secs(5)).await {
                DeviceEvent::Removed { id } => removed.push(id),
                DeviceEvent::BackendDown { status } => {
                    assert!(!status.available);
                    assert!(status.detail.is_some());
                    break;
                }
                e => panic!("unexpected {e:?}"),
            }
        }
        removed.sort();
        assert_eq!(removed, vec![HUNTSMAN_SERIAL, DOCK_SERIAL]);
        assert_eq!(
            p.list_devices().await.unwrap_err().kind,
            ErrorKind::BackendUnavailable
        );

        // Daemon comes back (same devices).
        state.lock().unwrap().calls.clear();
        let fake2 = FakeRazer::start_with_state(state).await;
        match next(&mut ev, Duration::from_secs(5)).await {
            DeviceEvent::BackendUp { status } => {
                assert!(status.available);
                assert_eq!(status.version.as_deref(), Some("3.12.5"));
            }
            e => panic!("unexpected {e:?}"),
        }
        let mut added = Vec::new();
        for _ in 0..2 {
            match next(&mut ev, Duration::from_secs(5)).await {
                DeviceEvent::Added { device } => added.push(device.id),
                e => panic!("unexpected {e:?}"),
            }
        }
        added.sort();
        assert_eq!(added, vec![HUNTSMAN_SERIAL, DOCK_SERIAL]);
        // Re-enumeration re-introspected (cache was dropped on BackendDown).
        assert!(!fake2.calls("Introspect").is_empty());
        p.device_state(HUNTSMAN_SERIAL).await.unwrap();
    });
}

#[test]
fn events_stream_is_shared_by_clones_and_watcher_starts_once() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let p = provider();
        let mut a = p.events();
        let mut b = p.clone().events();
        wait_seeded(&fake, 0).await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        // One watcher => one seeding getDevices.
        assert_eq!(fake.calls("getDevices").len(), 1, "{:?}", fake.members());
        fake.plug(MOUSE_SERIAL, FakeDevice::mouse()).await;
        for s in [&mut a, &mut b] {
            assert!(matches!(
                next(s, Duration::from_secs(5)).await,
                DeviceEvent::Added { .. }
            ));
        }
    });
}

/// A device unplugged without the watcher running: the provider's cache
/// still holds it, so a write reaches the bus and returns `Disconnected`
/// (UnknownObject). After a refresh it is still `Disconnected` (it was seen
/// before), matching the mock; `NotFound` is only for ids never seen.
#[test]
fn stale_cache_after_unplug() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let p = provider();
        p.list_devices().await.unwrap();
        fake.unplug(DOCK_SERIAL).await;
        let change = SettingChange::Brightness {
            zone: LightingZone::Main,
            value: 10.0,
        };
        let e = p.apply(DOCK_SERIAL, &change).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Disconnected);
        p.list_devices().await.unwrap();
        let e = p.apply(DOCK_SERIAL, &change).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Disconnected);
        let e = p.apply("XX9999999999999", &change).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
    });
}

/// At startup the UI's `list_devices` and the watcher's seeding run at the
/// same time; each device must still be introspected only once.
#[test]
fn concurrent_enumeration_introspects_each_device_once() {
    with_private_bus(|| async {
        let fake = two_devices().await;
        let p = provider();
        let _ev = p.events();
        let q = p.clone();
        let (a, b) = tokio::join!(p.list_devices(), q.list_devices());
        assert_eq!(a.unwrap().len(), 2);
        assert_eq!(b.unwrap().len(), 2);
        wait_seeded(&fake, 0).await;
        assert_eq!(fake.calls("Introspect").len(), 2, "{:?}", fake.members());
    });
}

/// Writes a fake razeraccessory node for the dock with the given `paired_pid`.
fn fake_sysfs(paired_pid: Option<&str>) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let node = tmp
        .path()
        .join("bus/hid/drivers/razeraccessory/0003:1532:00A4.0007");
    std::fs::create_dir_all(&node).unwrap();
    if let Some(v) = paired_pid {
        std::fs::write(node.join("paired_pid"), v).unwrap();
        std::fs::write(node.join("paired_slots"), "1:1:00db 2:0:ffff\n").unwrap();
    }
    tmp
}

async fn docked_setup() -> FakeRazer {
    FakeRazer::start(vec![
        (HUNTSMAN_SERIAL, FakeDevice::huntsman()),
        (DOCK_SERIAL, FakeDevice::dock()),
        (MOUSE_SERIAL, FakeDevice::docked_mouse()),
    ])
    .await
}

#[test]
fn docked_mouse_links_to_dock_and_reports_paired_pid() {
    with_private_bus(|| async {
        let _fake = docked_setup().await;
        let sysfs = fake_sysfs(Some("00db\n"));
        let p = provider_with_sysfs(sysfs.path());
        for _ in 0..2 {
            // Twice: cached entries must be re-linked from reported values.
            let devs = p.list_devices().await.unwrap();
            let m = find(&devs, MOUSE_SERIAL);
            assert_eq!(m.connection, ConnectionKind::Docked);
            assert_eq!(m.parent_id.as_deref(), Some(DOCK_SERIAL));
            assert_eq!(
                m.vid_pid,
                Some(VidPid {
                    vid: 0x1532,
                    pid: 0x00db
                })
            );
            let d = find(&devs, DOCK_SERIAL);
            assert_eq!(
                d.vid_pid,
                Some(VidPid {
                    vid: 0x1532,
                    pid: 0x00a4
                })
            );
            assert_eq!(d.parent_id, None);
            let h = find(&devs, HUNTSMAN_SERIAL);
            assert_eq!(h.connection, ConnectionKind::Unknown);
            assert_eq!(h.parent_id, None);
        }
    });
}

#[test]
fn docked_mouse_without_readable_paired_pid_has_no_vid_pid() {
    with_private_bus(|| async {
        let _fake = docked_setup().await;
        for sysfs in [
            fake_sysfs(Some("ffff\n")),
            fake_sysfs(Some("zz")),
            fake_sysfs(None),
        ] {
            let p = provider_with_sysfs(sysfs.path());
            let devs = p.list_devices().await.unwrap();
            let m = find(&devs, MOUSE_SERIAL);
            assert_eq!(m.parent_id.as_deref(), Some(DOCK_SERIAL));
            assert_eq!(m.vid_pid, None, "the dock's PID would be misleading");
        }
    });
}

struct StuckSource;

impl tuxrazer_openrazer::topology::PairedPidSource for StuckSource {
    fn paired_pid(&self, _: VidPid) -> Option<u16> {
        std::thread::sleep(Duration::from_secs(3));
        Some(0x00db)
    }
}

#[test]
fn stuck_sysfs_read_does_not_block_enumeration() {
    with_private_bus(|| async {
        let _fake = docked_setup().await;
        let p = provider_with_source(std::sync::Arc::new(StuckSource));
        let t = Instant::now();
        let devs = p.list_devices().await.unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(find(&devs, MOUSE_SERIAL).vid_pid, None);
        // While the first read is still stuck, no new one is started.
        let t = Instant::now();
        p.list_devices().await.unwrap();
        assert!(
            t.elapsed() < Duration::from_millis(400),
            "{:?}",
            t.elapsed()
        );
    });
}

/// `getDeviceImage` is a local D-Bus read; a device whose introspection lacks
/// it, or whose read fails, has no image.
#[test]
fn device_image_url_is_read_when_exposed() {
    with_private_bus(|| async {
        let fake = FakeRazer::start(vec![
            (HUNTSMAN_SERIAL, FakeDevice::huntsman()),
            (DOCK_SERIAL, FakeDevice::dock()),
            (MOUSE_SERIAL, FakeDevice::mouse()),
        ])
        .await;
        let p = provider();
        assert_eq!(
            p.device_image_url(HUNTSMAN_SERIAL)
                .await
                .unwrap()
                .as_deref(),
            Some(HUNTSMAN_IMAGE)
        );
        // The dock fixture lists the method but the fake has no value: the
        // failed read is `None`, not an error.
        assert_eq!(p.device_image_url(DOCK_SERIAL).await.unwrap(), None);
        // The synthetic mouse does not list the method: never called.
        assert_eq!(p.device_image_url(MOUSE_SERIAL).await.unwrap(), None);
        assert!(
            fake.calls("getDeviceImage")
                .iter()
                .all(|c| !c.path.ends_with(MOUSE_SERIAL))
        );
        assert!(p.device_image_url("bad id").await.is_err());
    });
}
