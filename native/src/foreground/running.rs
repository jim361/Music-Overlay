//! User-requested window picker. No persistent inventory or window titles.
use super::Process;
use std::collections::BTreeMap;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    System::Threading::GetCurrentProcessId,
    UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetShellWindow, GetWindowLongPtrW, GetWindowThreadProcessId,
        IsWindowVisible, WS_EX_TOOLWINDOW,
    },
};

fn visible_pid(window: HWND) -> Option<u32> {
    let mut pid = 0;
    let mut cloaked = 0u32;
    // Only top-level, user-visible windows. Treat unavailable DWM information as unknown.
    unsafe {
        if IsWindowVisible(window) == 0
            || window == GetShellWindow()
            || GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            || GetWindowThreadProcessId(window, &mut pid) == 0
            || pid == 0
            || pid == GetCurrentProcessId()
        {
            return None;
        }
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
    }
    (cloaked == 0).then_some(pid)
}

type Windows = BTreeMap<u32, Vec<HWND>>;

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> i32 {
    if let Some(pid) = visible_pid(window) {
        // EnumWindows calls us synchronously on the same thread.
        let windows = unsafe { &mut *(data as *mut Windows) };
        windows.entry(pid).or_default().push(window);
    }
    1
}

fn image(pid: u32) -> Option<String> {
    Process::query(pid)
        .filter(Process::is_running)
        .map(|p| p.exe)
}

pub struct RunningApps(BTreeMap<String, Windows>);

impl RunningApps {
    pub fn snapshot() -> Option<Self> {
        let mut windows = Windows::new();
        if unsafe { EnumWindows(Some(collect), (&raw mut windows) as LPARAM) } == 0 {
            return None;
        }
        Some(Self::group(windows, image))
    }

    fn group(windows: Windows, query: impl Fn(u32) -> Option<String>) -> Self {
        let mut apps = BTreeMap::<_, Windows>::new();
        for (pid, handles) in windows {
            if let Some(name) = query(pid) {
                apps.entry(name).or_default().insert(pid, handles);
            }
        }
        Self(apps)
    }

    pub fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// Recheck the window, PID and filename after the menu's nested message loop.
    pub fn resolve(&self, index: usize) -> Option<&str> {
        self.resolve_with(index, visible_pid, image)
    }

    fn resolve_with(
        &self,
        index: usize,
        owner: impl Fn(HWND) -> Option<u32>,
        query: impl Fn(u32) -> Option<String>,
    ) -> Option<&str> {
        let (name, candidates) = self.0.iter().nth(index)?;
        candidates
            .iter()
            .any(|(pid, windows)| {
                windows.iter().any(|&w| owner(w) == Some(*pid))
                    && query(*pid).as_ref() == Some(name)
            })
            .then_some(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_names_and_skips_inaccessible_processes() {
        let windows = (1..=4).map(|id| (id, vec![id as HWND])).collect();
        let apps = RunningApps::group(windows, |id| match id {
            1 | 4 => Some("z.exe".into()),
            2 => Some("a.exe".into()),
            _ => None,
        });
        assert_eq!(apps.names().collect::<Vec<_>>(), ["a.exe", "z.exe"]);
        let live = |w: HWND| (w as usize == 4).then_some(4);
        assert_eq!(
            apps.resolve_with(1, live, |_| Some("z.exe".into())),
            Some("z.exe")
        );
        assert_eq!(apps.resolve_with(0, live, |_| unreachable!()), None);
        assert_eq!(apps.resolve_with(1, live, |_| None), None);
        assert_eq!(
            apps.resolve_with(1, live, |_| Some("other.exe".into())),
            None
        );
        assert_eq!(apps.resolve_with(2, live, |_| unreachable!()), None);
    }

    #[test]
    fn desktop_snapshot_contains_only_plain_executable_names() {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_POPUP,
        };
        use windows_sys::core::w;
        // A new test desktop may have no top-level windows at all. Supply one
        // hidden window and check that the picker excludes it.
        let window = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                w!("private title"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!window.is_null());
        let hidden = visible_pid(window);
        let apps = RunningApps::snapshot();
        unsafe {
            DestroyWindow(window);
        }
        assert_eq!(hidden, None);
        let apps = apps.expect("enumerate desktop windows");
        for name in apps.names() {
            assert!(name.ends_with(".exe") && !name.contains(['\\', '/']));
        }
    }
}
