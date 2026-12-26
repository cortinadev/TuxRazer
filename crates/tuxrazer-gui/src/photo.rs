// SPDX-License-Identifier: GPL-3.0-or-later
//! Decodes cached product photos for the header hero.

use crate::state::Photo;
use image::ImageFormat as Fmt;
use tuxrazer_core::images::ImageFormat;

/// Largest side kept after decoding; the hero draws at most ~440 px wide.
const MAX_SIDE: u32 = 1024;

/// Decodes PNG, JPEG or WebP into RGBA8. `None` if the bytes do not decode.
pub fn decode(format: ImageFormat, bytes: &[u8]) -> Option<Photo> {
    let fmt = match format {
        ImageFormat::Png => Fmt::Png,
        ImageFormat::Jpeg => Fmt::Jpeg,
        ImageFormat::Webp => Fmt::WebP,
    };
    let img = match image::load_from_memory_with_format(bytes, fmt) {
        Ok(i) => i,
        Err(e) => {
            tracing::warn!("Cannot decode product image: {e}");
            return None;
        }
    };
    let img = if img.width() > MAX_SIDE || img.height() > MAX_SIDE {
        img.thumbnail(MAX_SIDE, MAX_SIDE)
    } else {
        img
    };
    let rgba = img.into_rgba8();
    let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    );
    Some(Photo { pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_png_and_rejects_garbage() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), Fmt::Png)
            .unwrap();
        let p = decode(ImageFormat::Png, &png).unwrap();
        assert_eq!((p.pixels.width(), p.pixels.height()), (3, 2));
        assert_eq!(p.pixels.as_slice()[0], slint::Rgba8Pixel::new(1, 2, 3, 255));
        assert!(decode(ImageFormat::Jpeg, b"not an image").is_none());
    }
}
