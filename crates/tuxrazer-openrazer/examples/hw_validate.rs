// SPDX-License-Identifier: GPL-3.0-or-later
//! Physical hardware validation through `OpenRazerProvider` on the real
//! session bus. Serials are redacted in the output.
//!
//! ```sh
//! cargo run -p tuxrazer-openrazer --example hw_validate            # read-only
//! cargo run -p tuxrazer-openrazer --example hw_validate -- huntsman-writes
//! cargo run -p tuxrazer-openrazer --example hw_validate -- restart-watch
//! ```
//!
//! `huntsman-writes` touches only a Huntsman V2 TKL (1532:026B) and only its
//! main-zone brightness and effect, restoring both afterwards even on
//! failure. `restart-watch` runs `systemctl --user restart openrazer-daemon`
//! while the provider's event stream is open.

use futures_util::StreamExt;
use std::time::{Duration, Instant};
use tuxrazer_core::*;
use tuxrazer_openrazer::OpenRazerProvider;

const HUNTSMAN: VidPid = VidPid {
    vid: 0x1532,
    pid: 0x026b,
};

fn redact(s: &str) -> String {
    // Real OpenRazer serials here start with PM2; keep the prefix only.
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("PM2") {
        out.push_str(&rest[..i]);
        out.push_str("PM2<redacted>");
        let tail = &rest[i + 3..];
        let n = tail
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(tail.len());
        rest = &tail[n..];
    }
    out.push_str(rest);
    out
}

macro_rules! say {
    ($($t:tt)*) => { println!("{}", redact(&format!($($t)*))) };
}

fn main_zone(st: &DeviceState) -> Option<&ZoneState> {
    st.lighting.iter().find(|z| z.zone == LightingZone::Main)
}

#[tokio::main]
async fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "read".into());
    let p = OpenRazerProvider::new();
    match mode.as_str() {
        "read" => read_only(&p).await,
        "huntsman-writes" => huntsman_writes(&p).await,
        "restart-watch" => restart_watch(&p).await,
        m => eprintln!("unknown mode {m}"),
    }
}

async fn read_only(p: &OpenRazerProvider) {
    let status = p.status().await;
    say!("status: {status:?}");
    let t = Instant::now();
    let devices = match p.list_devices().await {
        Ok(d) => d,
        Err(e) => {
            say!("list_devices failed: {e:?}");
            return;
        }
    };
    say!(
        "list_devices: {} devices in {:?}",
        devices.len(),
        t.elapsed()
    );
    for d in &devices {
        say!(
            "- {} | id={} | kind={:?} | vidpid={:?} | fw={:?} | conn={:?} | parent={:?}",
            d.name,
            d.id,
            d.kind,
            d.vid_pid.map(|v| format!("{:04x}:{:04x}", v.vid, v.pid)),
            d.firmware,
            d.connection,
            d.parent_id
        );
        say!("  caps: {:?}", d.capabilities);
        let t = Instant::now();
        match p.device_state(&d.id).await {
            Ok(st) => say!("  state ({:?}): {st:?}", t.elapsed()),
            Err(e) => say!("  state error: {e:?}"),
        }
    }
}

async fn huntsman_writes(p: &OpenRazerProvider) {
    let devices = p.list_devices().await.expect("list devices");
    let Some(dev) = devices.iter().find(|d| d.vid_pid == Some(HUNTSMAN)) else {
        say!("No Huntsman V2 TKL found; nothing written.");
        return;
    };
    let id = dev.id.clone();
    let before = p.device_state(&id).await.expect("read state");
    let zone = main_zone(&before).cloned().expect("main zone");
    say!(
        "BEFORE: brightness={:?} effect={:?}",
        zone.brightness,
        zone.effect
    );

    // ---- (a) brightness
    if let Some(orig) = zone.brightness {
        let target = if orig < 20.0 {
            orig + 10.0
        } else {
            orig - 10.0
        };
        let set = |v: f64| SettingChange::Brightness {
            zone: LightingZone::Main,
            value: v,
        };
        let res = p.apply(&id, &set(target)).await;
        let during = p
            .device_state(&id)
            .await
            .ok()
            .and_then(|s| main_zone(&s).and_then(|z| z.brightness));
        // Always restore, whatever happened above.
        let restore = p.apply(&id, &set(orig)).await;
        let after = p
            .device_state(&id)
            .await
            .ok()
            .and_then(|s| main_zone(&s).and_then(|z| z.brightness));
        say!(
            "BRIGHTNESS: orig={orig:.3} target={target:.3} set={res:?} during={during:?} restore={restore:?} after={after:?}"
        );
        let ok_during = during.is_some_and(|d| (d - target).abs() < 0.6);
        let ok_after = after.is_some_and(|a| (a - orig).abs() < 0.6);
        say!("BRIGHTNESS RESULT: readback_ok={ok_during} restored={ok_after}");
    } else {
        say!("BRIGHTNESS: not readable; skipped");
    }

    // ---- (b) effect
    let probe = Rgb {
        r: 0,
        g: 128,
        b: 255,
    };
    let static_fx = SettingChange::Effect {
        zone: LightingZone::Main,
        effect: Effect::Static { color: probe },
    };
    let res = p.apply(&id, &static_fx).await;
    let during = p
        .device_state(&id)
        .await
        .ok()
        .and_then(|s| main_zone(&s).and_then(|z| z.effect.clone()));
    let restore = match &zone.effect {
        Some(orig) => {
            let r = p
                .apply(
                    &id,
                    &SettingChange::Effect {
                        zone: LightingZone::Main,
                        effect: orig.clone(),
                    },
                )
                .await;
            format!("SettingChange {orig:?} -> {r:?}")
        }
        None => {
            let out = std::process::Command::new("busctl")
                .args([
                    "--user",
                    "call",
                    "org.razer",
                    &format!("/org/razer/device/{id}"),
                    "razer.device.lighting.chroma",
                    "restoreLastEffect",
                ])
                .output();
            format!(
                "original effect not representable; busctl restoreLastEffect -> {:?}",
                out.map(|o| o.status)
            )
        }
    };
    let after = p
        .device_state(&id)
        .await
        .ok()
        .and_then(|s| main_zone(&s).and_then(|z| z.effect.clone()));
    say!(
        "EFFECT: orig={:?} set={res:?} during={during:?}",
        zone.effect
    );
    say!("EFFECT: restore={restore} after={after:?}");
    say!(
        "EFFECT RESULT: readback_ok={} restored={}",
        during == Some(Effect::Static { color: probe }),
        after == zone.effect
    );
    let final_state = p.device_state(&id).await;
    say!("AFTER (full): {final_state:?}");
    say!("BEFORE (full): {before:?}");
}

async fn restart_watch(p: &OpenRazerProvider) {
    let before: Vec<String> = p
        .list_devices()
        .await
        .map(|d| d.into_iter().map(|d| d.id).collect())
        .unwrap_or_default();
    say!("before restart: {before:?}");
    let mut ev = p.events();
    // Let the watcher seed itself.
    tokio::time::sleep(Duration::from_secs(2)).await;
    let t0 = Instant::now();
    let st = std::process::Command::new("systemctl")
        .args(["--user", "restart", "openrazer-daemon"])
        .status();
    say!("systemctl restart -> {st:?} after {:?}", t0.elapsed());
    let (mut down, mut up, mut added) = (false, false, Vec::new());
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_secs(5), ev.next()).await {
            Ok(Some(e)) => {
                let short = match &e {
                    DeviceEvent::Added { device } => format!("Added {}", device.id),
                    DeviceEvent::Removed { id } => format!("Removed {id}"),
                    DeviceEvent::BackendDown { status } => format!("BackendDown {status:?}"),
                    DeviceEvent::BackendUp { status } => format!("BackendUp {status:?}"),
                    DeviceEvent::StateChanged { id, .. } => format!("StateChanged {id}"),
                };
                say!("[{:>6.2}s] {short}", t0.elapsed().as_secs_f64());
                match e {
                    DeviceEvent::BackendDown { .. } => down = true,
                    DeviceEvent::BackendUp { .. } => up = true,
                    DeviceEvent::Added { device } => added.push(device.id),
                    _ => {}
                }
                if up && added.len() >= before.len() {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                if up {
                    break;
                }
            }
        }
    }
    let after: Vec<String> = p
        .list_devices()
        .await
        .map(|d| d.into_iter().map(|d| d.id).collect())
        .unwrap_or_default();
    added.sort();
    let mut b = before.clone();
    b.sort();
    say!("RESULT: backend_down={down} backend_up={up} re_added={added:?} list_after={after:?}");
    say!("RESULT: devices re-enumerated = {}", added == b);
}
