//! End-to-end test of a separate application process. No keyboard or pointer
//! injection. Commands are addressed only to windows of the child process.
use music_overlay::config::Store;
use std::{
    fs,
    process::{Child, Command},
    ptr::{null, null_mut},
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

fn window(child: &Child, class: *const u16) -> HWND {
    let mut hwnd = null_mut();
    unsafe {
        loop {
            hwnd = FindWindowExW(null_mut(), hwnd, class, null());
            if hwnd.is_null() {
                return hwnd;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == child.id() {
                return hwnd;
            }
        }
    }
}
#[track_caller]
fn wait_for(mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "Timed out waiting for test window"
        );
        sleep(Duration::from_millis(40));
    }
}
fn width(hwnd: HWND) -> i32 {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut r);
    }
    r.right - r.left
}
fn post(hwnd: HWND, msg: u32, arg: usize) {
    assert!(!hwnd.is_null());
    assert_ne!(unsafe { PostMessageW(hwnd, msg, arg, 0) }, 0);
}
fn close(child: &mut Child, card: HWND) {
    post(card, WM_CLOSE, 0);
    wait_for(|| child.try_wait().unwrap().is_some());
    assert!(child.wait().unwrap().success());
}

#[test]
#[ignore = "Runs the packaged EXE twice with an isolated v0.3.0 settings file"]
fn packaged_v030_migration_keeps_original_and_prefers_native_after_save() {
    let root = std::env::temp_dir().join(format!(
        "overlay-v030-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let dir = root.join("Music Skin Overlay");
    fs::create_dir(&dir).unwrap();
    let original = include_bytes!("fixtures/v0.3.0-settings.json");
    let legacy = dir.join("settings.json");
    let native = dir.join("native.json");
    fs::write(&legacy, original).unwrap();
    let exe = std::env::var_os("MUSIC_OVERLAY_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_music-overlay").into());
    let start = || {
        let child = Command::new(&exe)
            .env("LOCALAPPDATA", &root)
            .args(["--dummy", "--open-settings", "--exit-after", "12"])
            .spawn()
            .unwrap();
        wait_for(|| unsafe {
            let dlg = window(&child, w!("#32770"));
            !dlg.is_null() && IsWindowVisible(dlg) != 0 && !GetDlgItem(dlg, 70).is_null()
        });
        let dlg = window(&child, w!("#32770"));
        let card = window(&child, w!("MusicOverlayNativeCard"));
        assert!(!card.is_null());
        for (id, expected) in [(20, 1), (21, 3)] {
            let combo = unsafe { GetDlgItem(dlg, id) };
            assert_eq!(unsafe { SendMessageW(combo, CB_GETCURSEL, 0, 0) }, expected);
        }
        (child, card, dlg)
    };
    let (mut child, card, dlg) = start();
    assert!(!native.exists());
    post(dlg, WM_COMMAND, IDOK as usize);
    wait_for(|| native.exists() && unsafe { IsWindow(dlg) == 0 });
    close(&mut child, card);
    assert_eq!(fs::read(&legacy).unwrap(), original);
    let saved = Store::load(&native).unwrap();
    let s = &saved.active;
    assert_eq!((s.corner.as_str(), s.x, s.y), ("free", -320, 85));
    assert_eq!(
        (s.display.as_str(), s.seconds, s.opacity),
        ("on_change", 8, 73)
    );
    assert_eq!(
        (s.title_size, s.detail_size, s.meta_size, s.width),
        (17, 12, 10, 390)
    );
    assert_eq!(s.font, "Segoe UI");
    assert!(s.show_art && s.show_title && s.show_time && !s.show_details && !s.show_progress);
    assert_eq!(
        (s.title_color, s.detail_color, s.meta_color, s.accent),
        (0x1234ef, 0x929aa5, 0x707a8a, 0xfcd535)
    );
    assert!(s.outline_auto && !saved.game_auto);
    // A conflicting legacy file must not override the saved English and Chrome selection.
    let changed = br#"{"overlay":{"language":"ko"},"media":{"selection_mode":"current"}}"#;
    fs::write(&legacy, changed).unwrap();
    let (mut child, card, dlg) = start();
    post(dlg, WM_COMMAND, IDCANCEL as usize);
    wait_for(|| unsafe { IsWindow(dlg) == 0 });
    close(&mut child, card);
    assert_eq!(fs::read(&legacy).unwrap(), changed);
    assert_eq!(Store::load(&native).unwrap(), saved);
    fs::remove_file(legacy).unwrap();
    fs::remove_file(native).unwrap();
    fs::remove_dir(dir).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
#[ignore = "Checks a v0.7.1 profile in the packaged EXE, with optional original EXE round trip"]
fn packaged_v071_profile_preserves_rules_and_visual_settings() {
    let root = std::env::temp_dir().join(format!(
        "overlay-071-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir = root.join("Music Skin Overlay");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("native.json");
    let extra = dir.join("사용자 메모.txt");
    fs::write(&path, include_bytes!("fixtures/v0.7.1-native.json")).unwrap();
    fs::write(&extra, b"user file").unwrap();
    let expected = Store::load(&path).unwrap();
    assert_eq!(expected.active.x, -1570);
    assert_eq!(expected.game_rules.len(), 3);
    assert_eq!(expected.game_rules["example.exe"], "사용자 설정");
    assert_eq!(expected.custom["사용자 설정"].margin, 27);
    assert!(expected.media.sticky && expected.game_follow.is_empty());
    assert_eq!(expected.shortcuts.toggle.unwrap().to_string(), "Ctrl+Alt+O");
    assert!(expected.shortcuts.peek.is_none());

    let edit = |exe: &std::ffi::OsStr, button: i32| {
        let mut child = Command::new(exe)
            .env("LOCALAPPDATA", &root)
            .args(["--dummy", "--open-settings", "--exit-after", "15"])
            .spawn()
            .unwrap();
        wait_for(|| unsafe {
            let dlg = window(&child, w!("#32770"));
            !dlg.is_null() && IsWindowVisible(dlg) != 0 && !GetDlgItem(dlg, 93).is_null()
        });
        let dlg = window(&child, w!("#32770"));
        let card = window(&child, w!("MusicOverlayNativeCard"));
        assert_eq!(
            unsafe { SendMessageW(GetDlgItem(dlg, 93), LB_GETCOUNT, 0, 0) },
            3
        );
        post(dlg, WM_COMMAND, button as usize);
        wait_for(|| unsafe { IsWindow(dlg) == 0 });
        close(&mut child, card);
        assert_eq!(Store::load(&path).unwrap(), expected);
        assert_eq!(fs::read(&extra).unwrap(), b"user file");
    };
    // CI supplies a verified copy of the executable from the original installer.
    if let Some(older) = std::env::var_os("MUSIC_OVERLAY_071_EXE") {
        edit(&older, IDOK);
        let old: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(old.get("shortcuts").is_none());
    }
    let current = std::env::var_os("MUSIC_OVERLAY_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_music-overlay").into());
    let before = fs::read(&path).unwrap();
    edit(&current, IDCANCEL);
    assert_eq!(fs::read(&path).unwrap(), before);
    edit(&current, IDOK);
    let saved = fs::read(&path).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert!(json["shortcuts"]["toggle"].is_object());
    edit(&current, IDCANCEL);
    assert_eq!(fs::read(&path).unwrap(), saved);
    fs::remove_file(extra).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
#[ignore = "Exercises the two registered hotkey commands in a temporary profile on an interactive desktop"]
fn packaged_peek_extends_the_card_and_respects_manual_hide() {
    use music_overlay::shortcut::Shortcut;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_F10, VK_F11,
    };
    let root = std::env::temp_dir().join(format!(
        "music-overlay-peek-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let path = root.join("Music Skin Overlay").join("native.json");
    let key = |vk| Shortcut {
        modifiers: MOD_CONTROL | MOD_ALT | MOD_SHIFT,
        key: vk as u8,
    };
    let mut store = Store::default();
    store.active = store.active.preset("Gaming");
    store.active.seconds = 1;
    store.shortcuts.toggle = Some(key(VK_F10));
    store.shortcuts.peek = Some(key(VK_F11));
    store.save(&path).unwrap();
    let original = fs::read(&path).unwrap();
    let exe = std::env::var_os("MUSIC_OVERLAY_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_music-overlay").into());
    let mut child = Command::new(exe)
        .env("LOCALAPPDATA", &root)
        .args(["--dummy", "--exit-after", "18"])
        .spawn()
        .unwrap();
    wait_for(|| !window(&child, w!("MusicOverlayNativeCard")).is_null());
    let card = window(&child, w!("MusicOverlayNativeCard"));
    let visible = || unsafe { IsWindowVisible(card) != 0 };
    let send = |slot, vk| {
        let data = (isize::from(vk as i16) << 16) | key(vk).modifiers as isize;
        assert_ne!(unsafe { PostMessageW(card, WM_HOTKEY, slot, data) }, 0);
    };
    let peek = || send(0x4d50, VK_F11);
    let toggle = || send(0x4d4f, VK_F10);
    wait_for(visible);
    wait_for(|| !visible());
    peek();
    wait_for(visible);
    let flags = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
    assert_eq!(
        unsafe { GetWindowLongPtrW(card, GWL_EXSTYLE) as u32 } & flags,
        flags
    );
    for _ in 0..10 {
        sleep(Duration::from_millis(140));
        assert!(visible());
        peek();
    }
    wait_for(|| !visible());
    peek();
    wait_for(visible);
    toggle();
    wait_for(|| !visible());
    peek();
    sleep(Duration::from_millis(200));
    assert!(!visible());
    toggle();
    wait_for(visible);
    close(&mut child, card);
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::remove_file(&path).unwrap();
    fs::remove_dir(path.parent().unwrap()).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
#[ignore = "Opens the demo overlay, settings, tray and global shortcut on an interactive Windows desktop"]
fn packaged_preview_cancel_apply_and_restart() {
    let root = std::env::temp_dir().join(format!(
        "music-overlay-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let path = root.join("Music Skin Overlay").join("native.json");
    let exe = std::env::var_os("MUSIC_OVERLAY_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_music-overlay").into());
    let mut cmd = Command::new(exe);
    cmd.env("LOCALAPPDATA", &root)
        .args(["--dummy", "--open-settings", "--exit-after", "12"]);
    let start = || {
        let child = cmd.spawn().unwrap();
        wait_for(|| {
            !window(&child, w!("MusicOverlayNativeCard")).is_null()
                && !window(&child, w!("#32770")).is_null()
        });
        let card = window(&child, w!("MusicOverlayNativeCard"));
        let dlg = window(&child, w!("#32770"));
        wait_for(|| unsafe {
            IsWindowVisible(card) != 0
                && IsWindowVisible(dlg) != 0
                && !GetDlgItem(dlg, 70).is_null()
        });
        (child, card, dlg)
    };
    let mut start = start;
    let (mut child, card, dlg) = start();
    let initial = width(card);
    assert!(initial >= 300);
    let select_minimal = |dlg| {
        // A test process cannot depend on foreground activation privileges.
        // Deliver the notification only to the child's editor.
        unsafe { SendMessageW(dlg, WM_ACTIVATEAPP, 1, 0) };
        // Change the draft first. Built-ins must not restore the language and
        // media source captured when the window was opened.
        for (id, index) in [(20, 1), (21, 3)] {
            let combo = unsafe { GetDlgItem(dlg, id) };
            assert_eq!(
                unsafe { SendMessageW(combo, CB_SETCURSEL, index, 0) },
                index as isize
            );
            // Language selection rebuilds the combos. Finish that command
            // synchronously before selecting the source.
            unsafe {
                SendMessageW(
                    dlg,
                    WM_COMMAND,
                    id as usize | ((CBN_SELCHANGE as usize) << 16),
                    combo as isize,
                );
            }
        }
        post(dlg, WM_COMMAND, 13);
        let list = unsafe { GetDlgItem(dlg, 70) };
        assert_eq!(unsafe { SendMessageW(list, LB_SETCURSEL, 2, 0) }, 2);
        post(dlg, WM_COMMAND, 70 | ((LBN_SELCHANGE as usize) << 16));
    };
    let customize = |dlg| unsafe {
        // Use the actual dialog controls in the isolated child process.
        post(dlg, WM_COMMAND, 14);
        let thickness = GetDlgItem(dlg, 65);
        wait_for(|| IsWindowVisible(thickness) != 0);
        assert_eq!(SendMessageW(thickness, CB_SETCURSEL, 4, 0), 4);
        post(dlg, WM_COMMAND, 65 | ((CBN_SELCHANGE as usize) << 16));
        post(GetDlgItem(dlg, 66), BM_CLICK, 0);
        post(GetDlgItem(dlg, 67), BM_CLICK, 0);
        post(dlg, WM_COMMAND, 15);
        wait_for(|| IsWindowVisible(GetDlgItem(dlg, 83)) != 0);
        post(GetDlgItem(dlg, 83), BM_CLICK, 0);
        post(dlg, WM_COMMAND, 16);
        let name = GetDlgItem(dlg, 88);
        wait_for(|| IsWindowVisible(name) != 0);
        post(GetDlgItem(dlg, 87), BM_CLICK, 0);
        assert_ne!(
            SendMessageW(
                name,
                WM_SETTEXT,
                0,
                w!("C:\\Demo\\OverlayGameTest.exe") as isize
            ),
            0
        );
        post(GetDlgItem(dlg, 98), BM_CLICK, 0);
        post(GetDlgItem(dlg, 91), BM_CLICK, 0);
        wait_for(|| SendMessageW(GetDlgItem(dlg, 93), LB_GETCOUNT, 0, 0) == 1);
        post(dlg, WM_COMMAND, 95);
        wait_for(|| IsWindowVisible(GetDlgItem(dlg, 110)) != 0);
        // Set Ctrl+Alt+Shift+F10 and F11 in the child's shortcut editor.
        for (id, index) in [(110, 3), (111, 46), (115, 3), (116, 47)] {
            let combo = GetDlgItem(dlg, id);
            assert_eq!(SendMessageW(combo, CB_SETCURSEL, index, 0), index as isize);
            SendMessageW(
                dlg,
                WM_COMMAND,
                id as usize | ((CBN_SELCHANGE as usize) << 16),
                combo as isize,
            );
        }
    };
    select_minimal(dlg);
    wait_for(|| width(card) < initial);
    // Switching away from the editor temporarily restores the saved card.
    // Only manipulate this test child's window, never send global keystrokes.
    let draft_width = width(card);
    unsafe { ShowWindow(dlg, SW_MINIMIZE) };
    wait_for(|| unsafe { IsIconic(dlg) != 0 && width(card) == initial });
    post(card, WM_HOTKEY, 0x4d4f);
    wait_for(|| unsafe { IsWindowVisible(card) == 0 });
    post(card, WM_HOTKEY, 0x4d4f);
    wait_for(|| unsafe { IsWindowVisible(card) != 0 });
    post(card, WM_APP + 2, 0);
    wait_for(|| unsafe { IsIconic(dlg) == 0 });
    post(dlg, WM_ACTIVATEAPP, 1);
    wait_for(|| unsafe { IsIconic(dlg) == 0 && width(card) == draft_width });
    assert!(!path.exists());
    customize(dlg);
    post(dlg, WM_COMMAND, IDCANCEL as usize);
    wait_for(|| width(card) == initial && unsafe { IsWindow(dlg) == 0 });
    assert!(!path.exists());
    post(card, WM_APP + 2, 0);
    wait_for(|| !window(&child, w!("#32770")).is_null());
    let dlg = window(&child, w!("#32770"));
    wait_for(|| unsafe { IsWindowVisible(dlg) != 0 });
    select_minimal(dlg);
    wait_for(|| width(card) < initial);
    customize(dlg);
    let expected = width(card);
    post(dlg, WM_COMMAND, IDOK as usize);
    wait_for(|| path.exists() && unsafe { IsWindow(dlg) == 0 });
    let store = Store::load(&path).unwrap();
    assert!(store.game_auto && store.media.sticky);
    assert_eq!(
        store.shortcuts.toggle.unwrap().to_string(),
        "Ctrl+Alt+Shift+F10"
    );
    assert_eq!(
        store.shortcuts.peek.unwrap().to_string(),
        "Ctrl+Alt+Shift+F11"
    );
    assert_eq!(store.game_rules["overlaygametest.exe"], "Gaming");
    assert!(store.game_follow.contains("overlaygametest.exe"));
    let saved = store.active;
    assert_eq!(
        (saved.language.as_str(), saved.source.as_str()),
        ("en", "chrome")
    );
    assert_eq!((saved.width, saved.outline_half_px), (210, 4));
    assert!(saved.shadow_enabled && !saved.outline_auto);
    close(&mut child, card);
    let (mut child, card, dlg) = start();
    wait_for(|| width(card) == expected);
    unsafe {
        assert_eq!(SendMessageW(GetDlgItem(dlg, 20), CB_GETCURSEL, 0, 0), 1);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 21), CB_GETCURSEL, 0, 0), 3);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 65), CB_GETCURSEL, 0, 0), 4);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 66), BM_GETCHECK, 0, 0), 0);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 67), BM_GETCHECK, 0, 0), 1);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 83), BM_GETCHECK, 0, 0), 1);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 87), BM_GETCHECK, 0, 0), 1);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 93), LB_GETCOUNT, 0, 0), 1);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 111), CB_GETCURSEL, 0, 0), 46);
        assert_eq!(SendMessageW(GetDlgItem(dlg, 116), CB_GETCURSEL, 0, 0), 47);
    }
    post(dlg, WM_CLOSE, 0);
    wait_for(|| unsafe { IsWindow(dlg) == 0 });
    post(card, WM_HOTKEY, 0x4d4f);
    wait_for(|| unsafe { IsWindowVisible(card) == 0 });
    post(card, WM_HOTKEY, 0x4d4f);
    wait_for(|| unsafe { IsWindowVisible(card) != 0 });
    close(&mut child, card);
    fs::remove_file(&path).unwrap();
    fs::remove_dir(path.parent().unwrap()).unwrap();
    fs::remove_dir(root).unwrap();
}
