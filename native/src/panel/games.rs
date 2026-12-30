//! Game rules are edited in a draft and never launch the selected executable.
use super::*;
use music_overlay::foreground::{RunningApps, normalize_exe};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

const NOTE: Label = (
    "게임을 벗어나면 원래 설정으로 돌아옵니다.\r\n경로와 관계없이 같은 이름의 실행 파일에 적용됩니다.",
    "Switching away restores the previous settings.\r\nThe rule matches the file name in any folder.",
);
const UNAVAILABLE: Label = (
    "선택할 수 있는 창이 없습니다. 게임을 열거나 찾아보기를 이용하세요.",
    "No windows available. Open your game or use Browse.",
);
const CLOSED: Label = (
    "창이 닫혔거나 권한이 없습니다. 다시 선택하거나 찾아보기를 이용하세요.",
    "Window closed or access denied. Try again or use Browse.",
);

struct Menu(HMENU);
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

impl Ui {
    pub(super) fn games_page(&mut self) -> Result<(), String> {
        self.page = GAMES;
        self.toggle(
            GAME_AUTO,
            12,
            36,
            284,
            (
                "활성 게임에 따라 자동 전환",
                "Switch automatically for the active game",
            ),
        )?;
        self.label(
            [12, 55, 279, 13],
            (
                "게임 실행 파일 이름 (예: Game.exe)",
                "Game executable name (e.g. Game.exe)",
            ),
        )?;
        self.add(
            GAME_EXE,
            w!("EDIT"),
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            [12, 69, 132, 16],
            EMPTY,
        )?;
        self.msg(GAME_EXE, EM_SETLIMITTEXT, 32767, 0);
        self.button(
            GAME_RUNNING,
            [149, 68, 75, 18],
            ("실행 중인 앱…", "Running apps…"),
        )?;
        self.button(GAME_BROWSE, [229, 68, 67, 18], ("찾아보기…", "Browse…"))?;
        self.combo(GAME_MODE, 12, 91, 143)?;
        self.toggle(
            GAME_FOLLOW,
            12,
            112,
            284,
            (
                "게임이 열린 모니터에 표시 (모서리 배치)",
                "Use game monitor for corner positions",
            ),
        )?;
        self.button(GAME_SET, [160, 90, 70, 18], ("추가 / 변경", "Add / update"))?;
        self.button(GAME_DELETE, [235, 90, 61, 18], ("삭제", "Remove"))?;
        self.add(
            GAME_LIST,
            w!("LISTBOX"),
            WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            [12, 131, 284, 48],
            EMPTY,
        )?;
        self.add(GAME_NOTE, w!("STATIC"), 0, [12, 184, 284, 27], NOTE)?;
        Ok(())
    }

    fn running_game(&self) -> Result<Option<String>, Label> {
        let apps = RunningApps::snapshot().ok_or(UNAVAILABLE)?;
        if apps.names().len() == 0 {
            return Err(UNAVAILABLE);
        }
        let mut rect = RECT::default();
        let handle = unsafe { CreatePopupMenu() };
        if handle.is_null() {
            return Err(UNAVAILABLE);
        }
        let menu = Menu(handle);
        for (index, name) in apps.names().enumerate() {
            let text = wide(&name.replace('&', "&&"));
            if unsafe { AppendMenuW(menu.0, MF_STRING, index + 1, text.as_ptr()) } == 0 {
                return Err(UNAVAILABLE);
            }
        }
        let choice = unsafe {
            if GetWindowRect(self.item(GAME_RUNNING), &mut rect) == 0 {
                return Err(UNAVAILABLE);
            }
            TrackPopupMenu(
                menu.0,
                TPM_RETURNCMD | TPM_NONOTIFY,
                rect.left,
                rect.bottom,
                0,
                self.hwnd,
                null(),
            )
        };
        if choice == 0 {
            return Ok(None);
        }
        apps.resolve(choice as usize - 1)
            .map(|s| Some(s.to_owned()))
            .ok_or(CLOSED)
    }

    fn browse_game(&self) -> Option<String> {
        let mut file = vec![0u16; 32_768];
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.hwnd,
            lpstrFilter: w!("*.exe\0*.exe\0"),
            lpstrFile: file.as_mut_ptr(),
            nMaxFile: file.len() as u32,
            Flags: OFN_DONTADDTORECENT
                | OFN_EXPLORER
                | OFN_FILEMUSTEXIST
                | OFN_HIDEREADONLY
                | OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST,
            ..Default::default()
        };
        // This is a modal file *picker*. The selected path is neither opened nor stored.
        if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
            return None;
        }
        let end = file.iter().position(|&ch| ch == 0)?;
        normalize_exe(&String::from_utf16(&file[..end]).ok()?)
    }
}

impl Panel {
    fn game_selection(&self, d: &Draft, key: Option<&str>) {
        self.ui.check(
            GAME_FOLLOW,
            key.is_some_and(|exe| d.rules.game_follow.contains(exe)),
        );
        self.game_controls(d);
    }

    pub(super) fn game_controls(&self, d: &Draft) {
        let ui = &self.ui;
        let exe = normalize_exe(&ui.text(GAME_EXE));
        let preset = ui.msg(GAME_MODE, CB_GETCURSEL, 0, 0) as usize;
        let corner = d
            .presets
            .get(preset)
            .is_some_and(|(_, s)| s.corner != "free");
        ui.enable(GAME_FOLLOW, corner);
        if !corner {
            ui.check(GAME_FOLLOW, false);
        }
        ui.enable(
            GAME_SET,
            exe.is_some() && ui.msg(GAME_MODE, CB_GETCURSEL, 0, 0) >= 0,
        );
        ui.enable(
            GAME_DELETE,
            exe.is_some_and(|key| d.rules.game_rules.contains_key(&key)),
        );
    }

    pub(super) fn show_games(&self, d: &Draft, selected: Option<&str>) {
        let ui = &self.ui;
        let s = &d.settings;
        let hidden = s.tr("오버레이 숨김", "Hide overlay");
        ui.set(GAME_NOTE, s.tr(NOTE.0, NOTE.1));
        ui.check(GAME_AUTO, d.rules.game_auto);
        ui.msg(GAME_MODE, CB_RESETCONTENT, 0, 0);
        for (name, _) in &d.presets {
            ui.msg(GAME_MODE, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
        }
        ui.msg(GAME_MODE, CB_ADDSTRING, 0, wide(hidden).as_ptr() as isize);
        ui.msg(GAME_MODE, CB_SETCURSEL, 0, 0);
        ui.set(GAME_EXE, selected.unwrap_or_default());
        ui.msg(GAME_LIST, LB_RESETCONTENT, 0, 0);
        let mut max = 0;
        for (i, (exe, preset)) in d.rules.game_rules.iter().enumerate() {
            let value = if preset.is_empty() {
                hidden
            } else {
                preset.as_str()
            };
            let suffix = if d.rules.game_follow.contains(exe) {
                s.tr("  ·  게임 화면", "  ·  Game monitor")
            } else {
                ""
            };
            let row = format!("{exe}    →    {value}{suffix}");
            max = max.max(row.chars().count());
            ui.msg(GAME_LIST, LB_ADDSTRING, 0, wide(&row).as_ptr() as isize);
            if Some(exe.as_str()) == selected {
                ui.msg(GAME_LIST, LB_SETCURSEL, i, 0);
                self.select_game_preset(d, preset);
            }
        }
        let height = ui.msg(GAME_LIST, LB_GETITEMHEIGHT, 0, 0).max(1) as usize;
        ui.msg(GAME_LIST, LB_SETHORIZONTALEXTENT, max * height, 0);
        if ui.styled {
            let empty = d.rules.game_rules.is_empty();
            ui.set(
                FRAME + GAME_LIST,
                if empty {
                    s.tr("아직 등록한 게임이 없습니다.", "No games added yet.")
                } else {
                    ""
                },
            );
            if ui.checked(GAMES) {
                unsafe {
                    ShowWindow(ui.item(GAME_LIST), if empty { SW_HIDE } else { SW_SHOWNA });
                }
            }
        }
        self.game_selection(d, selected);
    }

    fn select_game_preset(&self, d: &Draft, preset: &str) {
        let index = d
            .presets
            .iter()
            .position(|(name, _)| name == preset)
            .unwrap_or(d.presets.len());
        self.ui.msg(GAME_MODE, CB_SETCURSEL, index, 0);
    }

    pub(super) fn picked_game(&self, d: &Draft, result: Result<Option<String>, Label>) {
        if self.closed.get() {
            return;
        }
        let note = match result {
            Ok(None) => return,
            Err(note) => note,
            Ok(Some(exe)) => {
                self.ui.set(GAME_EXE, &exe);
                if let Some(preset) = d.rules.game_rules.get(&exe) {
                    self.select_game_preset(d, preset);
                }
                self.game_selection(d, Some(&exe));
                NOTE
            }
        };
        self.ui.set(GAME_NOTE, d.settings.tr(note.0, note.1));
    }

    pub(super) fn game_command(&self, id: i32, code: u32, d: &mut Draft) {
        let ui = &self.ui;
        match (id, code) {
            (GAME_AUTO, BN_CLICKED) => d.rules.game_auto = ui.checked(id),
            (GAME_RUNNING, BN_CLICKED) => self.picked_game(d, ui.running_game()),
            (GAME_BROWSE, BN_CLICKED) => self.picked_game(d, Ok(ui.browse_game())),
            (GAME_LIST, LBN_SELCHANGE) => {
                let index = ui.msg(GAME_LIST, LB_GETCURSEL, 0, 0) as usize;
                if let Some((exe, preset)) = d.rules.game_rules.iter().nth(index) {
                    ui.set(GAME_EXE, exe);
                    self.select_game_preset(d, preset);
                    self.game_selection(d, Some(exe));
                }
            }
            (GAME_EXE, EN_CHANGE) => {
                self.game_selection(d, normalize_exe(&ui.text(GAME_EXE)).as_deref());
            }
            (GAME_MODE, CBN_SELCHANGE) => self.game_controls(d),
            (GAME_SET | GAME_DELETE, BN_CLICKED) => {
                let Some(exe) = normalize_exe(&ui.text(GAME_EXE)) else {
                    return;
                };
                if id == GAME_DELETE {
                    d.rules.game_follow.remove(&exe);
                    d.rules.game_rules.remove(&exe);
                    self.show_games(d, None);
                } else {
                    let index = ui.msg(GAME_MODE, CB_GETCURSEL, 0, 0) as usize;
                    if index > d.presets.len() {
                        return;
                    }
                    let name = d
                        .presets
                        .get(index)
                        .map(|(name, _)| name.clone())
                        .unwrap_or_default();
                    if ui.checked(GAME_FOLLOW)
                        && d.presets
                            .get(index)
                            .is_some_and(|(_, s)| s.corner != "free")
                    {
                        d.rules.game_follow.insert(exe.clone());
                    } else {
                        d.rules.game_follow.remove(&exe);
                    }
                    d.rules.game_rules.insert(exe.clone(), name);
                    self.show_games(d, Some(&exe));
                }
            }
            _ => {}
        }
    }
}
