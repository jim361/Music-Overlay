//! Global shortcuts are edited here. Only the host knows which keys Windows registered.
use super::*;
use music_overlay::shortcut::{KEYS, MODIFIERS, Shortcut, key_name};

#[derive(Clone, Copy)]
struct Row {
    modifiers: i32,
    key: i32,
    clear: i32,
    restore: i32,
    status: i32,
}

const TOGGLE: Row = Row {
    modifiers: TOGGLE_MODIFIERS,
    key: TOGGLE_KEY,
    clear: TOGGLE_CLEAR,
    restore: TOGGLE_DEFAULT,
    status: TOGGLE_STATUS,
};
const PEEK: Row = Row {
    modifiers: PEEK_MODIFIERS,
    key: PEEK_KEY,
    clear: PEEK_CLEAR,
    restore: PEEK_DEFAULT,
    status: PEEK_STATUS,
};
const TOGGLE_LABEL: Label = ("오버레이 표시 전환", "Toggle overlay");

pub(super) fn duplicate(keys: Shortcuts) -> bool {
    keys.toggle.is_some() && keys.toggle == keys.peek
}

impl Ui {
    pub(super) fn shortcuts_page(&mut self) -> Result<(), String> {
        self.page = SHORTCUTS;
        for (row, y, title) in [
            (TOGGLE, 36, TOGGLE_LABEL),
            (PEEK, 113, ("현재 곡 다시 보기", "Show current track again")),
        ] {
            self.group(y, 71, title)?;
            self.label([24, y + 14, 98, 12], ("보조키", "Modifiers"))?;
            self.combo(row.modifiers, 24, y + 28, 98)?;
            for &(_, label) in MODIFIERS {
                self.msg(
                    row.modifiers,
                    CB_ADDSTRING,
                    0,
                    wide(label).as_ptr() as isize,
                );
            }
            self.label([128, y + 14, 54, 12], ("키", "Key"))?;
            self.combo(row.key, 128, y + 28, 54)?;
            self.button(row.clear, [188, y + 27, 45, 18], ("해제", "Clear"))?;
            self.button(row.restore, [239, y + 27, 45, 18], ("기본값", "Default"))?;
            self.add(row.status, w!("STATIC"), 0, [24, y + 51, 260, 14], EMPTY)?;
            self.decorate(appearance::HINT);
        }
        self.add(SHORTCUT_NOTE, w!("STATIC"), 0, [12, 193, 284, 18], EMPTY)
    }

    fn select_modifier(&self, row: Row, binding: Option<Shortcut>) {
        let index = binding
            .or(Shortcuts::default().toggle)
            .and_then(|v| MODIFIERS.iter().position(|m| m.0 == v.modifiers))
            .unwrap_or(0);
        self.msg(row.modifiers, CB_SETCURSEL, index, 0);
    }

    pub(super) fn shortcut_modifiers(&self, keys: Shortcuts) {
        self.select_modifier(TOGGLE, keys.toggle);
        self.select_modifier(PEEK, keys.peek);
    }

    fn select_key(&self, row: Row, binding: Option<Shortcut>) {
        // Index zero is the localized "None" option, outside the list of valid keys.
        let index = binding
            .and_then(|v| KEYS.iter().position(|&k| k == v.key))
            .map_or(0, |i| i + 1);
        self.msg(row.key, CB_SETCURSEL, index, 0);
    }
}

impl Panel {
    pub(super) fn show_shortcuts(&self, d: &Draft) {
        let ui = &self.ui;
        let keys = d.rules.shortcuts;
        // Refresh only the localized key lists. An unbound row can already have
        // a modifier selected for the next edit, even though its binding is None.
        for (row, binding) in [(TOGGLE, keys.toggle), (PEEK, keys.peek)] {
            ui.msg(row.key, CB_RESETCONTENT, 0, 0);
            let none = d.settings.tr("없음", "None");
            ui.msg(row.key, CB_ADDSTRING, 0, wide(none).as_ptr() as isize);
            for &key in KEYS {
                ui.msg(
                    row.key,
                    CB_ADDSTRING,
                    0,
                    wide(&key_name(key)).as_ptr() as isize,
                );
            }
            ui.select_key(row, binding);
        }
        self.shortcut_status(d);
    }

    pub(super) fn shortcut_status(&self, d: &Draft) {
        let s = &d.settings;
        let live = self.live_shortcuts.get();
        let saved = self.saved_shortcuts;
        let edit = d.rules.shortcuts;
        for (row, registered, original, pending) in [
            (TOGGLE, live.map(|v| v.toggle), saved.toggle, edit.toggle),
            (PEEK, live.map(|v| v.peek), saved.peek, edit.peek),
        ] {
            let mut status = match registered {
                None => s.tr("확인 중…", "Checking…").into(),
                Some(Some(key)) => key.to_string(),
                Some(None) if original.is_some() => s.tr("등록 안 됨", "Not registered").into(),
                Some(None) => s.tr("현재 사용 안 함", "Currently off").into(),
            };
            if row.key == TOGGLE_KEY {
                let title = s.tr(TOGGLE_LABEL.0, TOGGLE_LABEL.1);
                self.ui.set(SHORTCUT, &format!("{title}\r\n{status}"));
            }
            if matches!(registered, Some(Some(_))) {
                status = format!("{}  {status}", s.tr("현재 등록", "Active"));
            } else if let (Some(None), Some(key)) = (registered, original) {
                status = format!("{status}  ({} {key})", s.tr("저장된 키", "saved"));
            }
            if pending != original {
                status.push_str(s.tr("   ·   저장 전", "   ·   Unsaved"));
            }
            self.ui.set(row.status, &status);
        }
        self.ui.set(
            SHORTCUT_NOTE,
            if duplicate(edit) {
                s.tr(
                    "단축키가 중복됩니다. 서로 다른 키 조합을 지정하세요.",
                    "Duplicate shortcut. Choose different key combinations.",
                )
            } else {
                s.tr(
                    "확인을 누르면 단축키가 저장되고 적용됩니다.",
                    "Click OK to save and apply these shortcuts.",
                )
            },
        );
    }

    pub(super) fn shortcut_command(&self, id: i32, code: u32, d: &mut Draft) {
        let ui = &self.ui;
        let keys = &mut d.rules.shortcuts;
        let defaults = Shortcuts::default();
        let (row, binding, default) = match id {
            TOGGLE_MODIFIERS..=TOGGLE_DEFAULT => (TOGGLE, &mut keys.toggle, defaults.toggle),
            PEEK_MODIFIERS..=PEEK_DEFAULT => (PEEK, &mut keys.peek, defaults.peek),
            _ => return,
        };
        if code == CBN_SELCHANGE && (id == row.modifiers || id == row.key) {
            let i = ui.msg(row.modifiers, CB_GETCURSEL, 0, 0) as usize;
            let Some(&(modifiers, _)) = MODIFIERS.get(i) else {
                return;
            };
            let index = ui.msg(row.key, CB_GETCURSEL, 0, 0);
            *binding = if index == 0 {
                None
            } else if let Some(&key) = KEYS.get((index - 1) as usize) {
                Some(Shortcut { modifiers, key })
            } else {
                return;
            };
        } else if code == BN_CLICKED && (id == row.clear || id == row.restore) {
            *binding = if id == row.restore {
                ui.select_modifier(row, default);
                default
            } else {
                None
            };
            ui.select_key(row, *binding);
        } else {
            return;
        }
        self.shortcut_status(d);
    }
}
