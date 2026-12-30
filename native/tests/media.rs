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

fn fake_sample(title: &str) -> Sample {
    Sample {
        snapshot: fake_track(title),
        measured_at: Instant::now(),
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
        status: Some(status),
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
        choose_session(&request, None, options(Status::Playing)).index,
        Some(5)
    );
    assert_eq!(
        choose_session(&request, None, options(Status::Paused)).index,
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
        choose_session(&request, Some(2), options(Status::Paused)).index,
        Some(0)
    );
    Arc::make_mut(&mut request.policy).sticky = true;
    assert_eq!(
        choose_session(&request, Some(2), options(Status::Paused)).index,
        Some(1)
    );
    for status in [Status::Stopped, Status::Closed] {
        assert_eq!(
            choose_session(&request, Some(2), options(status)).index,
            Some(0)
        );
    }
    Arc::make_mut(&mut request.policy)
        .excluded
        .push("chrome".into());
    assert_eq!(
        choose_session(&request, Some(2), options(Status::Paused)).index,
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
        choose_session(&request, None, options(Status::Paused)).index,
        Some(2)
    );
    assert_eq!(
        choose_session(&request, None, options(Status::Closed)).index,
        Some(0)
    );
    request.source = Source::Auto;
    assert_eq!(
        choose_session(&request, None, options(Status::Paused)).index,
        Some(2)
    );
    request.pin = Some(42);
    assert_eq!(
        choose_session(&request, None, options(Status::Paused)).index,
        Some(0)
    );
}

#[test]
fn unreadable_pin_blocks_fallback_until_recovery_stop_or_removal() {
    let shared = Shared::new(Source::Auto);
    let mut request = shared.next(Instant::now()).unwrap();
    request.pin = Some(2);
    let options = |status| {
        [
            candidate(1, "spotify", Status::Playing, true),
            Some(Candidate {
                id: 2,
                app: "chrome",
                status,
                current: false,
            }),
        ]
    };
    let waiting = choose_session(&request, Some(1), options(None));
    assert!(waiting.waiting_for_pin());
    assert_eq!(waiting.pin, Some(2));
    assert_eq!(waiting.index, None);
    let recovered = choose_session(&request, None, options(Some(Status::Paused)));
    assert_eq!(
        recovered,
        Selection {
            index: Some(1),
            pin: Some(2)
        }
    );

    let automatic = Selection {
        index: Some(0),
        pin: None,
    };
    for status in [Status::Closed, Status::Stopped] {
        assert_eq!(
            choose_session(&request, None, options(Some(status))),
            automatic
        );
    }
    let remaining = [candidate(1, "spotify", Status::Playing, true)];
    assert_eq!(choose_session(&request, None, remaining), automatic);
    request.pin = None;
    assert_eq!(choose_session(&request, None, options(None)), automatic);
}

#[test]
fn late_media_and_clock_while_waiting_for_pin_leave_the_last_sample_to_expire() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let initial = shared.next(Instant::now()).unwrap();
    shared.publish_sessions(&initial, vec![menu_session(2)].into(), false);
    worker.pin(Some(2));
    let request = shared.next(Instant::now()).unwrap();
    shared.publish(&request, fake_sample("Pinned"));
    let last = shared.lock().last_live;
    let waiting = choose_session(
        &request,
        None,
        [Some(Candidate {
            id: 2,
            app: "chrome",
            status: None,
            current: true,
        })],
    );
    assert!(waiting.waiting_for_pin());
    let mut entry = menu_session(2);
    entry.selected = false;
    shared.publish_sessions(&request, vec![entry].into(), waiting.pin != request.pin);
    for event in [MEDIA, CLOCK, MEDIA | CLOCK] {
        shared.signal(event);
        let late = shared.next(Instant::now()).unwrap();
        assert!(!late.needs_scan(false));
        assert!(late.needs_scan(true));
        assert_eq!(late.pin, Some(2));
    }
    assert_eq!(worker.try_recv(), Some(fake_track("Pinned")));
    assert_eq!(shared.lock().last_live, last);
    shared.lock().last_live = Some(Instant::now() - EXPIRE);
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    assert!(worker.sessions()[0].pinned);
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
fn late_cover_and_text_use_one_clock_even_when_both_wait_in_the_queue() {
    let mut sample = fake_sample("A");
    let start = sample.measured_at;
    sample.snapshot.position = 10.6;
    sample.snapshot.rate = 1.5;
    sample.snapshot.playing = true;
    let text = sample
        .clone()
        .into_snapshot(start + Duration::from_millis(200));
    sample.snapshot.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    let cover = sample
        .clone()
        .into_snapshot(start + Duration::from_millis(1500));
    assert!((text.position - 10.9).abs() < 1e-9);
    assert!((cover.position - 12.85).abs() < 1e-9);
    assert!((cover.position - text.position - 1.3 * 1.5).abs() < 1e-9);
    assert!(cover.art.is_some());

    let later = start + Duration::from_secs(2);
    sample.snapshot.duration = 11.0;
    assert_eq!(sample.clone().into_snapshot(later).position, 11.0);
    sample.snapshot.duration = 0.0;
    assert_eq!(sample.clone().into_snapshot(later).position, 13.6);
    sample.snapshot.playing = false;
    assert_eq!(sample.into_snapshot(later).position, 10.6);
}

#[test]
fn cover_identity_ignores_timeline_but_detects_another_track() {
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
    assert!(same_track(&first, &next));
    assert!(!same_track(&first, &fake_track("B")));
}

#[test]
fn scan_starting_playback_checks_the_paused_track_before_announcing_it() {
    let now = Instant::now();
    let mut paused = fake_track("A");
    paused.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    let mut retry = ArtRetry::default();
    retry.record(now, true);

    let plan = ReadPlan::new(SCAN, false, paused.playing, true, &retry, now);
    assert_eq!(plan, ReadPlan::Metadata);
    let mut playing = paused.clone();
    playing.playing = true;
    assert!(!plan.prepare_cover(&paused, &mut playing, &mut retry));
    assert_eq!(playing.art, paused.art);
    assert_eq!(
        ReadPlan::new(SCAN, false, playing.playing, true, &retry, now),
        ReadPlan::Timeline
    );

    playing.title = "B".into();
    assert!(plan.prepare_cover(&paused, &mut playing, &mut retry));
    assert!(playing.art.is_none());
}

#[test]
fn playback_start_after_empty_metadata_reads_the_track_without_waiting_for_a_poll() {
    let empty = Snapshot::default();
    let mut retry = ArtRetry::default();
    let now = Instant::now();
    let plan = ReadPlan::new(SCAN, false, empty.playing, true, &retry, now);
    assert_eq!(plan, ReadPlan::Metadata);
    let mut next = fake_track("First");
    assert!(plan.prepare_cover(&empty, &mut next, &mut retry));
    // An unrelated scan while already playing must not repeatedly read an
    // empty provider just because the published snapshot was reset.
    assert_eq!(
        ReadPlan::new(SCAN, false, true, true, &retry, now),
        ReadPlan::Timeline
    );
}

#[test]
fn playback_first_then_missing_truncated_and_replaced_covers_recover_on_schedule() {
    let png = |red| {
        let mut data = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(4, 4, image::Rgba([red, 20, 30, 255]))
            .write_to(&mut data, image::ImageFormat::Png)
            .unwrap();
        data.into_inner()
    };
    let start = Instant::now();
    let mut retry = ArtRetry::default();
    let mut paused = fake_track("A");
    retry.accept(&mut paused.art, Some(&png(1)), start);
    assert!(paused.art.is_some());

    let mut playing = paused.clone();
    playing.playing = true;
    playing.title = "B".into();
    let first = ReadPlan::new(SCAN, false, paused.playing, true, &retry, start);
    assert_eq!(first, ReadPlan::Metadata);
    assert!(first.prepare_cover(&paused, &mut playing, &mut retry));
    assert!(playing.art.is_none());
    let replacement = png(2);
    retry.accept(&mut playing.art, None, start);
    let after = |ms| start + Duration::from_millis(ms);
    for (ms, bytes) in [(350, &replacement[..20]), (1350, &replacement[..])] {
        assert_eq!(retry.at, Some(after(ms)));
        assert_eq!(
            ReadPlan::new(MEDIA, false, playing.playing, true, &retry, after(ms - 1)),
            ReadPlan::Metadata
        );
        let plan = ReadPlan::new(0, false, playing.playing, true, &retry, after(ms));
        assert_eq!(plan, ReadPlan::Cover);
        assert!(playing.art.is_none());
        retry.accept(&mut playing.art, Some(bytes), after(ms));
    }
    let valid = playing.art.clone().unwrap();
    assert_eq!(valid.get_pixel(0, 0)[0], 2);
    assert_eq!((retry.at, retry.attempt), (None, 0));

    // A second update changes only the cover. Preserve B while its replacement is broken.
    let plan = ReadPlan::new(
        MEDIA | SCAN,
        false,
        playing.playing,
        true,
        &retry,
        after(1400),
    );
    assert!(plan.prepare_cover(&playing.clone(), &mut playing, &mut retry));
    retry.accept(&mut playing.art, Some(b"broken"), after(1400));
    assert!(Arc::ptr_eq(playing.art.as_ref().unwrap(), &valid));
    assert_eq!(retry.at, Some(after(1750)));
    retry.accept(&mut playing.art, Some(&png(3)), after(1750));
    assert_eq!(playing.art.unwrap().get_pixel(0, 0)[0], 3);
    assert_eq!((retry.at, retry.attempt), (None, 0));
}

#[test]
fn growing_stream_keeps_its_cover_and_backoff_but_a_new_track_clears_both() {
    let mut track = fake_track("Live");
    let image = Arc::new(image::RgbaImage::new(2, 2));
    track.art = Some(image.clone());
    let now = Instant::now();
    let mut retry = ArtRetry::default();
    retry.record(now, false);
    let retry_at = retry.at;
    for second in 1..=60 {
        let mut next = track.clone();
        next.duration += 1.0;
        next.position += 1.0;
        let plan = ReadPlan::new(CLOCK, second % 3 == 0, track.playing, false, &retry, now);
        if second % 3 == 0 {
            assert_eq!(plan, ReadPlan::Metadata);
            assert!(!plan.prepare_cover(&track, &mut next, &mut retry));
        } else {
            assert_eq!(plan, ReadPlan::Timeline);
        }
        assert!(Arc::ptr_eq(next.art.as_ref().unwrap(), &image));
        assert_eq!(retry.at, retry_at);
        track = next;
    }
    let mut changed = track.clone();
    changed.title = "Next".into();
    assert!(ReadPlan::Metadata.prepare_cover(&track, &mut changed, &mut retry));
    assert!(changed.art.is_none());
    assert_eq!((retry.at, retry.attempt), (None, 0));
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
    // Both OpenReadAsync and LoadAsync must finish with a rescan pending.
    shared.signal(SCAN);
    let bytes = thumbnail(&shared, &request, &reference).unwrap();
    assert_eq!(&*bytes, &data);
    assert_eq!(shared.next(Instant::now()).unwrap().events, SCAN);
    stream.Close().unwrap();
}

#[test]
fn scan_storm_keeps_periodic_metadata_and_picks_up_a_silent_track_change() {
    let start = Instant::now();
    let mut deadline = start + IDLE_RESCAN;
    let mut track = fake_track("A");
    track.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    let mut retry = ArtRetry::default();
    retry.record(start, true);
    let mut polls = Vec::new();
    let mut replacements = 0;
    for tick in 0..=100 {
        let now = start + Duration::from_millis(tick * 100);
        let periodic = now >= deadline;
        deadline = next_scan(deadline, now, periodic, false);
        let plan = ReadPlan::new(SCAN, periodic, track.playing, false, &retry, now);
        if plan == ReadPlan::Timeline {
            continue;
        }
        polls.push(tick);
        let mut next = track.clone();
        if tick >= 35 {
            next.title = "B".into();
        }
        if plan.prepare_cover(&track, &mut next, &mut retry) {
            assert!(next.art.is_none());
            next.art = Some(Arc::new(image::RgbaImage::new(3, 3)));
            retry.record(now, true);
            replacements += 1;
        }
        track = next;
    }
    assert_eq!(polls, [30, 60, 90]);
    assert_eq!(replacements, 1);
    assert_eq!(track.title, "B");
    assert_eq!(track.art.unwrap().width(), 3);
}

#[test]
fn scan_storm_cannot_cancel_same_title_cover_or_starve_publication() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let initial = shared.next(Instant::now()).unwrap();
    let mut sample = fake_sample("Same");
    sample.snapshot.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    shared.publish(&initial, sample.clone());
    let old = worker.try_recv().unwrap();
    shared.lock().last_live = Some(Instant::now() - EXPIRE);
    shared.signal(MEDIA);
    shared.signal(SCAN);
    let request = shared.next(Instant::now()).unwrap();
    let mut retry = ArtRetry::default();
    let plan = ReadPlan::new(
        request.events,
        false,
        old.playing,
        false,
        &retry,
        Instant::now(),
    );
    for _ in 0..100 {
        shared.signal(SCAN);
        assert!(shared.pause(&request, Duration::ZERO, REPLACE_READ));
    }
    assert!(plan.prepare_cover(&old, &mut sample.snapshot, &mut retry));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    retry.accept(
        &mut sample.snapshot.art,
        Some(bytes.get_ref()),
        Instant::now(),
    );
    shared.publish(&request, sample);
    let new = worker.try_recv().unwrap();
    assert_eq!(old.title, new.title);
    assert_ne!(old.art, new.art);
    assert_eq!(shared.next(Instant::now()).unwrap().events, SCAN);
}

#[test]
fn scan_only_cover_recheck_is_bounded_and_does_not_override_retry_or_clock() {
    let start = Instant::now();
    let mut retry = ArtRetry::default();
    retry.record(start, true);
    let due = start + COVER_RECHECK;
    assert!(!retry.due(SCAN, false, due - Duration::from_millis(1)));
    assert!(!retry.due(CLOCK, false, due));
    assert!(!retry.due(0, false, due));
    assert!(retry.due(SCAN, false, due));
    retry.record(due, false);
    assert!(!retry.due(SCAN, true, due));
    assert!(retry.due(0, false, retry.at.unwrap()));
    retry.record(due + TICK, true);
    assert!(!retry.due(SCAN, false, due + TICK));
}

#[test]
fn timeline_only_provider_rechecks_the_same_cover_on_bounded_periodic_polls() {
    let start = Instant::now();
    let mut track = fake_track("Live");
    track.playing = true;
    track.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    let mut retry = ArtRetry::default();
    retry.record(start, true);
    let mut reads = Vec::new();
    let mut deadline = start + RESCAN;
    for second in 1..=120 {
        let now = start + Duration::from_secs(second);
        let periodic = now >= deadline;
        if periodic {
            deadline = next_scan(deadline, now, true, false);
        }
        let plan = ReadPlan::new(CLOCK, periodic, track.playing, true, &retry, now);
        assert_eq!(plan == ReadPlan::Timeline, !periodic);
        let mut next = track.clone();
        next.position += 1.0;
        next.duration += 1.0;
        if periodic && plan.prepare_cover(&track, &mut next, &mut retry) {
            reads.push(second);
            retry.record(now, true);
        }
        track = next;
    }
    assert_eq!(reads, [30, 60, 90, 120]);
}

#[test]
fn corrupt_cover_media_burst_respects_backoff_but_manual_and_new_tracks_bypass_it() {
    let start = Instant::now();
    let mut track = fake_track("A");
    let good = Arc::new(image::RgbaImage::new(2, 2));
    track.art = Some(good.clone());
    let mut retry = ArtRetry::default();
    retry.record(start, true);
    let mut reads = Vec::new();
    for tick in 0..50 {
        let now = start + Duration::from_millis(tick * 100);
        let plan = ReadPlan::new(MEDIA, tick == 30, track.playing, false, &retry, now);
        assert_ne!(plan, ReadPlan::Timeline);
        let mut next = track.clone();
        if plan.prepare_cover(&track, &mut next, &mut retry) {
            reads.push(tick);
            retry.accept(&mut next.art, Some(b"invalid"), now);
        }
        assert!(Arc::ptr_eq(next.art.as_ref().unwrap(), &good));
        track = next;
    }
    assert_eq!(reads, [0, 4, 14, 44]);

    let now = start + Duration::from_secs(5);
    for events in [MANUAL, MANUAL | MEDIA] {
        assert_eq!(
            ReadPlan::new(events, false, track.playing, false, &retry, now),
            ReadPlan::Cover
        );
    }
    assert_eq!(
        ReadPlan::new(0, false, track.playing, false, &retry, retry.at.unwrap()),
        ReadPlan::Cover
    );
    let plan = ReadPlan::new(MEDIA, false, track.playing, false, &retry, now);
    assert_eq!(plan, ReadPlan::Metadata);
    let mut next = track.clone();
    next.artist = "New artist".into();
    assert!(plan.prepare_cover(&track, &mut next, &mut retry));
    assert!(next.art.is_none());
    assert_eq!((retry.at, retry.attempt), (None, 0));
    retry.record(now, true);
    assert_eq!(
        ReadPlan::new(MEDIA, false, next.playing, false, &retry, now),
        ReadPlan::Cover
    );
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
    shared.publish(&request, fake_sample("A"));
    shared.publish(&request, fake_sample("B"));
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
    assert!(shared.pause(&request, Duration::ZERO, REPLACE_READ));
    shared.signal(MEDIA);
    assert!(!shared.pause(&request, Duration::ZERO, REPLACE_READ));
    assert!(shared.pause(&request, Duration::ZERO, 0));
    assert_eq!(shared.next(Instant::now()).unwrap().events, CLOCK | MEDIA);
}

#[test]
fn media_arriving_during_cover_decode_rejects_the_completed_old_image() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let request = shared.next(Instant::now()).unwrap();
    let mut sample = fake_sample("A");
    shared.publish(&request, sample.clone());
    assert_eq!(worker.try_recv(), Some(fake_track("A")));
    let last = shared.lock().last_live;

    // The stream read finished. A replacement arrives after the last I/O
    // cancellation check, before the decoder can publish the old image.
    assert!(shared.pause(&request, Duration::ZERO, REPLACE_READ));
    shared.signal(MEDIA);
    sample.snapshot.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    shared.publish(&request, sample);
    assert!(worker.try_recv().is_none());
    assert_eq!(shared.lock().last_live, last);

    let replacement = shared.next(Instant::now()).unwrap();
    assert_eq!(replacement.events, MEDIA);
    shared.signal(SCAN | CLOCK);
    shared.publish(&replacement, fake_sample("B"));
    assert_eq!(worker.try_recv(), Some(fake_track("B")));
}

#[test]
fn scan_does_not_delay_manual_refresh_source_switch_or_shutdown() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let request = shared.next(Instant::now()).unwrap();
    shared.signal(SCAN);
    worker.refresh();
    assert!(!shared.pause(&request, Duration::ZERO, REPLACE_READ));
    let refresh = shared.next(Instant::now()).unwrap();
    assert_eq!(refresh.events, SCAN | MANUAL);
    shared.signal(SCAN);
    worker.set_source("chrome");
    assert!(!shared.pause(&refresh, Duration::ZERO, 0));
    let switched = shared.next(Instant::now()).unwrap();
    shared.signal(SCAN);
    drop(worker);
    assert!(!shared.pause(&switched, Duration::ZERO, 0));
    assert!(shared.next(Instant::now()).is_none());
}

#[test]
fn switch_rejects_late_results_and_empty_sessions_clear_the_display() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let old = shared.next(Instant::now()).unwrap();
    shared.publish(&old, fake_sample("A"));
    worker.set_source("chrome");
    assert!(!shared.pause(&old, Duration::ZERO, 0));
    let new = shared.next(Instant::now()).unwrap();
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    shared.publish(&new, fake_sample("B"));
    shared.publish(&old, fake_sample("A"));
    assert_eq!(worker.try_recv(), Some(fake_track("B")));
    shared.publish(&new, Sample::default());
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
fn twenty_simulated_spotify_chrome_switches_reject_old_covers_and_clear_on_exit() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let mut request = shared.next(Instant::now()).unwrap();
    let mut rows = [menu_session(1), menu_session(2)];
    rows[0].app = "Spotify".into();
    rows[1].selected = false;
    assert!(shared.publish_sessions(&request, rows.clone().into(), false));
    for i in 0..20 {
        let index = 1 - i % 2;
        let old = request;
        worker.pin(Some(rows[index].id));
        request = shared.next(Instant::now()).unwrap();
        let chosen = choose_session(
            &request,
            None,
            [
                candidate(1, "spotify", Status::Playing, true),
                candidate(2, "chrome", Status::Playing, false),
            ],
        );
        assert_eq!(chosen.index, Some(index));
        rows[index].selected = true;
        rows[1 - index].selected = false;
        assert!(shared.publish_sessions(&request, rows.clone().into(), false));
        assert_eq!(worker.try_recv(), Some(Snapshot::default()));
        let mut sample = fake_sample("Shared title");
        sample.snapshot.source.clone_from(&rows[index].app);
        assert!(shared.publish(&request, sample.clone()));
        assert!(worker.try_recv().unwrap().art.is_none());
        sample.snapshot.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
        assert!(shared.publish(&request, sample.clone()));
        let mut delayed = fake_sample("Shared title");
        delayed.snapshot.source.clone_from(&rows[1 - index].app);
        delayed.snapshot.art = Some(Arc::new(image::RgbaImage::new(4, 4)));
        assert!(!shared.publish(&old, delayed));
        assert_eq!(worker.try_recv(), Some(sample.snapshot));
    }
    assert!(shared.publish_sessions(&request, Arc::default(), true));
    assert_eq!(worker.menu_sessions(), (vec![], None));
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
}

#[test]
fn pinned_chrome_tab_closing_clears_its_pending_cover_before_the_other_tab_is_read() {
    let shared = Arc::new(Shared::new(Source::Chrome));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let initial = shared.next(Instant::now()).unwrap();
    let mut a = menu_session(1);
    let mut b = menu_session(2);
    b.selected = false;
    assert!(shared.publish_sessions(&initial, vec![a.clone(), b.clone()].into(), false));
    worker.pin(Some(b.id));
    let pinned = shared.next(Instant::now()).unwrap();
    let tabs = |status| {
        [
            candidate(2, "chrome", status, false),
            candidate(1, "chrome", Status::Playing, true),
        ]
    };
    // Same app and title, reordered. Only the session ID distinguishes the tabs.
    let selected = choose_session(&pinned, None, tabs(Status::Paused));
    assert_eq!((selected.index, selected.pin), (Some(0), Some(2)));
    a.selected = false;
    b.selected = true;
    assert!(shared.publish_sessions(&pinned, vec![b.clone(), a.clone()].into(), false));
    assert!(worker.pin_ready());
    let mut previous = fake_sample(&b.title);
    previous.snapshot.art = Some(Arc::new(image::RgbaImage::new(2, 2)));
    shared.publish(&pinned, previous);

    shared.signal(SCAN);
    let closing = shared.next(Instant::now()).unwrap();
    let fallback = choose_session(&closing, None, tabs(Status::Closed));
    assert_eq!((fallback.index, fallback.pin), (Some(1), None));
    a.selected = true;
    assert!(shared.publish_sessions(
        &closing,
        vec![a.clone()].into(),
        fallback.pin != closing.pin
    ));
    assert_eq!(worker.menu_sessions(), (vec![a.clone()], None));
    // The fallback's read can block or be superseded. Don't deliver B as A.
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    assert!(shared.lock().last_live.is_none());
    worker.pin(Some(b.id));
    assert_eq!(worker.menu_sessions().1, None);
    shared.publish(&closing, fake_sample(&a.title));
    assert_eq!(worker.try_recv(), Some(fake_track(&a.title)));

    shared.signal(SCAN);
    let empty = shared.next(Instant::now()).unwrap();
    assert!(shared.publish_sessions(&empty, Arc::default(), false));
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    assert_eq!(worker.try_recv(), None);
}

#[test]
fn automatic_tab_reordering_keeps_the_sample_until_the_selected_id_changes() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let request = shared.next(Instant::now()).unwrap();
    let mut a = menu_session(1);
    let mut b = menu_session(2);
    b.selected = false;
    assert!(shared.publish_sessions(&request, vec![a.clone(), b.clone()].into(), false));
    shared.publish(&request, fake_sample(&a.title));
    assert!(shared.publish_sessions(&request, vec![b.clone(), a.clone()].into(), false));
    assert_eq!(worker.try_recv(), Some(fake_track(&a.title)));

    a.selected = false;
    b.selected = true;
    assert!(shared.publish_sessions(&request, vec![b, a].into(), false));
    assert_eq!(worker.try_recv(), Some(Snapshot::default()));
    assert_eq!(worker.try_recv(), None);
}

#[test]
fn stale_menu_keeps_pin_until_the_worker_releases_it() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let request = shared.next(Instant::now()).unwrap();
    assert!(shared.publish_sessions(&request, vec![menu_session(1)].into(), false));
    worker.pin(Some(1));
    shared.lock().sessions_at = Some(Instant::now() - EXPIRE);
    assert_eq!(worker.menu_sessions(), (vec![], Some(1)));
    assert!(!worker.pin_ready());
    worker.pin(None);
    assert!(worker.pin_ready());
    assert_eq!(worker.menu_sessions(), (vec![], None));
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
    shared.publish(&request, fake_sample("A"));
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
