// SPDX-License-Identifier: GPL-3.0-or-later
//! Product images: the opt-in download of each device's official picture.
//!
//! The OpenRazer daemon reports an image URL per device
//! (`razer.device.misc.getDeviceImage`). TuxRazer never bundles those images
//! (they are the vendor's assets); with the user's consent it downloads each
//! one once and caches it locally. This module holds the IPC types and the
//! pure checks (allowed hosts, content sniffing); the download lives in the
//! app layer (`crates/tuxrazer-app/src/images.rs`).

use crate::types::{ErrorKind, TuxError, TuxResult};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A device's product image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeviceImage {
    /// The image URL the backend reports (an allowed host). The UI keys
    /// per-image calibration data on it.
    pub url: String,
    /// The image as a `data:` URI, or `None` while product images are off or
    /// the download failed.
    pub src: Option<String>,
}

/// Whether TuxRazer may download product images.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImagePrefs {
    /// Off by default: no network access unless the user turns this on.
    pub enabled: bool,
    /// The user has answered (Show or Not now), so the prompt stays hidden.
    pub asked: bool,
}

/// Hosts the daemon's image URLs may point to. Anything else is refused.
pub const ALLOWED_IMAGE_HOSTS: [&str; 2] = ["dl.razerzone.com", "assets.razerzone.com"];

/// Largest image TuxRazer downloads or reads back from its cache.
pub const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;

const MAX_URL_LEN: usize = 2048;

fn invalid(msg: impl Into<String>) -> TuxError {
    TuxError::new(ErrorKind::Invalid, msg)
}

/// Accepts only `https://<allowed host>/<path>` with no port, user info or
/// fragment, and only URL-safe ASCII in the path.
pub fn validate_image_url(url: &str) -> TuxResult<()> {
    if url.len() > MAX_URL_LEN {
        return Err(invalid("Image URL is too long"));
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| invalid("Image URL must use https"))?;
    let (host, path) = rest
        .split_once('/')
        .ok_or_else(|| invalid("Image URL has no path"))?;
    if !ALLOWED_IMAGE_HOSTS.contains(&host) {
        return Err(invalid("Image URL is not on an allowed host").with_detail(host.to_owned()));
    }
    if path.is_empty() {
        return Err(invalid("Image URL has no path"));
    }
    let ok = |c: char| c.is_ascii_alphanumeric() || "-._~/%?=&+,;!$'()*:".contains(c);
    if !path.chars().all(ok) {
        return Err(invalid("Image URL contains unexpected characters"));
    }
    Ok(())
}

/// An image format TuxRazer accepts, identified by its magic bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

impl ImageFormat {
    pub const ALL: [ImageFormat; 3] = [Self::Png, Self::Jpeg, Self::Webp];

    /// The format of `bytes`, from its signature; `None` for anything else.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(Self::Webp)
        } else {
            None
        }
    }

    /// The format a `Content-Type` header names (parameters ignored).
    pub fn from_content_type(value: &str) -> Option<Self> {
        let mime = value.split(';').next()?.trim().to_ascii_lowercase();
        match mime.as_str() {
            "image/png" => Some(Self::Png),
            "image/jpeg" => Some(Self::Jpeg),
            "image/webp" => Some(Self::Webp),
            _ => None,
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
        }
    }
}

/// Checks a downloaded body: within the size cap, an accepted content type,
/// and magic bytes that match it.
pub fn check_image(content_type: Option<&str>, bytes: &[u8]) -> TuxResult<ImageFormat> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(invalid("Image is larger than 2 MB"));
    }
    let declared = content_type
        .and_then(ImageFormat::from_content_type)
        .ok_or_else(|| invalid("Image has an unexpected content type"))?;
    let actual = ImageFormat::sniff(bytes)
        .ok_or_else(|| invalid("Data is not a PNG, JPEG or WebP image"))?;
    if actual != declared {
        return Err(invalid("Image content does not match its content type"));
    }
    Ok(actual)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn accepts_daemon_urls() {
        for url in [
            "https://dl.razerzone.com/src2/15141/15141-1-en-v1.png",
            "https://assets.razerzone.com/eeimages/products/1/a.png",
            "https://dl.razerzone.com/src/3890-1-en-v1.png?v=2",
        ] {
            validate_image_url(url).unwrap();
        }
    }

    #[test]
    fn refuses_other_urls() {
        for url in [
            "http://dl.razerzone.com/a.png",
            "https://dl.razerzone.com",
            "https://dl.razerzone.com/",
            "https://dl.razerzone.com:8443/a.png",
            "https://user@dl.razerzone.com/a.png",
            "https://dl.razerzone.com.evil.example/a.png",
            "https://evil.example/dl.razerzone.com/a.png",
            "https://DL.razerzone.com/a.png",
            "https://dl.razerzone.com/a b.png",
            "https://dl.razerzone.com/a.png#frag",
            "https://dl.razerzone.com/a\\b.png",
            "https://dl.razerzone.com/a.png\n",
            "file:///etc/passwd",
            "",
        ] {
            assert!(validate_image_url(url).is_err(), "{url}");
        }
        let long = format!("https://dl.razerzone.com/{}", "a".repeat(MAX_URL_LEN));
        assert!(validate_image_url(&long).is_err());
    }

    #[test]
    fn sniffs_magic_bytes() {
        assert_eq!(ImageFormat::sniff(PNG), Some(ImageFormat::Png));
        assert_eq!(
            ImageFormat::sniff(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            ImageFormat::sniff(b"RIFF\0\0\0\0WEBPVP8 "),
            Some(ImageFormat::Webp)
        );
        assert_eq!(ImageFormat::sniff(b"<svg xmlns="), None);
        assert_eq!(ImageFormat::sniff(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(ImageFormat::sniff(b""), None);
    }

    #[test]
    fn checks_downloads() {
        assert_eq!(
            check_image(Some("image/png"), PNG).unwrap(),
            ImageFormat::Png
        );
        assert_eq!(
            check_image(Some("IMAGE/PNG; charset=x"), PNG).unwrap(),
            ImageFormat::Png
        );
        assert!(check_image(None, PNG).is_err());
        assert!(check_image(Some("text/html"), PNG).is_err());
        assert!(check_image(Some("image/svg+xml"), PNG).is_err());
        assert!(check_image(Some("image/jpeg"), PNG).is_err());
        assert!(check_image(Some("image/png"), b"<html>").is_err());
        let mut big = PNG.to_vec();
        big.resize(MAX_IMAGE_BYTES + 1, 0);
        assert!(check_image(Some("image/png"), &big).is_err());
    }

    #[test]
    fn prefs_are_off_by_default() {
        assert_eq!(
            ImagePrefs::default(),
            ImagePrefs {
                enabled: false,
                asked: false
            }
        );
    }
}
