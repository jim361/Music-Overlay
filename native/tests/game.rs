// Compile the private calculations here without exposing them through the app API.
include!("../src/game.rs");

use windows_sys::Win32::UI::WindowsAndMessaging::{
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

const PRIMARY: RECT = RECT {
    left: 40,
    top: 20,
    right: 1920,
    bottom: 1040,
};

#[test]
fn click_through_changes_only_the_transparent_bit() {
    let base = WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    for style in [base, 0, !WS_EX_TRANSPARENT] {
        let on = input_style(style, true);
        assert_eq!(on ^ style, WS_EX_TRANSPARENT);
        assert_eq!(input_style(on, true), on);
        assert_eq!(input_style(on, false), style);
        assert_eq!(input_style(style, false), style);
    }
}

#[test]
fn hotkey_binding_uses_application_id_and_no_repeat() {
    assert!((0..=0xbfff).contains(&HOTKEY_ID));
    let key = music_overlay::shortcut::Shortcuts::default()
        .toggle
        .unwrap();
    assert_eq!(hotkey_flags(key), key.modifiers | MOD_NOREPEAT);
}

#[test]
fn corners_use_work_area_offsets_and_scale_only_the_margin() {
    let saved = POINT { x: -300, y: 450 };
    let pad = margin_pixels(15, 144);
    assert_eq!(pad, 23);
    for (corner, expected) in [
        ("tl", (63, 43)),
        ("tr", (1597, 43)),
        ("bl", (63, 917)),
        ("br", (1597, 917)),
    ] {
        assert_eq!(fit(PRIMARY, corner, pad, saved, 300, 100), expected);
    }
}

#[test]
fn primary_selection_ignores_saved_position() {
    // Read-only monitor lookup. No assumptions about the desktop resolution.
    let origin = place("tl", 0, 0, 0, 1, 1, 96);
    assert_eq!(place("tl", 0, -3000, -1000, 1, 1, 96), origin);
    assert_eq!(place("free", 99, origin.0, origin.1, 1, 1, 192), origin);
}

#[test]
fn free_position_preserves_negative_coordinates_and_ignores_margin() {
    let secondary = RECT {
        left: -1920,
        top: -480,
        right: 0,
        bottom: 560,
    };
    let saved = POINT { x: -1500, y: -300 };
    assert_eq!(fit(secondary, "free", 300, saved, 400, 120), (-1500, -300));
    let edge = POINT { x: -8, y: 550 };
    assert_eq!(fit(secondary, "free", 0, edge, 400, 120), (-400, 440));
}

#[test]
fn disconnected_monitor_and_oversized_window_keep_the_origin_visible() {
    let saved = POINT { x: -3000, y: 2300 };
    assert_eq!(fit(PRIMARY, "free", 0, saved, 400, 120), (40, 920));
    for corner in ["free", "tl", "tr", "bl", "br"] {
        assert_eq!(fit(PRIMARY, corner, 40, saved, 2200, 1800), (40, 20));
    }
}

#[test]
fn extreme_settings_do_not_overflow_or_escape_the_work_area() {
    assert_eq!(margin_pixels(-32, 144), 0);
    assert_eq!(margin_pixels(32, 0), 32);
    let pad = margin_pixels(i32::MAX, u32::MAX);
    assert_eq!(pad, i32::MAX);
    let saved = POINT {
        x: i32::MAX,
        y: i32::MIN,
    };
    assert_eq!(fit(PRIMARY, "free", pad, saved, 0, -1), (1919, 20));
    assert_eq!(fit(PRIMARY, "tl", pad, saved, 1, 1), (1919, 1039));
}

#[test]
fn startup_command_is_exact_quoted_utf16_with_one_terminator() {
    let exe = Path::new(r"C:\앱 폴더\Music Overlay\🎵.exe");
    let expected: Vec<_> = "\"C:\\앱 폴더\\Music Overlay\\🎵.exe\"\0"
        .encode_utf16()
        .collect();
    assert_eq!(quoted_command(exe).unwrap(), expected);
}

#[test]
fn startup_command_counts_quotes_and_never_truncates() {
    let limit = "a".repeat(258);
    assert_eq!(quoted_command(Path::new(&limit)).unwrap().len(), 261);
    assert!(quoted_command(Path::new(&"a".repeat(259))).is_err());
}
