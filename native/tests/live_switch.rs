//! Opt-in read-only test. Change the test worker's selection, never player state.
#[allow(dead_code)]
#[path = "../src/media.rs"]
mod media;

use media::MediaWorker;
use std::time::{Duration, Instant};

#[test]
#[ignore = "Requires Spotify and Chrome sessions with available titles and artwork"]
fn alternate_spotify_and_chrome_without_stale_snapshots() {
    let worker = MediaWorker::start("auto");
    let start = Instant::now();
    let targets = loop {
        let sessions = worker.sessions();
        let find = |app| {
            sessions
                .iter()
                .find(|s| s.app.to_ascii_lowercase().contains(app))
                .map(|s| (s.id, s.app.clone()))
        };
        if let (Some(a), Some(b)) = (find("spotify"), find("chrome")) {
            eprintln!("Windows sessions available: {}", sessions.len());
            break [a, b];
        }
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "Need both players"
        );
        std::thread::sleep(Duration::from_millis(25));
    };
    let mut times = Vec::new();
    for (id, app) in targets.iter().cycle().take(20) {
        let start = Instant::now();
        worker.pin(Some(*id));
        let mut last = None;
        loop {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "Switch {} timed out",
                times.len() + 1
            );
            if let Some(snapshot) = worker.try_recv() {
                assert!(
                    snapshot.source.is_empty() || &snapshot.source == app,
                    "Previous source returned"
                );
                last = Some(snapshot);
            }
            if let Some(ref snapshot) = last
                && !snapshot.title.is_empty()
                && snapshot.art.is_some()
                && worker
                    .sessions()
                    .iter()
                    .any(|s| s.id == *id && s.selected && s.pinned && s.app == snapshot.source)
            {
                times.push(start.elapsed().as_millis());
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    worker.pin(None);
    let start = Instant::now();
    loop {
        let sessions = worker.sessions();
        if !sessions.iter().any(|s| s.pinned)
            && let Some(snapshot) = worker.try_recv()
            && sessions
                .iter()
                .any(|s| s.selected && s.app == snapshot.source)
            && !snapshot.title.is_empty()
        {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "Release timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    times.sort_unstable();
    eprintln!(
        "20 switches, min={} ms, median={} ms, max={} ms",
        times[0],
        (times[9] + times[10]) as f64 / 2.0,
        times[19]
    );
}
