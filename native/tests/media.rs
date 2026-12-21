// Compile the standalone module with its private scheduling and selection policy.
include!("../src/media.rs");

fn fake_track(title: &str) -> Snapshot {
    Snapshot {
        source: "Chrome".into(),
        title: title.into(),
        duration: 180.0,
        ..Snapshot::default()
    }
}

#[test]
fn fixed_source_prefers_playing_tab_even_when_paused_is_current() {
    let chrome = Source::parse("Chrome");
    let paused = chrome.rank("Chrome", Status::Paused, true);
    let playing = chrome.rank("chrome.exe", Status::Playing, false);
    assert!(paused.is_some() && playing > paused);
    assert!(chrome.rank("msedge.exe", Status::Playing, true).is_none());
    assert!(
        Source::parse("edge")
            .rank("Microsoft.MicrosoftEdge", Status::Playing, false)
            .is_some()
    );
    assert!(
        Source::parse("spotify")
            .rank("SpotifyAB.SpotifyMusic!Spotify", Status::Paused, false)
            .is_some()
    );
}

#[test]
fn auto_prefers_playing_spotify_and_current_breaks_ties() {
    let auto = Source::parse("auto");
    let spotify = auto.rank("Spotify", Status::Playing, false);
    let current = auto.rank("Chrome", Status::Playing, true);
    assert!(spotify > current);
    assert!(current > auto.rank("Edge", Status::Playing, false));
    assert!(current > auto.rank("Spotify", Status::Paused, true));
    assert!(
        auto.rank("Chrome", Status::Paused, true) > auto.rank("Spotify", Status::Paused, false)
    );
}

#[test]
fn current_is_strict_and_closed_sessions_cannot_survive() {
    let current = Source::parse("current");
    assert!(current.rank("Chrome", Status::Paused, true).is_some());
    assert!(current.rank("Chrome", Status::Playing, false).is_none());
    for status in [Status::Closed, Status::Stopped] {
        assert!(current.rank("Chrome", status, true).is_none());
        assert!(Source::Auto.rank("Spotify", status, true).is_none());
    }
}

#[test]
fn timeline_advances_only_when_playing_and_clamps_to_duration() {
    assert_eq!(correct_position(3.0, 12.0, 2.0, true, 1.5), 6.0);
    assert_eq!(correct_position(3.0, 12.0, 2.0, false, 1.5), 3.0);
    assert_eq!(correct_position(11.0, 12.0, 2.0, true, 1.0), 12.0);
    assert_eq!(correct_position(-3.0, 12.0, 2.0, false, 1.0), 0.0);
    assert_eq!(correct_position(0.0, 0.0, 2.0, true, 1.0), 0.0);
    assert_eq!(correct_position(3.0, 12.0, 2.0, true, f64::NAN), 5.0);
}

#[test]
fn cover_identity_ignores_progress_but_detects_another_track() {
    let mut first = fake_track("A");
    first.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    let mut next = first.clone();
    next.position = 10.0;
    next.playing = true;
    assert!(same_track(&first, &next));
    assert!(Arc::ptr_eq(
        first.art.as_ref().unwrap(),
        next.art.as_ref().unwrap()
    ));
    next.duration = 0.0;
    assert!(same_track(&first, &next));
    next.duration = 200.0;
    assert!(!same_track(&first, &next));
    assert!(!same_track(&first, &fake_track("B")));
}

#[test]
fn missing_art_retries_quickly_then_backs_off_until_success() {
    let now = Instant::now();
    let mut retry = ArtRetry::default();
    retry.record(now, false);
    assert_eq!(retry.at, Some(now + Duration::from_millis(350)));
    for _ in 0..20 {
        retry.record(now, false);
    }
    assert_eq!(retry.at, Some(now + Duration::from_secs(30)));
    retry.record(now, true);
    assert!(retry.at.is_none());
    assert_eq!(retry.attempt, 0);
}

#[test]
fn invalid_then_valid_image_retries_and_preserves_same_track() {
    use image::{ImageFormat, Rgba, RgbaImage};
    let mut data = std::io::Cursor::new(Vec::new());
    let sample = RgbaImage::from_pixel(20, 20, Rgba([125, 190, 222, 255]));
    sample.write_to(&mut data, ImageFormat::Png).unwrap();
    let now = Instant::now();
    let mut retry = ArtRetry::default();
    let mut art = None;
    retry.accept(&mut art, Some(&data.get_ref()[..20]), now);
    assert!(art.is_none() && retry.at.is_some());
    retry.accept(&mut art, Some(data.get_ref()), now);
    assert_eq!(art.as_deref(), Some(&sample));
    assert!(retry.at.is_none());
    retry.accept(&mut art, Some(b"invalid"), now);
    assert_eq!(art.as_deref(), Some(&sample));
    assert!(retry.at.is_some());
    retry.accept(&mut art, None, now);
    assert_eq!(art.as_deref(), Some(&sample));
    assert_eq!(retry.attempt, 2);
}

#[test]
fn thumbnail_checks_size_before_narrowing_or_allocating() {
    assert_eq!(art_size(0), None);
    assert_eq!(art_size(1), Some(1));
    assert_eq!(art_size(MAX_ART), Some(MAX_ART as u32));
    assert_eq!(art_size(MAX_ART + 1), None);
    assert_eq!(art_size(u64::MAX), None);
}

#[test]
fn reads_only_encoded_bytes_from_a_synthetic_winrt_stream() {
    use windows::Storage::Streams::{
        DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
    };
    use windows::core::Interface;
    // SAFETY: confined to this test's thread, balanced by Apartment.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.unwrap();
    let _apartment = Apartment;
    let stream = InMemoryRandomAccessStream::new().unwrap();
    let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0).unwrap()).unwrap();
    let data = [1, 3, 5, 7];
    writer.WriteBytes(&data).unwrap();
    writer.StoreAsync().unwrap().join().unwrap();
    writer.Close().unwrap();
    let reference = RandomAccessStreamReference::CreateFromStream(&stream)
        .unwrap()
        .cast()
        .unwrap();
    let shared = Shared::new(Source::Auto);
    let request = shared.next(Instant::now()).unwrap();
    let bytes = thumbnail(&shared, request, &reference).unwrap();
    assert_eq!(&*bytes, &data);
    stream.Close().unwrap();
}

#[test]
fn coalesces_events_and_only_delivers_the_latest_result_once() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    for _ in 0..1000 {
        worker.refresh();
        shared.signal(CLOCK);
        shared.signal(MEDIA);
    }
    let request = shared.next(Instant::now()).unwrap();
    assert_eq!(request.events, CLOCK | MANUAL | MEDIA);
    assert_eq!(shared.next(Instant::now()).unwrap().events, 0);
    shared.publish(request, fake_track("A"));
    shared.publish(request, fake_track("B"));
    assert_eq!(worker.try_recv(), Some(fake_track("B")));
    assert_eq!(worker.try_recv(), None);
    let _guard = shared.lock();
    assert!(worker.try_recv().is_none());
}

#[test]
fn new_track_interrupts_a_cover_read_but_clock_events_do_not() {
    let shared = Shared::new(Source::Auto);
    let request = shared.next(Instant::now()).unwrap();
    shared.signal(CLOCK);
    assert!(shared.pause(request, Duration::ZERO, SCAN | MEDIA));
    shared.signal(MEDIA);
    assert!(!shared.pause(request, Duration::ZERO, SCAN | MEDIA));
    assert!(shared.pause(request, Duration::ZERO, 0));
    assert_eq!(shared.next(Instant::now()).unwrap().events, CLOCK | MEDIA);
}

#[test]
fn switch_rejects_late_results_and_empty_sessions_clear_the_display() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let old = shared.next(Instant::now()).unwrap();
    shared.publish(old, fake_track("A"));
    worker.set_source("chrome");
    assert!(!shared.pause(old, Duration::ZERO, 0));
    let new = shared.next(Instant::now()).unwrap();
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    shared.publish(new, fake_track("B"));
    shared.publish(old, fake_track("A"));
    assert_eq!(worker.try_recv(), Some(fake_track("B")));
    shared.publish(new, Snapshot::default());
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    drop(worker);
    assert!(shared.next(Instant::now()).is_none());
}

#[test]
fn stalled_backend_expires_even_after_the_last_result_was_consumed() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let request = shared.next(Instant::now()).unwrap();
    shared.publish(request, fake_track("A"));
    assert!(worker.try_recv().is_some());
    shared.lock().last_live = Some(Instant::now() - EXPIRE);
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    assert_eq!(worker.try_recv(), None);
}

#[test]
#[ignore = "requires an interactive Windows session with GSMTC access"]
fn live_manager_connects_and_registers_both_events() {
    thread::spawn(|| {
        // SAFETY: isolated MTA, balanced by Apartment after the monitor drops.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.unwrap();
        let _apartment = Apartment;
        let shared = Arc::new(Shared::new(Source::Current));
        let request = shared.next(Instant::now()).unwrap();
        let mut monitor = Monitor::connect(&shared, request).expect("GSMTC unavailable");
        assert!(monitor.update(&shared, request).is_some());
        assert!(monitor.current.is_some() && monitor.sessions.is_some());
        assert!(shared.lock().latest.is_some());
    })
    .join()
    .unwrap();
}

#[test]
fn worker_starts_and_releases_its_background_state_without_logging_media() {
    let worker = MediaWorker::start("current");
    let shared = Arc::downgrade(&worker.shared);
    let start = Instant::now();
    while worker.try_recv().is_none() {
        assert!(start.elapsed() < Duration::from_secs(6));
        thread::sleep(Duration::from_millis(10));
    }
    drop(worker);
    let start = Instant::now();
    while shared.strong_count() > 0 {
        assert!(start.elapsed() < Duration::from_secs(3));
        thread::sleep(Duration::from_millis(10));
    }
}
