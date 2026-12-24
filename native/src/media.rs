// Read-only GSMTC monitor. No WinRT objects cross the UI boundary.
use music_overlay::artwork::{self, Artwork, MAX_BYTES as MAX_ART};
use music_overlay::config::MediaPolicy;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    task::Poll,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as MediaProperties,
        GlobalSystemMediaTransportControlsSessionPlaybackInfo as PlaybackInfo,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{IUnknown, Interface, RuntimeType},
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: u64,
    pub app: String,
    pub title: String,
    pub playing: bool,
    pub selected: bool,
    pub pinned: bool,
}

const RESCAN: Duration = Duration::from_secs(3);
const IDLE_RESCAN: Duration = Duration::from_secs(12);
const TICK: Duration = Duration::from_secs(1);
const EXPIRE: Duration = Duration::from_secs(7);
const IO_TIMEOUT: Duration = Duration::from_millis(1500);
const TITLE_POLL: Duration = Duration::from_millis(100);
const TITLE_REFRESH: Duration = Duration::from_secs(15);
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

    // Compare playback before policy priority or affinity, even within one browser.
    fn rank(
        self,
        app: &str,
        status: Status,
        current: bool,
        policy: &MediaPolicy,
    ) -> Option<(bool, usize, bool)> {
        if inactive(status) {
            return None;
        }
        let matches = match self {
            Self::Current => current,
            Self::Auto => !policy.excluded.iter().any(|rule| matches_app(rule, app)),
            Self::Spotify => matches_app("spotify", app),
            Self::Chrome => matches_app("chrome", app),
            Self::Edge => matches_app("edge", app),
        };
        let playing = status == Status::Playing;
        let priority = if playing && self == Self::Auto {
            policy
                .priority
                .iter()
                .position(|rule| matches_app(rule, app))
                .map_or(0, |index| policy.priority.len() - index)
        } else {
            0
        };
        matches.then_some((playing, priority, current))
    }
}

fn matches_app(rule: &str, normalized_app: &str) -> bool {
    match rule {
        "spotify" | "chrome" | "edge" => normalized_app.contains(rule),
        _ => normalized_app == rule,
    }
}

fn inactive(status: Status) -> bool {
    matches!(status, Status::Closed | Status::Stopped)
}

#[derive(Clone)]
struct Request {
    source: Source,
    policy: Arc<MediaPolicy>,
    pin: Option<u64>,
    generation: u64,
    events: u8,
}

// Keep one pending snapshot and one session list. The lock never covers
// WinRT calls, waits for I/O or thumbnail copies.
struct State {
    notify_window: isize,
    request: Request,
    stopped: bool,
    latest: Option<Snapshot>,
    last_live: Option<Instant>,
    sessions: Arc<[SessionInfo]>,
    sessions_at: Option<Instant>,
}

impl State {
    fn selection_changed(&mut self, clear: bool) {
        self.request.generation = self.request.generation.wrapping_add(1);
        self.request.events |= MANUAL;
        self.latest = clear.then(Snapshot::default);
        if clear {
            self.last_live = None;
        }
    }
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    next_id: AtomicU64,
}

impl Shared {
    fn new(source: Source) -> Self {
        Self {
            state: Mutex::new(State {
                notify_window: 0,
                request: Request {
                    source,
                    policy: Arc::new(MediaPolicy::default()),
                    pin: None,
                    generation: 0,
                    events: MANUAL,
                },
                stopped: false,
                latest: None,
                last_live: None,
                sessions: Arc::default(),
                sessions_at: None,
            }),
            wake: Condvar::new(),
            next_id: AtomicU64::new(1),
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
        let request = state.request.clone();
        state.request.events = 0;
        (!state.stopped).then_some(request)
    }

    // Interrupt retries and outstanding operations on a source switch or Drop.
    fn pause(&self, request: &Request, duration: Duration, interrupt: u8) -> bool {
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

    fn publish(&self, request: &Request, snapshot: Snapshot) {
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

    fn publish_sessions(
        &self,
        request: &Request,
        sessions: Arc<[SessionInfo]>,
        clear_pin: bool,
    ) -> bool {
        let mut state = self.lock();
        if state.stopped || request.generation != state.request.generation {
            return false;
        }
        if clear_pin {
            state.request.pin = None;
        }
        state.sessions = sessions;
        state.sessions_at = Some(Instant::now());
        true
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

    #[allow(dead_code)] // Some clients only use configure.
    pub fn set_source(&self, source: &str) {
        let source = Source::parse(source);
        let mut state = self.shared.lock();
        if state.request.source != source || state.request.pin.is_some() {
            state.request.source = source;
            state.request.pin = None;
            state.selection_changed(true);
        }
        state.request.events |= MANUAL;
        self.shared.wake.notify_one();
    }

    #[allow(dead_code)] // Standalone artwork probes use set_source.
    pub fn configure(&self, source: &str, policy: &MediaPolicy) {
        let source = Source::parse(source);
        let mut state = self.shared.lock();
        let source_changed = state.request.source != source;
        if !source_changed && *state.request.policy == *policy {
            return;
        }
        if source_changed {
            state.request.source = source;
            state.request.pin = None;
        }
        state.request.policy = Arc::new(policy.clone());
        state.selection_changed(source_changed);
        self.shared.wake.notify_one();
    }

    /// A cached list. Each ID is valid only for the lifetime of its listed session.
    #[allow(dead_code)] // Standalone artwork probes do not present a session menu.
    pub fn sessions(&self) -> Vec<SessionInfo> {
        let Ok(state) = self.shared.state.try_lock() else {
            return Vec::new();
        };
        if state
            .sessions_at
            .is_none_or(|time| time.elapsed() >= EXPIRE)
        {
            return Vec::new();
        }
        let cached = state.sessions.clone();
        let pin = state.request.pin;
        drop(state);
        let mut sessions = cached.to_vec();
        for session in &mut sessions {
            session.pinned = pin == Some(session.id);
        }
        sessions
    }

    #[allow(dead_code)] // Standalone artwork probes use fixed sources.
    pub fn pin(&self, id: Option<u64>) {
        let mut state = self.shared.lock();
        if id == state.request.pin
            || id.is_some_and(|id| {
                state
                    .sessions_at
                    .is_none_or(|time| time.elapsed() >= EXPIRE)
                    || !state.sessions.iter().any(|session| session.id == id)
            })
        {
            return;
        }
        state.request.pin = id;
        state.selection_changed(true);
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
        if !$shared.pause($request, Duration::ZERO, $interrupt) {
            return None;
        }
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
        let result = $shared
            .pause($request, Duration::ZERO, $interrupt)
            .then(|| op.GetResults());
        let _ = op.Close();
        result?.ok()?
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
            monitor = Monitor::connect(&shared, &request);
        }
        if let Some(next) = monitor.as_mut().and_then(|m| m.update(&shared, &request)) {
            deadline = next;
            // Coalesce bursts from browsers without delaying shutdown.
            shared.pause(&request, Duration::from_millis(35), 0);
        } else {
            if shared.publish_sessions(&request, Arc::default(), true) {
                shared.publish(&request, Snapshot::default());
                monitor = None;
                shared.pause(&request, TICK, MANUAL);
            }
            deadline = Instant::now();
        }
    }
}

struct Monitor {
    manager: Manager,
    current: Option<i64>,
    sessions: Option<i64>,
    tracked: Vec<(usize, Tracked)>,
    selected: Option<Selected>,
    sticky: Option<u64>,
    title_read: Option<TitleRead>,
    scan_at: Instant,
    tick_at: Option<Instant>,
}

impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(token) = self.sessions {
            let _ = self.manager.RemoveSessionsChanged(token);
        }
        if let Some(token) = self.current {
            let _ = self.manager.RemoveCurrentSessionChanged(token);
        }
    }
}

struct Choice {
    id: u64,
    session: Session,
    app: String,
    playing: bool,
    rate: f64,
}

struct Tracked {
    session: Session,
    // Keep the canonical IUnknown alive while using its address as a lookup key.
    _identity: IUnknown,
    id: u64,
    app: Option<(String, String)>,
    status: Option<Status>,
    playback: Option<i64>,
    duplicate: bool,
    title: String,
    title_at: Instant,
}

impl Drop for Tracked {
    fn drop(&mut self) {
        if let Some(token) = self.playback {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
    }
}

impl Tracked {
    fn scan(&mut self, shared: &Arc<Shared>) -> Option<PlaybackInfo> {
        if self.playback.is_none() {
            self.playback = self.session.PlaybackInfoChanged(&shared.handler(SCAN)).ok();
        }
        if self.app.is_none() {
            self.app = self.session.SourceAppUserModelId().ok().map(|id| {
                let app = id.to_string_lossy();
                let normalized = app.to_ascii_lowercase();
                (app, normalized)
            });
        }
        let info = self.session.GetPlaybackInfo().ok();
        self.status = info.as_ref().and_then(|info| info.PlaybackStatus().ok());
        info
    }

    fn listed(&self) -> bool {
        self.app.is_some() && self.status.is_none_or(|status| !inactive(status))
    }
}

// Keep IDs and per-session state through reordering, and deduplicate interfaces
// for the same object. Entries absent from the new list are dropped.
fn reconcile_sessions<T, S>(
    previous: Vec<(usize, T)>,
    discovered: impl IntoIterator<Item = (usize, S)>,
    mut new: impl FnMut(S) -> T,
) -> Vec<(usize, T)> {
    let mut old: HashMap<_, _> = previous.into_iter().collect();
    let mut seen = HashSet::new();
    discovered
        .into_iter()
        .filter(|(key, _)| seen.insert(*key))
        .map(|(key, session)| {
            let entry = old.remove(&key).unwrap_or_else(|| new(session));
            (key, entry)
        })
        .collect()
}

struct Candidate<'a> {
    id: u64,
    app: &'a str,
    status: Status,
    current: bool,
}

fn choose_session<'a>(
    request: &Request,
    sticky: Option<u64>,
    candidates: impl IntoIterator<Item = Option<Candidate<'a>>>,
) -> Option<usize> {
    candidates
        .into_iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            let Candidate {
                id,
                app,
                status,
                current,
            } = candidate?;
            if inactive(status) {
                return None;
            }
            let pinned = request.pin == Some(id);
            let rank = request.source.rank(app, status, current, &request.policy);
            let sticky = request.source == Source::Auto
                && request.policy.sticky
                && sticky == Some(id)
                && rank.is_some();
            let rank = if pinned { (false, 0, false) } else { rank? };
            Some(((pinned, sticky, rank, std::cmp::Reverse(index)), index))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, index)| index)
}

// A separate, non-waiting read for an unselected duplicate. The closure keeps
// the projected async-operation type inferred, as with complete! above.
struct TitleRead {
    id: u64,
    deadline: Instant,
    step: Box<dyn FnMut(bool) -> Poll<Option<String>>>,
    finished: bool,
}

impl TitleRead {
    fn start(entry: &Tracked, now: Instant) -> Option<Self> {
        let op = entry.session.TryGetMediaPropertiesAsync().ok()?;
        Some(Self {
            id: entry.id,
            deadline: now + IO_TIMEOUT,
            step: Box::new(move |cancel| {
                if op.Status().is_ok_and(|status| status.0 == 0) {
                    if cancel {
                        let _ = op.Cancel();
                        return Poll::Ready(None);
                    }
                    return Poll::Pending;
                }
                let title = if cancel {
                    None
                } else {
                    op.GetResults()
                        .and_then(|props| props.Title())
                        .ok()
                        .map(|title| title.to_string_lossy())
                };
                let _ = op.Close();
                Poll::Ready(title)
            }),
            finished: false,
        })
    }

    fn poll(&mut self, now: Instant) -> Poll<Option<String>> {
        let result = (self.step)(now >= self.deadline);
        self.finished = result.is_ready();
        result
    }
}

impl Drop for TitleRead {
    fn drop(&mut self) {
        if !self.finished {
            let _ = (self.step)(true);
        }
    }
}

impl Monitor {
    fn connect(shared: &Arc<Shared>, request: &Request) -> Option<Self> {
        let manager = complete!(shared, request, Manager::RequestAsync());
        Some(Self {
            current: None,
            sessions: None,
            manager,
            tracked: Vec::new(),
            selected: None,
            sticky: None,
            title_read: None,
            scan_at: Instant::now(),
            tick_at: None,
        })
    }

    fn scan(&mut self, shared: &Arc<Shared>, request: &Request) -> Option<()> {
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
        let current = self
            .manager
            .GetCurrentSession()
            .and_then(|session| session.cast::<IUnknown>())
            .ok();
        let list = self.manager.GetSessions().ok()?;
        let size = list.Size().ok()?;
        let discovered = (0..size).filter_map(|index| {
            let session = list.GetAt(index).ok()?;
            let identity = session.cast::<IUnknown>().ok()?;
            Some((identity.as_raw() as usize, (session, identity)))
        });
        self.tracked = reconcile_sessions(
            std::mem::take(&mut self.tracked),
            discovered,
            |(session, identity)| Tracked {
                session,
                _identity: identity,
                id: shared.next_id.fetch_add(1, Ordering::Relaxed),
                app: None,
                status: None,
                playback: None,
                duplicate: false,
                title: String::new(),
                title_at: Instant::now(),
            },
        );
        let playback: Vec<_> = self
            .tracked
            .iter_mut()
            .map(|(_, entry)| entry.scan(shared))
            .collect();
        let choice = choose_session(
            request,
            self.sticky,
            self.tracked.iter().map(|(key, entry)| {
                Some(Candidate {
                    id: entry.id,
                    app: &entry.app.as_ref()?.1,
                    status: entry.status?,
                    current: current
                        .as_ref()
                        .is_some_and(|id| id.as_raw() as usize == *key),
                })
            }),
        )
        .map(|index| {
            let entry = &self.tracked[index].1;
            Choice {
                id: entry.id,
                session: entry.session.clone(),
                app: entry.app.as_ref().unwrap().0.clone(),
                playing: entry.status == Some(Status::Playing),
                rate: playback[index]
                    .as_ref()
                    .and_then(|info| info.PlaybackRate().and_then(|v| v.Value()).ok())
                    .unwrap_or(1.0),
            }
        });
        let pin = request.pin.filter(|&id| {
            self.tracked
                .iter()
                .any(|(_, entry)| entry.id == id && entry.listed())
        });
        let selected_id = choice.as_ref().map(|choice| choice.id);
        self.update_duplicates();
        if !self.publish_sessions(shared, request, selected_id, pin != request.pin) {
            return Some(());
        }

        self.sticky = choice.as_ref().and_then(|choice| {
            (pin.is_none()
                && request.source == Source::Auto
                && (choice.playing || self.sticky == selected_id))
                .then_some(choice.id)
        });
        match (self.selected.as_mut(), choice) {
            (Some(old), Some(new)) if old.choice.id == new.id => old.choice = new,
            (_, new) => self.selected = new.map(Selected::new),
        }
        if let Some(selected) = &mut self.selected {
            selected.subscribe(shared);
        }
        Some(())
    }

    fn update_duplicates(&mut self) {
        let mut seen = HashSet::new();
        let mut duplicates = HashSet::new();
        for (_, entry) in &self.tracked {
            if let Some((_, app)) = &entry.app
                && entry.listed()
                && !seen.insert(app.clone())
            {
                duplicates.insert(app.clone());
            }
        }
        for (_, entry) in &mut self.tracked {
            entry.duplicate = entry.listed()
                && entry
                    .app
                    .as_ref()
                    .is_some_and(|(_, app)| duplicates.contains(app));
        }
    }

    fn publish_sessions(
        &self,
        shared: &Shared,
        request: &Request,
        selected: Option<u64>,
        clear_pin: bool,
    ) -> bool {
        let sessions = self
            .tracked
            .iter()
            .filter(|(_, entry)| entry.listed())
            .map(|(_, entry)| {
                let selected = selected == Some(entry.id);
                SessionInfo {
                    id: entry.id,
                    app: entry.app.as_ref().unwrap().0.clone(),
                    title: if selected || entry.duplicate {
                        entry.title.clone()
                    } else {
                        String::new()
                    },
                    playing: entry.status == Some(Status::Playing),
                    selected,
                    pinned: false, // Read with the latest requested pin in sessions().
                }
            })
            .collect();
        shared.publish_sessions(request, sessions, clear_pin)
    }

    fn update_titles(
        &mut self,
        shared: &Shared,
        request: &Request,
        selected: Option<u64>,
    ) -> Option<Instant> {
        let now = Instant::now();
        let eligible = |entry: &Tracked| entry.duplicate && selected != Some(entry.id);
        if let Some(read) = &mut self.title_read {
            if let Some((_, entry)) = self
                .tracked
                .iter_mut()
                .find(|(_, entry)| entry.id == read.id && eligible(entry))
            {
                match read.poll(now) {
                    Poll::Pending => return Some((now + TITLE_POLL).min(read.deadline)),
                    Poll::Ready(Some(title)) if title != entry.title => {
                        entry.title = title;
                        self.publish_sessions(shared, request, selected, false);
                    }
                    Poll::Ready(_) => {}
                }
            }
            self.title_read = None;
        }
        let (_, entry) = self
            .tracked
            .iter_mut()
            .filter(|(_, entry)| eligible(entry))
            .min_by_key(|(_, entry)| entry.title_at)?;
        if entry.title_at > now {
            return Some(entry.title_at);
        }
        entry.title_at = now + TITLE_REFRESH;
        self.title_read = TitleRead::start(entry, now);
        Some(now + TITLE_POLL)
    }

    fn update(&mut self, shared: &Arc<Shared>, request: &Request) -> Option<Instant> {
        let scan = Instant::now() >= self.scan_at || request.events & (SCAN | MANUAL) != 0;
        if scan {
            self.scan(shared, request)?;
            self.scan_at = Instant::now()
                + if self.selected.is_none()
                    && self.sessions.is_some()
                    && self.current.is_some()
                    && self.tracked.is_empty()
                {
                    IDLE_RESCAN
                } else {
                    RESCAN
                };
        }
        if !shared.pause(request, Duration::ZERO, 0) {
            return Some(Instant::now());
        }
        let selected_id = self.selected.as_ref().map(|s| s.choice.id);
        if let Some(selected) = &mut self.selected {
            let now = Instant::now();
            if scan
                || request.events & (MEDIA | CLOCK) != 0
                || self.tick_at.is_some_and(|time| now >= time)
                || selected.retry.at.is_some_and(|time| now >= time)
            {
                let art = match selected.update(shared, request, scan) {
                    Some(art) => art,
                    None if shared.pause(request, Duration::ZERO, SCAN | MEDIA) => {
                        selected.snapshot = Snapshot::default();
                        selected.retry = ArtRetry::default();
                        shared.publish(request, Snapshot::default());
                        None
                    }
                    None => return Some(Instant::now()),
                };
                if let Some((_, entry)) = self
                    .tracked
                    .iter_mut()
                    .find(|(_, e)| Some(e.id) == selected_id)
                    && entry.title != selected.snapshot.title
                {
                    entry.title.clone_from(&selected.snapshot.title);
                    self.publish_sessions(shared, request, selected_id, false);
                }
                if let Some(props) = art {
                    self.selected
                        .as_mut()
                        .unwrap()
                        .update_art(shared, request, props);
                }
                self.tick_at = self
                    .selected
                    .as_ref()
                    .filter(|s| s.choice.playing)
                    .map(|_| Instant::now() + TICK);
            }
        } else {
            self.tick_at = None;
            if scan {
                shared.publish(request, Snapshot::default());
            }
        }
        let title_at = if shared.pause(request, Duration::ZERO, SCAN | MEDIA | MANUAL) {
            self.update_titles(shared, request, selected_id)
        } else {
            None
        };
        let retry_at = self.selected.as_ref().and_then(|s| s.retry.at);
        Some(
            [self.tick_at, retry_at, title_at]
                .into_iter()
                .flatten()
                .fold(self.scan_at, Instant::min),
        )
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

    fn update(
        &mut self,
        shared: &Shared,
        request: &Request,
        scan: bool,
    ) -> Option<Option<MediaProperties>> {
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
        let mut art = None;
        if scan || media_changed || retry || duration_changed(self.snapshot.duration, duration) {
            let props = complete!(
                shared,
                request,
                choice.session.TryGetMediaPropertiesAsync(),
                SCAN | MEDIA
            );
            next.source = choice.app.clone();
            next.title = props.Title().unwrap_or_default().to_string_lossy();
            next.artist = props.Artist().unwrap_or_default().to_string_lossy();
            next.album = props.AlbumTitle().unwrap_or_default().to_string_lossy();
            if !next.has_media() {
                self.snapshot = Snapshot::default();
                self.retry = ArtRetry::default();
                shared.publish(request, Snapshot::default());
                return Some(None);
            }
            let changed = !same_track(&next, &self.snapshot);
            if changed {
                next.art = None;
                self.retry = ArtRetry::default();
            }
            if changed || media_changed || retry || request.events & MANUAL != 0 {
                art = Some(props);
            }
        }
        if !next.has_media() {
            next = Snapshot::default();
        }
        shared.publish(request, next.clone());
        self.snapshot = next;
        Some(art)
    }

    fn update_art(&mut self, shared: &Shared, request: &Request, props: MediaProperties) {
        let art = props
            .Thumbnail()
            .ok()
            .and_then(|reference| thumbnail(shared, request, &reference));
        if shared.pause(request, Duration::ZERO, SCAN | MEDIA) {
            self.retry
                .accept(&mut self.snapshot.art, art.as_deref(), Instant::now());
            shared.publish(request, self.snapshot.clone());
        } else if self.retry.at.is_none() {
            // The next scan may still select this track. Give its cover
            // another chance without counting the interrupted read as a failure.
            self.retry.at = Some(Instant::now());
        }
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
    request: &Request,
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
