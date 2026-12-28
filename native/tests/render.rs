#[path = "../src/render.rs"]
mod render;

use std::io::Cursor;

use image::{ImageFormat, Rgba, RgbaImage};
use music_overlay::artwork::decode;
use music_overlay::config::Settings;
use render::{Content, Frame, Renderer};

fn track() -> Content<'static> {
    Content {
        title: "밤의 궤도 (Night Orbit)",
        artist: "지윤 & The Astronomers",
        album: "Between Satellites",
        position: 83.6,
        duration: 224.0,
        playing: true,
        art: None,
    }
}

fn blank() -> Settings {
    Settings {
        show_art: false,
        show_title: false,
        show_details: false,
        show_time: false,
        show_progress: false,
        opacity: 0,
        outline_half_px: 0,
        ..Settings::default()
    }
}

fn png(image: RgbaImage) -> Vec<u8> {
    let mut data = Cursor::new(Vec::new());
    image.write_to(&mut data, ImageFormat::Png).unwrap();
    data.into_inner()
}

fn pixel(frame: &Frame, x: i32, y: i32) -> &[u8] {
    let start = ((y * frame.width + x) * 4) as usize;
    &frame.bgra[start..start + 4]
}

fn pixels(frame: &Frame) -> impl Iterator<Item = [u8; 4]> + '_ {
    frame.bgra.as_chunks::<4>().0.iter().copied()
}

fn check(frame: &Frame) {
    assert_eq!(frame.bgra.len(), (frame.width * frame.height * 4) as usize);
    assert!(pixels(frame).all(|p| p[..3].iter().all(|c| *c <= p[3])));
    assert_eq!(pixel(frame, 0, 0), [0; 4]);
}

#[test]
fn visibility_dpi_and_background_alpha() {
    let mut renderer = Renderer::new();
    for flags in 0..32 {
        let s = Settings {
            show_art: flags & 1 != 0,
            show_title: flags & 2 != 0,
            show_details: flags & 4 != 0,
            show_time: flags & 8 != 0,
            show_progress: flags & 16 != 0,
            opacity: 50,
            ..Settings::default()
        };
        let frame = renderer.draw(&s, &track(), 96, 0);
        check(&frame);
        if flags == 0 {
            assert_eq!(frame.bgra, [0; 4]);
            continue;
        }
        assert_eq!(pixel(&frame, frame.width / 2, 4)[3], 128);
        assert!(pixels(&frame).any(|p| p[3] > 180));
        if flags == 1 {
            assert_eq!((frame.width, frame.height), (100, 100));
        } else if !s.show_art {
            assert_eq!(frame.width, s.width + 24);
        }
    }
    let s = Settings {
        show_art: false,
        ..Settings::default()
    };
    let scaled = renderer.draw(&s, &track(), 192, 0);
    assert_eq!(scaled.width, (s.width + 24) * 2);
    check(&scaled);
    let extreme = Settings {
        width: 180,
        title_size: 32,
        detail_size: 28,
        meta_size: 24,
        align: "center".into(),
        ..Settings::default()
    };
    let long = Content {
        title: &"하늘🚀 & ".repeat(1000),
        position: f64::MAX,
        duration: f64::MAX,
        ..track()
    };
    check(&renderer.draw(&extreme, &long, 288, u64::MAX));
}

#[test]
fn late_replaced_and_invalid_art_preserve_orientation_and_alpha() {
    let mut renderer = Renderer::new();
    let s = Settings {
        show_art: true,
        ..blank()
    };
    let mut content = track();
    let fallback = renderer.draw(&s, &content, 96, 0);
    assert!(pixels(&fallback).any(|p| p == [53, 213, 252, 255]));
    let mut bytes = png(RgbaImage::from_fn(20, 10, |x, y| {
        if !(5..15).contains(&x) {
            Rgba([0, 255, 0, 255])
        } else if y < 5 {
            Rgba([255, 0, 0, 128])
        } else {
            Rgba([0, 0, 255, 255])
        }
    }));
    let mut replacement = png(RgbaImage::from_pixel(10, 10, Rgba([255, 128, 32, 255])));
    replacement.resize(bytes.len().max(replacement.len()), 0);
    bytes.resize(replacement.len(), 0);
    let first = decode(&bytes).unwrap();
    content.art = Some(&first);
    let frame = renderer.draw(&s, &content, 96, 0);
    check(&frame);
    assert_eq!(pixel(&frame, 16, 30), [0, 0, 128, 128]);
    assert_eq!(pixel(&frame, 50, 75), [255, 0, 0, 255]);
    assert!(renderer.draw(&s, &content, 96, 1).bgra == frame.bgra);
    let second = decode(&replacement).unwrap();
    content.art = Some(&second);
    assert_eq!(
        pixel(&renderer.draw(&s, &content, 96, 3), 50, 50),
        [32, 128, 255, 255]
    );
    for bad in [Some(&[0, 1, 2][..]), None] {
        let art = bad.and_then(decode);
        assert!(art.is_none());
        let missing = Content {
            art: art.as_ref(),
            ..track()
        };
        assert!(renderer.draw(&s, &missing, 96, 4).bgra == fallback.bgra);
    }
}

#[test]
fn supported_cover_formats_and_transparent_fallback() {
    let mut renderer = Renderer::new();
    let s = Settings {
        show_art: true,
        ..blank()
    };
    let sample = image::RgbImage::from_pixel(24, 20, image::Rgb([18, 192, 143]));
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Bmp,
    ] {
        let mut data = Cursor::new(Vec::new());
        sample.write_to(&mut data, format).unwrap();
        let decoded = decode(data.get_ref()).unwrap();
        let song = Content {
            album: "",
            artist: "",
            art: Some(&decoded),
            ..track()
        };
        let frame = renderer.draw(&s, &song, 144, 0);
        let p = pixel(&frame, 75, 75);
        assert!(
            p[0].abs_diff(143) < 5 && p[1].abs_diff(192) < 5 && p[2].abs_diff(18) < 5,
            "{format:?}: {p:?}"
        );
        assert_eq!(p[3], 255);
    }
    let empty = png(RgbaImage::new(8, 8));
    let invalid = decode(&empty);
    assert!(invalid.is_none());
    let song = Content {
        art: invalid.as_ref(),
        ..track()
    };
    assert!(renderer.draw(&s, &song, 96, 0).bgra == renderer.draw(&s, &track(), 96, 0).bgra);
}

#[test]
fn title_only_auto_accent_tracks_artwork_only_for_a_visible_background() {
    let mut renderer = Renderer::new();
    let mut s = Settings {
        show_title: true,
        auto_accent: true,
        ..blank()
    };
    let red = decode(&png(RgbaImage::from_pixel(4, 4, Rgba([255, 0, 0, 255])))).unwrap();
    let green = decode(&png(RgbaImage::from_pixel(4, 4, Rgba([0, 255, 0, 255])))).unwrap();
    let mut song = Content {
        art: Some(&red),
        ..track()
    };
    // No visible consumer of the cover yet. Leave the artwork cache untouched.
    let transparent = renderer.draw(&s, &song, 96, 0);
    assert_eq!(pixel(&transparent, 20, 5), [0; 4]);
    assert_eq!(std::sync::Arc::strong_count(&red), 1);
    s.opacity = 90;
    s.auto_accent = false;
    let plain = renderer.draw(&s, &song, 96, 0);
    assert_eq!(std::sync::Arc::strong_count(&red), 1);

    s.auto_accent = true;
    let warm = renderer.draw(&s, &song, 96, 0);
    song.art = Some(&green);
    let cool = renderer.draw(&s, &song, 96, 0);
    // Sample the top padding, outside the title, in BGRA order.
    let base = pixel(&plain, 20, 5);
    assert!(pixel(&warm, 20, 5)[2] > base[2]);
    assert!(pixel(&cool, 20, 5)[1] > pixel(&warm, 20, 5)[1]);
    assert_eq!(pixel(&cool, 20, 5)[3], base[3]);
    song.art = None;
    assert!(renderer.draw(&s, &song, 96, 0).bgra == plain.bgra);
}

#[test]
fn auto_accent_without_visible_cover_and_bounded_position() {
    let mut renderer = Renderer::new();
    let mut s = Settings {
        show_progress: true,
        auto_accent: true,
        ..blank()
    };
    let png = png(RgbaImage::from_pixel(4, 4, Rgba([16, 220, 150, 255])));
    let decoded = decode(&png).unwrap();
    let mut content = Content {
        art: Some(&decoded),
        position: 5.0,
        duration: 10.0,
        ..track()
    };
    let frame = renderer.draw(&s, &content, 96, 0);
    assert_eq!(pixel(&frame, 80, 15), [150, 220, 16, 255]);
    let unfilled = pixel(&frame, 235, 15);
    assert_ne!(pixel(&frame, 80, 15), unfilled);
    content.position = 20.0;
    let full = renderer.draw(&s, &content, 96, 0);
    assert_eq!(pixel(&full, 235, 15), [150, 220, 16, 255]);
    s.auto_accent = false;
    assert_eq!(
        pixel(&renderer.draw(&s, &content, 96, 0), 80, 15),
        [53, 213, 252, 255]
    );
    for (position, duration) in [(-1., 10.), (1., 0.), (f64::NAN, 10.), (5., f64::INFINITY)] {
        content.position = position;
        content.duration = duration;
        assert_eq!(pixel(&renderer.draw(&s, &content, 96, 0), 80, 15), unfilled);
    }
}

#[test]
fn localized_idle_alignment_and_independent_text_colours() {
    let mut renderer = Renderer::new();
    let mut s = Settings {
        show_title: true,
        title_color: 0xff0000,
        ..blank()
    };
    let mut song = Content {
        title: "",
        artist: "\t",
        album: " ",
        ..track()
    };
    for (lang, label) in [("ko", "재생 중인 미디어 없음"), ("en", "No media playing")] {
        s.language = lang.into();
        song.title = "";
        let idle = renderer.draw(&s, &song, 96, 0);
        song.title = label;
        assert!(idle.bgra == renderer.draw(&s, &song, 96, 0).bgra);
        assert!(pixels(&idle).any(|p| p[2] > 160));
        assert!(pixels(&idle).all(|p| p[0] == 0 && p[1] == 0 && p[2] == p[3]));
    }
    song.title = "별";
    for (align, x) in [("left", 12), ("center", 154), ("right", 296)] {
        s.align = align.into();
        let frame = renderer.draw(&s, &song, 96, 0);
        let left = pixels(&frame)
            .enumerate()
            .filter(|(_, p)| p[3] > 0)
            .map(|(i, _)| i as i32 % frame.width)
            .min()
            .unwrap();
        assert!((left - x).abs() <= 8);
    }
    let s = Settings {
        show_time: true,
        show_details: true,
        meta_color: 0x00ff00,
        detail_color: 0x0000ff,
        ..blank()
    };
    let f = renderer.draw(&s, &track(), 96, 0);
    assert!(pixels(&f).any(|p| p[0] > 100));
    assert!(pixels(&f).any(|p| p[1] > 100));
    assert!(pixels(&f).all(|p| p[2] == 0));
}

#[test]
fn automatic_outline_selects_the_contrast_for_each_line_and_preserves_fills() {
    let mut r = Renderer::new();
    for (title, details, time, color, rim) in [
        (true, false, false, 0x0f0fff, 0xffffff),
        (false, true, false, 0xffffff, 0x000000),
        (false, false, true, 0x000000, 0xffffff),
        (true, false, false, 0xffe000, 0x000000),
    ] {
        let mut s = Settings {
            show_title: title,
            show_details: details,
            show_time: time,
            title_color: color,
            detail_color: color,
            meta_color: color,
            ..blank()
        };
        let plain = r.draw(&s, &track(), 96, 0);
        s.outline_half_px = 3;
        let auto = r.draw(&s, &track(), 96, 0);
        check(&auto);
        assert!(auto.bgra != plain.bgra);
        s.outline_auto = false;
        s.outline_color = rim;
        assert!(auto.bgra == r.draw(&s, &track(), 96, 0).bgra);
        s.outline_color = 0x25bc75;
        let manual = r.draw(&s, &track(), 96, 0);
        assert!(manual.bgra != auto.bgra);
        assert!(pixels(&manual).any(|p| p == [0x75, 0xbc, 0x25, 255]));
        for (base, painted) in pixels(&plain).zip(pixels(&manual)) {
            if base[3] == 255 {
                assert_eq!(base, painted);
            }
        }
        s.outline_half_px = 0;
        assert!(plain.bgra == r.draw(&s, &track(), 96, 0).bgra);
    }
}

#[test]
fn outline_steps_and_shadow_follow_dpi_without_moving_the_text() {
    let mut r = Renderer::new();
    for dpi in [96, 144, 192] {
        let mut s = Settings {
            show_title: true,
            title_color: 0xffffff,
            shadow_color: 0xff0000,
            shadow_opacity: 50,
            shadow_distance: 6,
            align: "right".into(),
            ..blank()
        };
        let mut coverage = 0;
        for step in 0..=6 {
            s.outline_half_px = step;
            let base = r.draw(&s, &track(), dpi, 0);
            check(&base);
            let sum: u64 = pixels(&base).map(|p| u64::from(p[3])).sum();
            assert!(sum > coverage);
            coverage = sum;
            s.shadow_enabled = true;
            let shadow = r.draw(&s, &track(), dpi, 0);
            check(&shadow);
            let offset = 6 * dpi as i32 / 96;
            let mut samples = 0;
            for (i, p) in pixels(&base).enumerate().filter(|(_, p)| p[3] == 255) {
                let (x, y) = (i as i32 % base.width, i as i32 / base.width);
                assert_eq!(pixel(&shadow, x, y), p);
                if pixel(&base, x + offset, y + offset)[3] == 0 {
                    assert_eq!(pixel(&shadow, x + offset, y + offset), [0, 0, 128, 128]);
                    samples += 1;
                }
            }
            assert!(samples > 0);
            s.shadow_opacity = 0;
            assert!(r.draw(&s, &track(), dpi, 0).bgra == base.bgra);
            s.shadow_opacity = 50;
            s.shadow_enabled = false;
        }
    }
}

#[test]
fn scroll_only_changes_long_playing_titles() {
    let mut renderer = Renderer::new();
    let mut s = Settings {
        show_title: true,
        width: 180,
        ..blank()
    };
    let mut song = Content {
        title: "Somewhere in a Distant Sea — 늦은 밤의 긴 여행 / Instrumental",
        ..track()
    };
    let fixed = renderer.draw(&s, &song, 96, 0);
    assert!(fixed.bgra == renderer.draw(&s, &song, 96, 3500).bgra);
    s.scroll = true;
    let start = renderer.draw(&s, &song, 96, 0);
    assert!(renderer.scrolling);
    assert!(start.bgra != fixed.bgra);
    assert!(start.bgra == renderer.draw(&s, &song, 96, 1000).bgra);
    let moved = renderer.draw(&s, &song, 96, 3500);
    assert!(moved.bgra != start.bgra);
    for y in 0..moved.height {
        assert_eq!(pixel(&moved, 11, y), [0; 4]);
        assert_eq!(pixel(&moved, 192, y), [0; 4]);
    }
    let effects = Settings {
        outline_half_px: 6,
        shadow_enabled: true,
        shadow_distance: 6,
        ..s.clone()
    };
    let scrolling = renderer.draw(&effects, &song, 96, 3500);
    check(&scrolling);
    for y in 0..scrolling.height {
        assert_eq!(pixel(&scrolling, 11, y), [0; 4]);
        assert_eq!(pixel(&scrolling, 192, y), [0; 4]);
    }
    song.playing = false;
    assert!(fixed.bgra == renderer.draw(&s, &song, 96, 3500).bgra);
    song.playing = true;
    song.title = "iiiiiiiiiiiiiii";
    renderer.draw(&s, &song, 96, 0);
    assert!(!renderer.scrolling);
    song.title = "Sea";
    assert!(renderer.draw(&s, &song, 96, 0).bgra == renderer.draw(&s, &song, 96, u64::MAX).bgra);
}

#[test]
#[ignore = "process-wide GDI count, run alone with --test-threads=1"]
fn gdi_cleanup() {
    use windows_sys::Win32::System::Threading::{
        GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources,
    };
    let objects = || unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
    let mut s = Settings {
        show_art: false,
        opacity: 0,
        ..Settings::default()
    };
    let mut renderer = Renderer::new();
    renderer.draw(&s, &track(), 96, 0);
    let before = objects();
    for i in 0..200 {
        s.title_size = 12 + i % 5;
        let song = Content {
            position: i as f64,
            ..track()
        };
        renderer.draw(&s, &song, 96, 0);
    }
    drop(renderer);
    let after = objects();
    eprintln!("GDI handles before={before}, after={after}");
    assert!(after <= before);
}

#[test]
#[ignore = "write visual samples to native/target only"]
fn preview() {
    let mut renderer = Renderer::new();
    let mut save = |name: &str, s: &Settings, content: &Content<'_>, dpi, ms| {
        let f = renderer.draw(s, content, dpi, ms);
        check(&f);
        let image = RgbaImage::from_fn(f.width as u32, f.height as u32, |x, y| {
            let p = pixel(&f, x as i32, y as i32);
            let a = p[3].max(1) as u32;
            let unpremultiply = |c: u8| ((c as u32 * 255 + a / 2) / a) as u8;
            Rgba([
                unpremultiply(p[2]),
                unpremultiply(p[1]),
                unpremultiply(p[0]),
                p[3],
            ])
        });
        image.save(format!("target/render-{name}.png")).unwrap();
    };
    let mut s = Settings::default();
    save("default", &s, &track(), 96, 0);
    let idle = Content {
        title: "",
        artist: "",
        album: "",
        position: 0.,
        duration: 0.,
        playing: false,
        art: None,
    };
    save("idle", &s, &idle, 144, 0);
    let bytes = png(RgbaImage::from_fn(320, 240, |x, y| {
        let (x, y) = (x as f32 - 160., y as f32 - 120.);
        let rgb = if y > 45. + 13. * (x / 20.).sin() {
            [18, 23, 58]
        } else if y > 20. - 17. * (x / 33.).sin() {
            [87, 54, 111]
        } else if x * x + (y + 14.) * (y + 14.) < 61. * 61. {
            [255, 139, 104]
        } else {
            [((y + 120.) * 0.75) as u8, 53, 109]
        };
        Rgba([rgb[0], rgb[1], rgb[2], 255])
    }));
    let decoded = decode(&bytes).unwrap();
    let mut song = Content {
        art: Some(&decoded),
        ..track()
    };
    s.auto_accent = true;
    save("cover", &s, &song, 192, 0);
    let mut effects = Settings {
        opacity: 0,
        title_color: 0x0f0fff,
        detail_color: 0xffffff,
        meta_color: 0xffffff,
        font: "Arial Black".into(),
        title_size: 15,
        detail_size: 11,
        meta_size: 11,
        width: 250,
        ..s.clone()
    };
    save("effects", &effects, &song, 96, 0);
    save("effects-2x", &effects, &song, 192, 0);
    effects.shadow_enabled = true;
    effects.shadow_color = 0x461249;
    effects.outline_auto = false;
    effects.outline_color = 0x101024;
    effects.title_color = 0xffe689;
    save("shadow", &effects, &song, 192, 0);
    save(
        "album",
        &Settings {
            show_art: true,
            ..blank()
        },
        &song,
        144,
        0,
    );
    s.show_art = false;
    song.title = "비 내리는 날의 산책 — Walking in the Rain (Extended Version)";
    save("text", &s, &song, 144, 0);
    s.scroll = true;
    save("scroll", &s, &song, 144, 4500);
}
