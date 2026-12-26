// SPDX-License-Identifier: GPL-3.0-or-later
//! Mock devices modeled on the OpenRazer D-Bus surface in `docs/research.md`
//! section 4.1. Serials are fake.

use crate::{BACKEND, MockDevice};
use tuxrazer_core::*;

pub const HUNTSMAN_ID: &str = "MOCKHV2TKL0001";
pub const DOCK_ID: &str = "MOCKDOCKPRO0001";
pub const COBRA_ID: &str = "MOCKCOBRAHS0001";
pub const COBRA_DOCKED_ID: &str = "MOCKCOBRADK0001";

const RAZER_VID: u16 = 0x1532;

fn zone(zone: LightingZone, effects: &[EffectKind], brightness: bool) -> LightingZoneCaps {
    LightingZoneCaps {
        zone,
        effects: effects.to_vec(),
        brightness,
    }
}

/// Huntsman V2 TKL-like keyboard: main zone with the full keyboard effect set.
pub fn huntsman_v2_tkl() -> MockDevice {
    use EffectKind::*;
    MockDevice {
        device: Device {
            id: HUNTSMAN_ID.into(),
            name: "Huntsman V2 Tenkeyless (mock)".into(),
            kind: DeviceKind::Keyboard,
            vid_pid: Some(VidPid {
                vid: RAZER_VID,
                pid: 0x026B,
            }),
            firmware: Some("v1.0".into()),
            backend: BACKEND.into(),
            capabilities: Capabilities {
                poll_rates: vec![125, 250, 500, 1000, 2000, 4000, 8000],
                lighting: vec![zone(
                    LightingZone::Main,
                    &[
                        None,
                        Static,
                        Spectrum,
                        Wave,
                        BreathSingle,
                        BreathDual,
                        BreathRandom,
                        Reactive,
                        StarlightSingle,
                        StarlightDual,
                        StarlightRandom,
                    ],
                    true,
                )],
                ..Default::default()
            },
            connection: ConnectionKind::Wired,
            parent_id: Option::None,
        },
        state: DeviceState {
            poll_rate: Some(1000),
            lighting: vec![ZoneState {
                zone: LightingZone::Main,
                brightness: Some(75.0),
                effect: Some(Effect::Spectrum),
            }],
            ..Default::default()
        },
    }
}

/// Mouse Dock Pro-like accessory: lighting only.
pub fn mouse_dock_pro() -> MockDevice {
    use EffectKind::*;
    MockDevice {
        device: Device {
            id: DOCK_ID.into(),
            name: "Mouse Dock Pro (mock)".into(),
            kind: DeviceKind::Accessory,
            vid_pid: Some(VidPid {
                vid: RAZER_VID,
                pid: 0x00A4,
            }),
            firmware: Some("v2.1".into()),
            backend: BACKEND.into(),
            capabilities: Capabilities {
                lighting: vec![zone(
                    LightingZone::Main,
                    &[
                        None,
                        Static,
                        Spectrum,
                        Wave,
                        BreathSingle,
                        BreathDual,
                        BreathRandom,
                    ],
                    true,
                )],
                ..Default::default()
            },
            connection: ConnectionKind::Wired,
            parent_id: Option::None,
        },
        state: DeviceState {
            lighting: vec![ZoneState {
                zone: LightingZone::Main,
                brightness: Some(60.0),
                effect: Some(Effect::Static {
                    color: Rgb {
                        r: 0x30,
                        g: 0x80,
                        b: 0xff,
                    },
                }),
            }],
            ..Default::default()
        },
    }
}

/// Cobra HyperSpeed-like wireless mouse (dongle PID 00DB).
pub fn cobra_hyperspeed() -> MockDevice {
    use EffectKind::*;
    let basic = [None, Static, Spectrum, Wave];
    MockDevice {
        device: Device {
            id: COBRA_ID.into(),
            name: "Cobra HyperSpeed (mock)".into(),
            kind: DeviceKind::Mouse,
            vid_pid: Some(VidPid {
                vid: RAZER_VID,
                pid: 0x00DB,
            }),
            firmware: Some("v1.1".into()),
            backend: BACKEND.into(),
            capabilities: Capabilities {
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
                    zone(LightingZone::Main, &basic, true),
                    zone(LightingZone::Logo, &basic, true),
                ],
            },
            connection: ConnectionKind::Wireless,
            parent_id: Option::None,
        },
        state: DeviceState {
            dpi: Some(Dpi { x: 1600, y: 1600 }),
            dpi_stages: Some(DpiStages {
                active: 2,
                stages: vec![
                    Dpi { x: 800, y: 800 },
                    Dpi { x: 1600, y: 1600 },
                    Dpi { x: 3200, y: 3200 },
                ],
            }),
            poll_rate: Some(1000),
            battery: Some(BatteryState {
                percent: 78.0,
                charging: Some(false),
            }),
            idle_time: Some(300),
            low_battery_threshold: Some(10),
            lighting: vec![
                ZoneState {
                    zone: LightingZone::Main,
                    brightness: Some(50.0),
                    effect: Some(Effect::Spectrum),
                },
                ZoneState {
                    zone: LightingZone::Logo,
                    brightness: Some(50.0),
                    effect: Some(Effect::Wave {
                        direction: WaveDirection::Right,
                    }),
                },
            ],
        },
    }
}

/// The same mouse sitting on the Mouse Dock Pro: OpenRazer reports it as a
/// separate "(Docked)" device. Its real PID (00DB) comes from the dock's
/// `paired_pid`, not from the daemon, which reports the dock's PID.
pub fn cobra_hyperspeed_docked() -> MockDevice {
    let mut m = cobra_hyperspeed();
    m.device.id = COBRA_DOCKED_ID.into();
    m.device.name = "Cobra HyperSpeed (Docked) (mock)".into();
    m.device.connection = ConnectionKind::Docked;
    m.device.parent_id = Some(DOCK_ID.into());
    m.device.vid_pid = Some(VidPid {
        vid: RAZER_VID,
        pid: 0x00DB,
    });
    if let Some(b) = m.state.battery.as_mut() {
        b.percent = 92.0;
        b.charging = Some(true);
    }
    m
}

pub fn all() -> Vec<MockDevice> {
    vec![
        huntsman_v2_tkl(),
        mouse_dock_pro(),
        cobra_hyperspeed(),
        cobra_hyperspeed_docked(),
    ]
}
