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
    let origin = Placement::new("tl", POINT::default(), None, 96).place(0, 1, 1);
    let saved = POINT { x: -3000, y: -1000 };
    assert_eq!(Placement::new("tl", saved, None, 96).place(0, 1, 1), origin);
    let saved = POINT {
        x: origin.0,
        y: origin.1,
    };
    assert_eq!(
        Placement::new("free", saved, None, 192).place(99, 1, 1),
        origin
    );
}

#[test]
fn game_monitor_changes_dpi_disconnects_and_reconnects_without_moving_free_coordinates() {
    let left = RECT {
        left: -1920,
        top: -400,
        right: 0,
        bottom: 640,
    };
    let monitor = std::ptr::dangling_mut();
    let saved = POINT { x: -1600, y: -300 };
    let primary = |point: POINT| {
        assert_eq!((point.x, point.y), (0, 0));
        (PRIMARY, 96)
    };
    for (dpi, expected) in [(96, (-264, -376)), (144, (-396, -364)), (192, (-528, -352))] {
        let screen = Placement::resolve("tr", saved, Some(monitor), |_| Some((left, dpi)), primary);
        let width = 240 * screen.dpi as i32 / 96;
        assert_eq!(screen.place(24, width, 96), expected);
        let lost = Placement::resolve("tr", saved, Some(monitor), |_| None, primary);
        assert_eq!(lost.place(24, 240, 96), (1656, 44));
    }
    for (area, expected) in [
        (left, (-1600, -300)),
        (PRIMARY, (40, 20)),
        (left, (-1600, -300)),
    ] {
        let free = Placement::resolve(
            "free",
            saved,
            Some(monitor),
            |_| unreachable!(),
            |anchor| {
                assert_eq!((anchor.x, anchor.y), (-1600, -300));
                (area, 144)
            },
        );
        assert_eq!(free.place(24, 400, 100), expected);
    }
}

#[test]
fn changing_primary_affects_only_non_following_corner_rules() {
    let secondary = RECT {
        left: 1920,
        top: 0,
        right: 3840,
        bottom: 1080,
    };
    for primary in [
        PRIMARY,
        RECT {
            left: 0,
            top: 0,
            right: 1600,
            bottom: 900,
        },
    ] {
        let at = |target| {
            Placement::resolve(
                "br",
                POINT::default(),
                target,
                |_| Some((secondary, 96)),
                |_| (primary, 96),
            )
            .place(10, 300, 100)
        };
        assert_eq!(at(None), (primary.right - 310, primary.bottom - 110));
        assert_eq!(at(Some(std::ptr::dangling_mut())), (3530, 970));
    }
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
