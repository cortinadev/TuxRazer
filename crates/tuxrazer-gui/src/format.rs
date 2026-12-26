// SPDX-License-Identifier: GPL-3.0-or-later
//! Display strings, ported from ui/src/lib/format.ts, connection.ts and
//! api/errors.ts so both UIs say the same thing.

use tuxrazer_core::{ConnectionKind, Device, DeviceKind, ErrorKind, TuxError, VidPid};

/// Name without OpenRazer's connection suffix ("Razer Cobra (Docked)" →
/// "Razer Cobra"). A trailing " (mock)" is kept.
pub fn display_name(name: &str) -> String {
    let (base, mock) = match name.trim_end().strip_suffix("(mock)") {
        Some(rest) => (rest.trim_end(), true),
        None => (name.trim_end(), false),
    };
    let lower = base.to_ascii_lowercase();
    let stripped = ["(docked)", "(wired)", "(wireless)", "(bluetooth)"]
        .iter()
        .find(|s| lower.ends_with(*s))
        .map(|s| base[..base.len() - s.len()].trim_end());
    match stripped {
        Some(b) if !b.is_empty() => {
            if mock {
                format!("{b} (mock)")
            } else {
                b.to_owned()
            }
        }
        _ => name.to_owned(),
    }
}

pub fn kind_label(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Keyboard => "Keyboard",
        DeviceKind::Mouse => "Mouse",
        DeviceKind::Mousemat => "Mouse mat",
        DeviceKind::Headset => "Headset",
        DeviceKind::Keypad => "Keypad",
        DeviceKind::Accessory => "Accessory",
        DeviceKind::Unknown => "Unknown device",
    }
}

/// Icon name in ui/widgets.slint.
pub fn kind_icon(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Keyboard => "keyboard",
        DeviceKind::Mouse => "mouse",
        DeviceKind::Mousemat => "mousemat",
        DeviceKind::Headset => "headset",
        DeviceKind::Keypad => "keypad",
        DeviceKind::Accessory => "accessory",
        DeviceKind::Unknown => "unknown",
    }
}

pub fn connection_label(kind: ConnectionKind) -> Option<&'static str> {
    match kind {
        ConnectionKind::Wired => Some("Wired"),
        ConnectionKind::Wireless => Some("Wireless receiver"),
        ConnectionKind::Docked => Some("Docked"),
        ConnectionKind::Bluetooth => Some("Bluetooth"),
        ConnectionKind::Unknown => None,
    }
}

pub fn connection_icon(kind: ConnectionKind) -> &'static str {
    match kind {
        ConnectionKind::Wired => "plug",
        ConnectionKind::Wireless => "wireless",
        ConnectionKind::Docked => "dock",
        ConnectionKind::Bluetooth => "bluetooth",
        ConnectionKind::Unknown => "",
    }
}

pub fn connection_description(device: &Device, parent_name: Option<&str>) -> Option<String> {
    Some(match device.connection {
        ConnectionKind::Wired => "Connected by cable".into(),
        ConnectionKind::Wireless => "Connected via wireless receiver".into(),
        ConnectionKind::Docked => match parent_name {
            Some(p) => format!("Connected via {p}"),
            None => "Connected via a dock".into(),
        },
        ConnectionKind::Bluetooth => "Connected via Bluetooth".into(),
        ConnectionKind::Unknown => return None,
    })
}

pub fn format_hz(hz: u32) -> String {
    if hz >= 1000 {
        let k = f64::from(hz) / 1000.0;
        format!("{k} kHz")
    } else {
        format!("{hz} Hz")
    }
}

pub fn format_vid_pid(v: Option<VidPid>) -> Option<String> {
    v.map(|v| format!("{:04X}:{:04X}", v.vid, v.pid))
}

pub fn format_duration(seconds: u32) -> String {
    if seconds < 60 {
        return format!("{seconds} s");
    }
    let (m, s) = (seconds / 60, seconds % 60);
    if s == 0 {
        format!("{m} min")
    } else {
        format!("{m} min {s} s")
    }
}

pub fn error_title(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::BackendUnavailable => "Backend unavailable",
        ErrorKind::PermissionDenied => "Permission denied",
        ErrorKind::Unsupported => "Not supported",
        ErrorKind::Disconnected => "Device disconnected",
        ErrorKind::Invalid => "Invalid value",
        ErrorKind::NotFound => "Not found",
        ErrorKind::Timeout => "No acknowledgement",
        ErrorKind::Io => "I/O error",
        ErrorKind::Internal => "Internal error",
    }
}

pub const TIMEOUT_MESSAGE: &str = "The device did not acknowledge the command. Try again; if it keeps happening, wake the device or move it closer to its receiver or dock.";

/// User-facing sentence; `timeout` gets fixed copy (see errors.ts).
pub fn error_message(e: &TuxError) -> String {
    if e.kind == ErrorKind::Timeout {
        TIMEOUT_MESSAGE.into()
    } else {
        e.message.clone()
    }
}

/// Technical detail, including a replaced timeout message.
pub fn error_detail(e: &TuxError) -> String {
    if e.kind != ErrorKind::Timeout || e.message.is_empty() {
        return e.detail.clone().unwrap_or_default();
    }
    match &e.detail {
        Some(d) => format!("{}\n{d}", e.message),
        None => e.message.clone(),
    }
}

/// Separator before item `i` of `n`, as in "A, B and C".
pub fn list_separator(i: usize, n: usize) -> &'static str {
    match i {
        0 => "",
        _ if i == n - 1 => "and",
        _ => ",",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names() {
        assert_eq!(
            display_name("Razer Cobra HyperSpeed (Docked)"),
            "Razer Cobra HyperSpeed"
        );
        assert_eq!(
            display_name("Cobra HyperSpeed (Wireless) (mock)"),
            "Cobra HyperSpeed (mock)"
        );
        assert_eq!(
            display_name("Mouse Dock Pro (mock)"),
            "Mouse Dock Pro (mock)"
        );
        assert_eq!(display_name("(Docked)"), "(Docked)");
        assert_eq!(display_name("Huntsman"), "Huntsman");
    }

    #[test]
    fn numbers() {
        assert_eq!(format_hz(125), "125 Hz");
        assert_eq!(format_hz(1000), "1 kHz");
        assert_eq!(format_hz(8000), "8 kHz");
        assert_eq!(format_duration(45), "45 s");
        assert_eq!(format_duration(300), "5 min");
        assert_eq!(format_duration(330), "5 min 30 s");
        assert_eq!(
            format_vid_pid(Some(VidPid {
                vid: 0x1532,
                pid: 0xa4
            }))
            .as_deref(),
            Some("1532:00A4")
        );
    }

    #[test]
    fn timeout_copy() {
        let e = TuxError::new(ErrorKind::Timeout, "gone").with_detail("trace");
        assert_eq!(error_message(&e), TIMEOUT_MESSAGE);
        assert_eq!(error_detail(&e), "gone\ntrace");
        let e = TuxError::new(ErrorKind::Io, "disk");
        assert_eq!(error_message(&e), "disk");
        assert_eq!(error_detail(&e), "");
    }
}
