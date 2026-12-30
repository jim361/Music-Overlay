//! Non-interactive Win32 integration check. No tray, hotkey or user settings.
#![allow(dead_code)]
#[path = "../src/game.rs"]
mod game;
#[path = "../src/shell.rs"]
mod shell;

#[test]
fn hidden_window_accepts_full_card_before_show() {
    let shell = shell::Shell::create(true).unwrap().unwrap();
    let frame = vec![255; 440 * 100 * 4];
    shell.paint((12, 18), 440, 100, &frame, 255).unwrap();
    let rect = shell.rect();
    assert_eq!((rect.right - rect.left, rect.bottom - rect.top), (440, 100));
    assert!(!shell.visible());
    game::apply_input(shell.hwnd, true).unwrap();
    game::apply_input(shell.hwnd, false).unwrap();
    assert!(shell.paint((0, 0), 10, 10, &[], 255).is_err());
}

#[test]
#[ignore = "Needs two connected displays. Both test windows stay hidden and never take focus."]
fn move_hidden_game_between_physical_monitors_and_restore_the_card() {
    use windows_sys::Win32::{
        Foundation::{LPARAM, POINT, RECT},
        Graphics::Gdi::{
            EnumDisplayMonitors, HDC, HMONITOR, MONITOR_DEFAULTTONULL, MonitorFromWindow,
        },
        UI::WindowsAndMessaging::GetForegroundWindow,
    };
    unsafe extern "system" fn collect(_: HMONITOR, _: HDC, rect: *mut RECT, data: LPARAM) -> i32 {
        unsafe { (*(data as *mut Vec<RECT>)).push(*rect) };
        1
    }
    let game = shell::Shell::create(true).unwrap().unwrap();
    let card = shell::Shell::create(true).unwrap().unwrap();
    let monitor = |w: &shell::Shell| unsafe { MonitorFromWindow(w.hwnd, MONITOR_DEFAULTTONULL) };
    let mut screens = Vec::<RECT>::new();
    unsafe {
        assert_ne!(
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(collect),
                (&raw mut screens) as LPARAM
            ),
            0
        );
    }
    assert!(screens.len() >= 2, "Need two displays");
    let focus = unsafe { GetForegroundWindow() };
    let saved = POINT {
        x: screens[0].left + 100,
        y: screens[0].top + 100,
    };
    let free = || game::Placement::new("free", saved, None, card.dpi()).place(0, 200, 90);
    let base = free();
    let pixels = vec![255; 200 * 90 * 4];
    card.paint(base, 200, 90, &pixels, 255).unwrap();
    let mut previous = monitor(&card);
    for i in 1..=11 {
        let area = screens[i % 2];
        game.paint((area.left + 50, area.top + 50), 200, 90, &pixels, 255)
            .unwrap();
        let target = monitor(&game);
        assert!(!target.is_null());
        assert_ne!(target, previous);
        let layout = game::Placement::new("tr", saved, Some(target), card.dpi());
        let position = layout.place(24, 200, 90);
        card.paint(position, 200, 90, &pixels, 255).unwrap();
        assert_eq!(monitor(&card), target);
        assert_eq!((card.rect().left, card.rect().top), position);
        assert!(!card.visible() && !game.visible());
        previous = target;
    }
    card.paint(free(), 200, 90, &pixels, 255).unwrap();
    assert_eq!((card.rect().left, card.rect().top), base);
    assert_ne!(monitor(&card), previous);
    assert_eq!(unsafe { GetForegroundWindow() }, focus);
}

#[test]
#[ignore = "Temporarily registers Ctrl+Alt+O. Run only on an interactive test desktop."]
fn register_and_release_global_shortcut() {
    let window = shell::Shell::create(true).unwrap().unwrap();
    for _ in 0..2 {
        let key = music_overlay::shortcut::Shortcuts::default()
            .toggle
            .unwrap();
        game::register_hotkey(window.hwnd, game::HOTKEY_ID, key).unwrap();
        game::unregister_hotkey(window.hwnd, game::HOTKEY_ID);
    }
}
