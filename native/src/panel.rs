//! Modeless settings dialog. The caller pumps IsDialogMessageW on the creating thread.
#[path = "panel/appearance.rs"]
mod appearance;
#[path = "panel/games.rs"]
mod games;
#[path = "panel/shortcuts.rs"]
mod shortcuts;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap},
    ptr::{null, null_mut},
    rc::Rc,
    sync::mpsc::Sender,
};

use music_overlay::config::{BUILTINS, MediaPolicy, Settings, Store};
use music_overlay::shortcut::Shortcuts;
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{
                Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW},
                *,
            },
            Input::KeyboardAndMouse::EnableWindow,
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Rules {
    pub media: MediaPolicy,
    pub game_auto: bool,
    pub game_rules: std::collections::BTreeMap<String, String>,
    pub game_follow: BTreeSet<String>,
    pub shortcuts: Shortcuts,
}

#[derive(Debug)]
pub enum Action {
    Preview(Settings),
    Apply(Settings, Box<Rules>),
    SavePreset(String, Settings),
    DeletePreset(String),
    Startup(bool),
    Closed,
}

// Stable control IDs also make it possible to exercise the real dialog in tests.
pub(super) mod id {
    pub const GENERAL: i32 = 10;
    pub const LAYOUT: i32 = 11;
    pub const STYLE: i32 = 12;
    pub const PRESETS: i32 = 13;
    pub const EFFECTS: i32 = 14;
    pub const MEDIA: i32 = 15;
    pub const GAMES: i32 = 16;
    pub const BRAND: i32 = 17;
    pub const SHORTCUT: i32 = 18;
    pub const DIVIDER: i32 = 19;
    pub const LANGUAGE: i32 = 20;
    pub const SOURCE: i32 = 21;
    pub const DISPLAY: i32 = 22;
    pub const SECONDS: i32 = 23;
    pub const HIDE_IDLE: i32 = 24;
    pub const STARTUP: i32 = 25;
    pub const DURATION_NOTE: i32 = 26;
    pub const ART: i32 = 30;
    pub const TITLE: i32 = 31;
    pub const DETAILS: i32 = 32;
    pub const TIME: i32 = 33;
    pub const PROGRESS: i32 = 34;
    pub const CORNER: i32 = 35;
    pub const MARGIN: i32 = 36;
    pub const WIDTH: i32 = 37;
    pub const OPACITY: i32 = 38;
    pub const LOCKED: i32 = 39;
    pub const CLICK_THROUGH: i32 = 40;
    pub const SCROLL: i32 = 41;
    pub const ANIMATE: i32 = 42;
    pub const FONT: i32 = 50;
    pub const ALIGN: i32 = 51;
    pub const TITLE_SIZE: i32 = 52;
    pub const DETAIL_SIZE: i32 = 53;
    pub const META_SIZE: i32 = 54;
    pub const OUTLINE_COLOR: i32 = 58;
    pub const SHADOW_COLOR: i32 = 59;
    pub const TITLE_COLOR: i32 = 60;
    pub const DETAIL_COLOR: i32 = 61;
    pub const META_COLOR: i32 = 62;
    pub const ACCENT: i32 = 63;
    pub const AUTO_ACCENT: i32 = 64;
    pub const OUTLINE_WIDTH: i32 = 65;
    pub const OUTLINE_AUTO: i32 = 66;
    pub const SHADOW: i32 = 67;
    pub const SHADOW_OPACITY: i32 = 68;
    pub const SHADOW_DISTANCE: i32 = 69;
    pub const LIST: i32 = 70;
    pub const NAME: i32 = 71;
    pub const SAVE: i32 = 72;
    pub const DELETE: i32 = 73;
    pub const RESET: i32 = 80;
    pub const PRIORITY: i32 = 81;
    pub const EXCLUDED: i32 = 82;
    pub const STICKY: i32 = 83;
    pub const APP_LIST: i32 = 84;
    pub const PREFER_APP: i32 = 85;
    pub const EXCLUDE_APP: i32 = 86;
    pub const GAME_AUTO: i32 = 87;
    pub const GAME_EXE: i32 = 88;
    pub const GAME_BROWSE: i32 = 89;
    pub const GAME_MODE: i32 = 90;
    pub const GAME_SET: i32 = 91;
    pub const GAME_DELETE: i32 = 92;
    pub const GAME_LIST: i32 = 93;
    pub const MEDIA_NOTE: i32 = 94;
    pub const SHORTCUTS: i32 = 95;
    pub const GAME_RUNNING: i32 = 96;
    pub const GAME_NOTE: i32 = 97;
    pub const GAME_FOLLOW: i32 = 98;
    pub const TOGGLE_MODIFIERS: i32 = 110;
    pub const TOGGLE_KEY: i32 = 111;
    pub const TOGGLE_CLEAR: i32 = 112;
    pub const TOGGLE_DEFAULT: i32 = 113;
    pub const TOGGLE_STATUS: i32 = 114;
    pub const PEEK_MODIFIERS: i32 = 115;
    pub const PEEK_KEY: i32 = 116;
    pub const PEEK_CLEAR: i32 = 117;
    pub const PEEK_DEFAULT: i32 = 118;
    pub const PEEK_STATUS: i32 = 119;
    pub const SHORTCUT_NOTE: i32 = 120;
    pub const SWATCH: i32 = 100; // + color edit ID
    pub const PICK: i32 = 200; // + color edit ID
    pub const SPIN: i32 = 300; // + numeric edit ID
    pub const FRAME: i32 = 400; // + edit or list ID
}
use id::*;

type Label = (&'static str, &'static str);
type Bounds = [i32; 4]; // x, y, width, height in dialog units
const ALWAYS: i32 = 0;
const SIDEBAR: i32 = 104;
const PAGE_X: i32 = SIDEBAR + 8;
const PAGE_Y: i32 = 18;
const HEIGHT: i16 = 278;
const COMPACT_HEIGHT: i16 = 234;
const PAGES: [(i32, Label, Label); 8] = [
    (
        GENERAL,
        ("일반", "General"),
        (
            "재생 앱과 오버레이를 표시할 시점을 선택하세요.",
            "Choose a media source and when to show the overlay.",
        ),
    ),
    (
        MEDIA,
        ("미디어", "Media"),
        (
            "여러 앱이 재생 중일 때 먼저 표시할 앱을 정하세요.",
            "Choose which app takes priority when several are playing.",
        ),
    ),
    (
        GAMES,
        ("게임", "Games"),
        (
            "게임별로 프리셋을 바꾸거나 오버레이를 숨길 수 있어요.",
            "Switch presets or hide the overlay while a game is active.",
        ),
    ),
    (
        LAYOUT,
        ("레이아웃", "Layout"),
        (
            "카드에 표시할 정보와 화면에서의 위치를 조절하세요.",
            "Choose what appears on the card and where it sits.",
        ),
    ),
    (
        STYLE,
        ("글꼴과 색", "Font && colors"),
        (
            "글꼴과 색상을 바꾸면 오버레이에서 바로 확인할 수 있어요.",
            "Preview font and color changes directly on the overlay.",
        ),
    ),
    (
        EFFECTS,
        ("글자 효과", "Effects"),
        (
            "밝은 장면에서도 글자가 잘 보이도록 외곽선과 그림자를 조절하세요.",
            "Adjust outlines and shadows to keep text legible in bright scenes.",
        ),
    ),
    (
        SHORTCUTS,
        ("단축키", "Shortcuts"),
        (
            "다른 앱을 사용할 때도 작동하는 전역 단축키를 설정하세요.",
            "Set global shortcuts that work while you use other apps.",
        ),
    ),
    (
        PRESETS,
        ("프리셋", "Presets"),
        (
            "목록에서 미리 보거나 현재 설정을 새 이름으로 저장하세요.",
            "Preview a preset or save the current settings under a new name.",
        ),
    ),
];
const EMPTY: Label = ("", "");
const SS_ETCHEDHORZ: u32 = 0x10;
const SS_NOTIFY: u32 = 0x100;
const SS_SUNKEN: u32 = 0x1000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

// In-memory, DWORD-aligned standard dialog template. The three zero WORDs
// select no menu, the default dialog class and an initially empty caption.
#[repr(C, align(4))]
struct Template {
    header: DLGTEMPLATE,
    menu_class_title: [u16; 3],
    points: u16,
    face: [u16; 9],
}

struct Control {
    id: i32,
    page: i32,
    label: Label,
}

struct Ui {
    hwnd: HWND,
    styled: bool,
    compact: bool,
    controls: Vec<Control>,
    page: i32,
    fonts: Vec<String>,
    apps: Vec<String>,
}

impl Ui {
    fn page_y(&self) -> i32 {
        if self.compact {
            PAGE_Y - i32::from(HEIGHT - COMPACT_HEIGHT)
        } else {
            PAGE_Y
        }
    }

    fn item(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.hwnd, id) }
    }

    fn msg(&self, id: i32, message: u32, w: usize, l: isize) -> isize {
        unsafe { SendDlgItemMessageW(self.hwnd, id, message, w, l) }
    }

    fn set(&self, id: i32, text: &str) {
        unsafe {
            SetDlgItemTextW(self.hwnd, id, wide(text).as_ptr());
        }
    }

    fn text(&self, id: i32) -> String {
        let len = unsafe { GetWindowTextLengthW(self.item(id)) }.clamp(0, 32767);
        let mut buf = vec![0u16; len as usize + 1];
        let n = unsafe { GetDlgItemTextW(self.hwnd, id, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n as usize])
    }

    fn enable(&self, id: i32, enabled: bool) {
        unsafe {
            EnableWindow(self.item(id), enabled.into());
        }
    }

    fn check(&self, id: i32, checked: bool) {
        unsafe {
            CheckDlgButton(self.hwnd, id, checked.into());
        }
    }

    fn checked(&self, id: i32) -> bool {
        unsafe { IsDlgButtonChecked(self.hwnd, id) == BST_CHECKED }
    }

    fn show_page(&self, page: i32) {
        // Page IDs are stable, but no longer contiguous.
        for (id, _, _) in PAGES {
            self.check(id, id == page);
        }
        unsafe {
            for c in &self.controls {
                let show = (c.page == ALWAYS || c.page == page)
                    && !(self.styled
                        && c.id == GAME_LIST
                        && self.msg(GAME_LIST, LB_GETCOUNT, 0, 0) == 0);
                ShowWindow(self.item(c.id), if show { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    fn add(
        &mut self,
        id: i32,
        class: PCWSTR,
        style: u32,
        bounds: Bounds,
        label: Label,
    ) -> Result<(), String> {
        let [left, top, width, height] = bounds;
        // Page content shares a coordinate system to the right of the navigation.
        let navigation = matches!(id, GENERAL..=DIVIDER | SHORTCUTS);
        let (left, top) = if navigation {
            (left, top)
        } else {
            (left + PAGE_X, top + self.page_y())
        };
        let mut r = RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        let id = if id == 0 {
            1000 + self.controls.len() as i32
        } else {
            id
        };
        let field = matches!(id, SECONDS | MARGIN..=OPACITY | TITLE_SIZE..=META_SIZE | OUTLINE_COLOR..=ACCENT | SHADOW_OPACITY | SHADOW_DISTANCE | LIST | NAME | PRIORITY | EXCLUDED | GAME_EXE | GAME_LIST);
        let edge = if field && !self.styled {
            WS_EX_CLIENTEDGE
        } else {
            0
        };
        if field && self.styled {
            // Keep editing, caret placement, selection and scrollbars entirely native.
            r.left += 4;
            r.right -= 4;
            r.top += 3;
            r.bottom -= 2;
        }
        unsafe {
            if MapDialogRect(self.hwnd, &mut r) == 0 {
                return Err(format!(
                    "MapDialogRect: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let child = CreateWindowExW(
                edge,
                class,
                w!(""),
                WS_CHILD | style,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                self.hwnd,
                id as _,
                GetModuleHandleW(null()),
                null(),
            );
            if child.is_null() {
                return Err(format!("Control {id}: {}", std::io::Error::last_os_error()));
            }
            let font = SendMessageW(self.hwnd, WM_GETFONT, 0, 0);
            SendMessageW(child, WM_SETFONT, font as usize, 0);
            if self.styled && navigation {
                appearance::install(child, appearance::NAV);
            }
        }
        self.controls.push(Control {
            id,
            page: self.page,
            label,
        });
        if field && self.styled {
            // Added after the input so its border sits behind the native child.
            self.add(
                FRAME + id,
                w!("STATIC"),
                WS_CLIPSIBLINGS | SS_NOTIFY,
                bounds,
                EMPTY,
            )?;
            self.decorate(appearance::FIELD);
            if matches!(id, LIST | GAME_LIST) {
                let mut size = RECT {
                    bottom: 14,
                    ..Default::default()
                };
                unsafe {
                    MapDialogRect(self.hwnd, &mut size);
                }
                self.msg(id, LB_SETITEMHEIGHT, 0, size.bottom as isize);
            }
        }
        Ok(())
    }

    fn label(&mut self, r: Bounds, text: Label) -> Result<(), String> {
        self.add(0, w!("STATIC"), 0, r, text)
    }

    fn decorate(&self, kind: usize) {
        if self.styled
            && let Some(c) = self.controls.last()
        {
            appearance::install(self.item(c.id), kind);
        }
    }

    fn group(&mut self, y: i32, h: i32, text: Label) -> Result<(), String> {
        if self.styled {
            self.add(0, w!("STATIC"), WS_GROUP, [12, y, 284, 12], text)?;
            self.decorate(appearance::SECTION);
            return Ok(());
        }
        self.add(
            0,
            w!("BUTTON"),
            WS_GROUP | BS_GROUPBOX as u32,
            [12, y, 284, h],
            text,
        )
    }

    fn button(&mut self, id: i32, r: Bounds, text: Label) -> Result<(), String> {
        let style = if id == IDOK {
            BS_DEFPUSHBUTTON
        } else {
            BS_PUSHBUTTON
        };
        self.add(id, w!("BUTTON"), WS_TABSTOP | style as u32, r, text)?;
        self.decorate(appearance::BUTTON);
        Ok(())
    }

    fn toggle(&mut self, id: i32, x: i32, y: i32, width: i32, text: Label) -> Result<(), String> {
        self.add(
            id,
            w!("BUTTON"),
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [x, y, width, 14],
            text,
        )?;
        self.decorate(appearance::CHECK);
        Ok(())
    }

    fn combo(&mut self, id: i32, x: i32, y: i32, width: i32) -> Result<(), String> {
        self.add(
            id,
            w!("COMBOBOX"),
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            [x, y, width, 145],
            EMPTY,
        )?;
        if self.styled {
            let mut size = RECT {
                bottom: 14,
                ..Default::default()
            };
            unsafe {
                MapDialogRect(self.hwnd, &mut size);
            }
            self.msg(id, CB_SETITEMHEIGHT, usize::MAX, size.bottom as isize);
            self.msg(id, CB_SETITEMHEIGHT, 0, size.bottom as isize);
            self.decorate(appearance::COMBO);
        }
        Ok(())
    }

    fn number(&mut self, id: i32, x: i32, y: i32, width: i32) -> Result<(), String> {
        let (min, max) = range(id);
        self.add(
            id,
            w!("EDIT"),
            WS_TABSTOP | (ES_NUMBER | ES_RIGHT | ES_AUTOHSCROLL) as u32,
            [x, y, width, 15],
            EMPTY,
        )?;
        self.msg(id, EM_SETLIMITTEXT, max.to_string().len(), 0);
        self.add(
            SPIN + id,
            UPDOWN_CLASSW,
            UDS_ALIGNRIGHT | UDS_SETBUDDYINT | UDS_ARROWKEYS | UDS_NOTHOUSANDS,
            [x, y, 10, 15],
            EMPTY,
        )?;
        self.decorate(appearance::SPIN_BUTTON);
        self.msg(SPIN + id, UDM_SETBUDDY, self.item(id) as usize, 0);
        self.msg(SPIN + id, UDM_SETRANGE32, min as usize, max as isize);
        Ok(())
    }

    fn color_input(&mut self, id: i32, y: i32) -> Result<(), String> {
        self.add(
            id,
            w!("EDIT"),
            WS_TABSTOP | (ES_AUTOHSCROLL | ES_CENTER) as u32,
            [156, y, 55, 15],
            EMPTY,
        )?;
        self.msg(id, EM_SETLIMITTEXT, 7, 0);
        self.add(
            SWATCH + id,
            w!("STATIC"),
            if self.styled {
                SS_NOTIFY
            } else {
                SS_NOTIFY | SS_SUNKEN
            },
            [215, y, 16, 15],
            EMPTY,
        )?;
        self.button(PICK + id, [236, y - 1, 48, 17], ("선택…", "Pick…"))
    }

    fn build(&mut self) -> Result<(), String> {
        let (brand, row, height) = if self.compact {
            (36, 20, i32::from(COMPACT_HEIGHT))
        } else {
            (44, 23, i32::from(HEIGHT))
        };
        self.add(
            BRAND,
            w!("STATIC"),
            0,
            [0, 0, SIDEBAR, brand],
            ("Music Overlay", "Music Overlay"),
        )?;
        for (index, (id, text, _)) in PAGES.into_iter().enumerate() {
            let first = if id == GENERAL {
                WS_GROUP | WS_TABSTOP
            } else {
                0
            };
            self.add(
                id,
                w!("BUTTON"),
                first | (BS_AUTORADIOBUTTON | BS_PUSHLIKE) as u32,
                [0, brand + index as i32 * row, SIDEBAR, row],
                text,
            )?;
        }
        let footer = brand + PAGES.len() as i32 * row;
        self.add(
            SHORTCUT,
            w!("STATIC"),
            WS_GROUP,
            [0, footer, SIDEBAR, height - footer],
            EMPTY,
        )?;
        if !self.compact {
            for (page, title, hint) in PAGES {
                self.page = page;
                self.label([12, -7, 284, 18], title)?;
                self.decorate(appearance::TITLE);
                self.label([12, 14, 284, 13], hint)?;
                self.decorate(appearance::HINT);
            }
        }

        self.page = GENERAL;
        self.group(36, 109, ("재생 및 표시", "Playback and display"))?;
        for (id, y, text) in [
            (LANGUAGE, 51, ("표시 언어", "Language")),
            (SOURCE, 74, ("미디어 소스", "Media source")),
            (DISPLAY, 97, ("표시 모드", "Display mode")),
        ] {
            self.label([24, y + 4, 90, 13], text)?;
            self.combo(id, 116, y, 166)?;
        }
        self.label([24, 123, 90, 13], ("표시 시간", "Show for"))?;
        self.number(SECONDS, 116, 119, 51)?;
        self.add(DURATION_NOTE, w!("STATIC"), 0, [175, 123, 110, 13], EMPTY)?;
        self.group(153, 54, ("동작", "Behavior"))?;
        self.toggle(
            HIDE_IDLE,
            24,
            167,
            258,
            ("재생 중이 아닐 때 숨기기", "Hide when idle"),
        )?;
        self.toggle(
            STARTUP,
            24,
            185,
            258,
            (
                "Windows 시작 시 실행 (즉시 반영)",
                "Start with Windows (takes effect immediately)",
            ),
        )?;

        self.page = MEDIA;
        self.group(36, 116, ("자동 선택 규칙", "Automatic selection"))?;
        self.label(
            [24, 48, 260, 13],
            (
                "우선순위 (왼쪽부터, 쉼표로 구분)",
                "Priority (first to last, comma separated)",
            ),
        )?;
        self.label(
            [24, 84, 260, 13],
            ("제외할 앱 (쉼표로 구분)", "Excluded apps (comma separated)"),
        )?;
        for (id, y) in [(PRIORITY, 62), (EXCLUDED, 98)] {
            self.add(
                id,
                w!("EDIT"),
                WS_TABSTOP | ES_AUTOHSCROLL as u32,
                [24, y, 260, 16],
                EMPTY,
            )?;
            self.msg(id, EM_SETLIMITTEXT, 16500, 0);
        }
        self.toggle(
            STICKY,
            24,
            118,
            260,
            (
                "일시정지해도 현재 세션 유지",
                "Keep the selected session when paused",
            ),
        )?;
        self.add(MEDIA_NOTE, w!("STATIC"), 0, [24, 135, 260, 13], EMPTY)?;
        self.label(
            [12, 159, 284, 13],
            (
                "앱 추가 (세션 고정은 트레이 메뉴에서)",
                "Add an app. Pin a session from the tray menu.",
            ),
        )?;
        self.combo(APP_LIST, 12, 175, 142)?;
        self.button(PREFER_APP, [159, 174, 66, 18], ("우선 추가", "Prioritize"))?;
        self.button(EXCLUDE_APP, [230, 174, 66, 18], ("제외 추가", "Exclude"))?;
        for app in &self.apps {
            self.msg(APP_LIST, CB_ADDSTRING, 0, wide(app).as_ptr() as isize);
        }
        self.msg(APP_LIST, CB_SETCURSEL, 0, 0);
        self.msg(APP_LIST, CB_SETDROPPEDWIDTH, 300, 0);

        self.page = LAYOUT;
        self.group(
            36,
            55,
            (
                "표시 항목 (한 개 이상)",
                "Visible elements (choose at least one)",
            ),
        )?;
        self.toggle(ART, 24, 51, 76, ("앨범 아트", "Album art"))?;
        self.toggle(TITLE, 103, 51, 72, ("곡 제목", "Title"))?;
        self.toggle(
            DETAILS,
            180,
            51,
            105,
            ("아티스트 및 앨범", "Artist and album"),
        )?;
        self.toggle(TIME, 24, 69, 76, ("재생 시간", "Time"))?;
        self.toggle(PROGRESS, 103, 69, 140, ("진행 표시줄", "Progress bar"))?;
        self.group(98, 109, ("위치 및 효과", "Placement and effects"))?;
        self.label([24, 117, 58, 12], ("화면 위치", "Position"))?;
        self.combo(CORNER, 84, 113, 76)?;
        self.label([170, 116, 67, 12], ("여백 (px)", "Margin (px)"))?;
        self.number(MARGIN, 238, 113, 46)?;
        self.label([24, 139, 60, 13], ("텍스트 폭 (px)", "Text width (px)"))?;
        self.number(WIDTH, 84, 136, 76)?;
        self.label([170, 139, 68, 13], ("불투명도 (%)", "Opacity (%)"))?;
        self.number(OPACITY, 238, 136, 46)?;
        self.toggle(LOCKED, 24, 161, 130, ("위치 잠금", "Lock position"))?;
        self.toggle(CLICK_THROUGH, 170, 161, 115, ("클릭 통과", "Click through"))?;
        self.toggle(
            SCROLL,
            24,
            182,
            130,
            ("긴 제목 스크롤", "Scroll long titles"),
        )?;
        self.toggle(ANIMATE, 170, 182, 115, ("애니메이션", "Animations"))?;

        self.page = STYLE;
        self.label([12, 40, 160, 12], ("글꼴", "Font family"))?;
        self.combo(FONT, 12, 54, 174)?;
        self.label([196, 40, 100, 12], ("텍스트 정렬", "Text alignment"))?;
        self.combo(ALIGN, 196, 54, 100)?;
        self.group(79, 128, ("텍스트 및 포인트", "Text and accent"))?;
        self.label([94, 92, 60, 12], ("크기 (px)", "Size (px)"))?;
        self.label([156, 92, 105, 12], ("색상 (#RRGGBB)", "Color (#RRGGBB)"))?;
        for (id, text) in [
            (TITLE_COLOR, ("곡 제목", "Title")),
            (DETAIL_COLOR, ("상세 정보", "Details")),
            (META_COLOR, ("재생 시간", "Time")),
            (ACCENT, ("포인트", "Accent")),
        ] {
            let y = 106 + (id - TITLE_COLOR) * 20;
            self.label([24, y + 3, 68, 12], text)?;
            if id != ACCENT {
                self.number(TITLE_SIZE + id - TITLE_COLOR, 94, y, 51)?;
            }
            self.color_input(id, y)?;
        }
        self.toggle(
            AUTO_ACCENT,
            24,
            187,
            260,
            (
                "앨범 아트에서 포인트 색상 자동 선택",
                "Use album art for the accent color",
            ),
        )?;

        self.page = EFFECTS;
        self.group(36, 81, ("글자 외곽선", "Text outline"))?;
        self.label([24, 54, 110, 13], ("두께", "Thickness"))?;
        self.combo(OUTLINE_WIDTH, 156, 51, 128)?;
        self.toggle(
            OUTLINE_AUTO,
            24,
            72,
            260,
            (
                "글자 색에 따라 검정 또는 흰색 자동 선택",
                "Choose black or white for each text color",
            ),
        )?;
        self.label(
            [24, 95, 125, 13],
            ("직접 지정 (#RRGGBB)", "Custom color (#RRGGBB)"),
        )?;
        self.color_input(OUTLINE_COLOR, 92)?;

        self.group(123, 84, ("글자 그림자", "Text shadow"))?;
        self.toggle(SHADOW, 24, 138, 260, ("그림자 표시", "Show shadow"))?;
        self.label(
            [24, 160, 120, 13],
            ("그림자 색 (#RRGGBB)", "Shadow color (#RRGGBB)"),
        )?;
        self.color_input(SHADOW_COLOR, 157)?;
        self.label([24, 184, 63, 13], ("강도 (%)", "Opacity (%)"))?;
        self.number(SHADOW_OPACITY, 90, 181, 49)?;
        self.label([156, 184, 78, 13], ("거리 (px)", "Distance (px)"))?;
        self.number(SHADOW_DISTANCE, 235, 181, 49)?;

        self.games_page()?;
        self.shortcuts_page()?;
        self.page = PRESETS;
        self.label([12, 41, 136, 12], ("프리셋 미리보기", "Preview a preset"))?;
        self.add(
            LIST,
            w!("LISTBOX"),
            WS_GROUP | WS_TABSTOP | WS_VSCROLL | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
            [12, 56, 136, 150],
            EMPTY,
        )?;
        self.label([160, 41, 136, 12], ("프리셋 이름", "Preset name"))?;
        self.add(
            NAME,
            w!("EDIT"),
            WS_TABSTOP | ES_AUTOHSCROLL as u32,
            [160, 56, 136, 16],
            EMPTY,
        )?;
        self.msg(NAME, EM_SETLIMITTEXT, 128, 0);
        self.button(SAVE, [160, 81, 136, 19], EMPTY)?;
        self.button(
            DELETE,
            [160, 105, 136, 19],
            ("선택한 프리셋 삭제", "Delete selected preset"),
        )?;
        self.label(
            [160, 136, 136, 36],
            (
                "기본 프리셋은 새 이름으로 저장하세요.\r\n이름은 최대 64자입니다.",
                "Save built-in presets under a new name (up to 64 characters).",
            ),
        )?;
        self.label(
            [160, 178, 136, 31],
            (
                "저장과 삭제는 즉시 반영됩니다.",
                "Saves and deletions take effect immediately.",
            ),
        )?;

        self.page = ALWAYS;
        self.add(
            DIVIDER,
            w!("STATIC"),
            if self.styled { 0 } else { SS_ETCHEDHORZ },
            [PAGE_X + 12, self.page_y() + 216, 284, 1],
            EMPTY,
        )?;
        self.button(
            RESET,
            [12, 228, 96, 20],
            ("기본값으로 초기화", "Reset to defaults"),
        )?;
        self.button(IDOK, [168, 228, 60, 20], ("확인", "OK"))?;
        self.button(IDCANCEL, [236, 228, 60, 20], ("취소", "Cancel"))?;
        for font in &self.fonts {
            self.msg(FONT, CB_ADDSTRING, 0, wide(font).as_ptr() as isize);
        }
        Ok(())
    }
}

fn fonts(hwnd: HWND, settings: &Settings, presets: &[(String, Settings)]) -> Vec<String> {
    unsafe extern "system" fn collect(
        lf: *const LOGFONTW,
        _: *const TEXTMETRICW,
        _: u32,
        data: LPARAM,
    ) -> i32 {
        // EnumFontFamiliesExW invokes us synchronously with a live LOGFONTW.
        let family = unsafe { &(*lf).lfFaceName };
        let end = family.iter().position(|&c| c == 0).unwrap_or(family.len());
        let face = String::from_utf16_lossy(&family[..end]);
        if !face.is_empty() && !face.starts_with('@') {
            unsafe { &mut *(data as *mut BTreeSet<String>) }.insert(face);
        }
        1
    }

    // Preserve the exact family if a profile came from a different PC.
    let mut names = BTreeSet::from([settings.font.clone()]);
    names.extend(presets.iter().map(|(_, s)| s.font.clone()));
    names.insert(Settings::default().font);
    let query = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    unsafe {
        let dc = GetDC(hwnd);
        if !dc.is_null() {
            EnumFontFamiliesExW(dc, &query, Some(collect), (&raw mut names) as isize, 0);
            ReleaseDC(hwnd, dc);
        }
    }
    names.into_iter().collect()
}

fn choices(id: i32) -> &'static [(&'static str, &'static str, &'static str)] {
    match id {
        LANGUAGE => &[("ko", "한국어", "한국어"), ("en", "English", "English")],
        SOURCE => &[
            ("auto", "자동", "Automatic"),
            ("current", "현재 Windows 세션", "Current Windows session"),
            ("spotify", "Spotify", "Spotify"),
            ("chrome", "Chrome", "Chrome"),
            ("edge", "Edge", "Edge"),
        ],
        DISPLAY => &[
            ("always", "항상 표시", "Always visible"),
            ("on_change", "곡 변경 시 표시", "On track change"),
        ],
        CORNER => &[
            ("tl", "왼쪽 위", "Top left"),
            ("tr", "오른쪽 위", "Top right"),
            ("bl", "왼쪽 아래", "Bottom left"),
            ("br", "오른쪽 아래", "Bottom right"),
            ("free", "자유 배치", "Free"),
        ],
        ALIGN => &[
            ("left", "왼쪽", "Left"),
            ("center", "가운데", "Center"),
            ("right", "오른쪽", "Right"),
        ],
        _ => &[],
    }
}

fn range(id: i32) -> (i32, i32) {
    match id {
        SECONDS => (1, 60),
        MARGIN => (0, 300),
        WIDTH => (180, 760),
        OPACITY | SHADOW_OPACITY => (0, 100),
        SHADOW_DISTANCE => (1, 6),
        TITLE_SIZE => (9, 32),
        DETAIL_SIZE => (8, 28),
        META_SIZE => (8, 24),
        _ => (0, 0),
    }
}

fn colors(s: &Settings) -> [u32; 6] {
    [
        s.outline_color,
        s.shadow_color,
        s.title_color,
        s.detail_color,
        s.meta_color,
        s.accent,
    ]
}

fn color_ref(rgb: u32) -> u32 {
    // COLORREF is 0x00BBGGRR. This conversion works in either direction.
    (rgb & 0xff) << 16 | (rgb & 0xff00) | (rgb >> 16 & 0xff)
}

fn parse_color(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()) {
        u32::from_str_radix(hex, 16).ok()
    } else {
        None
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 64
        && !name.chars().any(char::is_control)
        && !BUILTINS.iter().any(|b| b.eq_ignore_ascii_case(name))
}

struct Draft {
    settings: Settings,
    rules: Rules,
    presets: Vec<(String, Settings)>,
    preset_undo: Option<PresetUndo>,
    palette: [u32; 16],
}

// Only the last immediate preset operation can fail. Keep the inputs that
// rebuilding the two lists clears, and only the draft rules removed by a delete.
struct PresetUndo {
    name: String,
    previous_index: Option<usize>,
    selected: Option<usize>,
    game_exe: String,
    game_mode: usize,
    game_row: usize,
    follow_checked: bool,
    game_follow: BTreeSet<String>,
    removed_rules: Vec<(String, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DialogState {
    Editing,
    Applying,
    Closing,
}

struct Panel {
    ui: Ui,
    send: Sender<Action>,
    draft: RefCell<Draft>,
    saved_shortcuts: Shortcuts,
    live_shortcuts: Cell<Option<Shortcuts>>,
    swatches: Cell<[u32; 6]>,
    state: Cell<DialogState>,
    app_active: Cell<bool>,
    closed: Cell<bool>,
}

impl Panel {
    fn defer_close(&self) {
        // BM_CLICK can still be processing the button. Only destroy it
        // after control has returned to the UI message loop.
        self.state.set(
            if unsafe { PostMessageW(self.ui.hwnd, WM_CLOSE, 0, 0) } != 0 {
                DialogState::Closing
            } else {
                DialogState::Editing
            },
        );
    }

    fn emit(&self, action: Action) {
        if !self.closed.get() {
            let _ = self.send.send(action);
        }
    }

    fn refresh(&self, d: &Draft) {
        let ui = &self.ui;
        let s = &d.settings;
        self.show_media(d);
        self.show_games(d, None);
        self.show_shortcuts(d);
        let title = s.tr("Music Overlay 설정", "Music Overlay Settings");
        unsafe {
            SetWindowTextW(ui.hwnd, wide(title).as_ptr());
        }
        for c in &ui.controls {
            if c.label != EMPTY {
                ui.set(c.id, s.tr(c.label.0, c.label.1));
            }
        }
        for (id, value) in [
            (LANGUAGE, &s.language),
            (SOURCE, &s.source),
            (DISPLAY, &s.display),
            (CORNER, &s.corner),
            (ALIGN, &s.align),
        ] {
            ui.msg(id, CB_RESETCONTENT, 0, 0);
            let mut selected = 0;
            for (i, &(key, ko, en)) in choices(id).iter().enumerate() {
                ui.msg(id, CB_ADDSTRING, 0, wide(s.tr(ko, en)).as_ptr() as isize);
                if value == key {
                    selected = i;
                }
            }
            ui.msg(id, CB_SETCURSEL, selected, 0);
        }
        ui.msg(OUTLINE_WIDTH, CB_RESETCONTENT, 0, 0);
        for label in [
            s.tr("끄기", "Off"),
            "0.5 px",
            "1 px",
            "1.5 px",
            "2 px",
            "2.5 px",
            "3 px",
        ] {
            ui.msg(
                OUTLINE_WIDTH,
                CB_ADDSTRING,
                0,
                wide(label).as_ptr() as isize,
            );
        }
        ui.msg(OUTLINE_WIDTH, CB_SETCURSEL, s.outline_half_px as usize, 0);
        if let Some(i) = ui.fonts.iter().position(|f| *f == s.font) {
            ui.msg(FONT, CB_SETCURSEL, i, 0);
        }
        for (id, checked) in [
            (HIDE_IDLE, s.hide_idle),
            (ART, s.show_art),
            (TITLE, s.show_title),
            (DETAILS, s.show_details),
            (TIME, s.show_time),
            (PROGRESS, s.show_progress),
            (LOCKED, s.locked),
            (CLICK_THROUGH, s.click_through),
            (SCROLL, s.scroll),
            (ANIMATE, s.animate),
            (AUTO_ACCENT, s.auto_accent),
            (OUTLINE_AUTO, s.outline_auto),
            (SHADOW, s.shadow_enabled),
        ] {
            ui.check(id, checked);
        }
        for id in [
            SECONDS,
            MARGIN,
            WIDTH,
            OPACITY,
            TITLE_SIZE,
            DETAIL_SIZE,
            META_SIZE,
            SHADOW_OPACITY,
            SHADOW_DISTANCE,
        ] {
            self.format_number(id, s);
        }
        for id in OUTLINE_COLOR..=ACCENT {
            self.format_color(id, s);
        }
        self.dependencies(s);
        self.preset_buttons(d);
    }

    fn format_number(&self, id: i32, s: &Settings) {
        let n = match id {
            SECONDS => s.seconds as i32,
            MARGIN => s.margin,
            WIDTH => s.width,
            OPACITY => s.opacity as i32,
            TITLE_SIZE => s.title_size,
            DETAIL_SIZE => s.detail_size,
            META_SIZE => s.meta_size,
            SHADOW_OPACITY => s.shadow_opacity as i32,
            SHADOW_DISTANCE => s.shadow_distance,
            _ => return,
        };
        self.ui.msg(SPIN + id, UDM_SETPOS32, 0, n as isize);
        self.ui.set(id, &n.to_string());
    }

    fn format_color(&self, id: i32, s: &Settings) {
        self.swatches.set(colors(s));
        self.ui.set(
            id,
            &format!("#{:06X}", colors(s)[(id - OUTLINE_COLOR) as usize]),
        );
        unsafe {
            InvalidateRect(self.ui.item(SWATCH + id), null(), 1);
        }
    }

    fn dependencies(&self, s: &Settings) {
        for id in [SECONDS, SPIN + SECONDS] {
            self.ui.enable(id, s.display == "on_change");
        }
        self.ui.set(
            DURATION_NOTE,
            if s.display == "on_change" {
                s.tr("초 (1~60)", "seconds (1–60)")
            } else {
                s.tr("곡 변경 시에만 사용", "Only on track change")
            },
        );
        for id in [MARGIN, SPIN + MARGIN] {
            self.ui.enable(id, s.corner != "free");
        }
        self.ui.enable(OUTLINE_AUTO, s.outline_half_px > 0);
        for (id, enabled) in [
            (ACCENT, !s.auto_accent),
            (OUTLINE_COLOR, s.outline_half_px > 0 && !s.outline_auto),
            (SHADOW_COLOR, s.shadow_enabled),
        ] {
            for control in [id, SWATCH + id, PICK + id] {
                self.ui.enable(control, enabled);
            }
        }
        for id in [SHADOW_OPACITY, SHADOW_DISTANCE] {
            self.ui.enable(id, s.shadow_enabled);
            self.ui.enable(SPIN + id, s.shadow_enabled);
        }
        // Keep at least one element visible, matching Settings::normalized.
        let visible = [
            s.show_art,
            s.show_title,
            s.show_details,
            s.show_time,
            s.show_progress,
        ];
        let multiple = visible.iter().filter(|&&v| v).count() > 1;
        for (id, checked) in (ART..=PROGRESS).zip(visible) {
            self.ui.enable(id, multiple || !checked);
        }
    }

    fn show_media(&self, d: &Draft) {
        let media = &d.rules.media;
        for (id, list) in [(PRIORITY, &media.priority), (EXCLUDED, &media.excluded)] {
            // Never replace an over-limit edit with the bounded parse result.
            if list.len() <= MediaPolicy::APP_LIMIT {
                self.ui.set(id, &list.join(", "));
            }
        }
        self.ui.check(STICKY, media.sticky);
        self.media_controls(d);
    }

    fn media_controls(&self, d: &Draft) {
        let media = &d.rules.media;
        let selected = self.ui.msg(APP_LIST, CB_GETCURSEL, 0, 0) as usize;
        let invalid = media_overflow(media).is_some();
        let mut full = false;
        for (id, list) in [
            (PREFER_APP, &media.priority),
            (EXCLUDE_APP, &media.excluded),
        ] {
            full |= list.len() >= MediaPolicy::APP_LIMIT;
            let fits = self
                .ui
                .apps
                .get(selected)
                .is_some_and(|app| list.len() < MediaPolicy::APP_LIMIT || list.contains(app));
            self.ui.enable(id, !invalid && fits);
        }
        let note = if invalid {
            (
                "목록마다 앱을 32개 이하로 줄여 주세요.",
                "Reduce each list to 32 apps or fewer to save.",
            )
        } else if full {
            (
                "목록이 가득 찼습니다. 앱을 빼고 추가하세요.",
                "List full (32 apps). Remove an app before adding another.",
            )
        } else {
            (
                "일반 → 미디어 소스가 자동일 때 적용됩니다.",
                "Applies when General → Media source is Automatic.",
            )
        };
        self.ui.set(MEDIA_NOTE, d.settings.tr(note.0, note.1));
    }

    fn preset_buttons(&self, d: &Draft) {
        let ui = &self.ui;
        let input = ui.text(NAME);
        let name = input.trim();
        let allowed = valid_name(name);
        let replace = allowed && d.presets.iter().any(|(n, _)| n == name);
        let s = &d.settings;
        ui.set(
            SAVE,
            if replace {
                s.tr("덮어쓰기", "Overwrite")
            } else {
                s.tr("현재 설정 저장", "Save current settings")
            },
        );
        ui.enable(SAVE, allowed);
        let i = ui.msg(LIST, LB_GETCURSEL, 0, 0) as usize;
        ui.enable(
            DELETE,
            allowed && d.presets.get(i).is_some_and(|(n, _)| n == name),
        );
    }

    fn preset_list(&self, d: &Draft, selected: Option<usize>) {
        let ui = &self.ui;
        ui.msg(LIST, LB_RESETCONTENT, 0, 0);
        for (name, _) in &d.presets {
            ui.msg(LIST, LB_ADDSTRING, 0, wide(name).as_ptr() as isize);
        }
        if let Some(i) = selected {
            ui.msg(LIST, LB_SETCURSEL, i, 0);
            ui.set(NAME, &d.presets[i].0);
        } else {
            ui.set(NAME, "");
        }
        self.preset_buttons(d);
    }

    fn edit_preset(&self, id: i32, d: &mut Draft) {
        let ui = &self.ui;
        let input = ui.text(NAME);
        let name = input.trim().to_owned();
        if !valid_name(&name) {
            return;
        }
        let index = d.presets.iter().position(|(n, _)| *n == name);
        let selected = ui.msg(LIST, LB_GETCURSEL, 0, 0) as usize;
        if id == DELETE && index != Some(selected) {
            return;
        }
        d.preset_undo = Some(PresetUndo {
            name: input,
            previous_index: index,
            selected: (selected < d.presets.len()).then_some(selected),
            game_exe: ui.text(GAME_EXE),
            game_mode: ui.msg(GAME_MODE, CB_GETCURSEL, 0, 0) as usize,
            game_row: ui.msg(GAME_LIST, LB_GETCURSEL, 0, 0) as usize,
            follow_checked: ui.checked(GAME_FOLLOW),
            game_follow: d.rules.game_follow.clone(),
            removed_rules: if id == DELETE {
                d.rules
                    .game_rules
                    .extract_if(.., |_, target| *target == name)
                    .collect()
            } else {
                Vec::new()
            },
        });
        if id == DELETE || d.settings.corner == "free" {
            d.rules.game_follow.retain(|exe| {
                d.rules
                    .game_rules
                    .get(exe)
                    .is_some_and(|target| target != &name)
            });
        }
        if id == SAVE {
            let i = if let Some(i) = index {
                d.presets[i].1 = d.settings.clone();
                i
            } else {
                d.presets.push((name.clone(), d.settings.clone()));
                d.presets.len() - 1
            };
            self.preset_list(d, Some(i));
            self.emit(Action::SavePreset(name, d.settings.clone()));
        } else {
            d.presets.remove(selected);
            self.preset_list(d, None);
            self.emit(Action::DeletePreset(name));
        }
        self.show_games(d, None);
    }

    fn choose_color(&self, id: i32, d: &mut Draft) -> Option<u32> {
        let mut cc = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: self.ui.hwnd,
            rgbResult: color_ref(colors(&d.settings)[(id - OUTLINE_COLOR) as usize]),
            lpCustColors: d.palette.as_mut_ptr(),
            Flags: CC_FULLOPEN | CC_RGBINIT,
            ..Default::default()
        };
        // ChooseColorW runs a nested message loop. The caller holds an Rc and
        // ignores subsequent commands until this operation has returned.
        if unsafe { ChooseColorW(&mut cc) } != 0 && !self.closed.get() {
            Some(color_ref(cc.rgbResult))
        } else {
            None
        }
    }

    fn command(&self, id: i32, code: u32, d: &mut Draft) {
        let ui = &self.ui;
        match (id, code) {
            (IDOK, BN_CLICKED) => {
                let invalid = media_overflow(&d.rules.media)
                    .map(|field| (MEDIA, field))
                    .or_else(|| {
                        shortcuts::duplicate(d.rules.shortcuts).then_some((SHORTCUTS, PEEK_KEY))
                    });
                if let Some((page, field)) = invalid {
                    ui.show_page(page);
                    unsafe {
                        SendMessageW(ui.hwnd, WM_NEXTDLGCTL, ui.item(field) as usize, 1);
                    }
                    return;
                }
                // Do not tear down the dialog or move out its draft until the
                // UI thread has reported that the save actually succeeded.
                self.state.set(DialogState::Applying);
                self.emit(Action::Apply(d.settings.clone(), Box::new(d.rules.clone())));
            }
            (IDCANCEL, BN_CLICKED) => self.defer_close(),
            (GENERAL..=GAMES | SHORTCUTS, BN_CLICKED) => ui.show_page(id),
            (GAME_AUTO..=GAME_LIST | GAME_RUNNING, _) => self.game_command(id, code, d),
            (TOGGLE_MODIFIERS..=PEEK_DEFAULT, _) => self.shortcut_command(id, code, d),
            (STICKY, BN_CLICKED) => d.rules.media.sticky = ui.checked(STICKY),
            (PRIORITY | EXCLUDED, EN_CHANGE) => {
                let list = MediaPolicy::draft_app_list(&ui.text(id));
                if id == PRIORITY {
                    d.rules.media.priority = list;
                } else {
                    d.rules.media.excluded = list;
                }
                self.media_controls(d);
            }
            (APP_LIST, CBN_SELCHANGE) => self.media_controls(d),
            (PREFER_APP | EXCLUDE_APP, BN_CLICKED) => {
                let index = ui.msg(APP_LIST, CB_GETCURSEL, 0, 0) as usize;
                if let Some(app) = ui.apps.get(index) {
                    let m = &mut d.rules.media;
                    let target = if id == PREFER_APP {
                        &m.priority
                    } else {
                        &m.excluded
                    };
                    if media_overflow(m).is_some()
                        || (target.len() >= MediaPolicy::APP_LIMIT && !target.contains(app))
                    {
                        return;
                    }
                    m.priority.retain(|v| v != app);
                    m.excluded.retain(|v| v != app);
                    let list = if id == PREFER_APP {
                        &mut m.priority
                    } else {
                        &mut m.excluded
                    };
                    list.insert(0, app.clone());
                    self.show_media(d);
                }
            }
            (STARTUP, BN_CLICKED) => self.emit(Action::Startup(ui.checked(id))),
            (NAME, EN_CHANGE) => self.preset_buttons(d),
            (SAVE | DELETE, BN_CLICKED) => self.edit_preset(id, d),
            (LIST, LBN_SELCHANGE) => {
                let i = ui.msg(LIST, LB_GETCURSEL, 0, 0) as usize;
                if let Some((name, settings)) = d.presets.get(i) {
                    d.settings = if BUILTINS.contains(&name.as_str()) {
                        d.settings.preset(name)
                    } else {
                        settings.clone()
                    };
                    ui.set(NAME, name);
                    self.refresh(d);
                    self.emit(Action::Preview(d.settings.clone()));
                }
            }
            (RESET, BN_CLICKED) => {
                d.settings = Settings::default();
                d.rules.media = MediaPolicy::default();
                d.rules.game_auto = false;
                d.rules.shortcuts = Shortcuts::default();
                ui.shortcut_modifiers(d.rules.shortcuts);
                self.preset_list(d, None);
                self.refresh(d);
                self.emit(Action::Preview(d.settings.clone()));
            }
            (OUTLINE_COLOR..=ACCENT, EN_KILLFOCUS) => self.format_color(id, &d.settings),
            (
                SECONDS
                | MARGIN
                | WIDTH
                | OPACITY
                | TITLE_SIZE..=META_SIZE
                | SHADOW_OPACITY
                | SHADOW_DISTANCE,
                EN_KILLFOCUS,
            ) => {
                self.format_number(id, &d.settings);
            }
            _ => {
                let previous = d.settings.clone();
                self.input(id, code, d);
                if previous != d.settings {
                    if previous.language != d.settings.language {
                        self.refresh(d);
                    } else {
                        self.dependencies(&d.settings);
                    }
                    self.emit(Action::Preview(d.settings.clone()));
                }
            }
        }
    }

    fn input(&self, id: i32, code: u32, d: &mut Draft) {
        let ui = &self.ui;
        let s = &mut d.settings;
        match (id, code) {
            (LANGUAGE | SOURCE | DISPLAY | CORNER | ALIGN | FONT, CBN_SELCHANGE) => {
                let i = ui.msg(id, CB_GETCURSEL, 0, 0) as usize;
                if id == FONT {
                    if let Some(name) = ui.fonts.get(i) {
                        s.font.clone_from(name);
                    }
                } else if let Some(&(key, _, _)) = choices(id).get(i) {
                    match id {
                        LANGUAGE => s.language = key.into(),
                        SOURCE => s.source = key.into(),
                        DISPLAY => s.display = key.into(),
                        CORNER => s.corner = key.into(),
                        ALIGN => s.align = key.into(),
                        _ => {}
                    }
                }
            }
            (OUTLINE_WIDTH, CBN_SELCHANGE) => {
                if let n @ 0..=6 = ui.msg(id, CB_GETCURSEL, 0, 0) {
                    s.outline_half_px = n as u32;
                }
            }
            (
                SECONDS
                | MARGIN
                | WIDTH
                | OPACITY
                | TITLE_SIZE..=META_SIZE
                | SHADOW_OPACITY
                | SHADOW_DISTANCE,
                EN_CHANGE,
            ) => {
                let (min, max) = range(id);
                let Ok(n) = ui.text(id).parse::<i32>() else {
                    return;
                };
                let n = n.clamp(min, max);
                match id {
                    SECONDS => s.seconds = n as u32,
                    MARGIN => s.margin = n,
                    WIDTH => s.width = n,
                    OPACITY => s.opacity = n as u32,
                    TITLE_SIZE => s.title_size = n,
                    DETAIL_SIZE => s.detail_size = n,
                    META_SIZE => s.meta_size = n,
                    SHADOW_OPACITY => s.shadow_opacity = n as u32,
                    SHADOW_DISTANCE => s.shadow_distance = n,
                    _ => {}
                }
            }
            (OUTLINE_COLOR..=ACCENT, EN_CHANGE) => {
                if let Some(rgb) = parse_color(&ui.text(id)) {
                    set_color(s, id, rgb);
                    self.swatches.set(colors(s));
                    unsafe {
                        InvalidateRect(ui.item(SWATCH + id), null(), 1);
                    }
                }
            }
            (_, BN_CLICKED) => match id {
                HIDE_IDLE => s.hide_idle = ui.checked(id),
                ART => s.show_art = ui.checked(id),
                TITLE => s.show_title = ui.checked(id),
                DETAILS => s.show_details = ui.checked(id),
                TIME => s.show_time = ui.checked(id),
                PROGRESS => s.show_progress = ui.checked(id),
                LOCKED => s.locked = ui.checked(id),
                CLICK_THROUGH => s.click_through = ui.checked(id),
                SCROLL => s.scroll = ui.checked(id),
                ANIMATE => s.animate = ui.checked(id),
                AUTO_ACCENT => s.auto_accent = ui.checked(id),
                OUTLINE_AUTO => s.outline_auto = ui.checked(id),
                SHADOW => s.shadow_enabled = ui.checked(id),
                _ => {
                    // Both the swatch and its adjacent keyboard-accessible button
                    // open the same color picker (STN_CLICKED == BN_CLICKED).
                    let color = id - if id >= PICK { PICK } else { SWATCH };
                    if (OUTLINE_COLOR..=ACCENT).contains(&color)
                        && let Some(rgb) = self.choose_color(color, d)
                    {
                        set_color(&mut d.settings, color, rgb);
                        self.format_color(color, &d.settings);
                    }
                }
            },
            _ => {}
        }
    }
}

fn set_color(s: &mut Settings, id: i32, rgb: u32) {
    match id {
        OUTLINE_COLOR => s.outline_color = rgb,
        SHADOW_COLOR => s.shadow_color = rgb,
        TITLE_COLOR => s.title_color = rgb,
        DETAIL_COLOR => s.detail_color = rgb,
        META_COLOR => s.meta_color = rgb,
        ACCENT => s.accent = rgb,
        _ => {}
    }
}

// Dialog callbacks always run on the creator's thread. No borrowed Rust
// pointers are stored in HWNDs. Never keep the map borrowed across Win32 calls.
thread_local! {
    static PANELS: RefCell<HashMap<HWND, Rc<Panel>>> = RefCell::default();
}

fn find_panel(hwnd: HWND) -> Option<Rc<Panel>> {
    PANELS.with(|map| map.borrow().get(&hwnd).cloned())
}

#[cfg(test)]
#[allow(dead_code)]
pub(super) fn simulate_game_pick(hwnd: HWND, result: Result<Option<String>, Label>) {
    let panel = find_panel(hwnd).unwrap();
    panel.picked_game(&panel.draft.borrow_mut(), result);
}

/// Owned color and file pickers can take focus without leaving the app.
pub fn preview_active(hwnd: HWND) -> bool {
    find_panel(hwnd).is_some_and(|p| p.app_active.get() && unsafe { IsIconic(hwnd) == 0 })
}

fn media_overflow(media: &MediaPolicy) -> Option<i32> {
    [(PRIORITY, &media.priority), (EXCLUDED, &media.excluded)]
        .into_iter()
        .find_map(|(id, list)| (list.len() > MediaPolicy::APP_LIMIT).then_some(id))
}

/// Called once for each Apply after the host has tried to persist the draft.
pub fn finish_apply(hwnd: HWND, saved: bool) {
    if let Some(panel) = find_panel(hwnd)
        && panel.state.get() == DialogState::Applying
    {
        if saved {
            panel.defer_close();
        } else {
            panel.state.set(DialogState::Editing);
        }
    }
}

/// Reflect the actual Windows startup setting without sending another action.
pub fn sync_startup(hwnd: HWND, enabled: bool) {
    if let Some(panel) = find_panel(hwnd) {
        panel.ui.check(STARTUP, enabled);
    }
}

/// Report the actual registrations independently of the saved and edited keys.
pub fn sync_shortcuts(hwnd: HWND, live: Shortcuts) {
    if let Some(panel) = find_panel(hwnd) {
        panel.live_shortcuts.set(Some(live));
        if let Ok(d) = panel.draft.try_borrow() {
            panel.shortcut_status(&d);
        }
    }
}

/// Roll back a failed immediate save/delete on the UI thread. Preserve edits
/// that have not yet been applied, including game rules absent from the store.
pub fn sync_presets(hwnd: HWND, store: &Store) {
    let Some(panel) = find_panel(hwnd) else {
        return;
    };
    let Ok(mut d) = panel.draft.try_borrow_mut() else {
        return;
    };
    let Some(undo) = d.preset_undo.take() else {
        return;
    };
    // Restore just this entry. Rebuilding from store.choices() would sort
    // presets appended in this session and move both lists' selections.
    let name = undo.name.trim();
    d.presets.retain(|(n, _)| n != name);
    if let Some(i) = undo.previous_index
        && let Some(previous) = store.custom.get(name)
    {
        d.presets.insert(i, (name.to_owned(), previous.clone()));
        d.rules.game_rules.extend(undo.removed_rules);
    }
    panel.preset_list(&d, undo.selected.filter(|&i| i < d.presets.len()));
    panel.ui.set(NAME, &undo.name);
    panel.preset_buttons(&d);
    panel.show_games(&d, None);
    panel.ui.msg(GAME_MODE, CB_SETCURSEL, undo.game_mode, 0);
    panel.ui.msg(GAME_LIST, LB_SETCURSEL, undo.game_row, 0);
    panel.ui.set(GAME_EXE, &undo.game_exe);
    d.rules.game_follow = undo.game_follow;
    panel.ui.check(GAME_FOLLOW, undo.follow_checked);
    panel.game_controls(&d);
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        return 1;
    }
    if msg == WM_NCDESTROY {
        let removed = PANELS.with(|map| map.borrow_mut().remove(&hwnd));
        if let Some(panel) = removed {
            panel.closed.set(true);
            let _ = panel.send.send(Action::Closed);
        }
        return 0;
    }
    if !matches!(
        msg,
        WM_ACTIVATEAPP
            | WM_CLOSE
            | WM_COMMAND
            | WM_CTLCOLORSTATIC
            | WM_CTLCOLORDLG
            | WM_CTLCOLORBTN
    ) {
        return 0;
    }
    let Some(panel) = find_panel(hwnd) else {
        return 0;
    };
    match msg {
        WM_ACTIVATEAPP => {
            panel.app_active.set(w != 0);
            0
        }
        WM_CLOSE if panel.state.get() == DialogState::Applying => 1,
        WM_CLOSE => {
            unsafe {
                DestroyWindow(hwnd);
            }
            1
        }
        WM_COMMAND => {
            // Updating edit controls synchronously sends more WM_COMMANDs.
            let id = (w & 0xffff) as i32;
            let code = ((w >> 16) & 0xffff) as u32;
            if panel.ui.styled
                && matches!(
                    code,
                    EN_SETFOCUS | EN_KILLFOCUS | LBN_SETFOCUS | LBN_KILLFOCUS
                )
            {
                let frame = panel.ui.item(FRAME + id);
                if !frame.is_null() {
                    unsafe {
                        InvalidateRect(frame, null(), 0);
                    }
                }
            }
            if panel.state.get() == DialogState::Editing
                && let Ok(mut d) = panel.draft.try_borrow_mut()
            {
                panel.command(id, code, &mut d);
            }
            1
        }
        WM_CTLCOLORDLG | WM_CTLCOLORBTN | WM_CTLCOLORSTATIC => unsafe {
            let id = GetDlgCtrlID(l as HWND);
            if (SWATCH + OUTLINE_COLOR..=SWATCH + ACCENT).contains(&id) {
                let rgb = panel.swatches.get()[(id - SWATCH - OUTLINE_COLOR) as usize];
                SetBkColor(w as HDC, color_ref(rgb));
                SetDCBrushColor(w as HDC, color_ref(rgb));
                GetStockObject(DC_BRUSH) as isize
            } else if panel.ui.styled {
                SetTextColor(w as HDC, color_ref(0x354258));
                SetBkColor(w as HDC, 0xffffff);
                GetStockObject(WHITE_BRUSH) as isize
            } else {
                0
            }
        },
        _ => 0,
    }
}

/// Open a modeless settings dialog on the calling UI thread. The returned
/// handle is valid until the dialog closes. Destruction never posts WM_QUIT.
pub fn open(
    store: &Store,
    sessions: Vec<String>,
    startup: bool,
    send: Sender<Action>,
) -> Result<HWND, String> {
    open_with_layout(
        store,
        sessions,
        startup,
        send,
        None,
        !appearance::high_contrast(),
    )
}

// Let Win32 tests exercise both dialog sizes and the native high-contrast
// controls without changing the desktop's work area or accessibility settings.
pub(super) fn open_with_layout(
    store: &Store,
    sessions: Vec<String>,
    startup: bool,
    send: Sender<Action>,
    compact: Option<bool>,
    styled: bool,
) -> Result<HWND, String> {
    let settings = store.active.clone();
    let presets = store.choices();
    let mut apps = vec![
        "spotify".to_string(),
        "chrome".to_string(),
        "edge".to_string(),
    ];
    for app in sessions {
        let key = app.to_ascii_lowercase();
        if !key.is_empty()
            && !key.contains([',', ';'])
            && !key.chars().any(char::is_control)
            && key.len() <= 512
            && !apps.contains(&key)
        {
            apps.push(key);
        }
    }
    let icc = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_UPDOWN_CLASS,
    };
    if unsafe { InitCommonControlsEx(&icc) } == 0 {
        return Err("InitCommonControlsEx(ICC_UPDOWN_CLASS) failed".into());
    }
    let mut hwnd = create_dialog(false)?;
    let compact = compact.unwrap_or_else(|| exceeds_work_area(hwnd));
    if compact {
        // Recreate before installing controls or publishing the handle to the caller.
        unsafe { DestroyWindow(hwnd) };
        hwnd = create_dialog(true)?;
    }
    let mut ui = Ui {
        hwnd,
        styled,
        compact,
        controls: Vec::new(),
        page: ALWAYS,
        fonts: fonts(hwnd, &settings, &presets),
        apps,
    };
    if let Err(error) = ui.build() {
        unsafe {
            DestroyWindow(hwnd);
        }
        return Err(error);
    }
    let panel = Rc::new(Panel {
        ui,
        send,
        saved_shortcuts: store.shortcuts,
        live_shortcuts: Cell::new(None),
        swatches: Cell::new(colors(&settings)),
        state: Cell::new(DialogState::Editing),
        app_active: Cell::new(false),
        closed: Cell::new(false),
        draft: RefCell::new(Draft {
            settings,
            rules: Rules {
                media: store.media.clone(),
                game_auto: store.game_auto,
                game_rules: store.game_rules.clone(),
                game_follow: store.game_follow.clone(),
                shortcuts: store.shortcuts,
            },
            presets,
            preset_undo: None,
            palette: [0xffffff; 16],
        }),
    });
    {
        let d = panel.draft.borrow();
        panel.ui.check(STARTUP, startup);
        panel.ui.shortcut_modifiers(store.shortcuts);
        panel.preset_list(&d, None);
        panel.refresh(&d);
        panel.ui.show_page(GENERAL);
    }
    PANELS.with(|map| map.borrow_mut().insert(hwnd, panel));
    unsafe {
        SendMessageW(hwnd, DM_SETDEFID, IDOK as usize, 0);
        ShowWindow(hwnd, SW_SHOW);
        SendMessageW(hwnd, WM_NEXTDLGCTL, GetDlgItem(hwnd, GENERAL) as usize, 1);
        // Opening from our own tray menu may not change the active app.
        if let Some(panel) = find_panel(hwnd) {
            panel.app_active.set(GetForegroundWindow() == hwnd);
        }
    }
    Ok(hwnd)
}

// Compare actual window pixels, including the caption, with the monitor minus its taskbar.
fn exceeds_work_area(hwnd: HWND) -> bool {
    let mut rect = RECT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetWindowRect(hwnd, &mut rect) != 0
            && GetMonitorInfoW(monitor, &mut info) != 0
            && (rect.bottom - rect.top > info.rcWork.bottom - info.rcWork.top
                || rect.right - rect.left > info.rcWork.right - info.rcWork.left)
    }
}

fn create_dialog(compact: bool) -> Result<HWND, String> {
    let template = Template {
        header: DLGTEMPLATE {
            style: WS_POPUP
                | WS_CAPTION
                | WS_SYSMENU
                | (DS_MODALFRAME | DS_CENTER | DS_SETFONT) as u32,
            dwExtendedStyle: WS_EX_APPWINDOW,
            cx: 428,
            cy: if compact { COMPACT_HEIGHT } else { HEIGHT },
            ..Default::default()
        },
        menu_class_title: [0; 3],
        points: if compact { 9 } else { 10 },
        face: (*b"Segoe UI\0").map(u16::from),
    };
    let hwnd = unsafe {
        CreateDialogIndirectParamW(
            GetModuleHandleW(null()),
            (&raw const template).cast(),
            null_mut(),
            Some(dialog_proc),
            0,
        )
    };
    if hwnd.is_null() {
        return Err(format!(
            "CreateDialogIndirectParamW: {}",
            std::io::Error::last_os_error()
        ));
    }

    Ok(hwnd)
}
