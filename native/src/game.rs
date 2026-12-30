use music_overlay::shortcut::Shortcut;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, GetLastError, HWND, POINT, RECT,
    SetLastError,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, SPI_GETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW,
    USER_DEFAULT_SCREEN_DPI, WS_EX_TRANSPARENT,
};
use windows_sys::core::{PCWSTR, w};

fn input_style(style: u32, click_through: bool) -> u32 {
    if click_through {
        style | WS_EX_TRANSPARENT
    } else {
        style & !WS_EX_TRANSPARENT
    }
}

// Both GetWindowLongPtrW and SetWindowLongPtrW can return a valid zero style.
fn check_style(value: u32) -> Result<u32, String> {
    if value == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(error as i32).to_string());
        }
    }
    Ok(value)
}

/// Change only click-through on the existing layered overlay, on its UI thread.
#[allow(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "HWND is an opaque Win32 handle"
)]
pub fn apply_input(hwnd: HWND, click_through: bool) -> Result<(), String> {
    let style = unsafe {
        SetLastError(ERROR_SUCCESS);
        check_style(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32)?
    };
    let next = input_style(style, click_through);
    if style == next {
        return Ok(());
    }
    unsafe {
        SetLastError(ERROR_SUCCESS);
        check_style(SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next as _) as u32)?;
        let flags = SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
        if SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, flags) == 0 {
            return Err(io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

pub const HOTKEY_ID: i32 = 0x4D4F;
fn hotkey_flags(key: Shortcut) -> u32 {
    key.modifiers | MOD_NOREPEAT
}

/// Register only a validated combination owned by this window.
#[allow(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "HWND is an opaque Win32 handle"
)]
pub fn register_hotkey(hwnd: HWND, id: i32, key: Shortcut) -> Result<(), String> {
    // A null HWND would register the hotkey on the calling thread instead.
    if hwnd.is_null() {
        return Err("RegisterHotKey: missing overlay window".into());
    }
    if !key.valid() {
        return Err("Invalid shortcut".into());
    }
    if unsafe { RegisterHotKey(hwnd, id, hotkey_flags(key), key.key.into()) } == 0 {
        return Err(format!("{key} ({})", io::Error::last_os_error()));
    }
    Ok(())
}

#[allow(
    clippy::not_unsafe_ptr_arg_deref,
    reason = "HWND is an opaque Win32 handle"
)]
pub fn unregister_hotkey(hwnd: HWND, id: i32) {
    if !hwnd.is_null() {
        unsafe { UnregisterHotKey(hwnd, id) };
    }
}

fn screen(monitor: HMONITOR, fallback_dpi: u32) -> Option<(RECT, u32)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        // The overlay may still be on the previous monitor during this first frame.
        let (mut x, mut y) = (0, 0);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) < 0 || x == 0 {
            x = fallback_dpi;
        }
        Some((info.rcWork, x))
    }
}

fn margin_pixels(margin: i32, dpi: u32) -> i32 {
    let base = i64::from(USER_DEFAULT_SCREEN_DPI);
    let dpi = if dpi == 0 { base } else { i64::from(dpi) };
    let px = (i64::from(margin.max(0)) * dpi + base / 2) / base;
    px.min(i64::from(i32::MAX)) as i32
}

fn fit(area: RECT, corner: &str, pad: i32, saved: POINT, width: i32, height: i32) -> (i32, i32) {
    let left = area.left;
    let top = area.top;
    let right = area.right.saturating_sub(width.max(1)).max(left);
    let bottom = area.bottom.saturating_sub(height.max(1)).max(top);
    let (x, y) = match corner {
        "free" => (saved.x, saved.y),
        "tr" => (right.saturating_sub(pad), top.saturating_add(pad)),
        "bl" => (left.saturating_add(pad), bottom.saturating_sub(pad)),
        "br" => (right.saturating_sub(pad), bottom.saturating_sub(pad)),
        _ => (left.saturating_add(pad), top.saturating_add(pad)),
    };
    (x.clamp(left, right), y.clamp(top, bottom))
}

/// Resolve the display before rendering so the frame and margin use one DPI.
pub struct Placement<'a> {
    corner: &'a str,
    saved: POINT,
    area: RECT,
    pub dpi: u32,
}

impl<'a> Placement<'a> {
    pub fn new(corner: &'a str, saved: POINT, game: Option<HMONITOR>, fallback_dpi: u32) -> Self {
        Self::resolve(
            corner,
            saved,
            game,
            |m| screen(m, fallback_dpi),
            |anchor| unsafe {
                let monitor = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
                screen(monitor, fallback_dpi).unwrap_or_else(|| {
                    // A monitor may disappear between lookup and painting.
                    let mut primary = RECT::default();
                    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut primary).cast(), 0);
                    (primary, fallback_dpi)
                })
            },
        )
    }

    fn resolve(
        corner: &'a str,
        saved: POINT,
        game: Option<HMONITOR>,
        lookup: impl FnOnce(HMONITOR) -> Option<(RECT, u32)>,
        nearest: impl FnOnce(POINT) -> (RECT, u32),
    ) -> Self {
        let (area, dpi) = if corner == "free" {
            nearest(saved)
        } else {
            // The primary monitor contains the virtual desktop origin.
            game.and_then(lookup)
                .unwrap_or_else(|| nearest(POINT::default()))
        };
        Self {
            corner,
            saved,
            area,
            dpi,
        }
    }

    pub fn place(&self, margin: i32, width: i32, height: i32) -> (i32, i32) {
        fit(
            self.area,
            self.corner,
            margin_pixels(margin, self.dpi),
            self.saved,
            width,
            height,
        )
    }
}

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("MusicSkinOverlay");
const RUN_COMMAND_LIMIT: usize = 260;

fn quoted_command(exe: &Path) -> Result<Vec<u16>, String> {
    let mut command = vec![b'"' as u16];
    command.extend(exe.as_os_str().encode_wide());
    command.push(b'"' as u16);
    if command.len() > RUN_COMMAND_LIMIT {
        return Err("Run command exceeds 260 UTF-16 code units".into());
    }
    command.push(0);
    Ok(command)
}

fn startup_command() -> Result<Vec<u16>, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    quoted_command(&exe)
}

/// Read-only. A stale path or a command with extra arguments is not a match.
pub fn startup_enabled() -> bool {
    let Ok(expected) = startup_command() else {
        return false;
    };
    let mut stored = vec![0u16; expected.len()];
    let bytes = size_of_val(stored.as_slice()) as u32;
    let mut size = bytes;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_VALUE,
            RRF_RT_REG_SZ,
            null_mut(),
            stored.as_mut_ptr().cast(),
            &mut size,
        )
    };
    status == ERROR_SUCCESS && size == bytes && stored == expected
}

/// Only call in response to an explicit user action.
pub fn set_startup(enabled: bool) -> Result<(), String> {
    let status = if enabled {
        let command = startup_command()?;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_VALUE,
                REG_SZ,
                command.as_ptr().cast(),
                size_of_val(command.as_slice()) as u32,
            )
        }
    } else {
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) };
        if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            return Ok(());
        }
        status
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32).to_string())
    }
}
