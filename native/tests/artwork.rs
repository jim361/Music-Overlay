//! Read-only checks using the player's own media image. Never persist media data.
#[path = "../src/media.rs"]
mod media;
#[path = "../src/render.rs"]
mod render;

use music_overlay::{artwork::Artwork, config::Settings};
use render::{Content, Renderer};
use std::time::{Duration, Instant};

fn verify_cover(art: &Artwork) {
    let mut renderer = Renderer::new();
    let settings = Settings {
        show_title: false,
        show_details: false,
        show_time: false,
        show_progress: false,
        ..Settings::default()
    };
    let mut content = Content {
        title: "Test",
        album: "",
        artist: "",
        playing: true,
        duration: 0.,
        position: 0.,
        art: None,
    };
    let fallback = renderer.draw(&settings, &content, 96, 0);
    content.art = Some(art);
    let picture = renderer.draw(&settings, &content, 96, 0);
    assert!(
        picture.bgra != fallback.bgra,
        "The record icon remained on screen"
    );
    content.art = None;
    assert!(renderer.draw(&settings, &content, 96, 0).bgra == fallback.bgra);
}

#[test]
#[ignore = "Requires at least one live Windows media session with an image"]
fn live_thumbnail_reaches_card() {
    let worker = media::MediaWorker::start("auto");
    let mut count = 0;
    for source in ["auto", "spotify", "chrome", "edge", "current"] {
        worker.set_source(source);
        worker.refresh();
        let start = Instant::now();
        let mut found = false;
        while start.elapsed() < Duration::from_secs(4) {
            if let Some(s) = worker.try_recv() {
                found |= !s.title.is_empty() || !s.artist.is_empty() || !s.album.is_empty();
                if let Some(data) = s.art {
                    verify_cover(&data);
                    println!(
                        "{source}: image rendered, album field present={}, {} ms",
                        !s.album.is_empty(),
                        start.elapsed().as_millis()
                    );
                    count += 1;
                    break;
                }
            }
            if !found && start.elapsed() > Duration::from_millis(750) {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        if found && start.elapsed() >= Duration::from_secs(4) {
            println!("{source}: metadata, no thumbnail received in 4 s");
        }
    }
    assert!(count > 0, "No live session delivered an image");
}
