#![windows_subsystem = "windows"]

mod desktop;
mod game;
mod hotkeys;
mod media;
mod panel;
mod playback;
mod profiles;
mod render;
mod shell;
mod tray;

use desktop::Desktop;
use panel::Action;
use std::{
    io,
    ptr::null_mut,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let probe = args.iter().any(|a| a == "--probe");
    if let Err(err) = run(&args, probe) {
        if !probe {
            shell::warn(&err.to_string());
        }
        std::process::exit(1)
    }
}
fn open_settings(app: &mut Desktop, hwnd: &mut HWND, tx: &mpsc::Sender<Action>) {
    if app.isolated {
        return;
    }
    if !hwnd.is_null() && unsafe { IsWindow(*hwnd) } != 0 {
        unsafe {
            ShowWindow(*hwnd, SW_RESTORE);
            SetForegroundWindow(*hwnd);
        }
        return;
    }
    let settings = app.store.active.clone();
    match panel::open(
        &app.store,
        app.media_apps(),
        game::startup_enabled(),
        tx.clone(),
    ) {
        Ok(handle) => {
            *hwnd = handle;
            panel::sync_shortcuts(handle, app.live_shortcuts());
            app.preview(Some(settings));
        }
        Err(e) => shell::warn(&e),
    }
}
fn actions(app: &mut Desktop, panel: &mut HWND, rx: &mpsc::Receiver<Action>) {
    for event in rx.try_iter() {
        match event {
            Action::Preview(s) => app.preview(Some(s)),
            Action::Apply(s, rules) => {
                let mut next = app.store.clone();
                next.active = s;
                next.media = rules.media;
                next.shortcuts = rules.shortcuts;
                next.game_auto = rules.game_auto;
                next.game_rules = rules.game_rules;
                next.game_follow = rules.game_follow;
                next.normalize_rules();
                let saved = app.apply(next);
                panel::sync_shortcuts(*panel, app.live_shortcuts());
                panel::finish_apply(*panel, saved);
            }
            Action::SavePreset(name, s) => {
                let mut next = app.store.clone();
                if !next.save_preset(&name, s) {
                    shell::warn(
                        app.store
                            .active
                            .tr("프리셋 이름을 확인하세요.", "Invalid preset name."),
                    );
                    panel::sync_presets(*panel, &app.store);
                } else if !app.commit(next) {
                    panel::sync_presets(*panel, &app.store);
                }
            }
            Action::DeletePreset(name) => {
                let mut next = app.store.clone();
                next.remove_preset(&name);
                if !app.commit(next) {
                    panel::sync_presets(*panel, &app.store);
                }
            }
            Action::Startup(on) => {
                if let Err(e) = game::set_startup(on) {
                    panel::sync_startup(*panel, game::startup_enabled());
                    shell::warn(&e);
                }
            }
            Action::Closed => {
                *panel = null_mut();
                app.preview(None);
            }
        }
    }
}

fn run(args: &[String], probe: bool) -> io::Result<()> {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let Some(mut app) = Desktop::start(probe, has("--dummy"))? else {
        return Ok(());
    };
    let limit = args
        .windows(2)
        .find(|a| a[0] == "--exit-after")
        .and_then(|a| a[1].parse::<u64>().ok())
        .or(probe.then_some(5))
        .map(|s| Duration::from_secs(s.clamp(1, 600)));
    let start = Instant::now();
    let (tx, rx) = mpsc::channel();
    let mut panel = null_mut();
    if has("--open-settings") {
        open_settings(&mut app, &mut panel, &tx);
    }
    let mut msg = MSG::default();
    while app.running {
        let result = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if result < 0 {
            return Err(io::Error::last_os_error());
        }
        if result == 0 {
            break;
        }
        unsafe {
            if panel.is_null() || IsDialogMessageW(panel, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        actions(&mut app, &mut panel, &rx);
        if !panel.is_null() {
            app.set_preview_active(panel::preview_active(panel));
        }
        for (id, wp, lp) in shell::drain() {
            if app.dispatch(id, wp, lp) {
                open_settings(&mut app, &mut panel, &tx);
            }
        }
        if limit.is_some_and(|d| start.elapsed() >= d) {
            break;
        }
        app.tick()?;
    }
    if !panel.is_null() {
        unsafe {
            DestroyWindow(panel);
        }
    }
    Ok(())
}
