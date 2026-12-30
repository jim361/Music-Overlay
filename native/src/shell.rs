//! Win32 resources live on the UI thread. The window procedure never borrows
//! the application, even if Shell_NotifyIcon or a popup sends a nested message.
use music_overlay::config::Settings;
use music_overlay::shortcut::{Shortcut, Shortcuts};
use std::{
    cell::RefCell,
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn warn(msg: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(msg).as_ptr(),
            w!("Music Overlay"),
            MB_ICONWARNING | MB_OK,
        );
    }
}
pub const TRAY: u32 = WM_APP + 1;
pub const OPEN_SETTINGS: u32 = WM_APP + 2;
const CLASS: *const u16 = w!("MusicOverlayNativeCard");
thread_local! {
    static INBOX: RefCell<Vec<(u32,usize,isize)>>=const{RefCell::new(Vec::new())};
    static RESTORE: u32=unsafe{RegisterWindowMessageW(w!("TaskbarCreated"))};
}
pub fn drain() -> Vec<(u32, usize, isize)> {
    INBOX.with(|q| q.take())
}
unsafe extern "system" fn route(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_CLOSE | WM_RBUTTONUP | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_TIMER
        | WM_HOTKEY | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE | OPEN_SETTINGS
        | TRAY => {}
        WM_MOUSEMOVE if wp & 1 != 0 => {}
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            return 0;
        }
        _ if RESTORE.with(|r| msg == *r && msg != 0) => {
            INBOX.with(|q| q.borrow_mut().push((TRAY, 0, 0)));
            return 0;
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    INBOX.with(|q| {
        let mut q = q.borrow_mut();
        // Native menus run a nested message pump. Coalesce timer ticks during it.
        if msg != WM_TIMER || !q.iter().any(|v| v.0 == WM_TIMER) {
            q.push((msg, wp, lp))
        }
    });
    0
}

pub struct Shell {
    pub hwnd: HWND,
    icon: HICON,
    mutex: HANDLE,
    tray: bool,
    interval: u32,
}
impl Shell {
    pub fn create(isolated: bool) -> io::Result<Option<Self>> {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut mutex = null_mut();
            if !isolated {
                mutex = CreateMutexW(null(), 0, w!("Local\\MusicOverlay.Native.Instance"));
                if mutex.is_null() {
                    return Err(io::Error::last_os_error());
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(mutex);
                    let previous = FindWindowW(CLASS, null());
                    if !previous.is_null() {
                        PostMessageW(previous, OPEN_SETTINGS, 0, 0);
                    }
                    return Ok(None);
                }
            }
            let instance = GetModuleHandleW(null());
            let mut icon = LoadIconW(instance, 1usize as _);
            if icon.is_null() {
                icon = LoadIconW(null_mut(), IDI_APPLICATION);
            }
            let wc = WNDCLASSW {
                lpszClassName: CLASS,
                hInstance: instance,
                hIcon: icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpfnWndProc: Some(route),
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(io::Error::last_os_error());
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                CLASS,
                w!("Music Overlay"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if hwnd.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Some(Self {
                hwnd,
                icon,
                mutex,
                tray: false,
                interval: 0,
            }))
        }
    }
    pub fn schedule(&mut self, ms: u32) {
        if ms != self.interval {
            unsafe {
                SetTimer(self.hwnd, 1, ms, None);
            }
            self.interval = ms;
        }
    }
    pub fn notify(&mut self, text: &str, recreate: bool) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            hIcon: self.icon,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY,
            ..Default::default()
        };
        let mut tip: Vec<u16> = text.encode_utf16().take(127).collect();
        if tip.last().is_some_and(|c| (0xd800..=0xdbff).contains(c)) {
            tip.pop();
        }
        data.szTip[..tip.len()].copy_from_slice(&tip);
        let action = if !self.tray || recreate {
            NIM_ADD
        } else {
            NIM_MODIFY
        };
        self.tray = unsafe { Shell_NotifyIconW(action, &data) != 0 };
        self.tray
    }
    pub fn dpi(&self) -> u32 {
        unsafe { GetDpiForWindow(self.hwnd) }.max(96)
    }
    pub fn rect(&self) -> RECT {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r);
        }
        r
    }
    pub fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }
    pub fn show(&self, show: bool) {
        if self.visible() != show {
            unsafe {
                ShowWindow(self.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }

    /// The window stays hidden until its entire first frame has been submitted.
    pub fn paint(
        &self,
        xy: (i32, i32),
        width: i32,
        height: i32,
        bgra: &[u8],
        alpha: u8,
    ) -> io::Result<()> {
        if width <= 0 || height <= 0 || bgra.len() != width as usize * height as usize * 4 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid frame"));
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = null_mut();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let point = POINT { x: xy.0, y: xy.1 };
        let size = SIZE {
            cx: width,
            cy: height,
        };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error());
            }
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if bitmap.is_null() {
                let e = io::Error::last_os_error();
                DeleteDC(dc);
                return Err(e);
            }
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), pixels.cast(), bgra.len());
            let old = SelectObject(dc, bitmap);
            let ok = UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &point,
                &size,
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            );
            let result = if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            };
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            result
        }
    }
}
impl Drop for Shell {
    fn drop(&mut self) {
        unsafe {
            if self.tray {
                let data = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: 1,
                    ..Default::default()
                };
                Shell_NotifyIconW(NIM_DELETE, &data);
            }
            KillTimer(self.hwnd, 1);
            DestroyWindow(self.hwnd);
            if !self.mutex.is_null() {
                CloseHandle(self.mutex);
            }
        }
    }
}
pub fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}

pub const CMD_SHOW: usize = 1;
pub const CMD_HIDE: usize = 9;
pub const CMD_PEEK: usize = 10;
pub const CMD_SETTINGS: usize = 2;
pub const CMD_EXIT: usize = 3;
pub const CMD_REFRESH: usize = 4;
pub const CMD_CLICK: usize = 5;
pub const CMD_LOCK: usize = 6;
pub const CMD_RESET: usize = 7;
pub const CMD_GAME_AUTO: usize = 8;
pub const CMD_SOURCE: usize = 20;
pub const CMD_UNPIN: usize = 29;
pub const CMD_SESSION: usize = 30;
pub const CMD_PRESET: usize = 100;
pub const SOURCES: [&str; 5] = ["auto", "spotify", "chrome", "edge", "current"];

pub struct MenuState<'a> {
    pub enabled: bool,
    pub has_rules: bool,
    pub active: Option<&'a str>,
    pub editing: bool,
    pub previewing: bool,
    pub status: &'a [String],
    pub pinned: bool,
    pub configured: Shortcuts,
    pub can_peek: bool,
}

impl MenuState<'_> {
    // The panel owns a draft until OK or Cancel. A tray write to the same
    // field in the meantime would be silently overwritten by that draft.
    fn allows(&self, id: usize) -> bool {
        match id {
            CMD_GAME_AUTO | CMD_SOURCE..CMD_UNPIN => !self.editing,
            CMD_CLICK | CMD_LOCK | CMD_RESET | CMD_PRESET.. => {
                !self.editing && self.active.is_none()
            }
            CMD_SHOW | CMD_HIDE => self.active != Some("") && !self.previewing,
            CMD_PEEK => self.can_peek && self.active != Some("") && !self.previewing,
            _ => true,
        }
    }
}

fn command_label(
    s: &Settings,
    action: &str,
    saved: Option<Shortcut>,
    live: Option<Shortcut>,
) -> String {
    let key = match live {
        Some(key) => key.to_string(),
        None if saved.is_some() => s.tr("등록 안 됨", "Not registered").into(),
        None => s.tr("키 없음", "No shortcut").into(),
    };
    format!("{action}\t{key}")
}

pub fn menu(
    hwnd: HWND,
    s: &Settings,
    visible: bool,
    live: Shortcuts,
    presets: &[String],
    sessions: &[(String, bool)],
    game: MenuState<'_>,
) -> usize {
    let tr = |ko, en| s.tr(ko, en);
    unsafe {
        let menu = CreatePopupMenu();
        let item = |m, id, text: &str, on| {
            AppendMenuW(
                m,
                (if on { MF_CHECKED } else { MF_STRING })
                    | if game.allows(id) { 0 } else { MF_GRAYED },
                id,
                wide(text).as_ptr(),
            );
        };
        let line = || {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        };
        for label in game.status {
            AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                wide(&label.replace('&', "&&")).as_ptr(),
            );
        }
        line();
        // TrackPopupMenu may stay open beyond the auto-hide deadline.
        let (command, label) = if visible {
            (CMD_HIDE, tr("숨기기", "Hide"))
        } else {
            (CMD_SHOW, tr("표시", "Show"))
        };
        item(
            menu,
            command,
            &command_label(s, label, game.configured.toggle, live.toggle),
            false,
        );
        item(
            menu,
            CMD_PEEK,
            &command_label(
                s,
                tr("현재 곡 다시 보기", "Show current track again"),
                game.configured.peek,
                live.peek,
            ),
            false,
        );
        item(menu, CMD_SETTINGS, tr("설정…", "Settings…"), false);
        if game.has_rules {
            let mut label = tr("게임별 자동 전환", "Auto-switch for games").to_string();
            if let Some(name) = game.active {
                label.push_str("  ·  ");
                if name.is_empty() {
                    label.push_str(tr("숨김", "Hidden"));
                } else {
                    label.push_str(&name.replace('&', "&&"));
                }
            }
            item(menu, CMD_GAME_AUTO, &label, game.enabled);
        }
        line();
        let source = CreatePopupMenu();
        for (i, label) in [
            tr("자동", "Auto"),
            "Spotify",
            "Chrome",
            "Edge",
            tr("현재 Windows 세션", "Current Windows session"),
        ]
        .iter()
        .enumerate()
        {
            item(source, CMD_SOURCE + i, label, s.source == SOURCES[i]);
        }
        AppendMenuW(
            menu,
            MF_POPUP
                | if game.allows(CMD_SOURCE) {
                    0
                } else {
                    MF_GRAYED
                },
            source as usize,
            wide(tr("미디어 소스", "Source")).as_ptr(),
        );
        let pins = CreatePopupMenu();
        item(
            pins,
            CMD_UNPIN,
            tr("고정 해제", "Follow source"),
            !game.pinned,
        );
        AppendMenuW(pins, MF_SEPARATOR, 0, null());
        if sessions.is_empty() {
            AppendMenuW(
                pins,
                MF_GRAYED,
                0,
                wide(tr("감지된 세션 없음", "No sessions detected")).as_ptr(),
            );
        }
        for (i, (label, pinned)) in sessions.iter().take(CMD_PRESET - CMD_SESSION).enumerate() {
            item(pins, CMD_SESSION + i, &label.replace('&', "&&"), *pinned);
        }
        AppendMenuW(
            menu,
            MF_POPUP,
            pins as usize,
            wide(tr("세션 고정", "Pin session")).as_ptr(),
        );
        let preset = CreatePopupMenu();
        for (i, name) in presets.iter().enumerate() {
            item(preset, CMD_PRESET + i, &name.replace('&', "&&"), false);
        }
        AppendMenuW(
            menu,
            MF_POPUP
                | if game.allows(CMD_PRESET) {
                    0
                } else {
                    MF_GRAYED
                },
            preset as usize,
            wide(tr("프리셋", "Presets")).as_ptr(),
        );
        item(menu, CMD_REFRESH, tr("새로고침", "Refresh"), false);
        line();
        item(
            menu,
            CMD_CLICK,
            tr("클릭 통과", "Click through"),
            s.click_through,
        );
        item(menu, CMD_LOCK, tr("위치 잠금", "Lock position"), s.locked);
        item(menu, CMD_RESET, tr("위치 초기화", "Reset position"), false);
        line();
        item(menu, CMD_EXIT, tr("종료", "Quit"), false);
        let p = cursor();
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            p.x,
            p.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if game.allows(id as usize) {
            id as usize
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_cannot_overwrite_an_open_draft() {
        let mut menu = MenuState {
            enabled: true,
            has_rules: true,
            active: None,
            editing: true,
            previewing: true,
            status: &[],
            pinned: false,
            configured: Shortcuts::default(),
            can_peek: true,
        };
        for command in [
            CMD_GAME_AUTO,
            CMD_CLICK,
            CMD_LOCK,
            CMD_RESET,
            CMD_SOURCE,
            CMD_SOURCE + 4,
            CMD_PRESET + 1,
        ] {
            assert!(!menu.allows(command));
        }
        for command in [
            CMD_SETTINGS,
            CMD_EXIT,
            CMD_REFRESH,
            CMD_UNPIN,
            CMD_SESSION + 1,
        ] {
            assert!(menu.allows(command));
        }
        assert!(!menu.allows(CMD_SHOW) && !menu.allows(CMD_HIDE));
        assert!(!menu.allows(CMD_PEEK));
        menu.previewing = false;
        assert!(menu.allows(CMD_PEEK));
        menu.can_peek = false;
        assert!(!menu.allows(CMD_PEEK));
        menu.can_peek = true;
        assert!(menu.allows(CMD_SHOW) && menu.allows(CMD_HIDE));
        assert!(!menu.allows(CMD_SOURCE) && !menu.allows(CMD_GAME_AUTO));
        menu.editing = false;
        assert!(menu.allows(CMD_PRESET) && menu.allows(CMD_GAME_AUTO));
        menu.active = Some("Gaming");
        assert!(!menu.allows(CMD_PRESET) && !menu.allows(CMD_CLICK));
        assert!(menu.allows(CMD_GAME_AUTO) && menu.allows(CMD_SOURCE));
        assert!(menu.allows(CMD_SHOW) && menu.allows(CMD_HIDE));
        menu.active = Some("");
        assert!(!menu.allows(CMD_PEEK));
        assert!(!menu.allows(CMD_SHOW) && !menu.allows(CMD_HIDE));
    }
}
