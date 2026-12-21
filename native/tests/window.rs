//! Non-interactive Win32 integration check. No tray, hotkey or user settings.
#![allow(dead_code)]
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
    assert!(shell.paint((0, 0), 10, 10, &[], 255).is_err());
}
