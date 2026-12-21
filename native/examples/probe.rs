//! Render into a hidden, isolated layered HWND. No music metadata is logged.
#![allow(dead_code)]
#[path = "../src/media.rs"]
mod media;
#[path = "../src/playback.rs"]
mod playback;
#[path = "../src/render.rs"]
mod render;
#[path = "../src/shell.rs"]
mod shell;
use media::{MediaWorker, Snapshot};
use music_overlay::config::Settings;
use playback::Playback;
use render::{Content, Renderer};
use std::time::{Duration, Instant};
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let seconds = args
        .get(1)
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(5)
        .clamp(1, 600);
    let dummy = args.iter().any(|s| s == "--dummy");
    let shell = shell::Shell::create(true).unwrap().unwrap();
    let settings = Settings::default();
    let worker = (!dummy).then(|| MediaWorker::start("auto"));
    let mut state = Playback::default();
    let mut renderer = Renderer::new();
    let start = Instant::now();
    let mut frames = 0;
    let mut received = false;
    if dummy {
        state.sample(
            Snapshot {
                title: "Demo Track A".into(),
                artist: "Demo Artist".into(),
                album: "Demo Album".into(),
                playing: true,
                duration: 204.,
                position: 17.,
                ..Default::default()
            },
            start,
        );
    }
    while start.elapsed().as_secs() < seconds {
        let now = Instant::now();
        if let Some(sample) = worker.as_ref().and_then(MediaWorker::try_recv) {
            received = true;
            state.sample(sample, now);
        }
        let t = &state.track;
        let f = renderer.draw(
            &settings,
            &Content {
                title: &t.title,
                artist: &t.artist,
                album: &t.album,
                playing: t.playing,
                duration: t.duration,
                position: state.position(now),
                art: t.art.as_deref(),
            },
            shell.dpi(),
            state.elapsed(now),
        );
        shell
            .paint((0, 0), f.width, f.height, &f.bgra, 255)
            .unwrap();
        assert!(f.width >= settings.width && !shell.visible());
        frames += 1;
        std::thread::sleep(Duration::from_millis(250));
    }
    println!("frames={frames} dummy={dummy} snapshot_received={received}");
}
