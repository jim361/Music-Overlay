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
    let policy = MediaPolicy {
        excluded: vec!["chrome".into()],
        ..MediaPolicy::default()
    };
    let paused = chrome.rank("chrome", Status::Paused, true, &policy);
    let playing = chrome.rank("chrome.exe", Status::Playing, false, &policy);
    assert!(paused.is_some() && playing > paused);
    assert!(
        chrome
            .rank("msedge.exe", Status::Playing, true, &policy)
            .is_none()
    );
    assert!(
        Source::parse("edge")
            .rank("microsoft.microsoftedge", Status::Playing, false, &policy)
            .is_some()
    );
    assert!(
        Source::parse("spotify")
            .rank(
                "spotifyab.spotifymusic!spotify",
                Status::Paused,
                false,
                &policy
            )
            .is_some()
    );
}

#[test]
fn auto_prefers_playing_spotify_and_current_breaks_ties() {
    let auto = Source::parse("auto");
    let policy = MediaPolicy::default();
    let spotify = auto.rank("spotify", Status::Playing, false, &policy);
    let current = auto.rank("chrome", Status::Playing, true, &policy);
    assert!(spotify > current);
    assert!(current > auto.rank("edge", Status::Playing, false, &policy));
    assert!(current > auto.rank("spotify", Status::Paused, true, &policy));
    assert!(
        auto.rank("chrome", Status::Paused, true, &policy)
            > auto.rank("spotify", Status::Paused, false, &policy)
    );
}

#[test]
fn current_is_strict_and_closed_sessions_cannot_survive() {
    let current = Source::parse("current");
    let policy = MediaPolicy::default();
    assert!(
        current
            .rank("chrome", Status::Paused, true, &policy)
            .is_some()
    );
    assert!(
        current
            .rank("chrome", Status::Playing, false, &policy)
            .is_none()
    );
    for status in [Status::Closed, Status::Stopped] {
        assert!(current.rank("chrome", status, true, &policy).is_none());
        assert!(
            Source::Auto
                .rank("spotify", status, true, &policy)
                .is_none()
        );
    }
}

fn candidate(id: u64, app: &str, status: Status, current: bool) -> Option<Candidate<'_>> {
    Some(Candidate {
        id,
        app,
        status,
        current,
    })
}

#[test]
fn ordered_auto_priority_supports_exact_ids_and_skips_unreadable_entries() {
    let shared = Shared::new(Source::Auto);
    let mut request = shared.next(Instant::now()).unwrap();
    request.policy = Arc::new(MediaPolicy {
        priority: vec!["demo.player!main".into(), "chrome".into(), "spotify".into()],
        excluded: vec!["demo.player!blocked".into(), "edge".into()],
        sticky: false,
    });
    let options = |status| {
        [
            None,
            candidate(1, "demo.player!blocked", Status::Playing, true),
            candidate(2, "spotify", Status::Playing, true),
            candidate(3, "demo.player!main.extra", Status::Playing, true),
            candidate(4, "chrome.exe", Status::Playing, false),
            candidate(5, "demo.player!main", status, false),
            candidate(6, "msedge.exe", Status::Playing, true),
        ]
    };
    assert_eq!(
        choose_session(&request, None, options(Status::Playing)),
        Some(5)
    );
    assert_eq!(
        choose_session(&request, None, options(Status::Paused)),
        Some(4)
    );
}

#[test]
fn sticky_holds_a_paused_session_until_it_is_ineligible() {
    let shared = Shared::new(Source::Auto);
    let mut request = shared.next(Instant::now()).unwrap();
    let options = |status| {
        [
            candidate(1, "spotify", Status::Playing, true),
            candidate(2, "chrome", status, false),
        ]
    };
    assert_eq!(
        choose_session(&request, Some(2), options(Status::Paused)),
        Some(0)
    );
    Arc::make_mut(&mut request.policy).sticky = true;
    assert_eq!(
        choose_session(&request, Some(2), options(Status::Paused)),
        Some(1)
    );
    for status in [Status::Stopped, Status::Closed] {
        assert_eq!(choose_session(&request, Some(2), options(status)), Some(0));
    }
    Arc::make_mut(&mut request.policy)
        .excluded
        .push("chrome".into());
    assert_eq!(
        choose_session(&request, Some(2), options(Status::Paused)),
        Some(0)
    );
}

#[test]
fn pin_targets_one_tab_and_overrides_source_and_exclusion_until_it_closes() {
    let shared = Shared::new(Source::Spotify);
    let mut request = shared.next(Instant::now()).unwrap();
    Arc::make_mut(&mut request.policy)
        .excluded
        .push("chrome".into());
    request.pin = Some(3);
    let options = |status| {
        [
            candidate(1, "spotify", Status::Playing, true),
            candidate(2, "chrome", Status::Playing, false),
            candidate(3, "chrome", status, false),
        ]
    };
    assert_eq!(
        choose_session(&request, None, options(Status::Paused)),
        Some(2)
    );
    assert_eq!(
        choose_session(&request, None, options(Status::Closed)),
        Some(0)
    );
    request.source = Source::Auto;
    assert_eq!(
        choose_session(&request, None, options(Status::Paused)),
        Some(2)
    );
    request.pin = Some(42);
    assert_eq!(
        choose_session(&request, None, options(Status::Paused)),
        Some(0)
    );
}

#[test]
fn reordering_preserves_identity_and_removed_objects_cannot_reclaim_an_id() {
    let mut next = 1..;
    let mut new = |()| next.next().unwrap();
    let first = reconcile_sessions(Vec::new(), [(100, ()), (200, ())], &mut new);
    assert_eq!(first, vec![(100, 1), (200, 2)]);
    let reordered = reconcile_sessions(first, [(200, ()), (100, ()), (200, ())], &mut new);
    assert_eq!(reordered, vec![(200, 2), (100, 1)]);
    let removed = reconcile_sessions(reordered, [(200, ())], &mut new);
    let reopened = reconcile_sessions(removed, [(200, ()), (100, ())], &mut new);
    assert_eq!(reopened, vec![(200, 2), (100, 3)]);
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
    let bytes = thumbnail(&shared, &request, &reference).unwrap();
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
    shared.publish(&request, fake_track("A"));
    shared.publish(&request, fake_track("B"));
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
    assert!(shared.pause(&request, Duration::ZERO, SCAN | MEDIA));
    shared.signal(MEDIA);
    assert!(!shared.pause(&request, Duration::ZERO, SCAN | MEDIA));
    assert!(shared.pause(&request, Duration::ZERO, 0));
    assert_eq!(shared.next(Instant::now()).unwrap().events, CLOCK | MEDIA);
}

#[test]
fn switch_rejects_late_results_and_empty_sessions_clear_the_display() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let old = shared.next(Instant::now()).unwrap();
    shared.publish(&old, fake_track("A"));
    worker.set_source("chrome");
    assert!(!shared.pause(&old, Duration::ZERO, 0));
    let new = shared.next(Instant::now()).unwrap();
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    shared.publish(&new, fake_track("B"));
    shared.publish(&old, fake_track("A"));
    assert_eq!(worker.try_recv(), Some(fake_track("B")));
    shared.publish(&new, Snapshot::default());
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    drop(worker);
    assert!(shared.next(Instant::now()).is_none());
}

fn menu_session(id: u64) -> SessionInfo {
    SessionInfo {
        id,
        app: "Chrome".into(),
        title: "Test tab".into(),
        playing: false,
        selected: true,
        pinned: false,
    }
}

#[test]
fn configure_keeps_a_pin_until_source_changes_and_set_source_always_unpins() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let request = shared.next(Instant::now()).unwrap();
    assert!(shared.publish_sessions(&request, vec![menu_session(1)].into(), false));
    worker.pin(Some(1));
    let pinned = shared.next(Instant::now()).unwrap();
    assert_eq!(pinned.pin, Some(1));
    assert!(worker.sessions()[0].pinned);

    let mut policy = MediaPolicy::default();
    worker.configure(" Auto ", &policy);
    assert_eq!(shared.next(Instant::now()).unwrap().events, 0);
    policy.sticky = true;
    worker.configure("auto", &policy);
    let configured = shared.next(Instant::now()).unwrap();
    assert_eq!(configured.pin, Some(1));
    assert_eq!(*configured.policy, policy);
    assert!(!shared.pause(&pinned, Duration::ZERO, 0));

    worker.configure("chrome", &policy);
    assert_eq!(shared.next(Instant::now()).unwrap().pin, None);
    assert!(!worker.sessions()[0].pinned);
    worker.pin(Some(1));
    worker.set_source("chrome");
    assert_eq!(shared.next(Instant::now()).unwrap().pin, None);
    worker.pin(Some(1));
    worker.pin(None);
    assert_eq!(shared.next(Instant::now()).unwrap().pin, None);
}

#[test]
fn session_cache_drops_stale_publications_and_rejects_outdated_menu_ids() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let old = shared.next(Instant::now()).unwrap();
    assert!(shared.publish_sessions(&old, vec![menu_session(1)].into(), false));
    worker.pin(Some(1));
    let pinned = shared.next(Instant::now()).unwrap();
    assert!(!shared.publish_sessions(&old, Arc::default(), true));
    assert!(worker.sessions()[0].pinned);

    assert!(shared.publish_sessions(&pinned, vec![menu_session(2)].into(), true));
    worker.pin(Some(1));
    let fallback = shared.next(Instant::now()).unwrap();
    assert_eq!(fallback.pin, None);
    assert_eq!(fallback.events, 0);
    let mut locked = shared.lock();
    assert!(worker.sessions().is_empty());
    locked.sessions_at = Some(Instant::now() - EXPIRE);
    drop(locked);
    assert!(worker.sessions().is_empty());
    worker.pin(Some(2));
    assert_eq!(shared.next(Instant::now()).unwrap().pin, None);
}

#[test]
fn supplemental_title_poll_is_non_waiting_and_cancels_on_timeout_or_drop() {
    let now = Instant::now();
    let canceled = Arc::new(AtomicU64::new(0));
    let new_read = || {
        let canceled = canceled.clone();
        TitleRead {
            id: 1,
            deadline: now + IO_TIMEOUT,
            step: Box::new(move |cancel| {
                if cancel {
                    canceled.fetch_add(1, Ordering::Relaxed);
                    Poll::Ready(None)
                } else {
                    Poll::Pending
                }
            }),
            finished: false,
        }
    };
    let mut read = new_read();
    assert_eq!(read.poll(now), Poll::Pending);
    assert_eq!(read.poll(now + IO_TIMEOUT), Poll::Ready(None));
    drop(read);
    assert_eq!(canceled.load(Ordering::Relaxed), 1);
    drop(new_read());
    assert_eq!(canceled.load(Ordering::Relaxed), 2);
}

#[test]
fn stalled_backend_expires_even_after_the_last_result_was_consumed() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let request = shared.next(Instant::now()).unwrap();
    shared.publish(&request, fake_track("A"));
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
        let mut monitor = Monitor::connect(&shared, &request).expect("GSMTC unavailable");
        assert!(monitor.update(&shared, &request).is_some());
        assert!(monitor.current.is_some() && monitor.sessions.is_some());
        assert!(shared.lock().latest.is_some());
    })
    .join()
    .unwrap();
}

#[test]
#[ignore = "starts the live Windows GSMTC worker"]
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
