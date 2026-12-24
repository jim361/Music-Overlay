//! Opt-in, read-only integration check. No playback commands or song names.
#[allow(dead_code)]
#[path = "../src/media.rs"]
mod media;

use media::MediaWorker;
use std::time::{Duration, Instant};

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(6) {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
#[ignore = "requires active Windows media sessions"]
fn live_select_and_release() {
    let worker = MediaWorker::start("auto");
    assert!(
        wait_until(|| !worker.sessions().is_empty()),
        "No active player available"
    );
    let sessions = worker.sessions();
    let count = sessions.len().min(3);
    for candidate in sessions.iter().take(count) {
        let id = candidate.id;
        worker.pin(Some(id));
        assert!(
            wait_until(|| worker
                .sessions()
                .iter()
                .any(|s| s.id == id && s.selected && s.pinned)),
            "Live session could not be pinned"
        );
        worker.refresh();
        assert!(wait_until(|| worker
            .try_recv()
            .is_some_and(|s| s.source == candidate.app)));
        assert!(worker.sessions().iter().any(|s| s.id == id && s.pinned));
    }
    worker.pin(None);
    assert!(wait_until(|| {
        let current = worker.sessions();
        current.iter().any(|s| s.selected) && !current.iter().any(|s| s.pinned)
    }));
    eprintln!("Pinned and released {count} live session(s)");
}
