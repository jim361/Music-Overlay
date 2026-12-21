//! Off-screen overlay composition. No window or GDI handle survives a draw call.

use std::io::Cursor;
use std::ptr::null_mut;

use image::{ImageReader, Limits, RgbaImage, imageops};
use music_overlay::config::Settings;
use windows_sys::Win32::{
    Foundation::{RECT, SIZE},
    Graphics::Gdi::*,
};

pub struct Content<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub art: Option<&'a [u8]>,
}

/// Top-down premultiplied BGRA, with exactly width * 4 bytes per row.
#[derive(Clone)]
pub struct Frame {
    pub width: i32,
    pub height: i32,
    pub bgra: Vec<u8>,
}

#[derive(Default)]
pub struct Renderer {
    cover: Cover,
    background: Option<(Panel, Frame)>,
    lines: [Line; 4],
}

impl Renderer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn draw(
        &mut self,
        settings: &Settings,
        content: &Content<'_>,
        dpi: u32,
        elapsed_ms: u64,
    ) -> Frame {
        let s = settings;
        let dpi = if dpi == 0 { 96 } else { dpi.clamp(72, 480) } as i32;
        let px = |n: i32| (n * dpi + 48) / 96;
        let width = px(s.width.clamp(180, 760));
        let mut title = content.title.trim();
        let mut artist = content.artist.trim();
        let album = content.album.trim();
        let idle_label = title.is_empty()
            && artist.is_empty()
            && album.is_empty()
            && (s.show_title || s.show_details);
        if idle_label {
            let idle = s.tr("재생 중인 미디어 없음", "No media playing");
            if s.show_title {
                title = idle;
            } else {
                artist = idle;
            }
        }

        let title_size = px(s.title_size.clamp(9, 32));
        let detail_size = px(s.detail_size.clamp(8, 28));
        let meta_size = px(s.meta_size.clamp(8, 24));
        let rows = [
            (s.show_title, title, title_size, s.title_color),
            (s.show_details, artist, detail_size, s.detail_color),
            (s.show_details, album, detail_size, s.detail_color),
        ];
        let mut stack = 0;
        let mut offsets = [0; 3];
        for (i, &(visible, text, size, _)) in rows.iter().enumerate() {
            if visible && !text.is_empty() {
                if stack != 0 {
                    stack += px(1);
                }
                offsets[i] = stack;
                stack += line_height(size);
            }
        }
        let bottom = if idle_label {
            0
        } else if s.show_time {
            line_height(meta_size)
        } else if s.show_progress {
            px(8)
        } else {
            0
        };
        if bottom != 0 {
            stack += bottom + if stack != 0 { px(5) } else { 0 };
        }
        if !s.show_art && stack == 0 {
            return Frame {
                width: 1,
                height: 1,
                bgra: vec![0; 4],
            };
        }

        let side = stack.clamp(px(76), px(180));
        let pad = px(12);
        let gap = if s.show_art && stack > 0 { px(14) } else { 0 };
        let art = if s.show_art { side } else { 0 };
        let x = pad + art + gap;
        // Compare actual bytes, including None -> Some and same-length replacements.
        let need_cover = s.show_art || (s.show_progress && s.auto_accent);
        let changed = need_cover && self.cover.update(content.art, side);
        let tint = if need_cover && s.auto_accent {
            self.cover.accent
        } else {
            None
        };
        let panel = Panel {
            width: x + if stack > 0 { width } else { 0 } + pad,
            height: stack.max(art) + pad * 2,
            pad,
            art,
            opacity: s.opacity.min(100),
            accent: s.accent,
            tint,
        };

        if changed || self.background.as_ref().is_none_or(|(p, _)| p != &panel) {
            self.background = Some((panel, panel.paint(self.cover.image.as_ref())));
        }
        let mut frame = self.background.as_ref().unwrap().1.clone();
        let top = (frame.height - stack) / 2;
        let align = |w: i32| match s.align.as_str() {
            "center" => (width - w).max(0) / 2,
            "right" => (width - w).max(0),
            _ => 0,
        };
        for (i, &(visible, text, size, color)) in rows.iter().enumerate() {
            if visible && !text.is_empty() {
                let style = Style {
                    size,
                    width,
                    bold: i == 0,
                    scroll: i == 0 && s.scroll && content.playing,
                    fit: false,
                };
                let mask = self.lines[i].prepare(text, &s.font, style);
                let offset = scroll_offset(mask.width - width, elapsed_ms, px(32));
                mask.paint(
                    &mut frame,
                    x + align(mask.width),
                    top + offsets[i],
                    offset,
                    width,
                    color,
                );
            }
        }

        if bottom == 0 {
            return frame;
        }
        let duration = content.duration;
        let known = duration.is_finite() && duration > 0.0;
        let mut position = content.position;
        if known && position.is_finite() {
            position = position.min(duration);
        }
        let y = top + stack - bottom;
        let mut bar_width = width;
        if s.show_time {
            let time = format!(
                "{} / {}",
                clock(position),
                if known {
                    clock(duration)
                } else {
                    "--:--".into()
                }
            );
            let style = Style {
                size: meta_size,
                width: width - if s.show_progress { px(48) } else { 0 },
                bold: false,
                scroll: false,
                fit: true,
            };
            let mask = self.lines[3].prepare(&time, &s.font, style);
            let left = if s.show_progress {
                width - mask.width
            } else {
                align(mask.width)
            };
            mask.paint(&mut frame, x + left, y, 0, mask.width, s.meta_color);
            bar_width = left - px(10);
        }
        if s.show_progress {
            let ratio = if known && position.is_finite() {
                (position / duration).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let color = tint.unwrap_or(s.accent);
            let height = px(5);
            let y = y + (bottom - height) / 2;
            frame.pill(x, y, bar_width, height, 0x424b5b);
            frame.pill(
                x,
                y,
                (bar_width as f64 * ratio).round() as i32,
                height,
                color,
            );
        }
        frame
    }
}

fn clock(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "--:--".into();
    }
    let seconds = seconds as u64;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn scroll_offset(overflow: i32, elapsed_ms: u64, speed: i32) -> i32 {
    if overflow <= 0 {
        return 0;
    }
    // Read the start and end at rest. Traverse back without a jump at the loop.
    let travel = (overflow as u64 * 1000).div_ceil(speed as u64);
    let half = 1200 + travel;
    let t = elapsed_ms % (2 * half);
    let distance = (t % half).saturating_sub(1200) * speed as u64 / 1000;
    if t < half {
        distance as i32
    } else {
        overflow - distance as i32
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Panel {
    width: i32,
    height: i32,
    pad: i32,
    art: i32,
    opacity: u32,
    accent: u32,
    tint: Option<u32>,
}

impl Panel {
    fn paint(self, art: Option<&RgbaImage>) -> Frame {
        let mut frame = Frame {
            width: self.width,
            height: self.height,
            bgra: vec![0; (self.width * self.height * 4) as usize],
        };
        let scale = self.pad as f32 / 12.0;
        let radius = (16.0 * scale).min(self.height as f32 / 2.0);
        if self.opacity > 0 {
            for y in 0..self.height {
                let t = y as f32 / self.height as f32;
                let fill = mix(0x222936, 0x141923, t);
                let stroke = mix(0x48515e, 0x303745, t);
                for x in 0..self.width {
                    let d = inset(x, y, self.width, self.height, radius);
                    let mut color = mix(stroke, fill, (d + 0.5 - scale).clamp(0.0, 1.0));
                    if let Some(tint) = self.tint {
                        let falloff = (1.0 - x as f32 / (self.height * 2) as f32).max(0.0);
                        color = mix(color, tint, 0.15 * falloff * (1.0 - t));
                    }
                    let a = (coverage(d) as u32 * self.opacity + 50) / 100;
                    frame.over(x, y, color, a as u8);
                }
            }
        }
        let top = (self.height - self.art) / 2;
        for y in 0..self.art {
            for x in 0..self.art {
                let edge = coverage(inset(x, y, self.art, self.art, 10.0 * scale));
                let (color, alpha) = if let Some(image) = art {
                    let [r, g, b, a] = image.get_pixel(x as u32, y as u32).0;
                    (u32::from_be_bytes([0, r, g, b]), mul(a, edge))
                } else {
                    (record(x, y, self.art, self.accent), edge)
                };
                frame.over(self.pad + x, top + y, color, alpha);
            }
        }
        frame
    }
}

// Distance from the pixel centre to a rounded rectangle's edge, positive inside.
fn inset(x: i32, y: i32, w: i32, h: i32, radius: f32) -> f32 {
    let dx = radius - x.min(w - 1 - x) as f32 - 0.5;
    let dy = radius - y.min(h - 1 - y) as f32 - 0.5;
    if dx > 0.0 && dy > 0.0 {
        radius - (dx * dx + dy * dy).sqrt()
    } else {
        radius - dx.max(dy)
    }
}

fn coverage(d: f32) -> u8 {
    ((d + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        (x + (y - x) * t).round() as u32
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

fn mul(a: u8, b: u8) -> u8 {
    ((a as u32 * b as u32 + 127) / 255) as u8
}

impl Frame {
    fn over(&mut self, x: i32, y: i32, rgb: u32, a: u8) {
        if a == 0 {
            return;
        }
        let i = ((y * self.width + x) * 4) as usize;
        let p = &mut self.bgra[i..i + 4];
        let [b, g, r, _] = rgb.to_le_bytes();
        p[0] = mul(b, a) + mul(p[0], 255 - a);
        p[1] = mul(g, a) + mul(p[1], 255 - a);
        p[2] = mul(r, a) + mul(p[2], 255 - a);
        p[3] = a + mul(p[3], 255 - a);
    }

    fn pill(&mut self, left: i32, top: i32, width: i32, height: i32, color: u32) {
        let r = width.min(height) as f32 / 2.0;
        for y in 0..height {
            for x in 0..width {
                self.over(
                    left + x,
                    top + y,
                    color,
                    coverage(inset(x, y, width, height, r)),
                );
            }
        }
    }
}

// A record with two reflected arcs and a five-band waveform on its label.
fn record(x: i32, y: i32, side: i32, accent: u32) -> u32 {
    let scale = side as f32 / 76.0;
    let x = (x as f32 + 0.5) / scale - 38.0;
    let y = (y as f32 + 0.5) / scale - 38.0;
    let d = (x * x + y * y).sqrt();
    let sleeve = mix(0x46556d, 0x222835, (x + y + 76.0) / 152.0);
    let gleam = (1.0 - (x + 0.65 * y).abs() / 15.0).max(0.0);
    let mut disc = mix(0x0e1119, 0x364257, gleam * gleam);
    let edge = |r: f32| (0.5 + scale * r).clamp(0.0, 1.0);
    for r in [22.0, 25.0, 28.0] {
        disc = mix(disc, 0x677387, 0.45 * edge(0.45 - (d - r).abs()));
    }
    disc = mix(disc, accent, edge(17.0 - d));
    let band = (x / 5.0).round().clamp(-2.0, 2.0);
    let height = [1.5, 5.0, 8.0, 4.0, 2.0][(band + 2.0) as usize];
    let dx = x - band * 5.0;
    let dy = (y.abs() - height).max(0.0);
    disc = mix(disc, 0x10141d, edge(1.45 - (dx * dx + dy * dy).sqrt()));
    mix(sleeve, disc, edge(32.0 - d))
}

#[derive(Default)]
struct Cover {
    bytes: Vec<u8>,
    side: i32,
    image: Option<RgbaImage>,
    accent: Option<u32>,
}

impl Cover {
    fn update(&mut self, bytes: Option<&[u8]>, side: i32) -> bool {
        let bytes = bytes
            .filter(|b| b.len() <= 8 * 1024 * 1024)
            .unwrap_or_default();
        if self.side == side && self.bytes == bytes {
            return false;
        }
        self.bytes = bytes.to_vec();
        self.side = side;
        self.image = if bytes.is_empty() {
            None
        } else {
            decode(bytes, side as u32)
        };
        self.accent = self.image.as_ref().and_then(accent);
        true
    }
}

fn decode(bytes: &[u8], side: u32) -> Option<RgbaImage> {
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
    // Crop first so a very wide video thumbnail cannot create a huge intermediate.
    let mut src = if w == h {
        image.into_rgba8()
    } else {
        image.crop_imm((w - n) / 2, (h - n) / 2, n, n).into_rgba8()
    };
    // Filter in premultiplied space to keep transparent pixels out of the edges.
    for p in src.pixels_mut() {
        let a = p[3];
        if a != 255 {
            for c in &mut p.0[..3] {
                *c = mul(*c, a);
            }
        }
    }
    let mut result = imageops::resize(&src, side, side, imageops::FilterType::Triangle);
    let mut visible = false;
    for p in result.pixels_mut() {
        let a = p[3] as u32;
        visible |= a > 0;
        if a != 0 && a != 255 {
            for c in &mut p.0[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    visible.then_some(result)
}

// Vote by colour bucket so two complementary hues don't average out to grey.
fn accent(image: &RgbaImage) -> Option<u32> {
    let mut buckets = [[0u32; 5]; 512];
    let step = (image.width() / 48).max(1) as usize;
    for row in image.rows().step_by(step) {
        for p in row.step_by(step) {
            let [r, g, b, a] = p.0.map(u32::from);
            let peak = r.max(g).max(b);
            let chroma = peak - r.min(g).min(b);
            if a < 128 || peak < 70 || chroma < 35 {
                continue;
            }
            let index = ((r >> 5) << 6) | ((g >> 5) << 3) | (b >> 5);
            let bin = &mut buckets[index as usize];
            bin[0] += chroma * peak;
            bin[1] += 1;
            bin[2] += r;
            bin[3] += g;
            bin[4] += b;
        }
    }
    let &[_, n, r, g, b] = buckets.iter().max_by_key(|bin| bin[0])?;
    if n == 0 {
        return None;
    }
    let (r, g, b) = (r / n, g / n, b / n);
    let rgb = (r << 16) | (g << 8) | b;
    let lightness = (3 * r + 6 * g + b) / 10;
    let lift = 125u32.saturating_sub(lightness) as f32 / (255 - lightness) as f32;
    Some(mix(rgb, 0xffffff, lift))
}

fn line_height(size: i32) -> i32 {
    (size * 23 + 8) / 16
}

#[derive(Default, Clone, Copy, PartialEq)]
struct Style {
    size: i32,
    width: i32,
    bold: bool,
    scroll: bool,
    fit: bool,
}

#[derive(Default)]
struct Line {
    text: String,
    face: String,
    style: Style,
    mask: Mask,
}

impl Line {
    fn prepare(&mut self, text: &str, face: &str, style: Style) -> &Mask {
        let text = &text[..text.floor_char_boundary(4096)];
        let face = &face[..face.floor_char_boundary(128)];
        if self.style != style || self.face != face || self.text != text {
            self.style = style;
            text.clone_into(&mut self.text);
            face.clone_into(&mut self.face);
            let wide: Vec<u16> = text
                .encode_utf16()
                .map(|c| if c < 32 { 32 } else { c })
                .collect();
            self.mask = rasterize(&wide, face, style).unwrap_or_default();
        }
        &self.mask
    }
}

#[derive(Default)]
struct Mask {
    width: i32,
    alpha: Vec<u8>,
}

impl Mask {
    fn paint(&self, frame: &mut Frame, x: i32, y: i32, offset: i32, width: i32, color: u32) {
        if self.width == 0 {
            return;
        }
        let fade = (self.alpha.len() as i32 / self.width / 2).max(1);
        for (dy, row) in self.alpha.chunks_exact(self.width as usize).enumerate() {
            for (dx, &alpha) in row[offset as usize..]
                .iter()
                .take(width as usize)
                .enumerate()
            {
                if alpha != 0 {
                    let dx = dx as i32;
                    let mut a = alpha;
                    if offset > 0 && dx < fade {
                        a = (a as i32 * dx / fade) as u8;
                    } else if offset + width < self.width && width - dx <= fade {
                        a = (a as i32 * (width - dx - 1) / fade) as u8;
                    }
                    frame.over(x + dx, y + dy as i32, color, a);
                }
            }
        }
    }
}

// Objects are private to this memory DC. Destroying the DC first releases both
// selections, including on early returns during font fallback or DIB creation.
struct TextDc {
    dc: HDC,
    font: HFONT,
    bitmap: HBITMAP,
}

impl Drop for TextDc {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

impl TextDc {
    fn new(face: &str, size: i32, bold: bool) -> Option<Self> {
        let name: Vec<u16> = face.encode_utf16().take(31).chain([0]).collect();
        let weight = if bold { FW_SEMIBOLD } else { FW_NORMAL };
        // SAFETY: name is terminated, the selected font outlives the private DC.
        unsafe {
            let ctx = Self {
                dc: CreateCompatibleDC(null_mut()),
                font: CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    weight as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    ANTIALIASED_QUALITY as u32,
                    DEFAULT_PITCH as u32,
                    name.as_ptr(),
                ),
                bitmap: null_mut(),
            };
            if ctx.dc.is_null() || ctx.font.is_null() || SelectObject(ctx.dc, ctx.font).is_null() {
                return None;
            }
            Some(ctx)
        }
    }
}

fn rasterize(text: &[u16], face: &str, style: Style) -> Option<Mask> {
    // Avoid relying on hinted bitmap strikes for small Korean glyphs.
    let sample = if style.size <= 32 { 2 } else { 1 };
    let size = style.size * sample;
    let mut ctx = TextDc::new(face, size, style.bold)?;
    let height = line_height(style.size) * sample;
    let count = text.len() as i32;
    // SAFETY: text is bounded to 4096 UTF-16 units and every GDI call uses its
    // explicit length. Only a single glyph index is requested for the probe.
    unsafe {
        if let Some(hangul) = text
            .iter()
            .find(|&&c| matches!(c, 0xac00..=0xd7a3 | 0x3130..=0x318f))
        {
            let mut glyph = 0;
            GetGlyphIndicesW(ctx.dc, hangul, 1, &mut glyph, GGI_MARK_NONEXISTING_GLYPHS);
            if glyph == 0xffff {
                ctx = TextDc::new("Malgun Gothic", size, style.bold)?;
            }
        }
        let mut extent = SIZE::default();
        if GetTextExtentPoint32W(ctx.dc, text.as_ptr(), count, &mut extent) == 0 {
            return None;
        }
        if style.fit && extent.cx > style.width * sample {
            let size = (size * style.width * sample / extent.cx).max(1);
            ctx = TextDc::new(face, size, style.bold)?;
            if GetTextExtentPoint32W(ctx.dc, text.as_ptr(), count, &mut extent) == 0 {
                return None;
            }
        }
        let limit = if style.scroll { 8192 } else { style.width };
        let width = ((extent.cx + sample - 1) / sample).clamp(1, limit) * sample;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        ctx.bitmap = CreateDIBSection(ctx.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if ctx.bitmap.is_null() || bits.is_null() || SelectObject(ctx.dc, ctx.bitmap).is_null() {
            return None;
        }
        // A 32-bit BI_RGB DIB needs no row padding. GDI writes white on black
        // without ClearType, and its unused high byte is never treated as alpha.
        let len = (width * height * 4) as usize;
        bits.cast::<u8>().write_bytes(0, len);
        SetBkMode(ctx.dc, TRANSPARENT as i32);
        SetTextColor(ctx.dc, 0xffffff);
        let mut bounds = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        DrawTextW(
            ctx.dc,
            text.as_ptr(),
            count,
            &mut bounds,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        GdiFlush();
        // SAFETY: flushed DIB is alive until ctx drops. Copy out the coverage.
        let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), len);
        let alpha = if sample == 1 {
            pixels.as_chunks::<4>().0.iter().map(|p| p[1]).collect()
        } else {
            let stride = width as usize * 4;
            let mut alpha = Vec::with_capacity(len / 16);
            for rows in pixels.chunks_exact(stride * 2) {
                for x in (1..stride).step_by(8) {
                    let sum = rows[x] as u16
                        + rows[x + 4] as u16
                        + rows[x + stride] as u16
                        + rows[x + stride + 4] as u16;
                    alpha.push(((sum + 2) / 4) as u8);
                }
            }
            alpha
        };
        Some(Mask {
            width: width / sample,
            alpha,
        })
    }
}
