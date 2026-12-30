//! Opt-in provider diagnostics. Only fixed labels, counts and timings leave this test.
//! Timings start at each session's first query, not at a user action or UI paint.
#![allow(dead_code)]
include!("../src/media.rs");

const APPS: [&str; 3] = ["spotify", "chrome", "edge"];
const LIMIT: Duration = Duration::from_secs(2);
const WINDOW: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Missing,
    ReadError,
    Invalid,
    Received(Duration),
}

impl Field {
    fn label(self) -> String {
        match self {
            Self::Missing => "missing".into(),
            Self::ReadError => "read_error".into(),
            Self::Invalid => "invalid".into(),
            Self::Received(time) => {
                let status = if time > LIMIT { "late" } else { "ok" };
                format!("{status}({}ms)", time.as_nanos().div_ceil(1_000_000))
            }
        }
    }
}

fn outcome(title: Field, cover: Field) -> &'static str {
    use Field::*;
    match (title, cover) {
        (ReadError | Invalid, _) => "title_error",
        (Missing, Missing) => "no_data",
        (Missing, _) => "no_title",
        (_, Missing) => "no_cover",
        (_, ReadError) => "cover_read_error",
        (_, Invalid) => "invalid_cover",
        (Received(t), Received(c)) => {
            if t.max(c) > LIMIT {
                "late"
            } else {
                "ok"
            }
        }
    }
}

fn read_cover(
    shared: &Shared,
    request: &Request,
    props: &MediaProperties,
    start: Instant,
) -> Field {
    let reference = match props.Thumbnail() {
        Ok(reference) => reference,
        // windows-core projects a successful null interface as Error::empty().
        Err(error) if error.code().is_ok() => return Field::Missing,
        Err(_) => return Field::ReadError,
    };
    match thumbnail(shared, request, &reference) {
        None => Field::ReadError,
        Some(bytes) if artwork::decode(&bytes).is_none() => Field::Invalid,
        Some(_) => Field::Received(start.elapsed()),
    }
}

fn properties(shared: &Shared, request: &Request, session: &Session) -> Option<MediaProperties> {
    Some(complete!(
        shared,
        request,
        session.TryGetMediaPropertiesAsync()
    ))
}

// Keep a title timestamp only for a matching track. Blank metadata between
// reads cannot authenticate a previously observed title for a new cover.
fn title_time(
    first: &mut Option<(Snapshot, Duration)>,
    current: Snapshot,
    elapsed: Duration,
) -> Result<Field, &'static str> {
    if current.title.is_empty() {
        return Ok(Field::Missing);
    }
    if let Some((old, time)) = first {
        return same_track(old, &current)
            .then_some(Field::Received(*time))
            .ok_or("track_changed");
    }
    *first = Some((current, elapsed));
    Ok(Field::Received(elapsed))
}

fn probe(
    shared: &Shared,
    request: &Request,
    session: &Session,
) -> Result<(Field, Field), &'static str> {
    let start = Instant::now();
    let mut first = None;
    let mut sample = || {
        let status = session
            .GetPlaybackInfo()
            .and_then(|p| p.PlaybackStatus())
            .map_err(|_| "status_read_error")?;
        if inactive(status) {
            return Err("inactive");
        }
        let props = properties(shared, request, session).ok_or("metadata_read_error")?;
        let title = match props.Title() {
            Ok(text) => title_time(
                &mut first,
                Snapshot {
                    title: text.to_string_lossy(),
                    artist: props.Artist().unwrap_or_default().to_string_lossy(),
                    album: props.AlbumTitle().unwrap_or_default().to_string_lossy(),
                    ..Snapshot::default()
                },
                start.elapsed(),
            )?,
            Err(_) => Field::ReadError,
        };
        Ok((title, read_cover(shared, request, &props, start)))
    };
    let mut retry = ArtRetry::default();
    loop {
        let result = sample();
        if matches!(
            result,
            Ok((Field::Received(_), Field::Received(_))) | Err("inactive" | "track_changed")
        ) {
            return result;
        }
        retry.record(Instant::now(), false);
        if let Some(next) = retry.at.filter(|time| *time <= start + WINDOW) {
            thread::sleep(next.saturating_duration_since(Instant::now()));
        } else {
            return result;
        }
    }
}

#[test]
#[ignore = "Read-only Windows GSMTC inspection of existing sessions"]
fn report_windows_media_compatibility() -> Result<(), &'static str> {
    // SAFETY: initialization is balanced by Apartment on this test thread.
    assert!(
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok(),
        "WinRT unavailable"
    );
    let _apartment = Apartment;
    let shared = Arc::new(Shared::new(Source::Auto));
    let request = shared.next(Instant::now()).unwrap();
    let monitor = Monitor::connect(&shared, &request).expect("GSMTC unavailable");
    let sessions = monitor
        .manager
        .GetSessions()
        .map_err(|_| "Cannot list sessions")?;
    let count = sessions.Size().map_err(|_| "Cannot count sessions")?;
    let mut seen = [0; APPS.len()];
    for i in 0..count {
        let Ok(session) = sessions.GetAt(i) else {
            eprintln!("unclassified result=session_read_error");
            continue;
        };
        let Ok(id) = session.SourceAppUserModelId() else {
            eprintln!("unclassified result=app_read_error");
            continue;
        };
        let app = id.to_string_lossy().to_ascii_lowercase();
        let Some(index) = APPS.iter().position(|name| matches_app(name, &app)) else {
            continue;
        };
        seen[index] += 1;
        let label = APPS[index];
        let n = seen[index];
        match probe(&shared, &request, &session) {
            Ok((title, cover)) => eprintln!(
                "{label} #{n} result={} title={} cover={}",
                outcome(title, cover),
                title.label(),
                cover.label()
            ),
            Err(reason) => eprintln!("{label} #{n} result={reason}"),
        }
    }
    for (app, n) in APPS.into_iter().zip(seen) {
        if n == 0 {
            eprintln!("{app} result=no_data reason=no_matching_session");
        }
    }
    eprintln!("YouTube Music web result=not_identifiable_from_app_id");
    eprintln!("YouTube Music PWA result=not_identifiable_from_app_id");
    Ok(())
}

#[test]
fn missing_failed_and_late_fields_have_distinct_reports() {
    use Field::*;
    let ok = Received(LIMIT);
    let late = Received(LIMIT + Duration::from_micros(1));
    assert_eq!(outcome(Missing, Missing), "no_data");
    assert_eq!(outcome(Missing, ok), "no_title");
    assert_eq!(outcome(ok, Missing), "no_cover");
    assert_eq!(outcome(ReadError, ok), "title_error");
    assert_eq!(outcome(ok, ReadError), "cover_read_error");
    assert_eq!(outcome(ok, Invalid), "invalid_cover");
    assert_eq!(outcome(late, ok), "late");
    assert_eq!(outcome(ok, late), "late");
    assert_eq!(outcome(ok, ok), "ok");
    assert_eq!(late.label(), "late(2001ms)");
}

#[test]
fn delayed_cover_keeps_only_the_matching_title_time() {
    let mut first = None;
    let track = |artist: &str| Snapshot {
        title: "Same".into(),
        artist: artist.into(),
        ..Snapshot::default()
    };
    let early = Duration::from_millis(50);
    assert_eq!(
        title_time(&mut first, track("A"), early),
        Ok(Field::Received(early))
    );
    assert_eq!(
        title_time(&mut first, Snapshot::default(), TICK),
        Ok(Field::Missing)
    );
    assert_eq!(
        title_time(&mut first, track("A"), RESCAN),
        Ok(Field::Received(early))
    );
    assert_eq!(
        title_time(&mut first, track("B"), RESCAN),
        Err("track_changed")
    );
}
