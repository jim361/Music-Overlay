//! Paint the settings controls without taking over their Win32 input, focus or state.
use super::*;
use windows_sys::Win32::{
    Foundation::SIZE,
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{
            GetFocus, IsWindowEnabled, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
    },
};

pub(super) const NAV: usize = 1;
pub(super) const TITLE: usize = 2;
pub(super) const HINT: usize = 3;
pub(super) const SECTION: usize = 4;
pub(super) const BUTTON: usize = 5;
pub(super) const CHECK: usize = 6;
pub(super) const COMBO: usize = 7;
pub(super) const FIELD: usize = 8;
pub(super) const SPIN_BUTTON: usize = 9;

const NAVY: u32 = 0x151e35;
const GOLD: u32 = 0xffcf54;
const INK: u32 = 0x18253d;
const MUTED: u32 = 0x576783;
const LINE: u32 = 0xdce3ee;
const WHITE: u32 = 0xffffff;

pub(super) fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, (&raw mut info).cast(), 0) == 0
            || info.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

pub(super) fn install(hwnd: HWND, role: usize) {
    unsafe {
        SetWindowSubclass(hwnd, Some(control_proc), role, 0);
    }
}

// The subclass data is only a hover flag. No HWND owns a Rust pointer.
unsafe extern "system" fn control_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    role: usize,
    hot: usize,
) -> isize {
    unsafe {
        match msg {
            WM_LBUTTONDOWN if role == FIELD => {
                let input = GetDlgItem(GetParent(hwnd), GetDlgCtrlID(hwnd) - FRAME);
                if IsWindowVisible(input) != 0 && IsWindowEnabled(input) != 0 {
                    SetFocus(input);
                }
                return 0;
            }
            WM_PAINT | WM_PRINTCLIENT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = if msg == WM_PAINT {
                    BeginPaint(hwnd, &mut ps)
                } else {
                    w as HDC
                };
                if !dc.is_null() {
                    let saved = SaveDC(dc);
                    if saved != 0 {
                        paint(hwnd, dc, role, hot != 0);
                        RestoreDC(dc, saved);
                    }
                }
                if msg == WM_PAINT {
                    EndPaint(hwnd, &ps);
                }
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_MOUSEMOVE
                if hot == 0 && matches!(role, NAV | COMBO | CHECK | BUTTON | SPIN_BUTTON) =>
            {
                let mut request = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut request) != 0 {
                    SetWindowSubclass(hwnd, Some(control_proc), role, 1);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            WM_MOUSELEAVE => {
                SetWindowSubclass(hwnd, Some(control_proc), role, 0);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(control_proc), role);
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(
            msg,
            BM_SETCHECK
                | BM_SETSTATE
                | WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_ENABLE
                | WM_UPDATEUISTATE
                | WM_SETTEXT
                | CB_SETCURSEL
                | CB_SHOWDROPDOWN
        ) {
            InvalidateRect(hwnd, null(), 0);
        }
        result
    }
}

struct Canvas {
    dc: HDC,
    dpi: i32,
    bounds: RECT,
}

impl Canvas {
    fn px(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }

    fn inset(&self, x: i32, y: i32) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.bounds.right - self.px(x),
            bottom: self.bounds.bottom - self.px(y),
        }
    }

    fn rounded(&self, r: RECT, radius: i32, fill: u32, stroke: u32) {
        unsafe {
            SetDCPenColor(self.dc, color_ref(stroke));
            SetDCBrushColor(self.dc, color_ref(fill));
            RoundRect(
                self.dc,
                r.left,
                r.top,
                r.right,
                r.bottom,
                self.px(radius * 2),
                self.px(radius * 2),
            );
        }
    }

    fn text(&self, r: RECT, text: &str, color: u32, height: i32, weight: i32, align: u32) -> i32 {
        self.draw(r, text, color, (height, weight, "Segoe UI"), align)
    }

    fn icon(&self, r: RECT, glyph: &str, color: u32, height: i32) {
        self.draw(
            r,
            glyph,
            color,
            (height, 400, "Segoe MDL2 Assets"),
            DT_CENTER,
        );
    }

    fn draw(
        &self,
        mut r: RECT,
        text: &str,
        color: u32,
        (height, weight, face): (i32, i32, &str),
        align: u32,
    ) -> i32 {
        let mut font = LOGFONTW {
            lfHeight: -self.px(height),
            lfWeight: weight,
            lfCharSet: DEFAULT_CHARSET,
            lfQuality: CLEARTYPE_QUALITY,
            ..Default::default()
        };
        for (slot, c) in font.lfFaceName.iter_mut().zip(face.encode_utf16()) {
            *slot = c;
        }
        let label = wide(text);
        unsafe {
            let f = CreateFontIndirectW(&font);
            let old = SelectObject(self.dc, f);
            SetTextColor(self.dc, color_ref(color));
            let mut extent = SIZE::default();
            GetTextExtentPoint32W(self.dc, label.as_ptr(), label.len() as i32 - 1, &mut extent);
            DrawTextW(
                self.dc,
                label.as_ptr(),
                -1,
                &mut r,
                DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX | align,
            );
            SelectObject(self.dc, old);
            DeleteObject(f);
            extent.cx
        }
    }
}

fn paint(hwnd: HWND, dc: HDC, role: usize, hot: bool) {
    let mut bounds = RECT::default();
    let mut buf = [0u16; 512];
    let (id, dpi, len, enabled, focus) = unsafe {
        GetClientRect(hwnd, &mut bounds);
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, GetStockObject(DC_PEN));
        SelectObject(dc, GetStockObject(DC_BRUSH));
        (
            GetDlgCtrlID(hwnd),
            GetDpiForWindow(hwnd).max(96) as i32,
            GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) as usize,
            IsWindowEnabled(hwnd) != 0,
            GetFocus() == hwnd,
        )
    };
    let c = Canvas { dc, dpi, bounds };
    let px = |v| c.px(v);
    let label = String::from_utf16_lossy(&buf[..len]);
    let h = bounds.bottom;
    let w = bounds.right;
    let mid = h / 2;
    let bg = if role == NAV && id != DIVIDER {
        NAVY
    } else {
        WHITE
    };
    unsafe {
        SetDCBrushColor(dc, color_ref(bg));
        FillRect(dc, &bounds, GetStockObject(DC_BRUSH));
    }
    let mut focus_rect = c.inset(3, 3);
    let ink = if enabled { INK } else { 0x8590a3 };
    let pressed = matches!(role, BUTTON | NAV | CHECK)
        && unsafe { SendMessageW(hwnd, BM_GETSTATE, 0, 0) as u32 & BST_PUSHED != 0 };
    match role {
        NAV if id == BRAND => {
            c.rounded(
                RECT {
                    left: px(18),
                    top: mid - px(16),
                    right: px(50),
                    bottom: mid + px(16),
                },
                10,
                GOLD,
                GOLD,
            );
            for (i, n) in [3, 7, 11, 5, 8].into_iter().enumerate() {
                let x = px(25 + 4 * i as i32);
                c.rounded(
                    RECT {
                        left: x,
                        top: mid - px(n),
                        right: x + px(2),
                        bottom: mid + px(n),
                    },
                    1,
                    NAVY,
                    NAVY,
                );
            }
            c.text(
                RECT {
                    left: px(60),
                    bottom: mid + px(3),
                    top: mid - px(20),
                    ..bounds
                },
                &label,
                WHITE,
                16,
                700,
                DT_LEFT,
            );
            c.text(
                RECT {
                    left: px(60),
                    top: mid + px(3),
                    bottom: mid + px(21),
                    ..bounds
                },
                concat!("v", env!("CARGO_PKG_VERSION")),
                0xaab9d8,
                12,
                400,
                DT_LEFT,
            );
        }
        NAV if id == SHORTCUT => {
            let (action, binding) = label.split_once("\r\n").unwrap_or((&label, ""));
            c.rounded(
                RECT {
                    left: px(18),
                    right: w - px(18),
                    top: px(10),
                    bottom: px(11),
                },
                0,
                0x33405b,
                0x33405b,
            );
            c.text(
                RECT {
                    top: px(11),
                    bottom: mid + px(7),
                    ..bounds
                },
                action,
                0xaab9d8,
                12,
                400,
                DT_CENTER,
            );
            c.text(
                RECT {
                    top: mid + px(1),
                    bottom: h - px(9),
                    ..bounds
                },
                binding,
                0xf3f6ff,
                14,
                600,
                DT_CENTER,
            );
        }
        NAV if id == DIVIDER => c.rounded(bounds, 0, LINE, LINE),
        NAV => {
            let active = unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) != 0 };
            let fill = if pressed {
                0xe9b33d
            } else if active {
                GOLD
            } else if hot {
                0x273553
            } else {
                NAVY
            };
            c.rounded(c.inset(12, 3), 8, fill, fill);
            let icon = match id {
                GENERAL => "\u{e713}",
                MEDIA => "\u{e8d6}",
                GAMES => "\u{e7fc}",
                LAYOUT => "\u{e8a1}",
                STYLE => "\u{e8d2}",
                EFFECTS => "\u{e790}",
                SHORTCUTS => "\u{e765}",
                _ => "\u{e74e}",
            };
            let tint = if active || pressed {
                NAVY
            } else if hot {
                WHITE
            } else {
                0xcdd8ef
            };
            c.icon(
                RECT {
                    left: px(20),
                    right: px(53),
                    ..bounds
                },
                icon,
                tint,
                17,
            );
            c.text(
                RECT {
                    left: px(59),
                    ..c.inset(20, 0)
                },
                &label.replace("&&", "&"),
                tint,
                14,
                if active { 700 } else { 400 },
                DT_LEFT,
            );
            focus_rect = c.inset(17, 6);
        }
        TITLE => {
            c.text(bounds, &label.replace("&&", "&"), INK, 23, 700, DT_LEFT);
        }
        HINT => {
            c.text(bounds, &label, MUTED, 14, 400, DT_LEFT);
        }
        SECTION => {
            let width = c.text(bounds, &label, INK, 15, 700, DT_LEFT);
            if width + px(16) < w {
                c.rounded(
                    RECT {
                        left: width + px(16),
                        top: mid,
                        right: w,
                        bottom: mid + 1,
                    },
                    0,
                    LINE,
                    LINE,
                );
            }
        }
        BUTTON => {
            let (fill, border) = match id {
                IDOK if pressed => (0xeab63e, 0xeab63e),
                IDOK if hot => (0xffdd7e, 0xffdd7e),
                IDOK => (GOLD, GOLD),
                _ if !enabled => (0xf4f6fa, LINE),
                _ if pressed => (0xe3eaf5, 0x98a8c1),
                _ if hot => (0xf2f6fd, 0x9eacc2),
                RESET => (WHITE, WHITE),
                _ => (WHITE, 0xc6cfde),
            };
            c.rounded(bounds, 6, fill, border);
            let color = if id == RESET {
                MUTED
            } else if enabled && matches!(id, DELETE | GAME_DELETE) {
                0xb02a45
            } else {
                ink
            };
            c.text(
                bounds,
                &label,
                color,
                14,
                if id == IDOK { 700 } else { 400 },
                DT_CENTER,
            );
        }
        CHECK => {
            let checked = unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) != 0 };
            let edge = if !enabled {
                LINE
            } else if hot || pressed {
                INK
            } else {
                0x97a5bc
            };
            let fill = if !enabled {
                0xe9edf5
            } else if checked {
                GOLD
            } else {
                WHITE
            };
            let mark = if enabled { NAVY } else { 0x94a0b5 };
            if matches!(
                id,
                HIDE_IDLE
                    | STARTUP
                    | SHADOW
                    | STICKY
                    | GAME_AUTO
                    | GAME_FOLLOW
                    | AUTO_ACCENT
                    | OUTLINE_AUTO
            ) {
                let r = RECT {
                    left: w - px(38),
                    right: w,
                    top: mid - px(10),
                    bottom: mid + px(10),
                };
                let track = if checked {
                    fill
                } else if enabled {
                    0xcbd4e3
                } else {
                    LINE
                };
                c.rounded(r, 10, track, if pressed || hot { edge } else { track });
                let x = if checked { w - px(10) } else { w - px(28) };
                let dot = if checked { mark } else { WHITE };
                c.rounded(
                    RECT {
                        left: x - px(7),
                        right: x + px(7),
                        top: mid - px(7),
                        bottom: mid + px(7),
                    },
                    7,
                    dot,
                    dot,
                );
                c.text(
                    RECT {
                        right: r.left - px(6),
                        ..bounds
                    },
                    &label,
                    ink,
                    14,
                    400,
                    DT_LEFT,
                );
            } else {
                c.rounded(
                    RECT {
                        left: 0,
                        right: px(17),
                        top: mid - px(8),
                        bottom: mid + px(9),
                    },
                    4,
                    fill,
                    if checked { fill } else { edge },
                );
                if checked {
                    c.icon(
                        RECT {
                            right: px(17),
                            ..bounds
                        },
                        "\u{e73e}",
                        mark,
                        11,
                    );
                }
                c.text(
                    RECT {
                        left: px(25),
                        ..bounds
                    },
                    &label,
                    ink,
                    14,
                    400,
                    DT_LEFT,
                );
            }
            focus_rect = c.inset(0, 0);
        }
        FIELD => {
            let current = unsafe { GetFocus() == GetDlgItem(GetParent(hwnd), id - FRAME) };
            c.rounded(bounds, 5, WHITE, if current { 0x496eaf } else { 0xc6cfde });
            if !label.is_empty() {
                c.text(bounds, &label, MUTED, 14, 400, DT_CENTER);
            }
        }
        SPIN_BUTTON => {
            let tint = if !enabled {
                0xb7c1d1
            } else if hot {
                INK
            } else {
                MUTED
            };
            c.icon(
                RECT {
                    bottom: mid,
                    ..bounds
                },
                "\u{e70e}",
                tint,
                9,
            );
            c.icon(RECT { top: mid, ..bounds }, "\u{e70d}", tint, 9);
        }
        COMBO => {
            c.rounded(
                bounds,
                5,
                WHITE,
                if focus {
                    0x496eaf
                } else if hot {
                    0x8b9cb8
                } else {
                    0xc6cfde
                },
            );
            c.text(
                RECT {
                    left: px(10),
                    right: w - px(30),
                    ..bounds
                },
                &label,
                ink,
                14,
                400,
                DT_LEFT,
            );
            c.icon(
                RECT {
                    left: w - px(32),
                    ..bounds
                },
                "\u{e70d}",
                MUTED,
                11,
            );
        }
        _ => {}
    }
    if focus && unsafe { SendMessageW(hwnd, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0 } {
        unsafe {
            DrawFocusRect(dc, &focus_rect);
        }
    }
}
