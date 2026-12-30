//! Read-only foreground executable detection and transient game rule selection.

mod running;
pub use running::RunningApps;

use std::collections::{BTreeMap, BTreeSet};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Component, Path, Prefix};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONULL, MonitorFromWindow};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const POLL_INTERVAL: Duration = Duration::from_millis(600);

/// Convert a filename or Windows path to a lowercase rule key, including the .exe extension.
pub fn normalize_exe(input: &str) -> Option<String> {
    if input.chars().any(char::is_control) {
        return None;
    }
    let input = input.trim();
    let input = input
        .strip_prefix('"')
        .and_then(|unquoted| unquoted.strip_suffix('"'))
        .unwrap_or(input);
    let path = Path::new(input);

    // Reject incomplete network paths and device paths. Normal and extended disk/UNC paths work.
    if matches!(input.as_bytes(), [b'\\' | b'/', b'\\' | b'/', ..])
        && !matches!(path.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::VerbatimDisk(_)))
    {
        return None;
    }
    let tail = input.strip_prefix(r"\\?\").unwrap_or(input);
    let tail = match tail.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => &tail[2..],
        _ => tail,
    };
    if tail.contains(['<', '>', ':', '"', '|', '?', '*']) {
        return None;
    }

    let name = path.file_name()?.to_str()?;
    // Path::file_name can normalize away a trailing separator or a final ".".
    if tail.rsplit(['\\', '/']).next()? != name {
        return None;
    }
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.trim().is_empty() || !ext.eq_ignore_ascii_case("exe") {
        return None;
    }
    Some(name.to_lowercase())
}

/// Keep one foreground snapshot on the UI thread. The caller owns display changes and saving.
#[derive(Default)]
pub struct Foreground {
    process: Option<Process>,
    last_poll: Option<Instant>,
    missed_sample: bool,
    rule: Option<String>,
    monitor: Option<HMONITOR>,
}

impl Foreground {
    /// Return the current rule on every call. None restores the base display, and Some("") hides it.
    pub fn poll(
        &mut self,
        enabled: bool,
        rules: &BTreeMap<String, String>,
        follow: &BTreeSet<String>,
        now: Instant,
    ) -> Option<&str> {
        let previous = self.last_poll;
        self.poll_with(enabled, rules, now, observe);
        // Re-read the window even on a PID cache hit. A process can move or switch windows.
        if self.last_poll != previous {
            self.monitor = self.game_monitor(follow);
        }
        self.rule.as_deref()
    }

    pub fn monitor(&self) -> Option<HMONITOR> {
        self.monitor
    }

    fn game_monitor(&self, follow: &BTreeSet<String>) -> Option<HMONITOR> {
        let process = self.process.as_ref()?;
        if !follow.contains(&process.exe) || self.rule.as_deref().is_none_or(str::is_empty) {
            return None;
        }
        let (window, pid) = foreground_window()?;
        // Our own tray and settings keep the last external profile.
        if pid == unsafe { GetCurrentProcessId() } {
            return self.monitor;
        }
        if pid != process.pid {
            return None;
        }
        let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONULL) };
        (!monitor.is_null()).then_some(monitor)
    }

    /// Force a fresh lookup on the next enabled poll, preserving the snapshot while we have focus.
    pub fn reset(&mut self) {
        self.last_poll = None;
    }

    fn poll_with(
        &mut self,
        enabled: bool,
        rules: &BTreeMap<String, String>,
        now: Instant,
        read: impl FnOnce(Option<u32>) -> Sample,
    ) -> Option<&str> {
        if !enabled || rules.is_empty() {
            *self = Self::default();
            return None;
        }

        if self
            .last_poll
            .is_none_or(|last| now.saturating_duration_since(last) >= POLL_INTERVAL)
        {
            let refresh = self.last_poll.replace(now).is_none();
            if self
                .process
                .as_ref()
                .is_some_and(|process| !process.is_running())
            {
                self.process = None;
            }
            let cached_pid = self
                .process
                .as_ref()
                .filter(|_| !refresh && !self.missed_sample)
                .map(|process| process.pid);
            match read(cached_pid) {
                Sample::Retain => self.missed_sample = false,
                Sample::External(process) => {
                    self.process = Some(process);
                    self.missed_sample = false;
                }
                Sample::Unknown => {
                    // Focus can briefly disappear during a window switch.
                    if self.missed_sample {
                        self.process = None;
                    }
                    self.missed_sample = true;
                }
            }
        }

        let rule = self
            .process
            .as_ref()
            .and_then(|process| rules.get(&process.exe))
            .map(String::as_str);
        if self.rule.as_deref() != rule {
            self.rule = rule.map(str::to_owned);
        }
        self.rule.as_deref()
    }
}

enum Sample {
    Retain,
    External(Process),
    Unknown,
}

fn foreground_window() -> Option<(windows_sys::Win32::Foundation::HWND, u32)> {
    // SAFETY: HWND is used as an opaque handle, and the PID output points to a local u32.
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        if window.is_null() || GetWindowThreadProcessId(window, &mut pid) == 0 || pid == 0 {
            return None;
        }
        Some((window, pid))
    }
}

fn observe(cached_pid: Option<u32>) -> Sample {
    let Some((_, pid)) = foreground_window() else {
        return Sample::Unknown;
    };
    // SAFETY: This function takes no inputs and returns this process's ID.
    if pid == unsafe { GetCurrentProcessId() } || cached_pid == Some(pid) {
        return Sample::Retain;
    }
    let Some(process) = Process::query(pid) else {
        return Sample::Unknown;
    };
    // The window or its process could change while the image name is being read.
    if foreground_window().is_some_and(|(_, current)| current == pid) && process.is_running() {
        Sample::External(process)
    } else {
        Sample::Unknown
    }
}

struct Process {
    handle: OwnedHandle,
    pid: u32,
    exe: String,
}

impl Process {
    fn query(pid: u32) -> Option<Self> {
        // SAFETY: Request only image queries and termination checks, with no handle inheritance.
        let handle = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if handle.is_null() {
            return None;
        }
        // SAFETY: OpenProcess returned a real, uniquely owned handle that must be closed.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut path = vec![0u16; 32_768];
        let mut len = path.len() as u32;
        // SAFETY: The buffer is writable for len UTF-16 units and the handle remains open.
        if unsafe {
            QueryFullProcessImageNameW(
                handle.as_raw_handle(),
                PROCESS_NAME_WIN32,
                path.as_mut_ptr(),
                &mut len,
            )
        } == 0
        {
            return None;
        }
        let path = String::from_utf16(path.get(..len as usize)?).ok()?;
        let exe = normalize_exe(&path)?;
        Some(Self { handle, pid, exe })
    }

    fn is_running(&self) -> bool {
        // SAFETY: The owned process handle is open and has SYNCHRONIZE access. Zero never blocks.
        (unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) }) == WAIT_TIMEOUT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::io::AsHandle;
    use std::process::{Command, Stdio};

    fn game_rules() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("maple.exe".into(), "Gaming".into()),
            ("another.exe".into(), "Gaming".into()),
            ("hidden.exe".into(), String::new()),
        ])
    }

    fn sample(pid: u32, exe: &str) -> Sample {
        // Use a live handle to our own process with a synthetic identity and executable name.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, GetCurrentProcessId()) };
        assert!(!handle.is_null());
        Sample::External(Process {
            handle: unsafe { OwnedHandle::from_raw_handle(handle) },
            pid,
            exe: exe.to_owned(),
        })
    }

    fn unexpected_read(_: Option<u32>) -> Sample {
        panic!("unexpected foreground lookup")
    }

    #[test]
    fn normalizes_filenames_and_paths() {
        for (input, expected) in [
            ("  MAPLE.EXE  ", "maple.exe"),
            (r#""C:\Program Files\Games\Maple.EXE""#, "maple.exe"),
            ("C:/Games/Maple.Client.exe", "maple.client.exe"),
            ("C:Maple.exe", "maple.exe"),
            (r"..\Games\MÄPLE.EXE", "mäple.exe"),
            (r"\\server\share\Maple.EXE", "maple.exe"),
            (r"\\?\C:\Games\Maple.EXE", "maple.exe"),
            (r"\\?\UNC\server\share\Maple.EXE", "maple.exe"),
        ] {
            assert_eq!(normalize_exe(input).as_deref(), Some(expected), "{input}");
        }
    }

    #[test]
    fn rejects_invalid_keys() {
        for input in [
            "",
            "   ",
            ".exe",
            "game",
            "game.exe.bak",
            "game.exe --option",
            r#""C:\Games\game.exe" --option"#,
            "game.exe:stream",
            "*.exe",
            "bad\0name.exe",
            "game.exe\n",
            r"C:\bad|dir\game.exe",
            r"C:\game.exe\",
            r"C:\game.exe\.",
            r"\\server.exe",
            r"\\server\share.exe",
            r"\\.\pipe\game.exe",
            "https://example.com/game.exe",
        ] {
            assert_eq!(normalize_exe(input), None, "{input:?}");
        }
    }

    #[test]
    fn throttles_observation_but_uses_current_rule_values() {
        let mut foreground = Foreground::default();
        let mut rules = game_rules();
        let now = Instant::now();
        assert_eq!(
            foreground.poll_with(true, &rules, now, |_| sample(42, "maple.exe")),
            Some("Gaming")
        );
        rules.insert("maple.exe".into(), "사용자 프리셋".into());
        assert_eq!(
            foreground.poll_with(
                true,
                &rules,
                now + Duration::from_millis(599),
                unexpected_read
            ),
            Some("사용자 프리셋")
        );
        assert_eq!(
            foreground.poll_with(true, &rules, now + POLL_INTERVAL, |cached_pid| {
                assert_eq!(cached_pid, Some(42));
                Sample::Retain
            }),
            Some("사용자 프리셋")
        );
        rules.remove("maple.exe");
        assert_eq!(
            foreground.poll_with(true, &rules, now + POLL_INTERVAL, unexpected_read),
            None
        );
    }

    #[test]
    fn switches_directly_between_rules_then_restores_the_base_display() {
        let mut foreground = Foreground::default();
        let rules = game_rules();
        let start = Instant::now();
        for (i, (exe, expected)) in [
            ("maple.exe", Some("Gaming")),
            ("another.exe", Some("Gaming")),
            ("hidden.exe", Some("")),
            ("unmatched.exe", None),
        ]
        .into_iter()
        .enumerate()
        {
            let i = i as u32;
            assert_eq!(
                foreground.poll_with(true, &rules, start + POLL_INTERVAL * i, |_| sample(
                    42 + i,
                    exe
                )),
                expected
            );
        }
    }

    #[test]
    fn preserves_live_snapshot_during_own_focus_and_one_unknown_sample() {
        let mut foreground = Foreground::default();
        let rules = game_rules();
        let start = Instant::now();
        assert_eq!(
            foreground.poll_with(true, &rules, start, |_| sample(42, "maple.exe")),
            Some("Gaming")
        );
        for (i, (observation, expected)) in [
            (Sample::Unknown, Some("Gaming")),
            (Sample::Retain, Some("Gaming")),
            (Sample::Unknown, Some("Gaming")),
            (Sample::Unknown, None),
            (sample(43, "hidden.exe"), Some("")),
        ]
        .into_iter()
        .enumerate()
        {
            let now = start + POLL_INTERVAL * (i as u32 + 1);
            assert_eq!(
                foreground.poll_with(true, &rules, now, |_| observation),
                expected
            );
        }
    }

    #[test]
    fn reset_requeries_and_disabling_or_removing_all_rules_clears_immediately() {
        let mut foreground = Foreground::default();
        let rules = game_rules();
        let now = Instant::now();
        foreground.poll_with(true, &rules, now, |_| sample(42, "maple.exe"));
        foreground.reset();
        assert_eq!(
            foreground.poll_with(true, &rules, now, |cached_pid| {
                assert_eq!(cached_pid, None);
                Sample::Retain
            }),
            Some("Gaming")
        );
        foreground.reset();
        assert_eq!(
            foreground.poll_with(true, &rules, now, |cached_pid| {
                assert_eq!(cached_pid, None);
                sample(43, "hidden.exe")
            }),
            Some("")
        );
        assert_eq!(
            foreground.poll_with(false, &rules, now, unexpected_read),
            None
        );
        assert_eq!(
            foreground.poll_with(true, &rules, now, |_| Sample::Retain),
            None
        );
        foreground.reset();
        foreground.poll_with(true, &rules, now, |_| sample(42, "maple.exe"));
        assert_eq!(
            foreground.poll_with(true, &BTreeMap::new(), now, unexpected_read),
            None
        );
        assert_eq!(
            foreground.poll_with(true, &rules, now, |_| Sample::Retain),
            None
        );
    }

    #[test]
    fn terminated_process_clears_before_preserving_own_focus() {
        let mut child = Command::new(std::env::current_exe().expect("test executable"))
            .args(["--exact", "no_such_test"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start test child");
        let process = Process {
            handle: child.as_handle().try_clone_to_owned().expect("test handle"),
            pid: child.id(),
            exe: "maple.exe".into(),
        };
        assert!(child.wait().expect("wait for test child").success());

        let now = Instant::now();
        let mut foreground = Foreground {
            process: Some(process),
            last_poll: Some(now),
            missed_sample: false,
            rule: Some("Gaming".into()),
            monitor: None,
        };
        assert_eq!(
            foreground.poll_with(true, &game_rules(), now + POLL_INTERVAL, |cached_pid| {
                assert_eq!(cached_pid, None);
                Sample::Retain
            }),
            None
        );
    }

    #[test]
    fn queries_a_live_image_without_disclosing_its_name() {
        let process =
            Process::query(unsafe { GetCurrentProcessId() }).expect("query the test process image");
        assert!(process.is_running() && process.exe.ends_with(".exe"));
    }
}
