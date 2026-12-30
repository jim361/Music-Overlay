use crate::{
    game,
    hotkeys::{Command, Hotkeys},
    media::{MediaWorker, Snapshot},
    playback::{Playback, has_media},
    profiles::{ProfileChange, Profiles},
    render::{Content, Renderer},
    shell::{self, Shell},
};
use music_overlay::config::{Settings, Store};
use music_overlay::shortcut::Shortcuts;
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
        WindowsAndMessaging::*,
    },
};

struct Drag {
    offset: POINT,
    position: Option<POINT>,
}

pub struct Desktop {
    // Drop the registrations before their owning window.
    hotkeys: Hotkeys,
    pub shell: Shell,
    pub store: Store,
    pub preview: Option<Settings>,
    preview_paused: bool,
    pub isolated: bool,
    pub running: bool,
    worker: Option<MediaWorker>,
    playback: Playback,
    profiles: Profiles,
    renderer: Renderer,
    path: Option<PathBuf>,
    drag: Option<Drag>,
    dirty: bool,
    last_frame: Option<Instant>,
    last_tooltip: String,
    last_alpha: u8,
    last_tray: Instant,
    tray_ok: bool,
}

pub fn demo() -> Snapshot {
    Snapshot {
        source: "Demo".into(),
        title: "Night Drive".into(),
        artist: "Music Overlay".into(),
        album: "After Hours".into(),
        playing: true,
        position: 58.,
        duration: 204.,
        ..Default::default()
    }
}
impl Desktop {
    pub fn start(isolated: bool, dummy: bool) -> io::Result<Option<Self>> {
        let Some(mut shell) = Shell::create(isolated)? else {
            return Ok(None);
        };
        // A corrupt file must not be silently overwritten on the next drag.
        let (path, store) = if isolated {
            (None, Store::default())
        } else {
            let path = Store::path()?;
            match Store::load(&path) {
                Ok(store) => (Some(path), store),
                Err(e) => {
                    shell::warn(&format!(
                        "설정을 읽지 못했습니다. 이번 실행에서는 저장하지 않습니다.\nCannot load settings. Changes will not be saved.\n{}\n{e}",
                        path.display()
                    ));
                    (None, Store::default())
                }
            }
        };
        let mut playback = Playback::default();
        let worker = if dummy {
            playback.sample(demo(), Instant::now());
            None
        } else {
            let worker = MediaWorker::start(&store.active.source);
            worker.configure(&store.active.source, &store.media);
            worker.notify_window(shell.hwnd as isize);
            Some(worker)
        };
        let (hotkeys, errors) = Hotkeys::start(
            if isolated {
                std::ptr::null_mut()
            } else {
                shell.hwnd
            },
            store.shortcuts,
        );
        if !errors.is_empty() && !isolated {
            shell::warn(&format!(
                "{}\n{}",
                store.active.tr(
                    "단축키를 등록할 수 없습니다. 트레이의 설정 → 단축키에서 변경하세요.",
                    "Shortcut unavailable. Open Settings → Shortcuts in the tray to change it.",
                ),
                errors.join("\n")
            ));
        }
        let tray_ok = isolated || shell.notify("Music Overlay", true);
        if !isolated && hotkeys.live().toggle.is_none() && !tray_ok {
            return Err(io::Error::other(
                "The tray and global hotkey are both unavailable.",
            ));
        }
        let mut app = Self {
            shell,
            store,
            worker,
            playback,
            profiles: Profiles::default(),
            path,
            hotkeys,
            renderer: Renderer::new(),
            drag: None,
            running: true,
            isolated,
            dirty: true,
            preview: None,
            preview_paused: false,
            last_frame: None,
            last_tooltip: String::new(),
            last_alpha: 0,
            last_tray: Instant::now(),
            tray_ok,
        };
        app.input();
        app.tick()?;
        Ok(Some(app))
    }

    fn input(&self) {
        let through = self
            .preview
            .as_ref()
            .filter(|_| !self.preview_paused)
            .or_else(|| self.profiles.overlay())
            .unwrap_or(&self.store.active)
            .click_through;
        if let Err(e) = game::apply_input(self.shell.hwnd, through)
            && !self.isolated
        {
            shell::warn(&e);
        }
    }

    // Save the candidate before switching state or notifying the worker.
    // A failed write must not silently change a later, unrelated save.
    pub fn commit(&mut self, next: Store) -> bool {
        if let Some(path) = &self.path
            && let Err(e) = next.save(path)
        {
            if !self.isolated {
                shell::warn(&format!(
                    "{}\n{e}",
                    self.store
                        .active
                        .tr("설정을 저장할 수 없습니다.", "Could not save settings.")
                ));
            }
            return false;
        }
        self.store = next;
        true
    }
    pub fn live_shortcuts(&self) -> Shortcuts {
        self.hotkeys.live()
    }

    pub fn apply(&mut self, mut next: Store) -> bool {
        next.active = next.active.normalized();
        let source_changed = next.active.source != self.store.active.source;
        let mut replacement = None;
        if next.shortcuts != self.hotkeys.live() {
            let hwnd = if self.isolated {
                std::ptr::null_mut()
            } else {
                self.shell.hwnd
            };
            match self.hotkeys.prepare(hwnd, next.shortcuts) {
                Ok(keys) => replacement = Some(keys),
                // A startup conflict should not prevent unrelated settings changes.
                Err(_) if next.shortcuts == self.store.shortcuts => {}
                Err(e) => {
                    if !self.isolated {
                        shell::warn(&format!("{}\n{e}", next.active.tr(
                            "단축키를 등록할 수 없습니다. 기존 설정을 유지합니다. 다른 조합을 선택하세요.",
                            "Cannot register shortcut. Your previous settings are unchanged. Choose another combination.",
                        )));
                    }
                    return false;
                }
            }
        }
        if !self.commit(next) {
            return false;
        }
        if let Some(keys) = replacement {
            self.hotkeys = keys;
        }
        if let Some(worker) = &self.worker {
            if source_changed {
                self.playback.sample(Snapshot::default(), Instant::now());
            }
            worker.configure(&self.store.active.source, &self.store.media);
        }
        self.preview(None);
        true
    }
    pub fn preview(&mut self, next: Option<Settings>) {
        self.preview = next.map(Settings::normalized);
        if self.preview.is_none() {
            self.preview_paused = false;
            self.profiles.invalidate();
        }
        self.input();
        self.dirty = true;
    }
    pub fn set_preview_active(&mut self, active: bool) {
        let paused = !active;
        if self.preview.is_none() || self.preview_paused == paused {
            return;
        }
        self.preview_paused = paused;
        if !active {
            self.profiles.invalidate();
        }
        self.input();
        self.dirty = true;
    }

    fn tooltip(&mut self, now: Instant, force: bool) {
        if self.isolated {
            return;
        }
        let t = &self.playback.track;
        let tip = if !has_media(t) {
            self.store
                .active
                .tr("재생 중인 미디어 없음", "No media playing")
                .to_string()
        } else if t.artist.is_empty() {
            t.title.clone()
        } else {
            format!("{} — {}", t.title, t.artist)
        };
        let retry = !self.tray_ok && now.duration_since(self.last_tray) > Duration::from_secs(4);
        if force || self.last_tooltip != tip || retry {
            self.tray_ok = self.shell.notify(&tip, force || retry);
            self.last_tooltip = tip;
            self.last_tray = now;
        }
    }
    pub fn tick(&mut self) -> io::Result<()> {
        let now = Instant::now();
        if let Some(t) = self.worker.as_ref().and_then(MediaWorker::try_recv) {
            let old = &self.playback.track;
            self.dirty |= t.source != old.source
                || t.playing != old.playing
                || (!t.playing && t.position != old.position)
                || t.title != old.title
                || t.artist != old.artist
                || t.album != old.album
                || t.duration != old.duration
                || match (&t.art, &old.art) {
                    (Some(a), Some(b)) => !std::sync::Arc::ptr_eq(a, b),
                    (None, None) => false,
                    _ => true,
                };
            self.playback.sample(t, now);
        }
        if self.dirty || !self.tray_ok {
            self.tooltip(now, false);
        }
        let watching = self.store.game_auto && !self.store.game_rules.is_empty();
        let idle_ms = if watching { 600 } else { 1000 };
        let preview = self.preview.as_ref().filter(|_| !self.preview_paused);
        if preview.is_none()
            && self.drag.is_none()
            && let Some(change) = self.profiles.poll(&self.store, now)
        {
            match change {
                ProfileChange::Switch => {
                    self.input();
                    self.playback
                        .switch_profile(self.profiles.overlay().is_some(), now);
                }
                ProfileChange::Refresh => self.input(),
                ProfileChange::Reposition => {}
            }
            self.dirty = true;
        }
        let s = preview
            .or_else(|| self.profiles.overlay())
            .unwrap_or(&self.store.active);
        if preview.is_none() && (self.profiles.hidden() || !self.playback.visible(s, now)) {
            self.shell.show(false);
            self.shell.schedule(idle_ms);
            self.dirty = false;
            self.last_frame = None;
            return Ok(());
        }
        let fallback;
        let (t, position) = if preview.is_some() && !has_media(&self.playback.track) {
            fallback = demo();
            (&fallback, fallback.position)
        } else {
            (&self.playback.track, self.playback.position(now))
        };
        let elapsed = self.playback.elapsed(now);
        let alpha = if s.animate && has_media(t) && preview.is_none() {
            ((elapsed.min(180) * 215 / 180) + 40) as u8
        } else {
            255
        };
        let scrolling = self.renderer.scrolling;
        let period = if scrolling {
            Duration::from_millis(30)
        } else {
            Duration::from_millis(400)
        };
        let redraw = t.playing && (scrolling || s.show_time || s.show_progress);
        if !self.dirty
            && self.last_alpha == alpha
            && self
                .last_frame
                .is_some_and(|prev| !redraw || now.duration_since(prev) < period)
        {
            return Ok(());
        }
        let content = Content {
            title: &t.title,
            artist: &t.artist,
            album: &t.album,
            playing: t.playing,
            position,
            duration: t.duration,
            art: t.art.as_ref(),
        };
        let drag = self.drag.as_ref().and_then(|d| d.position);
        let layout = game::Placement::new(
            if drag.is_some() { "free" } else { &s.corner },
            drag.unwrap_or(POINT { x: s.x, y: s.y }),
            if preview.is_some() {
                None
            } else {
                self.profiles.monitor()
            },
            self.shell.dpi(),
        );
        let frame = self.renderer.draw(s, &content, layout.dpi, elapsed);
        self.shell
            .schedule(if self.renderer.scrolling || alpha != 255 {
                33
            } else if s.display == "on_change" {
                200
            } else if t.playing && (s.show_time || s.show_progress) {
                400
            } else {
                idle_ms
            });
        let pos = layout.place(s.margin, frame.width, frame.height);
        self.shell
            .paint(pos, frame.width, frame.height, &frame.bgra, alpha)?;
        self.shell.show(!self.isolated);
        self.dirty = false;
        self.last_frame = Some(now);
        self.last_alpha = alpha;
        Ok(())
    }
    fn toggle(&mut self) {
        if self.profiles.hidden() || (self.preview.is_some() && !self.preview_paused) {
            return;
        }
        let s = self.profiles.overlay().unwrap_or(&self.store.active);
        self.playback.toggle(s, Instant::now());
        self.dirty = true;
    }
    fn peek(&mut self) {
        if self.profiles.hidden()
            || (self.preview.is_some() && !self.preview_paused)
            || self.worker.as_ref().is_some_and(|w| !w.pin_ready())
        {
            return;
        }
        let current = self.profiles.overlay().unwrap_or(&self.store.active);
        self.dirty |= self.playback.peek(current, Instant::now());
    }
    pub fn media_apps(&self) -> Vec<String> {
        self.worker
            .as_ref()
            .map(MediaWorker::sessions)
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.app)
            .collect()
    }
    fn menu(&mut self) -> bool {
        let mut settings = self.store.active.clone();
        let choices = self.store.choices();
        let names = choices.iter().map(|v| v.0.clone()).collect::<Vec<_>>();
        // Hold exactly the menu's original IDs while a nested message loop
        // is open. A browser can close or reorder its sessions meanwhile.
        let (sessions, pin) = self
            .worker
            .as_ref()
            .map(MediaWorker::menu_sessions)
            .unwrap_or_default();
        let labels: Vec<_> = sessions
            .iter()
            .map(|entry| {
                let state = if entry.playing { "▶" } else { "Ⅱ" };
                let active = if entry.selected { "● " } else { "" };
                let clean = |text: &str, count| {
                    text.chars()
                        .filter(|c| !c.is_control())
                        .take(count)
                        .collect::<String>()
                };
                let app = clean(&entry.app, 42);
                let title = clean(&entry.title, 60);
                let suffix = if title.is_empty() {
                    String::new()
                } else {
                    format!("  ·  {title}")
                };
                (
                    format!("{active}{state} {app}{suffix}  [#{}]", entry.id),
                    entry.pinned,
                )
            })
            .collect();
        let current = self.profiles.overlay().unwrap_or(&settings);
        let previewing = self.preview.is_some() && !self.preview_paused;
        let status = crate::tray::status(
            current,
            &self.playback,
            self.profiles.name(),
            previewing,
            &sessions,
            pin,
            Instant::now(),
        );
        let id = shell::menu(
            self.shell.hwnd,
            current,
            self.shell.visible(),
            self.hotkeys.live(),
            &names,
            &labels,
            shell::MenuState {
                enabled: self.store.game_auto,
                has_rules: !self.store.game_rules.is_empty(),
                active: self.profiles.name(),
                editing: self.preview.is_some(),
                previewing,
                status: &status,
                pinned: pin.is_some(),
                configured: self.store.shortcuts,
                can_peek: self.playback.can_peek(current)
                    && pin.is_none_or(|id| sessions.iter().any(|s| s.id == id && s.selected)),
            },
        );
        match id {
            shell::CMD_GAME_AUTO => {
                let mut next = self.store.clone();
                next.game_auto = !next.game_auto;
                if self.commit(next) {
                    self.profiles.invalidate();
                    self.dirty = true;
                }
                return false;
            }
            shell::CMD_SETTINGS => return true,
            shell::CMD_PEEK => {
                self.peek();
                return false;
            }
            shell::CMD_EXIT => {
                self.running = false;
                return false;
            }
            shell::CMD_SHOW | shell::CMD_HIDE => {
                self.playback
                    .set_visible(id == shell::CMD_SHOW, Instant::now());
                self.dirty = true;
                return false;
            }
            shell::CMD_REFRESH => {
                if let Some(w) = &self.worker {
                    w.refresh();
                }
                self.dirty = true;
                return false;
            }
            shell::CMD_CLICK => settings.click_through = !settings.click_through,
            shell::CMD_LOCK => settings.locked = !settings.locked,
            shell::CMD_RESET => {
                settings.corner = "tl".into();
                settings.margin = 32;
            }
            shell::CMD_UNPIN..shell::CMD_PRESET => {
                let pin = if id == shell::CMD_UNPIN {
                    None
                } else if let Some(session) = sessions.get(id - shell::CMD_SESSION) {
                    Some(session.id)
                } else {
                    return false;
                };
                if let Some(worker) = &self.worker {
                    worker.pin(pin);
                }
                return false;
            }
            id if (shell::CMD_SOURCE..shell::CMD_SOURCE + shell::SOURCES.len()).contains(&id) => {
                settings.source = shell::SOURCES[id - shell::CMD_SOURCE].into();
            }
            id if id >= shell::CMD_PRESET => {
                let Some((_, s)) = choices.get(id - shell::CMD_PRESET) else {
                    return false;
                };
                settings = s.clone();
            }
            _ => return false,
        }
        let reselect = (shell::CMD_SOURCE..shell::CMD_SOURCE + shell::SOURCES.len()).contains(&id)
            && settings.source == self.store.active.source;
        if self.apply(Store {
            active: settings,
            ..self.store.clone()
        }) && reselect
            && let Some(worker) = &self.worker
        {
            worker.set_source(&self.store.active.source);
        }
        false
    }
    /// Returns true only for commands that need the modeless settings dialog.
    pub fn dispatch(&mut self, msg: u32, wp: usize, lp: isize) -> bool {
        match msg {
            WM_CLOSE => self.running = false,
            shell::TRAY if lp == 0 => self.tooltip(Instant::now(), true),
            shell::TRAY if lp as u32 == WM_LBUTTONUP => self.toggle(),
            shell::TRAY if lp as u32 == WM_RBUTTONUP => return self.menu(),
            shell::OPEN_SETTINGS => return true,
            WM_RBUTTONUP => return self.menu(),
            WM_HOTKEY => match self.hotkeys.command(wp, lp) {
                Some(Command::Toggle) => self.toggle(),
                Some(Command::Peek) => self.peek(),
                None => {}
            },
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
                self.profiles.invalidate();
                self.dirty = true;
            }
            WM_LBUTTONDOWN
                if !self.store.active.locked
                    && self.preview.is_none()
                    && self.profiles.name().is_none() =>
            {
                let rect = self.shell.rect();
                let pos = shell::cursor();
                self.drag = Some(Drag {
                    offset: POINT {
                        x: pos.x - rect.left,
                        y: pos.y - rect.top,
                    },
                    position: None,
                });
                unsafe {
                    SetCapture(self.shell.hwnd);
                }
            }
            WM_MOUSEMOVE if self.drag.is_some() => {
                let drag = self.drag.as_mut().unwrap();
                let pos = shell::cursor();
                drag.position = Some(POINT {
                    x: pos.x - drag.offset.x,
                    y: pos.y - drag.offset.y,
                });
                self.dirty = true;
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED if self.drag.is_some() => {
                let position = self.drag.take().and_then(|drag| drag.position);
                if msg == WM_LBUTTONUP {
                    unsafe {
                        ReleaseCapture();
                    }
                }
                if let Some(point) = position {
                    let mut next = self.store.clone();
                    next.active.corner = "free".into();
                    next.active.x = point.x;
                    next.active.y = point.y;
                    self.commit(next);
                    self.dirty = true;
                }
            }
            _ => {}
        }
        false
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // Stop posting media wake-ups before destroying the target HWND.
        drop(self.worker.take());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_host_retries_real_write_before_deferred_close() {
        use crate::panel::{self, id::*};
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        let tmp = std::env::temp_dir().join(format!("music-overlay-retry-{}", std::process::id()));
        let path = tmp.join("native.json");
        std::fs::create_dir(&tmp).unwrap();
        // A directory in place of a file forces a failed rename, even as admin.
        std::fs::create_dir(&path).unwrap();
        app.path = Some(path.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let mut dialog = panel::open(&app.store, vec![], false, tx).unwrap();
        app.preview(Some(app.store.active.clone()));
        let click = |hwnd, id| unsafe {
            SendDlgItemMessageW(hwnd, id, BM_CLICK, 0, 0);
        };
        click(dialog, MEDIA);
        click(dialog, STICKY);
        click(dialog, IDOK);
        crate::actions(&mut app, &mut dialog, &rx);
        assert!(!app.store.media.sticky);
        assert!(app.preview.is_some() && unsafe { IsWindowVisible(dialog) } != 0);
        let mut msg = MSG::default();
        assert_eq!(
            unsafe { PeekMessageW(&mut msg, dialog, WM_CLOSE, WM_CLOSE, PM_NOREMOVE) },
            0
        );
        std::fs::remove_dir(&path).unwrap();
        click(dialog, IDOK);
        crate::actions(&mut app, &mut dialog, &rx);
        assert!(Store::load(&path).unwrap().media.sticky);
        unsafe {
            assert_ne!(
                PeekMessageW(&mut msg, dialog, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                0
            );
            DispatchMessageW(&msg);
        }
        crate::actions(&mut app, &mut dialog, &rx);
        assert!(dialog.is_null() && app.preview.is_none());
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&tmp).unwrap();
    }

    #[test]
    fn failed_save_retains_preview_and_rolls_back_source_game_rules_and_drag() {
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        let original = app.store.clone();
        let tmp =
            std::env::temp_dir().join(format!("music-overlay-invalid-{}", std::process::id()));
        std::fs::create_dir(&tmp).unwrap();
        // Rename to an existing directory fails, without changing ACLs.
        let path = tmp.join("directory.json");
        std::fs::create_dir(&path).unwrap();
        app.path = Some(path.clone());
        let mut next = original.clone();
        next.active.source = "edge".into();
        next.active.click_through = true;
        next.media.sticky = true;
        next.game_auto = true;
        next.game_rules.insert("demo.exe".into(), "Gaming".into());
        app.preview(Some(next.active.clone()));
        assert!(!app.apply(next.clone()));
        assert_eq!(app.preview.as_ref(), Some(&next.active));
        assert_eq!(app.store, original);
        assert!(has_media(&app.playback.track));
        app.preview(None);
        assert_eq!(
            unsafe { GetWindowLongPtrW(app.shell.hwnd, GWL_EXSTYLE) as u32 } & WS_EX_TRANSPARENT,
            0
        );
        app.drag = Some(Drag {
            offset: POINT::default(),
            position: Some(POINT { x: 220, y: 100 }),
        });
        app.dispatch(WM_CAPTURECHANGED, 0, 0);
        assert_eq!(app.store, original);
        std::fs::remove_dir(&path).unwrap();
        assert!(app.apply(next.clone()));
        assert_eq!(Store::load(&path).unwrap(), next);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&tmp).unwrap();
    }

    #[test]
    fn shortcut_update_is_atomic_with_settings_and_retry() {
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        let dir =
            std::env::temp_dir().join(format!("overlay-shortcut-save-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("native.json");
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        app.path = Some(path.clone());
        let before = app.store.clone();
        before.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mut new = before.clone();
        new.shortcuts.peek = new.shortcuts.toggle;
        new.active.width = 476;
        assert!(!app.apply(new.clone()));
        new.shortcuts.toggle = None;
        std::fs::create_dir(&temp).unwrap();
        assert!(!app.apply(new.clone()));
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(app.live_shortcuts(), before.shortcuts);
        assert_eq!(app.store, before);
        std::fs::remove_dir(&temp).unwrap();
        assert!(app.apply(new.clone()));
        assert_eq!(app.live_shortcuts(), new.shortcuts);
        assert_eq!(Store::load(&path).unwrap(), new);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn peek_respects_editor_activation_and_manual_hide() {
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        let mut wanted = app.store.clone();
        wanted.active = wanted.active.preset("Gaming");
        wanted.shortcuts.peek = wanted.shortcuts.toggle.take();
        assert!(app.apply(wanted));
        app.playback = Playback::default();
        app.playback
            .sample(demo(), Instant::now() - Duration::from_secs(8));
        let cfg = app.store.active.clone();
        let hotkey = |app: &mut Desktop| {
            app.dispatch(WM_HOTKEY, game::HOTKEY_ID as usize, 0);
        };
        app.preview(Some(cfg.clone()));
        hotkey(&mut app);
        assert!(!app.playback.visible(&cfg, Instant::now()));
        app.set_preview_active(false);
        hotkey(&mut app);
        assert!(app.playback.visible(&cfg, Instant::now()));
        assert!(!app.playback.muted);
        app.playback.set_visible(false, Instant::now());
        hotkey(&mut app);
        assert!(app.playback.muted);
    }

    #[test]
    fn inactive_editor_restores_input_and_hotkey_without_discarding_the_draft() {
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        let original = app.store.clone();
        let draft = original.active.preset("Gaming");
        let hwnd = app.shell.hwnd;
        let through =
            || unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 };
        app.preview(Some(draft.clone()));
        assert!(through());
        app.set_preview_active(false);
        app.tick().unwrap();
        assert!(!through());
        app.dispatch(WM_LBUTTONDOWN, 0, 0);
        assert!(app.drag.is_none());
        app.dispatch(WM_HOTKEY, game::HOTKEY_ID as usize, 0);
        app.tick().unwrap();
        assert!(app.playback.muted && app.last_frame.is_none());
        app.set_preview_active(true);
        app.tick().unwrap();
        assert!(through() && app.last_frame.is_some());
        assert_eq!(app.preview, Some(draft));
        app.preview(None);
        app.tick().unwrap();
        assert!(app.last_frame.is_none() && !through());
        assert_eq!(app.store, original);
    }

    #[test]
    #[ignore = "Needs a stable, accessible foreground app on an interactive Windows desktop"]
    fn live_game_rules_change_input_hide_and_restore_without_touching_settings() {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow},
            System::Threading::{
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        };
        // Use the current app as a stand-in for a game. Never move focus, log
        // its name, write a profile to disk, display a card or send it input.
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            assert!(!handle.is_null(), "foreground app is unavailable");
            let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
            CloseHandle(handle);
            assert_ne!(ok, 0);
        }
        let exe = music_overlay::foreground::normalize_exe(&String::from_utf16_lossy(
            &path[..len as usize],
        ))
        .expect("invalid executable name");
        let base = app.store.active.clone();
        let hwnd = app.shell.hwnd;
        let through =
            || unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 };
        assert!(!through());
        app.store.game_auto = true;
        app.store.game_rules.insert(exe.clone(), "Gaming".into());
        app.store.game_follow.insert(exe.clone());
        app.preview(Some(base.clone()));
        app.set_preview_active(false);
        app.tick().unwrap();
        assert!(through() && app.last_frame.is_some());
        let display = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONULL) };
        assert!(!display.is_null());
        assert_eq!(app.profiles.monitor(), Some(display));
        assert_eq!(
            unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) },
            display
        );
        let changed = app.playback.changed;
        for message in [WM_DPICHANGED, WM_SETTINGCHANGE, WM_DISPLAYCHANGE] {
            app.dispatch(message, 0, 0);
            app.tick().unwrap();
            assert_eq!(app.playback.changed, changed);
        }
        app.dispatch(WM_LBUTTONDOWN, 0, 0);
        assert!(app.drag.is_none());
        app.store.game_rules.insert(exe, String::new());
        app.tick().unwrap();
        assert!(app.profiles.hidden() && app.last_frame.is_none());
        assert!(app.profiles.monitor().is_none());
        app.peek();
        app.tick().unwrap();
        assert!(app.last_frame.is_none() && !app.playback.muted);
        app.set_preview_active(true);
        app.tick().unwrap();
        assert!(app.last_frame.is_some() && !through());
        app.set_preview_active(false);
        app.tick().unwrap();
        assert!(app.profiles.hidden() && app.last_frame.is_none());
        app.preview(None);
        app.store.game_auto = false;
        app.tick().unwrap();
        assert!(app.profiles.monitor().is_none());
        assert!(!through() && app.last_frame.is_some());
        assert_eq!(app.store.active, base);
        assert!(!app.shell.visible());
    }

    #[test]
    fn applying_settings_does_not_unmute_a_hidden_card() {
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        app.toggle();
        assert!(app.playback.muted);
        let mut next = app.store.clone();
        next.active.language = "en".into();
        app.preview(Some(next.active.clone()));
        app.toggle();
        assert!(app.playback.muted);
        assert!(app.apply(next));
        app.tick().unwrap();
        assert!(app.playback.muted && app.last_frame.is_none());
        app.toggle();
        app.tick().unwrap();
        assert!(!app.playback.muted && app.last_frame.is_some());
    }

    #[test]
    fn isolated_overlay_preserves_input_and_reveals_at_full_width() {
        let mut app = Desktop::start(true, true).unwrap().unwrap();
        let hwnd = app.shell.hwnd;
        let style = || unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
        let base = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOPMOST;
        assert_eq!(style() & base, base);
        let gaming = app.store.active.preset("Gaming");
        app.preview(Some(gaming.clone()));
        app.tick().unwrap();
        assert_ne!(style() & WS_EX_TRANSPARENT, 0);
        app.preview(None);
        assert_eq!(style() & WS_EX_TRANSPARENT, 0);
        app.apply(Store {
            active: gaming,
            ..app.store.clone()
        });
        app.dispatch(WM_LBUTTONDOWN, 0, 0);
        assert!(app.drag.is_none());
        app.dispatch(WM_HOTKEY, game::HOTKEY_ID as usize, 0);
        app.tick().unwrap();
        assert!(app.playback.muted);
        app.dispatch(WM_HOTKEY, game::HOTKEY_ID as usize, 0);
        app.tick().unwrap();
        let r = app.shell.rect();
        assert!(r.right - r.left >= app.store.active.width);
        assert!(!app.playback.muted);
        assert!(!app.shell.visible());
        app.dispatch(WM_CLOSE, 0, 0);
        assert!(!app.running);
    }
}
