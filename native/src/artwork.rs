//! Windows supplies one thumbnail for the selected content. It may be album
//! art or a video's representative image, regardless of the album text.
use image::{ImageReader, Limits, RgbaImage, imageops};
use std::{io::Cursor, sync::Arc};

pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
const CACHE_SIDE: u32 = 512;

/// A single validated, premultiplied thumbnail shared by the worker and UI.
pub type Artwork = Arc<RgbaImage>;

pub fn decode(bytes: &[u8]) -> Option<Artwork> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let (w, h) = (image.width(), image.height());
    let n = w.min(h);
    if n == 0 {
        return None;
    }
    let mut src = if w == h {
        image.into_rgba8()
    } else {
        image.crop_imm((w - n) / 2, (h - n) / 2, n, n).into_rgba8()
    };
    let mut visible = false;
    for p in src.pixels_mut() {
        let a = p[3];
        visible |= a != 0;
        if a != 255 {
            for c in &mut p.0[..3] {
                *c = ((*c as u16 * a as u16 + 127) / 255) as u8;
            }
        }
    }
    if !visible {
        return None;
    }
    if n > CACHE_SIDE {
        src = imageops::resize(&src, CACHE_SIDE, CACHE_SIDE, imageops::FilterType::Triangle);
    }
    Some(Arc::new(src))
}
