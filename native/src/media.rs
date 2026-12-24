// Read-only GSMTC monitor. No WinRT objects cross the UI boundary.
use music_overlay::artwork::{self, Artwork, MAX_BYTES as MAX_ART};
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::RuntimeType,
};

/// The raw app ID, text, seconds (zero if unavailable) and decoded thumbnail.
/// A default snapshot clears the previous track.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub rate: f64,
    pub position: f64,
    pub duration: f64,
    pub art: Option<Artwork>,
}

impl Snapshot {
    fn has_media(&self) -> bool {
        !(self.title.is_empty() && self.artist.is_empty() && self.album.is_empty())
    }
}

const RESCAN: Duration = Duration::from_secs(3);
const IDLE_RESCAN: Duration = Duration::from_secs(12);
const TICK: Duration = Duration::from_secs(1);
const EXPIRE: Duration = Duration::from_secs(7);
const IO_TIMEOUT: Duration = Duration::from_millis(1500);
const SCAN: u8 = 1;
const MEDIA: u8 = 2;
const CLOCK: u8 = 4;
const MANUAL: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Auto,
    Current,
    Spotify,
    Chrome,
    Edge,
}

impl Source {
    fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "spotify" => Self::Spotify,
            "chrome" => Self::Chrome,
            "edge" => Self::Edge,
            "current" => Self::Current,
            _ => Self::Auto,
        }
    }

    // Compare playback before current-session affinity, even within one browser.
    fn rank(self, app: &str, status: Status, current: bool) -> Option<(bool, bool, bool)> {
        if matches!(status, Status::Closed | Status::Stopped) {
            return None;
        }
        let id = app.to_ascii_lowercase();
        let spotify = id.contains("spotify");
        let matches = match self {
            Self::Current => current,
            Self::Auto => true,
            Self::Spotify => spotify,
            Self::Chrome => id.contains("chrome"),
            Self::Edge => id.contains("edge"),
        };
        let playing = status == Status::Playing;
        matches.then_some((playing, playing && self == Self::Auto && spotify, current))
    }
}

#[derive(Clone, Copy)]
struct Request {
    source: Source,
    generation: u64,
    events: u8,
}

// Both directions are bounded. The lock protects only flags and a single
// pending result, never a WinRT call, a wait for I/O or a thumbnail copy.
struct State {
    notify_window: isize,
    request: Request,
    stopped: bool,
    latest: Option<Snapshot>,
    last_live: Option<Instant>,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn new(source: Source) -> Self {
        Self {
            state: Mutex::new(State {
                notify_window: 0,
                request: Request {
                    source,
                    generation: 0,
                    events: MANUAL,
                },
                stopped: false,
                latest: None,
                last_live: None,
            }),
            wake: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn signal(&self, event: u8) {
        self.lock().request.events |= event;
        self.wake.notify_one();
    }

    fn handler<S: RuntimeType + 'static, A: RuntimeType + 'static>(
        self: &Arc<Self>,
        event: u8,
    ) -> TypedEventHandler<S, A> {
        let weak = Arc::downgrade(self);
        TypedEventHandler::new(move |_, _| {
            if let Some(shared) = weak.upgrade() {
                shared.signal(event);
            }
            Ok(())
        })
    }

    fn next(&self, deadline: Instant) -> Option<Request> {
        let (mut state, _) = self
            .wake
            .wait_timeout_while(
                self.lock(),
                deadline.saturating_duration_since(Instant::now()),
                |s| !s.stopped && s.request.events == 0,
            )
            .unwrap_or_else(|e| e.into_inner());
        let request = state.request;
        state.request.events = 0;
        (!state.stopped).then_some(request)
    }

    // Interrupt retries and outstanding operations on a source switch or Drop.
    fn pause(&self, request: Request, duration: Duration, interrupt: u8) -> bool {
        let active = |s: &mut State| {
            !s.stopped
                && request.generation == s.request.generation
                && s.request.events & interrupt == 0
        };
        let (mut state, _) = self
            .wake
            .wait_timeout_while(self.lock(), duration, active)
            .unwrap_or_else(|e| e.into_inner());
        active(&mut state)
    }

    fn publish(&self, request: Request, snapshot: Snapshot) {
        let mut state = self.lock();
        if !state.stopped && request.generation == state.request.generation {
            state.last_live = snapshot.has_media().then(Instant::now);
            if state.latest.replace(snapshot).is_none() && state.notify_window != 0 {
                // Wake the message loop once per pending batch. No pointers or
                // content cross the queue. A periodic timer covers failed posts.
                use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
                unsafe {
                    PostMessageW(state.notify_window as _, WM_APP + 3, 0, 0);
                }
            }
        }
    }
}

pub struct MediaWorker {
    shared: Arc<Shared>,
}

impl MediaWorker {
    #[allow(dead_code)] // Offscreen probes poll directly.
    pub fn notify_window(&self, window: isize) {
        self.shared.lock().notify_window = window;
    }

    pub fn start(source: &str) -> Self {
        let shared = Arc::new(Shared::new(Source::parse(source)));
        let worker = shared.clone();
        if thread::Builder::new()
            .name("gsmtc".into())
            .spawn(move || run(worker))
            .is_err()
        {
            shared.lock().latest = Some(Snapshot::default());
        }
        Self { shared }
    }

    pub fn set_source(&self, source: &str) {
        let source = Source::parse(source);
        let mut state = self.shared.lock();
        if state.request.source != source {
            state.request.generation = state.request.generation.wrapping_add(1);
            state.request.source = source;
            state.latest = Some(Snapshot::default());
            state.last_live = None;
        }
        state.request.events |= MANUAL;
        self.shared.wake.notify_one();
    }

    pub fn refresh(&self) {
        self.shared.signal(MANUAL);
    }

    /// None means no update. Expire even if a synchronous OS call stalls.
    pub fn try_recv(&self) -> Option<Snapshot> {
        let mut state = self.shared.state.try_lock().ok()?;
        if state.last_live.is_some_and(|time| time.elapsed() >= EXPIRE) {
            state.latest = Some(Snapshot::default());
            state.last_live = None;
        }
        state.latest.take()
    }
}

impl Drop for MediaWorker {
    fn drop(&mut self) {
        self.shared.lock().stopped = true;
        self.shared.wake.notify_one();
    }
}

// The projected async operation types live in windows-future. Keep them
// inferred here and avoid an unbounded join. WinRT AsyncStatus::Started = 0.
macro_rules! complete {
    ($shared:expr, $request:expr, $operation:expr) => {
        complete!($shared, $request, $operation, 0)
    };
    ($shared:expr, $request:expr, $operation:expr, $interrupt:expr) => {{
        let op = $operation.ok()?;
        let start = Instant::now();
        while op.Status().ok()?.0 == 0 {
            if start.elapsed() >= IO_TIMEOUT
                || !$shared.pause($request, Duration::from_millis(10), $interrupt)
            {
                let _ = op.Cancel();
                return None;
            }
        }
        let result = op.GetResults();
        let _ = op.Close();
        result.ok()?
    }};
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: constructed only after successful initialization on this thread.
        unsafe { RoUninitialize() };
    }
}

fn run(shared: Arc<Shared>) {
    let mut apartment = None;
    let mut monitor = None;
    let mut deadline = Instant::now();
    while let Some(request) = shared.next(deadline) {
        if apartment.is_none() {
            // SAFETY: this is a dedicated thread. The monitor drops before the apartment.
            apartment = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
                .ok()
                .map(|_| Apartment);
        }
        if apartment.is_some() && monitor.is_none() {
            monitor = Monitor::connect(&shared, request);
        }
        if let Some(next) = monitor.as_mut().and_then(|m| m.update(&shared, request)) {
            deadline = next;
            // Coalesce bursts from browsers without delaying shutdown.
            shared.pause(request, Duration::from_millis(35), 0);
        } else {
            shared.publish(request, Snapshot::default());
            monitor = None;
            shared.pause(request, TICK, MANUAL);
            deadline = Instant::now();
        }
    }
}

struct Monitor {
    manager: Manager,
    current: Option<i64>,
    sessions: Option<i64>,
    playback: Vec<(Session, i64)>,
    selected: Option<Selected>,
    scan_at: Instant,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        for (session, token) in &self.playback {
            let _ = session.RemovePlaybackInfoChanged(*token);
        }
        if let Some(token) = self.sessions {
            let _ = self.manager.RemoveSessionsChanged(token);
        }
        if let Some(token) = self.current {
            let _ = self.manager.RemoveCurrentSessionChanged(token);
        }
    }
}

struct Choice {
    session: Session,
    app: String,
    playing: bool,
    rate: f64,
}

impl Monitor {
    fn connect(shared: &Arc<Shared>, request: Request) -> Option<Self> {
        let manager = complete!(shared, request, Manager::RequestAsync());
        Some(Self {
            current: None,
            sessions: None,
            manager,
            playback: Vec::new(),
            selected: None,
            scan_at: Instant::now(),
        })
    }

    fn scan(&mut self, shared: &Arc<Shared>, source: Source) -> Option<()> {
        // Failed registrations fall back to polling and retry on later scans.
        if self.current.is_none() {
            self.current = self
                .manager
                .CurrentSessionChanged(&shared.handler(SCAN))
                .ok();
        }
        if self.sessions.is_none() {
            self.sessions = self.manager.SessionsChanged(&shared.handler(SCAN)).ok();
        }
        let current = match self.manager.GetCurrentSession() {
            Ok(session) => Some(session),
            // A successful WinRT call returning a null interface maps to Error::empty().
            Err(error) if error.code().is_ok() || source != Source::Current => None,
            Err(_) => return None,
        };
        let list = self.manager.GetSessions().ok()?;
        let mut sessions = Vec::new();
        for index in 0..list.Size().ok()? {
            sessions.push(list.GetAt(index).ok()?);
        }

        // Keep playback listeners on unselected tabs too. A paused tab can
        // become the winner without Windows changing the current session.
        self.playback.retain(|(session, token)| {
            if sessions.contains(session) {
                return true;
            }
            let _ = session.RemovePlaybackInfoChanged(*token);
            false
        });
        for session in &sessions {
            if !self.playback.iter().any(|(s, _)| s == session)
                && let Ok(token) = session.PlaybackInfoChanged(&shared.handler(SCAN))
            {
                self.playback.push((session.clone(), token));
            }
        }

        // App IDs alone cannot distinguish two tabs. In current mode take
        // the object Windows returned directly, including a null result.
        if source == Source::Current && !sessions.is_empty() {
            sessions = current.iter().cloned().collect();
        }
        let mut best = None;
        let mut choice = None;
        let mut readable = sessions.is_empty();
        for session in sessions {
            let Ok(info) = session.GetPlaybackInfo() else {
                continue;
            };
            let Ok(status) = info.PlaybackStatus() else {
                continue;
            };
            let Ok(app) = session.SourceAppUserModelId() else {
                continue;
            };
            readable = true;
            let app = app.to_string_lossy();
            let Some(rank) = source.rank(&app, status, current.as_ref() == Some(&session)) else {
                continue;
            };
            if best.is_none_or(|previous| rank > previous) {
                best = Some(rank);
                choice = Some(Choice {
                    session,
                    app,
                    playing: status == Status::Playing,
                    rate: info.PlaybackRate().and_then(|v| v.Value()).unwrap_or(1.0),
                });
            }
        }
        if !readable {
            return None;
        }
        match (self.selected.as_mut(), choice) {
            (Some(old), Some(new)) if old.choice.session == new.session => old.choice = new,
            (_, new) => self.selected = new.map(Selected::new),
        }
        if let Some(selected) = &mut self.selected {
            selected.subscribe(shared);
        }
        Some(())
    }

    fn update(&mut self, shared: &Arc<Shared>, request: Request) -> Option<Instant> {
        let scan = Instant::now() >= self.scan_at || request.events & (SCAN | MANUAL) != 0;
        if scan {
            self.scan(shared, request.source)?;
            self.scan_at = Instant::now()
                + if self.selected.is_none()
                    && self.sessions.is_some()
                    && self.current.is_some()
                    && self.playback.is_empty()
                {
                    IDLE_RESCAN
                } else {
                    RESCAN
                };
        }
        let Some(selected) = &mut self.selected else {
            shared.publish(request, Snapshot::default());
            return Some(self.scan_at);
        };
        selected.update(shared, request, scan)?;
        let mut next = self.scan_at;
        if selected.choice.playing {
            next = next.min(Instant::now() + TICK);
        }
        if let Some(retry) = selected.retry.at {
            next = next.min(retry);
        }
        Some(next)
    }
}

struct Selected {
    choice: Choice,
    media: Option<i64>,
    clock: Option<i64>,
    snapshot: Snapshot,
    retry: ArtRetry,
}

impl Drop for Selected {
    fn drop(&mut self) {
        if let Some(token) = self.media {
            let _ = self.choice.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.clock {
            let _ = self.choice.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

impl Selected {
    fn new(choice: Choice) -> Self {
        Self {
            media: None,
            clock: None,
            choice,
            snapshot: Snapshot::default(),
            retry: ArtRetry::default(),
        }
    }

    fn subscribe(&mut self, shared: &Arc<Shared>) {
        let session = &self.choice.session;
        if self.media.is_none() {
            self.media = session.MediaPropertiesChanged(&shared.handler(MEDIA)).ok();
        }
        if self.clock.is_none() {
            self.clock = session
                .TimelinePropertiesChanged(&shared.handler(CLOCK))
                .ok();
        }
    }

    fn update(&mut self, shared: &Shared, request: Request, scan: bool) -> Option<()> {
        let choice = &self.choice;
        let mut next = self.snapshot.clone();
        let (position, duration) = timeline(choice);
        next.position = position;
        next.duration = duration;
        next.playing = choice.playing;
        next.rate = if choice.rate.is_finite() && choice.rate > 0.0 {
            choice.rate
        } else {
            1.0
        };
        let media_changed = request.events & MEDIA != 0;
        let retry = self.retry.at.is_some_and(|time| Instant::now() >= time);
        if scan || media_changed || retry || duration_changed(self.snapshot.duration, duration) {
            let props = complete!(shared, request, choice.session.TryGetMediaPropertiesAsync());
            next.source = choice.app.clone();
            next.title = props.Title().unwrap_or_default().to_string_lossy();
            next.artist = props.Artist().unwrap_or_default().to_string_lossy();
            next.album = props.AlbumTitle().unwrap_or_default().to_string_lossy();
            if !next.has_media() {
                self.snapshot = Snapshot::default();
                self.retry = ArtRetry::default();
                shared.publish(request, Snapshot::default());
                return Some(());
            }
            let changed = !same_track(&next, &self.snapshot);
            if changed {
                next.art = None;
                self.retry = ArtRetry::default();
            }
            // Publish text first. A delayed cover must never hold up a new title.
            if changed || media_changed || retry || request.events & MANUAL != 0 {
                shared.publish(request, next.clone());
                let art = props
                    .Thumbnail()
                    .ok()
                    .and_then(|reference| thumbnail(shared, request, &reference));
                self.retry
                    .accept(&mut next.art, art.as_deref(), Instant::now());
            }
        }
        if !next.has_media() {
            next = Snapshot::default();
        }
        shared.publish(request, next.clone());
        self.snapshot = next;
        Some(())
    }
}

fn same_track(a: &Snapshot, b: &Snapshot) -> bool {
    a.source == b.source
        && a.title == b.title
        && a.artist == b.artist
        && a.album == b.album
        && !duration_changed(a.duration, b.duration)
}

fn duration_changed(a: f64, b: f64) -> bool {
    a > 0.0 && b > 0.0 && (a - b).abs() >= 0.1
}

#[derive(Default)]
struct ArtRetry {
    attempt: usize,
    at: Option<Instant>,
}

impl ArtRetry {
    fn accept(&mut self, current: &mut Option<Artwork>, bytes: Option<&[u8]>, now: Instant) {
        // A successful stream read may contain a truncated image. Only a
        // usable image completes a retry or replaces the same track's cover.
        let image = bytes.and_then(artwork::decode);
        self.record(now, image.is_some());
        if image.is_some() && image != *current {
            *current = image;
        }
    }

    fn record(&mut self, now: Instant, success: bool) {
        if success {
            *self = Self::default();
            return;
        }
        const DELAYS_MS: [u64; 5] = [350, 1000, 3000, 10000, 30000];
        self.at = Some(now + Duration::from_millis(DELAYS_MS[self.attempt]));
        self.attempt = (self.attempt + 1).min(DELAYS_MS.len() - 1);
    }
}

fn art_size(size: u64) -> Option<u32> {
    (1..=MAX_ART).contains(&size).then_some(size as u32)
}

fn thumbnail(
    shared: &Shared,
    request: Request,
    reference: &IRandomAccessStreamReference,
) -> Option<Vec<u8>> {
    // Prioritize a new track or a session change over an in-flight image.
    let stream = complete!(shared, request, reference.OpenReadAsync(), SCAN | MEDIA);
    let result = (|| {
        let size = art_size(stream.Size().ok()?)?;
        // The Python provider read the stream directly. Some providers only
        // expose a separate input stream at offset zero.
        let reader = DataReader::CreateDataReader(&stream)
            .or_else(|_| DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?))
            .ok()?;
        let bytes = (|| {
            if complete!(shared, request, reader.LoadAsync(size), SCAN | MEDIA) != size {
                return None;
            }
            let mut data = vec![0; size as usize];
            reader.ReadBytes(&mut data).ok()?;
            Some(data)
        })();
        let _ = reader.Close();
        bytes
    })();
    let _ = stream.Close();
    result
}

const TICKS_PER_SECOND: f64 = 10_000_000.0;

fn timeline(choice: &Choice) -> (f64, f64) {
    let Ok(time) = choice.session.GetTimelineProperties() else {
        return (0.0, 0.0);
    };
    let start = time.StartTime().unwrap_or_default().Duration;
    let end = time.EndTime().unwrap_or_default().Duration;
    let duration = end.saturating_sub(start).max(0) as f64 / TICKS_PER_SECOND;
    let Ok(position) = time.Position() else {
        return (0.0, duration);
    };
    // WinRT DateTime counts 100 ns ticks from 1601-01-01 UTC.
    let updated = time.LastUpdatedTime().unwrap_or_default().UniversalTime;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        + 11_644_473_600.0;
    let elapsed = if updated > 0 {
        (now - updated as f64 / TICKS_PER_SECOND).max(0.0)
    } else {
        0.0
    };
    let base = position.Duration.saturating_sub(start) as f64 / TICKS_PER_SECOND;
    (
        correct_position(base, duration, elapsed, choice.playing, choice.rate),
        duration,
    )
}

fn correct_position(base: f64, duration: f64, elapsed: f64, playing: bool, rate: f64) -> f64 {
    let rate = if rate.is_finite() && rate > 0.0 {
        rate
    } else {
        1.0
    };
    let position = if playing && duration > 0.0 {
        base + elapsed * rate
    } else {
        base
    };
    if duration > 0.0 {
        position.clamp(0.0, duration)
    } else {
        position.max(0.0)
    }
}
