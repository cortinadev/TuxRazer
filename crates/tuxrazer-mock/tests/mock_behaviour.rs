// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 1: mock provider events, disconnect semantics and concurrency.

use futures_core::stream::BoxStream;
use futures_util::StreamExt;
use std::sync::Arc;
use std::time::Duration;
use tuxrazer_core::*;
use tuxrazer_mock::{MockProvider, fixtures};

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

async fn next(s: &mut BoxStream<'static, DeviceEvent>) -> DeviceEvent {
    tokio::time::timeout(Duration::from_secs(1), s.next())
        .await
        .expect("event within 1s")
        .expect("stream open")
}

async fn assert_quiet(s: &mut BoxStream<'static, DeviceEvent>) {
    if let Ok(ev) = tokio::time::timeout(Duration::from_millis(50), s.next()).await {
        panic!("unexpected event: {ev:?}");
    }
}

#[tokio::test]
async fn events_for_connect_disconnect_and_backend_toggle() {
    let p = MockProvider::new();
    let mut a = p.events();
    let mut b = p.clone().events(); // clones share the channel

    p.disconnect(fixtures::HUNTSMAN_ID);
    p.connect(fixtures::huntsman_v2_tkl());
    p.set_backend_available(false);
    p.set_backend_available(true);

    for s in [&mut a, &mut b] {
        assert_eq!(
            next(s).await,
            DeviceEvent::Removed {
                id: fixtures::HUNTSMAN_ID.into()
            }
        );
        match next(s).await {
            DeviceEvent::Added { device } => {
                assert_eq!(device.id, fixtures::HUNTSMAN_ID);
                assert_eq!(device.backend, "mock");
            }
            e => panic!("{e:?}"),
        }
        match next(s).await {
            DeviceEvent::BackendDown { status } => {
                assert!(!status.available);
                assert_eq!(status.backend, "mock");
                assert!(status.detail.is_some());
            }
            e => panic!("{e:?}"),
        }
        match next(s).await {
            DeviceEvent::BackendUp { status } => {
                assert!(status.available);
                assert!(status.detail.is_none());
            }
            e => panic!("{e:?}"),
        }
        assert_quiet(s).await;
    }
}

#[tokio::test]
async fn no_events_for_noops_and_late_subscribers_miss_history() {
    let p = MockProvider::new();
    p.disconnect(fixtures::DOCK_ID); // before anyone listens
    let mut s = p.events();
    assert!(!p.disconnect(fixtures::DOCK_ID)); // already gone: no event
    p.set_backend_available(true); // already up: no event
    // Applying a setting does not emit StateChanged (the app poller does).
    p.apply(fixtures::HUNTSMAN_ID, &SettingChange::PollRate { hz: 500 })
        .await
        .unwrap();
    assert_quiet(&mut s).await;
}

#[tokio::test]
async fn reconnect_replaces_instead_of_duplicating() {
    let p = MockProvider::new();
    let mut s = p.events();
    p.connect(fixtures::huntsman_v2_tkl()); // already present
    assert!(matches!(next(&mut s).await, DeviceEvent::Added { .. }));
    let ids: Vec<_> = p
        .list_devices()
        .await
        .unwrap()
        .into_iter()
        .map(|d| d.id)
        .collect();
    assert_eq!(
        ids.iter().filter(|i| *i == fixtures::HUNTSMAN_ID).count(),
        1,
        "{ids:?}"
    );
}

#[tokio::test]
async fn slow_consumer_skips_lagged_events_without_ending() {
    let p = MockProvider::new();
    let mut s = p.events();
    for _ in 0..100 {
        p.set_backend_available(false);
        p.set_backend_available(true);
    }
    // 200 events into a 64-slot channel: the oldest are dropped, the stream
    // keeps going and ends on the latest event.
    let mut last = None;
    let mut n = 0;
    while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_millis(50), s.next()).await {
        last = Some(ev);
        n += 1;
    }
    assert!(n > 0 && n <= 64, "received {n}");
    assert!(matches!(last, Some(DeviceEvent::BackendUp { .. })));
    p.disconnect(fixtures::DOCK_ID);
    assert!(matches!(next(&mut s).await, DeviceEvent::Removed { .. }));
}

/// Current behaviour: a device that was unplugged is simply unknown.
#[tokio::test]
async fn apply_to_disconnected_device_current_behaviour() {
    let p = MockProvider::new();
    p.disconnect(fixtures::HUNTSMAN_ID);
    let e = p
        .apply(fixtures::HUNTSMAN_ID, &SettingChange::PollRate { hz: 500 })
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
    let e = p.device_state(fixtures::HUNTSMAN_ID).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
}

/// The contract documents `Disconnected` as "device disappeared"; the mock
/// returns `NotFound`, while the OpenRazer provider returns `Disconnected`
/// (UnknownObject) while its cache still holds the device and `NotFound`
/// after a refresh. The UI therefore sees different kinds for the same event.
#[tokio::test]
#[ignore = "BUG: mock returns NotFound (not Disconnected) for an unplugged device; providers disagree"]
async fn apply_to_disconnected_device_returns_disconnected() {
    let p = MockProvider::new();
    p.disconnect(fixtures::HUNTSMAN_ID);
    let e = p
        .apply(fixtures::HUNTSMAN_ID, &SettingChange::PollRate { hz: 500 })
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Disconnected);
}

#[tokio::test]
async fn backend_down_blocks_reads_and_writes_and_keeps_state() {
    let p = MockProvider::new();
    p.apply(fixtures::HUNTSMAN_ID, &SettingChange::PollRate { hz: 500 })
        .await
        .unwrap();
    p.set_backend_available(false);
    let e = p
        .apply(fixtures::HUNTSMAN_ID, &SettingChange::PollRate { hz: 125 })
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::BackendUnavailable);
    p.set_backend_available(true);
    let st = p.device_state(fixtures::HUNTSMAN_ID).await.unwrap();
    assert_eq!(st.poll_rate, Some(500), "write while down must not land");
}

#[tokio::test]
async fn invalid_apply_leaves_state_untouched() {
    let p = MockProvider::new();
    let before = p.device_state(fixtures::COBRA_ID).await.unwrap();
    for bad in [
        SettingChange::Dpi {
            dpi: Dpi { x: 0, y: 0 },
        },
        SettingChange::Brightness {
            zone: LightingZone::Logo,
            value: f64::NAN,
        },
        SettingChange::Effect {
            zone: LightingZone::Scroll,
            effect: Effect::Static { color: RED },
        },
        SettingChange::DpiStages {
            stages: DpiStages {
                active: 9,
                stages: vec![Dpi { x: 800, y: 800 }],
            },
        },
    ] {
        assert!(p.apply(fixtures::COBRA_ID, &bad).await.is_err(), "{bad:?}");
    }
    assert_eq!(p.device_state(fixtures::COBRA_ID).await.unwrap(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_applies_do_not_corrupt_state() {
    let p = Arc::new(MockProvider::new());
    let id = fixtures::COBRA_ID;
    let mut tasks = Vec::new();
    for i in 0..200u32 {
        let p = p.clone();
        tasks.push(tokio::spawn(async move {
            let change = match i % 4 {
                0 => SettingChange::Brightness {
                    zone: LightingZone::Logo,
                    value: f64::from(i % 101),
                },
                1 => SettingChange::Dpi {
                    dpi: Dpi {
                        x: 100 + i * 50,
                        y: 100 + i * 50,
                    },
                },
                2 => SettingChange::Effect {
                    zone: LightingZone::Main,
                    effect: Effect::Static {
                        color: Rgb {
                            r: i as u8,
                            g: 0,
                            b: 0,
                        },
                    },
                },
                _ => SettingChange::IdleTime { seconds: 60 + i },
            };
            p.apply(id, &change).await.unwrap();
            // Interleave reads and other devices.
            p.device_state(fixtures::HUNTSMAN_ID).await.unwrap();
            p.device_state(id).await.unwrap()
        }));
    }
    for t in tasks {
        let st = t.await.unwrap();
        assert_eq!(st.lighting.len(), 2, "zones must never duplicate");
    }
    let st = p.device_state(id).await.unwrap();
    assert_eq!(st.lighting.len(), 2);
    let zones: Vec<_> = st.lighting.iter().map(|z| z.zone).collect();
    assert!(zones.contains(&LightingZone::Main) && zones.contains(&LightingZone::Logo));
    let dpi = st.dpi.unwrap();
    assert_eq!(dpi.x, dpi.y);
    assert_eq!((dpi.x - 100) % 50, 0);
    let logo_b = st
        .lighting
        .iter()
        .find(|z| z.zone == LightingZone::Logo)
        .unwrap()
        .brightness
        .unwrap();
    assert!((0.0..=100.0).contains(&logo_b));
    // Untouched fields keep fixture values.
    assert_eq!(st.poll_rate, Some(1000));
    assert_eq!(st.low_battery_threshold, Some(10));
    // Every change is still valid for the device.
    let dev = p
        .list_devices()
        .await
        .unwrap()
        .into_iter()
        .find(|d| d.id == id)
        .unwrap();
    for c in tuxrazer_core::profiles::settings_from_state(&dev.capabilities, &st) {
        tuxrazer_core::validate::validate_change(&dev.capabilities, &c).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_hotplug_and_applies() {
    let p = Arc::new(MockProvider::new());
    let mut handles = Vec::new();
    for i in 0..50 {
        let p = p.clone();
        handles.push(tokio::spawn(async move {
            if i % 2 == 0 {
                p.disconnect(fixtures::DOCK_ID);
                p.connect(fixtures::mouse_dock_pro());
            } else {
                // May fail with NotFound mid-replug, but must never panic.
                let _ = p
                    .apply(
                        fixtures::DOCK_ID,
                        &SettingChange::Brightness {
                            zone: LightingZone::Main,
                            value: 10.0,
                        },
                    )
                    .await;
            }
        }));
    }
    for h in handles {
        h.await.unwrap();
    }
    let devs = p.list_devices().await.unwrap();
    assert_eq!(devs.len(), 3);
    assert_eq!(devs.iter().filter(|d| d.id == fixtures::DOCK_ID).count(), 1);
}

#[tokio::test]
async fn dpi_stages_on_device_without_dpi_is_unsupported() {
    let p = MockProvider::new();
    let e = p
        .apply(
            fixtures::HUNTSMAN_ID,
            &SettingChange::DpiStages {
                stages: DpiStages {
                    active: 1,
                    stages: vec![Dpi { x: 800, y: 800 }],
                },
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unsupported);
}
