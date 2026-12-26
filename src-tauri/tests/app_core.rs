// SPDX-License-Identifier: GPL-3.0-or-later
//! QA round 1: `AppCore` command logic over the mock provider.

use std::sync::Arc;
use tuxrazer_core::profiles::ProfileStore;
use tuxrazer_core::*;
use tuxrazer_lib::core::AppCore;
use tuxrazer_mock::{MockProvider, fixtures};

const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

fn setup() -> (MockProvider, AppCore, tempfile::TempDir) {
    let mock = MockProvider::new();
    let dir = tempfile::tempdir().unwrap();
    let core = AppCore::new(
        Arc::new(mock.clone()),
        Ok(ProfileStore::new(dir.path().join("profiles"))),
    );
    (mock, core, dir)
}

fn profile(settings: Vec<SettingChange>) -> Profile {
    Profile {
        schema_version: PROFILE_SCHEMA_VERSION,
        id: String::new(),
        name: "QA".into(),
        device_id: None,
        vid_pid: None,
        settings,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

#[tokio::test]
async fn apply_profile_reports_partial_failures_and_writes_only_diff() {
    let (mock, core, _d) = setup();
    let id = fixtures::HUNTSMAN_ID;
    let saved = core
        .save_profile(&profile(vec![
            SettingChange::PollRate { hz: 1000 }, // already current: unchanged
            SettingChange::Brightness {
                zone: LightingZone::Main,
                value: 20.0,
            },
            SettingChange::Dpi {
                dpi: Dpi { x: 800, y: 800 },
            }, // keyboard has no DPI: failed
            SettingChange::Effect {
                zone: LightingZone::Logo,
                effect: Effect::Static { color: RED },
            }, // no logo zone: failed
        ]))
        .unwrap();
    let (report, state) = core.apply_profile(&saved.id, id).await.unwrap();
    assert_eq!(report.applied.len(), 1, "{report:?}");
    assert_eq!(report.unchanged, vec![SettingChange::PollRate { hz: 1000 }]);
    assert_eq!(report.failed.len(), 2);
    assert!(
        report
            .failed
            .iter()
            .all(|f| f.error.kind == ErrorKind::Unsupported)
    );
    let st = state.expect("re-read after a write");
    assert_eq!(st.lighting[0].brightness, Some(20.0));
    assert_eq!(mock.device_state(id).await.unwrap(), st);

    // Applying again writes nothing and returns no state.
    let (report, state) = core.apply_profile(&saved.id, id).await.unwrap();
    assert!(report.applied.is_empty());
    assert_eq!(report.unchanged.len(), 2);
    assert!(state.is_none());
}

#[tokio::test]
async fn apply_with_backend_down_or_device_gone() {
    let (mock, core, _d) = setup();
    let saved = core
        .save_profile(&profile(vec![SettingChange::PollRate { hz: 500 }]))
        .unwrap();
    mock.set_backend_available(false);
    assert_eq!(
        core.apply_profile(&saved.id, fixtures::HUNTSMAN_ID)
            .await
            .unwrap_err()
            .kind,
        ErrorKind::BackendUnavailable
    );
    assert_eq!(
        core.apply_setting(fixtures::HUNTSMAN_ID, &SettingChange::PollRate { hz: 500 })
            .await
            .unwrap_err()
            .kind,
        ErrorKind::BackendUnavailable
    );
    mock.set_backend_available(true);
    mock.disconnect(fixtures::HUNTSMAN_ID);
    let e = core
        .apply_setting(fixtures::HUNTSMAN_ID, &SettingChange::PollRate { hz: 500 })
        .await
        .unwrap_err();
    // An unplugged device is `Disconnected` (QA round 1, bug 3).
    assert_eq!(e.kind, ErrorKind::Disconnected);
}

#[tokio::test]
async fn apply_setting_rejects_bad_ids_and_values_before_the_provider() {
    let (mock, core, _d) = setup();
    for bad in ["../x", "", "a/b"] {
        assert_eq!(
            core.apply_setting(bad, &SettingChange::PollRate { hz: 500 })
                .await
                .unwrap_err()
                .kind,
            ErrorKind::Invalid
        );
    }
    let before = mock.device_state(fixtures::COBRA_ID).await.unwrap();
    let e = core
        .apply_setting(
            fixtures::COBRA_ID,
            &SettingChange::Dpi {
                dpi: Dpi {
                    x: u32::MAX,
                    y: u32::MAX,
                },
            },
        )
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Invalid);
    assert_eq!(mock.device_state(fixtures::COBRA_ID).await.unwrap(), before);
}

#[tokio::test]
async fn profile_for_another_device_is_refused() {
    let (_mock, core, _d) = setup();
    let mut p = profile(vec![SettingChange::PollRate { hz: 500 }]);
    p.device_id = Some(fixtures::COBRA_ID.into());
    let saved = core.save_profile(&p).unwrap();
    let e = core
        .apply_profile(&saved.id, fixtures::HUNTSMAN_ID)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Invalid);
    assert_eq!(
        core.apply_profile("../etc", fixtures::HUNTSMAN_ID)
            .await
            .unwrap_err()
            .kind,
        ErrorKind::Invalid
    );
    assert_eq!(
        core.apply_profile("nope", fixtures::HUNTSMAN_ID)
            .await
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[tokio::test]
async fn profile_from_device_roundtrips_to_no_writes() {
    let (_mock, core, _d) = setup();
    for id in [
        fixtures::HUNTSMAN_ID,
        fixtures::DOCK_ID,
        fixtures::COBRA_ID,
        fixtures::COBRA_DOCKED_ID,
    ] {
        let p = core.profile_from_device(id, "  Snapshot  ").await.unwrap();
        assert_eq!(p.name, "Snapshot");
        assert_eq!(p.device_id.as_deref(), Some(id));
        let saved = core.save_profile(&p).unwrap();
        let (report, state) = core.apply_profile(&saved.id, id).await.unwrap();
        assert!(report.applied.is_empty(), "{id}: {report:?}");
        assert!(report.failed.is_empty(), "{id}: {report:?}");
        assert!(state.is_none());
    }
}

#[tokio::test]
async fn poller_survives_backend_down_and_device_removal() {
    let (mock, core, _d) = setup();
    assert!(core.poll_once().await.is_empty()); // baseline
    mock.set_backend_available(false);
    assert!(core.poll_once().await.is_empty());
    mock.set_backend_available(true);
    assert!(core.poll_once().await.is_empty(), "no change after outage");
    mock.disconnect(fixtures::COBRA_ID);
    assert!(core.poll_once().await.is_empty());
    // Re-plugged with a different battery: first sighting is a new baseline.
    mock.connect(fixtures::cobra_hyperspeed());
    mock.set_battery(
        fixtures::COBRA_ID,
        Some(BatteryState {
            percent: 5.0,
            charging: Some(true),
        }),
    );
    assert!(core.poll_once().await.is_empty());
    mock.set_battery(
        fixtures::COBRA_ID,
        Some(BatteryState {
            percent: 4.0,
            charging: Some(true),
        }),
    );
    let ev = core.poll_once().await;
    assert_eq!(ev.len(), 1);
    assert!(matches!(&ev[0], DeviceEvent::StateChanged { id, .. } if id == fixtures::COBRA_ID));
}

#[tokio::test]
async fn select_provider_by_env_value() {
    for (v, name) in [
        (Some("mock"), "mock"),
        (Some(" mock "), "mock"),
        (None, "openrazer"),
        (Some(""), "openrazer"),
        (Some("openrazer"), "openrazer"),
        (Some("bogus"), "openrazer"),
        // Case-insensitive since QA round 1.
        (Some("MOCK"), "mock"),
    ] {
        assert_eq!(tuxrazer_lib::select_provider(v).name(), name, "{v:?}");
    }
}
