#![cfg(windows)]

#[path = "../src/panel.rs"]
mod panel;

use music_overlay::config::{Settings, Store};
use music_overlay::shortcut::{KEYS, MODIFIERS, Shortcut, Shortcuts};
use panel::{Action, id::*};
use std::sync::{
    Mutex,
    mpsc::{self, Receiver, TryRecvError},
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

// Native activation and GetGuiResources are process-wide test concerns.
static UI: Mutex<()> = Mutex::new(());
struct Dialog(HWND, Receiver<Action>);

impl Dialog {
    fn open(settings: Settings, startup: bool) -> Self {
        let store = Store {
            active: settings,
            ..Store::default()
        };
        Self::open_store(&store, startup)
    }

    fn open_store(store: &Store, startup: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let hwnd = panel::open(store, vec!["Music.Test".into()], startup, tx).unwrap();
        let dialog = Self(hwnd, rx);
        assert!(unsafe { IsWindowVisible(hwnd) } != 0);
        dialog.quiet();
        dialog
    }

    fn item(&self, id: i32) -> HWND {
        let h = unsafe { GetDlgItem(self.0, id) };
        assert!(!h.is_null(), "missing control {id}");
        h
    }

    fn command(&self, id: i32, code: u32) {
        unsafe {
            SendMessageW(
                self.0,
                WM_COMMAND,
                id as usize | ((code as usize) << 16),
                self.item(id) as isize,
            );
        }
    }

    fn click(&self, id: i32) {
        unsafe {
            SendMessageW(self.item(id), BM_CLICK, 0, 0);
        }
    }

    fn edit(&self, id: i32, value: &str) {
        let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
        assert_ne!(unsafe { SetWindowTextW(self.item(id), wide.as_ptr()) }, 0);
    }

    fn text(&self, id: i32) -> String {
        let mut buf = vec![0u16; unsafe { GetWindowTextLengthW(self.item(id)) } as usize + 1];
        let n = unsafe { GetWindowTextW(self.item(id), buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n as usize])
    }

    fn combo(&self, id: i32, index: usize) {
        assert_eq!(
            unsafe { SendMessageW(self.item(id), CB_SETCURSEL, index, 0) },
            index as isize
        );
        self.command(id, CBN_SELCHANGE);
    }

    fn modifiers(&self, id: i32, value: u32) {
        self.combo(id, MODIFIERS.iter().position(|m| m.0 == value).unwrap());
    }

    fn shortcut_key(&self, id: i32, key: u8) {
        self.combo(id, 1 + KEYS.iter().position(|&k| k == key).unwrap());
    }

    fn select(&self, index: usize) {
        assert_eq!(
            unsafe { SendMessageW(self.item(LIST), LB_SETCURSEL, index, 0) },
            index as isize
        );
        self.command(LIST, LBN_SELCHANGE);
    }

    fn enabled(&self, id: i32) -> bool {
        unsafe { IsWindowEnabled(self.item(id)) != 0 }
    }

    fn key(&self, id: i32, key: VIRTUAL_KEY) {
        let msg = MSG {
            hwnd: self.item(id),
            message: WM_KEYDOWN,
            wParam: key as usize,
            ..Default::default()
        };
        unsafe {
            SetFocus(msg.hwnd);
            assert_ne!(IsDialogMessageW(self.0, &msg), 0);
        }
    }

    fn quiet(&self) {
        assert!(matches!(self.1.try_recv(), Err(TryRecvError::Empty)));
    }

    fn action(&self) -> Action {
        let action = self.1.try_recv().unwrap();
        if matches!(action, Action::Apply(..)) {
            panel::finish_apply(self.0, true);
        }
        action
    }

    fn preview(&self) -> Settings {
        let Action::Preview(s) = self.action() else {
            panic!("expected Preview")
        };
        self.quiet();
        s
    }

    fn closed(&self) {
        // Commands from the buttons finish before the owning UI thread tears
        // down the controls. Direct WM_CLOSE / DestroyWindow are already done.
        unsafe {
            if IsWindow(self.0) != 0 {
                let mut msg = MSG::default();
                assert_ne!(
                    PeekMessageW(&mut msg, self.0, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                    0
                );
                DispatchMessageW(&msg);
            }
        }
        assert!(matches!(self.action(), Action::Closed));
        assert!(matches!(self.1.try_recv(), Err(TryRecvError::Disconnected)));
        assert_eq!(unsafe { IsWindow(self.0) }, 0);
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        if unsafe { IsWindow(self.0) } != 0 {
            unsafe {
                DestroyWindow(self.0);
            }
        }
    }
}

#[test]
fn close_buttons_return_before_destruction_and_only_commit_once() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    for first in [IDOK, IDCANCEL] {
        let d = Dialog::open(Settings::default(), false);
        d.click(first);
        assert_ne!(unsafe { IsWindow(d.item(first)) }, 0);
        d.click(IDOK);
        d.click(IDCANCEL);
        if first == IDOK {
            assert!(matches!(d.action(), Action::Apply(..)));
        }
        d.quiet();
        d.closed();
    }
}

#[test]
fn preview_tracks_activation_without_changing_the_draft() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    d.click(MEDIA);
    d.edit(EXCLUDED, "edge");
    for active in [true, false, true] {
        unsafe {
            SendMessageW(d.0, WM_ACTIVATEAPP, active as usize, 0);
        }
        assert_eq!(panel::preview_active(d.0), active);
        assert_eq!(d.text(EXCLUDED), "edge");
        d.quiet();
    }
    d.click(IDCANCEL);
    d.closed();
    assert!(!panel::preview_active(d.0));
}

#[test]
fn failed_apply_keeps_all_draft_rules_and_can_be_retried_or_cancelled() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    for retry in [true, false] {
        let d = Dialog::open(Settings::default(), false);
        d.combo(LANGUAGE, 1);
        let edit = d.preview();
        d.click(MEDIA);
        d.edit(EXCLUDED, "chrome");
        d.click(STICKY);
        d.click(GAMES);
        d.click(GAME_AUTO);
        d.edit(GAME_EXE, "example.exe");
        d.click(GAME_SET);
        d.click(IDOK);
        let Action::Apply(s, rules) = d.1.try_recv().unwrap() else {
            panic!("apply")
        };
        assert_eq!(s, edit);
        assert!(rules.game_auto && rules.media.sticky);
        assert_eq!(rules.game_rules["example.exe"], "Gaming");
        assert_eq!(rules.media.excluded, ["chrome"]);
        d.click(IDOK);
        d.click(IDCANCEL);
        unsafe {
            SendMessageW(d.0, WM_CLOSE, 0, 0);
        }
        d.quiet();
        panel::finish_apply(d.0, false);
        assert_ne!(unsafe { IsWindowVisible(d.0) }, 0);
        assert_eq!(d.text(GAME_EXE), "example.exe");
        let mut msg = MSG::default();
        assert_eq!(
            unsafe { PeekMessageW(&mut msg, d.0, WM_CLOSE, WM_CLOSE, PM_NOREMOVE) },
            0
        );
        if retry {
            d.click(IDOK);
            assert!(
                matches!(d.action(),Action::Apply(next, state) if next == edit && state == rules)
            );
        } else {
            d.click(IDCANCEL);
        }
        d.closed();
    }
}

#[test]
fn startup_cancel_and_destroy_are_independent() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), true);
    assert_eq!(d.text(IDOK), "확인");
    assert_eq!(unsafe { IsDlgButtonChecked(d.0, STARTUP) }, BST_CHECKED);
    d.click(STARTUP);
    assert!(matches!(d.action(), Action::Startup(false)));
    d.quiet();
    d.click(IDCANCEL);
    d.closed();
    for close in [true, false] {
        let d = Dialog::open(Settings::default(), false);
        unsafe {
            if close {
                SendMessageW(d.0, WM_CLOSE, 0, 0);
            } else {
                DestroyWindow(d.0);
            }
        }
        d.closed();
    }
}

#[test]
fn startup_failure_restores_the_checkbox_without_retrying() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    for enabled in [false, true] {
        let d = Dialog::open(Settings::default(), enabled);
        d.click(STARTUP);
        assert!(matches!(d.action(), Action::Startup(on) if on != enabled));
        panel::sync_startup(d.0, enabled);
        assert_eq!(
            unsafe { IsDlgButtonChecked(d.0, STARTUP) } == BST_CHECKED,
            enabled
        );
        d.quiet();
        d.click(IDCANCEL);
        d.closed();
        panel::sync_startup(d.0, !enabled);
    }
}

#[test]
fn shortcut_registration_and_edits_survive_refresh_and_failed_saves() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let saved = Shortcuts {
        toggle: Some(Shortcut {
            modifiers: MOD_CONTROL | MOD_SHIFT,
            key: VK_F11 as u8,
        }),
        peek: Some(Shortcut {
            modifiers: MOD_ALT | MOD_SHIFT,
            key: b'7',
        }),
    };
    let mut store = Store {
        shortcuts: saved,
        ..Store::default()
    };
    assert!(store.save_preset("Work", Settings::default()));
    let d = Dialog::open_store(&store, false);
    d.click(SHORTCUTS);
    assert_eq!(d.text(SHORTCUTS), "단축키");
    assert_eq!(d.text(TOGGLE_MODIFIERS), "Ctrl+Shift");
    assert_eq!(d.text(TOGGLE_KEY), "F11");
    assert_eq!(d.text(PEEK_KEY), "7");
    assert!(d.text(SHORTCUT).contains("확인 중"));
    panel::sync_shortcuts(
        d.0,
        Shortcuts {
            toggle: None,
            ..saved
        },
    );
    assert!(d.text(SHORTCUT).ends_with("등록 안 됨"));
    assert!(d.text(TOGGLE_STATUS).contains("Ctrl+Shift+F11"));
    assert!(!d.text(TOGGLE_STATUS).contains("저장 전"));
    assert!(d.text(PEEK_STATUS).contains("Alt+Shift+7"));
    d.modifiers(TOGGLE_MODIFIERS, MOD_CONTROL | MOD_ALT | MOD_SHIFT);
    d.shortcut_key(TOGGLE_KEY, b'9');
    d.click(PEEK_CLEAR);
    d.modifiers(PEEK_MODIFIERS, MOD_CONTROL | MOD_SHIFT);
    assert_eq!(d.text(PEEK_KEY), "없음");
    assert!(d.text(PEEK_STATUS).contains("저장 전"));
    d.quiet();

    d.click(GENERAL);
    d.combo(LANGUAGE, 1);
    let english = d.preview();
    assert_eq!(d.text(SHORTCUTS), "Shortcuts");
    assert_eq!(d.text(PEEK_KEY), "None");
    assert_eq!(d.text(PEEK_CLEAR), "Clear");
    assert!(d.text(SHORTCUT).ends_with("Not registered"));
    assert!(d.text(TOGGLE_STATUS).contains("Unsaved"));
    d.click(PRESETS);
    d.edit(NAME, "New");
    d.click(SAVE);
    assert!(matches!(d.action(), Action::SavePreset(_, settings) if settings == english));
    panel::sync_presets(d.0, &store);
    d.select(0);
    d.preview();
    d.select(3);
    let settings = d.preview();
    assert_eq!(settings.language, "ko");
    d.click(SHORTCUTS);
    assert_eq!(d.text(PEEK_MODIFIERS), "Ctrl+Shift");
    d.shortcut_key(PEEK_KEY, VK_F1 as u8);
    panel::sync_shortcuts(d.0, saved);
    assert!(d.text(SHORTCUT).ends_with("Ctrl+Shift+F11"));
    assert_eq!(d.text(TOGGLE_MODIFIERS), "Ctrl+Alt+Shift");
    assert_eq!(d.text(TOGGLE_KEY), "9");
    assert!(d.text(TOGGLE_STATUS).contains("저장 전"));
    d.quiet();

    d.click(IDOK);
    let Action::Apply(first, rules) = d.1.try_recv().unwrap() else {
        panic!("apply")
    };
    assert_eq!(first, settings);
    assert_eq!(
        rules.shortcuts.toggle.unwrap().to_string(),
        "Ctrl+Alt+Shift+9"
    );
    assert_eq!(rules.shortcuts.peek.unwrap().to_string(), "Ctrl+Shift+F1");
    panel::finish_apply(d.0, false);
    panel::sync_shortcuts(
        d.0,
        Shortcuts {
            peek: None,
            ..saved
        },
    );
    assert!(d.text(PEEK_STATUS).contains("등록 안 됨"));
    assert!(d.text(PEEK_STATUS).contains("저장 전"));
    assert_eq!(d.text(PEEK_KEY), "F1");
    d.click(IDOK);
    assert!(matches!(d.action(), Action::Apply(s, r) if s == first && r == rules));
    d.closed();
    panel::sync_shortcuts(d.0, saved);
}

#[test]
fn duplicate_shortcuts_block_apply_from_any_page_until_fixed() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    panel::sync_shortcuts(d.0, Shortcuts::default());
    d.click(SHORTCUTS);
    assert!(d.text(SHORTCUT).ends_with("Ctrl+Alt+O"));
    assert_eq!(d.text(TOGGLE_KEY), "O");
    assert_eq!(d.text(PEEK_KEY), "없음");
    d.shortcut_key(PEEK_KEY, b'O');
    assert!(d.text(SHORTCUT_NOTE).contains("서로 다른"));
    d.click(GENERAL);
    d.combo(LANGUAGE, 1);
    d.preview();
    d.click(IDOK);
    d.quiet();
    assert_eq!(unsafe { IsDlgButtonChecked(d.0, SHORTCUTS) }, BST_CHECKED);
    assert_eq!(unsafe { GetFocus() }, d.item(PEEK_KEY));
    assert!(d.text(SHORTCUT_NOTE).contains("different"));
    d.key(PEEK_KEY, VK_RETURN);
    d.quiet();
    d.key(PEEK_KEY, VK_DOWN);
    assert_eq!(d.text(PEEK_KEY), "P");
    assert!(!d.text(SHORTCUT_NOTE).contains("different"));
    d.key(PEEK_KEY, VK_RETURN);
    let Action::Apply(_, rules) = d.action() else {
        panic!("apply")
    };
    assert_eq!(rules.shortcuts.peek.unwrap().to_string(), "Ctrl+Alt+P");
    d.closed();
}

#[test]
fn clear_and_default_work_per_shortcut_and_on_full_reset() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let off = Shortcuts {
        toggle: None,
        peek: None,
    };
    let d = Dialog::open(Settings::default(), false);
    panel::sync_shortcuts(d.0, Shortcuts::default());
    d.click(SHORTCUTS);
    d.click(TOGGLE_CLEAR);
    assert_eq!(d.text(TOGGLE_KEY), "없음");
    assert!(d.text(SHORTCUT).ends_with("Ctrl+Alt+O"));
    d.click(IDOK);
    assert!(matches!(d.action(), Action::Apply(_, r) if r.shortcuts == off));
    d.closed();

    let d = Dialog::open_store(
        &Store {
            shortcuts: off,
            ..Store::default()
        },
        false,
    );
    panel::sync_shortcuts(d.0, off);
    d.click(SHORTCUTS);
    assert!(d.text(SHORTCUT).ends_with("사용 안 함"));
    assert_eq!(d.text(TOGGLE_KEY), "없음");
    d.modifiers(TOGGLE_MODIFIERS, MOD_ALT | MOD_SHIFT);
    d.shortcut_key(TOGGLE_KEY, b'A');
    d.shortcut_key(PEEK_KEY, b'O');
    d.click(TOGGLE_DEFAULT);
    assert_eq!(d.text(TOGGLE_MODIFIERS), "Ctrl+Alt");
    assert_eq!(d.text(TOGGLE_KEY), "O");
    assert!(d.text(SHORTCUT_NOTE).contains("서로 다른"));
    d.click(PEEK_DEFAULT);
    assert_eq!(d.text(PEEK_KEY), "없음");
    assert!(!d.text(SHORTCUT_NOTE).contains("서로 다른"));
    d.click(TOGGLE_CLEAR);
    d.modifiers(PEEK_MODIFIERS, MOD_ALT | MOD_SHIFT);
    d.shortcut_key(PEEK_KEY, b'Z');
    d.quiet();
    d.click(RESET);
    assert_eq!(d.preview(), Settings::default());
    assert_eq!(d.text(PEEK_MODIFIERS), "Ctrl+Alt");
    assert_eq!(d.text(PEEK_KEY), "없음");
    assert!(d.text(SHORTCUT).ends_with("사용 안 함"));
    d.click(IDOK);
    assert!(matches!(d.action(), Action::Apply(_, r) if r.shortcuts == Shortcuts::default()));
    d.closed();
}

#[test]
fn preview_fields_and_apply_in_order() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let settings = Settings {
        x: -320,
        y: 45,
        ..Settings::default()
    };
    let d = Dialog::open(settings, false);
    assert!(!d.enabled(SECONDS));
    d.combo(LANGUAGE, 1);
    assert_eq!(d.preview().language, "en");
    assert_eq!(d.text(IDOK), "OK");
    d.combo(SOURCE, 4);
    assert_eq!(d.preview().source, "edge");
    d.combo(DISPLAY, 1);
    assert_eq!(d.preview().display, "on_change");
    assert!(d.enabled(SECONDS));
    d.edit(SECONDS, "99");
    assert_eq!(d.preview().seconds, 60);
    d.command(SECONDS, EN_KILLFOCUS);
    assert_eq!(d.text(SECONDS), "60");
    d.edit(SECONDS, "0");
    assert_eq!(d.preview().seconds, 1);
    d.click(HIDE_IDLE);
    assert!(d.preview().hide_idle);
    d.click(LAYOUT);
    assert_eq!(unsafe { IsWindowVisible(d.item(SOURCE)) }, 0);
    assert_ne!(unsafe { IsWindowVisible(d.item(WIDTH)) }, 0);
    d.combo(CORNER, 4);
    assert_eq!(d.preview().corner, "free");
    assert!(!d.enabled(MARGIN));
    d.combo(CORNER, 3);
    assert_eq!(d.preview().corner, "br");
    d.edit(MARGIN, "301");
    assert_eq!(d.preview().margin, 300);
    d.edit(WIDTH, "1");
    assert_eq!(d.preview().width, 180);
    d.edit(OPACITY, "0");
    assert_eq!(d.preview().opacity, 0);
    for id in [
        ART,
        TITLE,
        DETAILS,
        TIME,
        LOCKED,
        CLICK_THROUGH,
        SCROLL,
        ANIMATE,
    ] {
        d.click(id);
        d.preview();
    }
    assert!(!d.enabled(PROGRESS));
    d.click(TITLE);
    assert!(d.preview().show_title);
    d.click(PROGRESS);
    let s = d.preview();
    assert!(!s.show_progress && !s.show_time && !s.show_art && !s.show_details);
    assert!(s.locked && s.click_through && s.scroll && s.animate);
    d.click(STYLE);
    d.combo(ALIGN, 1);
    assert_eq!(d.preview().align, "center");
    let n = unsafe { SendMessageW(d.item(FONT), CB_GETCOUNT, 0, 0) };
    assert!(n > 1, "installed fonts were not enumerated");
    let i = unsafe { SendMessageW(d.item(FONT), CB_GETCURSEL, 0, 0) };
    d.combo(FONT, usize::from(i == 0));
    assert_ne!(d.preview().font, "Segoe UI");
    for (id, value) in [(TITLE_SIZE, "32"), (DETAIL_SIZE, "8"), (META_SIZE, "24")] {
        d.edit(id, value);
        d.preview();
    }
    d.edit(TITLE_COLOR, "#14");
    d.quiet();
    d.command(TITLE_COLOR, EN_KILLFOCUS);
    assert_eq!(d.text(TITLE_COLOR), "#F4F6FA");
    for id in [TITLE_COLOR, DETAIL_COLOR, META_COLOR, ACCENT] {
        d.edit(id, "ab03fe");
        d.preview();
    }
    d.click(AUTO_ACCENT);
    assert!(!d.enabled(ACCENT));
    let expected = d.preview();
    assert!(expected.auto_accent);
    assert_eq!((expected.x, expected.y), (-320, 45));
    assert_eq!(
        (
            expected.title_size,
            expected.detail_size,
            expected.meta_size
        ),
        (32, 8, 24)
    );
    assert_eq!(
        [
            expected.title_color,
            expected.detail_color,
            expected.meta_color,
            expected.accent
        ],
        [0xab03fe; 4]
    );
    d.click(IDOK);
    assert!(matches!(d.action(), Action::Apply(s,_) if s == expected));
    d.closed();
}

#[test]
fn running_app_selection_only_fills_the_editor_and_retains_existing_rules() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store::default();
    store.game_rules.insert("game.exe".into(), "Desktop".into());
    let d = Dialog::open_store(&store, false);
    d.click(GAMES);
    assert_eq!(d.text(GAME_RUNNING), "실행 중인 앱…");
    d.edit(GAME_EXE, "unsaved");
    panel::simulate_game_pick(d.0, Ok(None));
    assert_eq!(d.text(GAME_EXE), "unsaved");
    panel::simulate_game_pick(d.0, Err(("종료", "Closed")));
    assert_eq!(d.text(GAME_NOTE), "종료");
    assert_eq!(d.text(GAME_EXE), "unsaved");
    panel::simulate_game_pick(d.0, Ok(Some("game.exe".into())));
    assert_eq!(d.text(GAME_MODE), "Desktop");
    assert!(d.enabled(GAME_DELETE));
    panel::simulate_game_pick(d.0, Ok(Some("new.exe".into())));
    assert_eq!(d.text(GAME_EXE), "new.exe");
    assert!(!d.enabled(GAME_DELETE));
    d.quiet();
    d.click(IDOK);
    let Action::Apply(_, rules) = d.action() else {
        panic!("apply")
    };
    assert_eq!(rules.game_rules, store.game_rules);
    assert!(!rules.game_auto);
    d.closed();
}

#[test]
fn game_monitor_is_explicit_per_executable_and_only_available_for_corners() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store::default();
    store.save_preset(
        "Free",
        Settings {
            corner: "free".into(),
            ..Settings::default()
        },
    );
    let d = Dialog::open_store(&store, false);
    d.click(GAMES);
    let follows = || unsafe { IsDlgButtonChecked(d.0, GAME_FOLLOW) == BST_CHECKED };
    d.edit(GAME_EXE, "one.exe");
    assert!(!follows() && d.enabled(GAME_FOLLOW));
    d.click(GAME_FOLLOW);
    d.click(GAME_SET);
    assert!(follows());
    d.edit(GAME_EXE, "two.exe");
    assert!(!follows());
    d.click(GAME_FOLLOW);
    d.combo(GAME_MODE, 3);
    assert!(!follows() && !d.enabled(GAME_FOLLOW));
    d.click(GAME_SET);
    d.combo(GAME_MODE, 4);
    assert!(!follows() && !d.enabled(GAME_FOLLOW));
    panel::simulate_game_pick(d.0, Ok(Some("one.exe".into())));
    assert!(follows() && d.enabled(GAME_FOLLOW));
    d.click(IDOK);
    let Action::Apply(_, rules) = d.action() else {
        panic!("apply")
    };
    assert_eq!(rules.game_follow, ["one.exe".to_owned()].into());
    store.game_rules = rules.game_rules;
    store.game_follow = rules.game_follow;
    d.closed();

    let d = Dialog::open_store(&store, false);
    d.click(GAMES);
    unsafe {
        SendMessageW(d.item(GAME_LIST), LB_SETCURSEL, 0, 0);
    }
    d.command(GAME_LIST, LBN_SELCHANGE);
    assert_eq!(unsafe { IsDlgButtonChecked(d.0, GAME_FOLLOW) }, BST_CHECKED);
    d.click(GAME_DELETE);
    d.click(IDOK);
    let Action::Apply(_, rules) = d.action() else {
        panic!("apply")
    };
    assert!(rules.game_follow.is_empty());
    assert_eq!(rules.game_rules["two.exe"], "Free");
    d.closed();
}

#[test]
fn game_rules_edit_without_launching_and_keep_only_file_names() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    d.click(GAMES);
    assert!(unsafe { IsWindowVisible(d.item(GAME_EXE)) } != 0);
    assert_eq!(unsafe { IsDlgButtonChecked(d.0, GAME_AUTO) }, BST_UNCHECKED);
    assert_eq!(d.text(GAME_MODE), "Gaming");
    d.click(GAME_AUTO);
    d.edit(GAME_EXE, "launcher.exe --args");
    assert!(!d.enabled(GAME_SET));
    d.edit(GAME_EXE, r"C:\Example\Games\My Game.EXE");
    assert!(d.enabled(GAME_SET));
    d.click(GAME_SET);
    assert_eq!(d.text(GAME_EXE), "my game.exe");
    assert!(d.enabled(GAME_DELETE));
    d.combo(GAME_MODE, 1);
    d.click(GAME_SET);
    assert_eq!(
        unsafe { SendMessageW(d.item(GAME_LIST), LB_GETCOUNT, 0, 0) },
        1
    );
    d.edit(GAME_EXE, "hidden.exe");
    d.combo(GAME_MODE, 3);
    d.click(GAME_SET);
    assert_eq!(d.text(GAME_MODE), "오버레이 숨김");
    d.edit(GAME_EXE, "temporary.exe");
    d.click(GAME_SET);
    d.click(GAME_DELETE);
    assert_eq!(
        unsafe { SendMessageW(d.item(GAME_LIST), LB_GETCOUNT, 0, 0) },
        2
    );
    unsafe {
        SendMessageW(d.item(GAME_LIST), LB_SETCURSEL, 1, 0);
    }
    d.command(GAME_LIST, LBN_SELCHANGE);
    assert_eq!(d.text(GAME_EXE), "my game.exe");
    assert_eq!(d.text(GAME_MODE), "Desktop");
    d.click(GENERAL);
    d.combo(LANGUAGE, 1);
    assert_eq!(d.preview().language, "en");
    d.click(GAMES);
    assert_eq!(d.text(GAMES), "Games");
    assert_eq!(d.text(GAME_RUNNING), "Running apps…");
    d.click(IDOK);
    let Action::Apply(_, rules) = d.action() else {
        panic!("apply")
    };
    assert!(rules.game_auto);
    assert_eq!(rules.game_rules["my game.exe"], "Desktop");
    assert_eq!(rules.game_rules["hidden.exe"], "");
    assert_eq!(rules.game_rules.len(), 2);
    d.closed();
}

#[test]
fn game_rules_follow_custom_preset_save_deletion_and_cancel() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    d.click(PRESETS);
    d.edit(NAME, "레이싱");
    d.click(SAVE);
    assert!(matches!(d.action(), Action::SavePreset(_, _)));
    d.click(GAMES);
    d.edit(GAME_EXE, "demo.exe");
    d.combo(GAME_MODE, 3);
    assert_eq!(d.text(GAME_MODE), "레이싱");
    d.click(GAME_SET);
    d.click(PRESETS);
    d.click(DELETE);
    assert!(matches!(d.action(), Action::DeletePreset(_)));
    d.click(GAMES);
    assert_eq!(
        unsafe { SendMessageW(d.item(GAME_LIST), LB_GETCOUNT, 0, 0) },
        0
    );
    d.click(GAME_AUTO);
    d.click(IDCANCEL);
    d.closed();
}

#[test]
fn media_rules_are_global_editable_and_cancelable() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    d.click(MEDIA);
    assert_eq!(d.text(PRIORITY), "spotify");
    assert!(unsafe { IsWindowVisible(d.item(STICKY)) } != 0);
    d.edit(PRIORITY, " Edge, Spotify,edge ; Chrome ");
    d.combo(APP_LIST, 3);
    d.click(PREFER_APP);
    assert_eq!(d.text(PRIORITY), "music.test, edge, spotify, chrome");
    d.combo(APP_LIST, 1);
    d.click(EXCLUDE_APP);
    assert_eq!(d.text(EXCLUDED), "chrome");
    d.click(STICKY);
    d.click(PRESETS);
    d.select(0);
    d.preview();
    d.click(MEDIA);
    assert_eq!(d.text(PRIORITY), "music.test, edge, spotify");
    d.click(IDOK);
    let Action::Apply(_, rules) = d.action() else {
        panic!("apply")
    };
    assert!(rules.media.sticky);
    assert_eq!(rules.media.excluded, ["chrome"]);
    assert_eq!(rules.media.priority, ["music.test", "edge", "spotify"]);
    d.closed();

    let d = Dialog::open(Settings::default(), false);
    d.click(MEDIA);
    d.edit(EXCLUDED, "Spotify");
    d.click(IDCANCEL);
    d.closed();
}

#[test]
fn full_media_list_keeps_its_last_app_and_the_opposite_list() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    for (full, other, add) in [
        (EXCLUDED, PRIORITY, EXCLUDE_APP),
        (PRIORITY, EXCLUDED, PREFER_APP),
    ] {
        let d = Dialog::open(Settings::default(), false);
        d.click(MEDIA);
        let apps = (1..=32)
            .map(|i| format!("demo{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        d.edit(full, &apps);
        d.edit(other, "chrome");
        d.combo(APP_LIST, 1);
        assert!(!d.enabled(add));
        assert!(d.text(MEDIA_NOTE).contains("가득"));
        d.command(add, BN_CLICKED);
        assert_eq!(d.text(full), apps);
        assert_eq!(d.text(other), "chrome");
        d.edit(full, &apps.replace("demo32", "edge"));
        d.combo(APP_LIST, 2);
        assert!(d.enabled(add));
        d.click(add);
        assert_eq!(
            d.text(full),
            format!("edge, {}", apps.trim_end_matches(", demo32"))
        );
        d.click(IDCANCEL);
        d.closed();
    }
}

#[test]
fn pasted_overflow_survives_refresh_and_blocks_apply_until_corrected() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    let too_many = (1..=35)
        .map(|i| format!("Demo{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    d.click(MEDIA);
    d.edit(EXCLUDED, &too_many);
    assert!(!d.enabled(PREFER_APP) && !d.enabled(EXCLUDE_APP));
    d.click(GENERAL);
    d.combo(LANGUAGE, 1);
    d.preview();
    d.click(IDOK);
    d.quiet();
    assert_eq!(unsafe { GetFocus() }, d.item(EXCLUDED));
    assert!(d.text(MEDIA_NOTE).contains("32"));
    assert_eq!(d.text(EXCLUDED), too_many);
    d.edit(EXCLUDED, "Chrome, Chrome, Edge");
    assert!(d.enabled(EXCLUDE_APP));
    d.click(IDOK);
    let Action::Apply(_, rules) = d.action() else {
        panic!("apply")
    };
    assert_eq!(rules.media.excluded, ["chrome", "edge"]);
    d.closed();
}

#[test]
fn text_effects_preview_colors_limits_presets_and_apply() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    d.click(EFFECTS);
    assert_ne!(unsafe { IsWindowVisible(d.item(OUTLINE_WIDTH)) }, 0);
    assert_eq!(d.text(OUTLINE_WIDTH), "1.5 px");
    assert!(!d.enabled(OUTLINE_COLOR) && !d.enabled(PICK + OUTLINE_COLOR));
    assert!(!d.enabled(SHADOW_COLOR) && !d.enabled(SHADOW_DISTANCE));
    d.combo(OUTLINE_WIDTH, 0);
    assert_eq!(d.preview().outline_half_px, 0);
    assert!(!d.enabled(OUTLINE_AUTO));
    d.combo(OUTLINE_WIDTH, 5);
    assert_eq!(d.preview().outline_half_px, 5);
    d.click(OUTLINE_AUTO);
    assert!(!d.preview().outline_auto);
    assert!(d.enabled(OUTLINE_COLOR) && d.enabled(PICK + OUTLINE_COLOR));
    d.edit(OUTLINE_COLOR, "#15D3FE");
    assert_eq!(d.preview().outline_color, 0x15d3fe);
    d.edit(OUTLINE_COLOR, "#123");
    d.command(OUTLINE_COLOR, EN_KILLFOCUS);
    d.quiet();
    assert_eq!(d.text(OUTLINE_COLOR), "#15D3FE");
    d.click(SHADOW);
    assert!(d.preview().shadow_enabled);
    assert!(d.enabled(SWATCH + SHADOW_COLOR) && d.enabled(SPIN + SHADOW_DISTANCE));
    d.edit(SHADOW_COLOR, "fe1344");
    assert_eq!(d.preview().shadow_color, 0xfe1344);
    d.edit(SHADOW_OPACITY, "150");
    assert_eq!(d.preview().shadow_opacity, 100);
    d.edit(SHADOW_DISTANCE, "9");
    assert_eq!(d.preview().shadow_distance, 6);
    d.click(GENERAL);
    d.combo(LANGUAGE, 1);
    let expected = d.preview();
    d.click(EFFECTS);
    assert_eq!(d.text(EFFECTS), "Effects");
    assert_eq!(d.text(OUTLINE_WIDTH), "2.5 px");
    assert_eq!(d.text(SHADOW_COLOR), "#FE1344");
    d.click(PRESETS);
    d.edit(NAME, "Contrast");
    d.click(SAVE);
    assert!(matches!(d.action(), Action::SavePreset(_, s) if s == expected));
    d.select(0);
    let gaming = d.preview();
    assert_eq!((gaming.opacity, gaming.title_color), (0, 0xffffff));
    d.select(3);
    assert_eq!(d.preview(), expected);
    d.click(IDOK);
    let Action::Apply(applied, _) = d.action() else {
        panic!("expected Apply");
    };
    assert_eq!(applied, expected);
    d.closed();

    let path = std::env::temp_dir().join(format!("overlay-effects-{}.json", std::process::id()));
    let store = Store {
        active: applied,
        ..Store::default()
    };
    store.save(&path).unwrap();
    let restored = Store::load(&path).unwrap().active;
    assert_eq!(restored, expected);
    let reopened = Dialog::open(restored, false);
    reopened.click(EFFECTS);
    assert_eq!(reopened.text(OUTLINE_WIDTH), "2.5 px");
    assert_eq!(reopened.text(OUTLINE_COLOR), "#15D3FE");
    assert_eq!(reopened.text(SHADOW_COLOR), "#FE1344");
    assert_eq!(reopened.text(SHADOW_OPACITY), "100");
    assert_eq!(reopened.text(SHADOW_DISTANCE), "6");
    reopened.click(SHADOW);
    assert!(!reopened.preview().shadow_enabled);
    reopened.click(IDCANCEL);
    reopened.closed();
    assert_eq!(Store::load(&path).unwrap().active, expected);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn builtins_keep_edited_language_and_source_while_custom_restores_both() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    d.combo(SOURCE, 4);
    let saved = d.preview();
    d.click(PRESETS);
    d.edit(NAME, "Work");
    d.click(SAVE);
    assert!(matches!(d.action(), Action::SavePreset(_, s) if s == saved));

    d.click(GENERAL);
    d.combo(LANGUAGE, 1);
    d.preview();
    d.combo(SOURCE, 3);
    let edited = d.preview();
    d.click(PRESETS);
    for (i, name) in ["Gaming", "Desktop", "Minimal"].iter().enumerate() {
        d.select(i);
        assert_eq!(d.preview(), edited.preset(name));
        assert_eq!(d.text(IDOK), "OK");
        assert_eq!(d.text(SOURCE), "Chrome");
    }
    d.select(3);
    assert_eq!(d.preview(), saved);
    assert_eq!(d.text(IDOK), "확인");
    assert_eq!(d.text(SOURCE), "Edge");
    d.select(0);
    let expected = saved.preset("Gaming");
    assert_eq!(d.preview(), expected);
    d.click(IDOK);
    assert!(matches!(d.action(), Action::Apply(s, _) if s == expected));
    d.closed();
}

#[test]
fn failed_preset_save_and_overwrite_keep_the_draft_and_restore_choices() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store::default();
    let original = store.active.preset("Minimal");
    assert!(store.save_preset("Work", original.clone()));
    let d = Dialog::open_store(&store, false);
    d.click(LAYOUT);
    d.edit(WIDTH, "530");
    let edited = d.preview();
    d.click(GAMES);
    d.edit(GAME_EXE, "unfinished");
    d.combo(GAME_MODE, 4);
    d.click(PRESETS);
    for name in ["  New  ", "Work"] {
        d.edit(NAME, name);
        d.click(SAVE);
        assert!(matches!(d.action(), Action::SavePreset(n, s) if n == name.trim() && s == edited));
        panel::sync_presets(d.0, &store);
        d.quiet();
        assert_eq!(unsafe { SendMessageW(d.item(LIST), LB_GETCOUNT, 0, 0) }, 4);
        assert_eq!(
            unsafe { SendMessageW(d.item(GAME_MODE), CB_GETCOUNT, 0, 0) },
            5
        );
        assert_eq!(d.text(NAME), name);
        assert!(d.enabled(SAVE) && !d.enabled(DELETE));
        assert_eq!(d.text(WIDTH), "530");
        assert_eq!(d.text(GAME_EXE), "unfinished");
        assert_eq!(d.text(GAME_MODE), "오버레이 숨김");
        assert!(!d.enabled(GAME_SET));
    }
    d.select(3);
    assert_eq!(d.preview(), original);
    d.click(IDCANCEL);
    d.closed();
    panel::sync_presets(d.0, &store);
}

#[test]
fn failed_preset_delete_restores_only_removed_draft_rules() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = Store::default();
    assert!(store.save_preset("Work", Settings::default()));
    store.game_rules.insert("old.exe".into(), "Work".into());
    store.game_rules.insert("changed.exe".into(), "Work".into());
    store.game_follow = ["old.exe".to_owned(), "changed.exe".to_owned()].into();
    let d = Dialog::open_store(&store, false);
    d.click(PRESETS);
    // The dialog appends new items even if the store sorts them before Work.
    d.edit(NAME, "Arcade");
    d.click(SAVE);
    let Action::SavePreset(name, value) = d.action() else {
        panic!("expected SavePreset")
    };
    assert!(store.save_preset(&name, value));
    d.select(3);
    d.preview();
    d.click(LAYOUT);
    d.edit(WIDTH, "530");
    let edited = d.preview();
    d.click(MEDIA);
    d.edit(PRIORITY, "Edge, Chrome");
    d.click(GAMES);
    d.click(GAME_AUTO);
    d.edit(GAME_EXE, "changed.exe");
    d.combo(GAME_MODE, 5);
    d.click(GAME_SET);
    d.edit(GAME_EXE, "new.exe");
    d.combo(GAME_MODE, 3);
    d.click(GAME_FOLLOW);
    d.click(GAME_SET);
    d.click(PRESETS);
    d.click(DELETE);
    assert!(matches!(d.action(), Action::DeletePreset(name) if name == "Work"));
    assert_eq!(
        unsafe { SendMessageW(d.item(GAME_LIST), LB_GETCOUNT, 0, 0) },
        1
    );
    panel::sync_presets(d.0, &store);
    d.quiet();
    assert_eq!(d.text(NAME), "Work");
    assert_eq!(unsafe { SendMessageW(d.item(LIST), LB_GETCURSEL, 0, 0) }, 3);
    assert!(d.enabled(DELETE));
    assert_eq!(d.text(GAME_EXE), "new.exe");
    assert_eq!(d.text(GAME_MODE), "Work");
    assert!(d.enabled(GAME_DELETE));
    assert_eq!(
        unsafe { SendMessageW(d.item(GAME_LIST), LB_GETCOUNT, 0, 0) },
        3
    );
    assert_eq!(
        unsafe { SendMessageW(d.item(GAME_LIST), LB_GETCURSEL, 0, 0) },
        1
    );
    assert_eq!(d.text(PRIORITY), "Edge, Chrome");
    d.click(IDOK);
    let Action::Apply(s, rules) = d.action() else {
        panic!("expected Apply")
    };
    assert_eq!(s, edited);
    assert_eq!(rules.media.priority, ["edge", "chrome"]);
    assert!(rules.game_auto);
    assert_eq!(rules.game_rules.len(), 3);
    assert_eq!(rules.game_rules["old.exe"], "Work");
    assert_eq!(rules.game_rules["new.exe"], "Work");
    assert_eq!(rules.game_rules["changed.exe"], "");
    assert_eq!(
        rules.game_follow,
        ["old.exe".to_owned(), "new.exe".to_owned()].into()
    );
    d.closed();
}

#[test]
fn presets_are_updated_locally_and_reset_preserves_startup() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), true);
    d.click(PRESETS);
    for (i, name) in ["Gaming", "Desktop", "Minimal"].iter().enumerate() {
        d.select(i);
        assert_eq!(d.preview(), Settings::default().preset(name));
        assert_eq!(d.text(NAME), *name);
        assert!(!d.enabled(DELETE) && !d.enabled(SAVE));
        d.command(DELETE, BN_CLICKED);
        d.command(SAVE, BN_CLICKED);
        d.quiet();
    }
    for invalid in [" ", "gaMinG", &"가".repeat(65)] {
        d.edit(NAME, invalid);
        assert!(!d.enabled(SAVE));
    }
    d.edit(NAME, "  운전 🎵  ");
    assert!(d.enabled(SAVE));
    d.click(SAVE);
    assert!(
        matches!(d.action(), Action::SavePreset(n, s) if n == "운전 🎵" && s == Settings::default().preset("Minimal"))
    );
    assert_eq!(d.text(SAVE), "덮어쓰기");
    d.select(0);
    let gaming = d.preview();
    d.edit(NAME, "운전 🎵");
    assert!(!d.enabled(DELETE));
    d.click(SAVE);
    assert!(matches!(d.action(), Action::SavePreset(n, s) if n == "운전 🎵" && s == gaming));
    assert_eq!(unsafe { SendMessageW(d.item(LIST), LB_GETCOUNT, 0, 0) }, 4);
    d.select(1);
    d.preview();
    d.select(3);
    assert_eq!(d.preview(), gaming);
    d.click(DELETE);
    assert!(matches!(d.action(), Action::DeletePreset(n) if n == "운전 🎵"));
    assert_eq!(unsafe { SendMessageW(d.item(LIST), LB_GETCOUNT, 0, 0) }, 3);
    d.click(RESET);
    assert_eq!(d.preview(), Settings::default());
    assert_eq!(unsafe { IsDlgButtonChecked(d.0, STARTUP) }, BST_CHECKED);
    d.click(IDCANCEL);
    d.closed();
}

#[test]
fn page_navigation_and_duration_help_follow_the_selected_language() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    assert_eq!(d.text(DURATION_NOTE), "곡 변경 시에만 사용");
    d.combo(LANGUAGE, 1);
    d.preview();
    assert_eq!(d.text(DURATION_NOTE), "Only on track change");
    d.combo(DISPLAY, 1);
    d.preview();
    assert_eq!(d.text(DURATION_NOTE), "seconds (1–60)");
    let pages = [
        (GENERAL, LANGUAGE),
        (MEDIA, STICKY),
        (GAMES, GAME_AUTO),
        (LAYOUT, ART),
        (STYLE, FONT),
        (EFFECTS, SHADOW),
        (SHORTCUTS, TOGGLE_KEY),
        (PRESETS, LIST),
    ];
    for (page, _) in pages {
        d.click(page);
        for (other, item) in pages {
            assert_eq!(
                unsafe { IsDlgButtonChecked(d.0, other) } == BST_CHECKED,
                page == other
            );
            assert_eq!(unsafe { IsWindowVisible(d.item(item)) } != 0, page == other);
        }
        d.quiet();
    }
    d.click(IDCANCEL);
    d.closed();
}

#[test]
fn game_placeholder_tracks_add_remove_and_page_switch() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    d.click(GAMES);
    let styled = !unsafe { GetDlgItem(d.0, FRAME + GAME_LIST) }.is_null();
    if styled {
        assert_eq!(unsafe { IsWindowVisible(d.item(GAME_LIST)) }, 0);
        assert!(!d.text(FRAME + GAME_LIST).is_empty());
        unsafe {
            SendMessageW(d.item(FRAME + GAME_EXE), WM_LBUTTONDOWN, 0, 0);
            assert_eq!(GetFocus(), d.item(GAME_EXE));
        }
    }
    d.edit(GAME_EXE, "sample.exe");
    d.click(GAME_SET);
    assert_ne!(unsafe { IsWindowVisible(d.item(GAME_LIST)) }, 0);
    d.click(STYLE);
    assert_eq!(unsafe { IsWindowVisible(d.item(GAME_LIST)) }, 0);
    d.click(GAMES);
    assert_ne!(unsafe { IsWindowVisible(d.item(GAME_LIST)) }, 0);
    d.click(GAME_DELETE);
    if styled {
        assert_eq!(unsafe { IsWindowVisible(d.item(GAME_LIST)) }, 0);
        assert!(!d.text(FRAME + GAME_LIST).is_empty());
    }
    d.quiet();
    d.click(IDCANCEL);
    d.closed();
}

#[test]
fn arrow_keys_move_the_sidebar_selection_and_wrap_without_applying() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    let mut current = GENERAL;
    for (key, next, item) in [
        (VK_DOWN, MEDIA, STICKY),
        (VK_DOWN, GAMES, GAME_EXE),
        (VK_UP, MEDIA, PRIORITY),
        (VK_UP, GENERAL, LANGUAGE),
        (VK_UP, PRESETS, LIST),
        (VK_UP, SHORTCUTS, PEEK_KEY),
        (VK_UP, EFFECTS, SHADOW),
        (VK_DOWN, SHORTCUTS, TOGGLE_KEY),
        (VK_DOWN, PRESETS, LIST),
        (VK_DOWN, GENERAL, DISPLAY),
    ] {
        d.key(current, key);
        assert_eq!(unsafe { GetFocus() }, d.item(next));
        assert_eq!(unsafe { IsDlgButtonChecked(d.0, next) }, BST_CHECKED);
        assert_ne!(unsafe { IsWindowVisible(d.item(item)) }, 0);
        d.quiet();
        current = next;
    }
    d.key(current, VK_ESCAPE);
    d.closed();
}

fn assert_page_layout(d: &Dialog) {
    use windows_sys::Win32::Graphics::Gdi::{IntersectRect, MapWindowPoints};
    unsafe {
        let mut client = RECT::default();
        assert_ne!(GetClientRect(d.0, &mut client), 0);
        MapWindowPoints(d.0, std::ptr::null_mut(), (&raw mut client).cast(), 2);
        let mut visible = Vec::new();
        let mut child = GetWindow(d.0, GW_CHILD);
        while !child.is_null() {
            let hwnd = child;
            child = GetWindow(hwnd, GW_HWNDNEXT);
            if IsWindowVisible(hwnd) == 0 {
                continue;
            }
            let id = GetDlgCtrlID(hwnd);
            let mut rect = RECT::default();
            assert_ne!(GetWindowRect(hwnd, &mut rect), 0);
            assert!(
                rect.left >= client.left
                    && rect.top >= client.top
                    && rect.right <= client.right
                    && rect.bottom <= client.bottom
                    && rect.right > rect.left
                    && rect.bottom > rect.top,
                "control {id} outside the dialog"
            );
            // Native group boxes intentionally contain their row's controls.
            if GetWindowLongW(hwnd, GWL_STYLE) & BS_TYPEMASK == BS_GROUPBOX {
                continue;
            }
            for (other, bounds) in &visible {
                if id == FRAME + other || *other == FRAME + id {
                    continue;
                }
                assert_eq!(
                    IntersectRect(&mut RECT::default(), &rect, bounds),
                    0,
                    "controls {id} and {other} overlap"
                );
            }
            visible.push((id, rect));
        }
    }
}

#[test]
fn shortcut_layout_and_tab_order_in_both_sizes_and_high_contrast() {
    use windows_sys::Win32::Graphics::Gdi::{
        RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
    };
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let store = Store {
        shortcuts: Shortcuts {
            toggle: Some(Shortcut {
                modifiers: MOD_CONTROL | MOD_ALT | MOD_SHIFT,
                key: VK_F11 as u8,
            }),
            peek: None,
        },
        ..Store::default()
    };
    for (compact, styled) in [(false, true), (true, true), (false, false), (true, false)] {
        let (tx, rx) = mpsc::channel();
        let hwnd =
            panel::open_with_layout(&store, vec![], false, tx, Some(compact), styled).unwrap();
        let d = Dialog(hwnd, rx);
        panel::sync_shortcuts(hwnd, store.shortcuts);
        assert!(d.text(SHORTCUT).ends_with("Ctrl+Alt+Shift+F11"));
        assert_eq!(
            unsafe { GetDlgItem(hwnd, FRAME + GAME_LIST) }.is_null(),
            !styled
        );
        for (id, count) in [
            (TOGGLE_MODIFIERS, MODIFIERS.len()),
            (TOGGLE_KEY, KEYS.len() + 1),
            (PEEK_MODIFIERS, MODIFIERS.len()),
            (PEEK_KEY, KEYS.len() + 1),
        ] {
            assert_eq!(
                unsafe { SendMessageW(d.item(id), CB_GETCOUNT, 0, 0) },
                count as isize
            );
        }
        for english in [false, true] {
            if english {
                d.click(GENERAL);
                d.combo(LANGUAGE, 1);
                d.preview();
            }
            d.click(GAMES);
            assert_page_layout(&d);
            d.click(SHORTCUTS);
            d.click(TOGGLE_CLEAR);
            panel::sync_shortcuts(
                hwnd,
                Shortcuts {
                    toggle: None,
                    peek: None,
                },
            );
            assert_page_layout(&d);
            let mut previous = SHORTCUTS;
            for id in [
                TOGGLE_MODIFIERS,
                TOGGLE_KEY,
                TOGGLE_CLEAR,
                TOGGLE_DEFAULT,
                PEEK_MODIFIERS,
                PEEK_KEY,
                PEEK_CLEAR,
                PEEK_DEFAULT,
                RESET,
                IDOK,
                IDCANCEL,
            ] {
                assert_ne!(unsafe { IsWindowVisible(d.item(id)) }, 0);
                assert_eq!(
                    unsafe { GetNextDlgTabItem(hwnd, d.item(previous), 0) },
                    d.item(id)
                );
                assert_eq!(
                    unsafe { GetNextDlgTabItem(hwnd, d.item(id), 1) },
                    d.item(previous)
                );
                previous = id;
            }
            assert_ne!(
                unsafe {
                    RedrawWindow(
                        hwnd,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
                    )
                },
                0
            );
            d.quiet();
        }
        d.key(PEEK_MODIFIERS, VK_ESCAPE);
        d.closed();
    }
}

#[test]
fn dialog_keyboard_navigation() {
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let d = Dialog::open(Settings::default(), false);
    let first = unsafe { GetNextDlgTabItem(d.0, d.item(GENERAL), 0) };
    assert_eq!(
        unsafe { GetDlgCtrlID(first) },
        LANGUAGE,
        "first tab stop on General"
    );
    let reverse = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    d.key(GENERAL, VK_TAB);
    assert_eq!(
        unsafe { GetFocus() },
        if reverse { d.item(IDCANCEL) } else { first },
        "Shift+Tab should wrap to Cancel, Tab should select Language (shift={reverse})"
    );
    d.key(LANGUAGE, VK_ESCAPE);
    d.closed();
    let d = Dialog::open(Settings::default(), false);
    d.click(LAYOUT);
    d.edit(WIDTH, "580");
    let expected = d.preview();
    d.key(WIDTH, VK_RETURN);
    assert!(matches!(d.action(), Action::Apply(s,_) if s == expected));
    d.closed();
}

#[test]
fn repeated_open_close_releases_native_resources() {
    use windows_sys::Win32::Graphics::Gdi::{
        RDW_ALLCHILDREN, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
    };
    use windows_sys::Win32::System::Threading::{
        GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources,
    };
    let _guard = UI.lock().unwrap_or_else(|e| e.into_inner());
    let count = || unsafe {
        [GR_GDIOBJECTS, GR_USEROBJECTS].map(|flag| GetGuiResources(GetCurrentProcess(), flag))
    };
    let cycle = |i| {
        eprintln!("cycle {i}: open");
        let d = Dialog::open(Settings::default(), false);
        eprintln!("cycle {i}: style");
        d.click(STYLE);
        eprintln!("cycle {i}: edit");
        d.edit(ACCENT, "#678ABC");
        assert_eq!(d.preview().accent, 0x678abc);
        // Exercise the custom paint path before closing, even when the test
        // driver would otherwise destroy the dialog before WM_PAINT runs.
        for page in [STYLE, EFFECTS, GAMES, SHORTCUTS, PRESETS] {
            d.click(page);
            assert_ne!(
                unsafe {
                    RedrawWindow(
                        d.0,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
                    )
                },
                0
            );
        }
        eprintln!("cycle {i}: cancel");
        d.click(IDCANCEL);
        d.closed();
        eprintln!("cycle {i}: closed, pump");
    };
    // Pump the creator thread after the deferred close to settle posted cleanup.
    let settled_count = || {
        for step in 0..=4 {
            if step != 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let mut msg = MSG::default();
            unsafe {
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        count()
    };
    for i in 0..3 {
        cycle(i);
        settled_count();
    }
    let before = count();
    let samples = (3..13)
        .map(|i| {
            cycle(i);
            settled_count()
        })
        .collect::<Vec<_>>();
    let after = samples[9];
    println!("GDI / USER handles: {before:?} -> {samples:?}");
    assert!(after[0] <= before[0] && after[1] <= before[1]);
}
