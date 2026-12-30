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
