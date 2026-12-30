//! Presentation rules. A user's explicit mute survives a track change.
//! The reveal deadline is separate from pause/resume and cover updates.
use super::media::Snapshot;
use music_overlay::config::Settings;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Visibility {
    Shown,
    Muted,
    NoMedia,
    Paused,
    Waiting,
    Expired,
}

#[derive(Default)]
pub struct Playback {
    pub track: Snapshot,
    pub muted: bool,
    pub changed: Option<Instant>,
    sampled: Option<Instant>,
    reveal: Option<Instant>,
    in_profile: bool,
    profile_reveal: Option<Instant>,
    announced: bool,
}

pub fn has_media(s: &Snapshot) -> bool {
    !(s.title.is_empty() && s.album.is_empty() && s.artist.is_empty())
}

impl Playback {
    pub fn sample(&mut self, next: Snapshot, now: Instant) {
        let prev = &self.track;
        let new_track = prev.source != next.source
            || prev.title != next.title
            || prev.artist != next.artist
            || (!prev.album.is_empty() && !next.album.is_empty() && prev.album != next.album);
        if new_track || !has_media(&next) {
            self.changed = Some(now);
            self.reveal = None;
            self.profile_reveal = None;
            self.announced = false;
        }
        if has_media(&next) && next.playing && !self.announced {
            self.announced = true;
            self.reveal = Some(now);
            self.changed = Some(now);
        }
        self.track = next;
        self.sampled = Some(now);
    }
    pub fn position(&self, now: Instant) -> f64 {
        let t = &self.track;
        let drift = if t.playing {
            self.sampled
                .map_or(0., |s| now.saturating_duration_since(s).as_secs_f64())
        } else {
            0.
        };
        let rate = if t.rate.is_finite() && t.rate > 0. {
            t.rate
        } else {
            1.
        };
        let position = (t.position + drift * rate).max(0.);
        if t.duration > 0. {
            position.min(t.duration)
        } else {
            position
        }
    }
    pub fn visible(&self, s: &Settings, now: Instant) -> bool {
        self.visibility(s, now) == Visibility::Shown
    }
    pub fn visibility(&self, s: &Settings, now: Instant) -> Visibility {
        if self.muted {
            return Visibility::Muted;
        }
        if !has_media(&self.track)
            && (s.display != "always" || (s.hide_idle && !self.track.playing))
        {
            return Visibility::NoMedia;
        }
        if s.hide_idle && !self.track.playing {
            return Visibility::Paused;
        }
        if s.display == "always" {
            return Visibility::Shown;
        }
        match self.profile_reveal.or(self.reveal) {
            None => Visibility::Waiting,
            Some(t) if now.saturating_duration_since(t) < Duration::from_secs(s.seconds.into()) => {
                Visibility::Shown
            }
            Some(_) => Visibility::Expired,
        }
    }
    pub fn toggle(&mut self, s: &Settings, now: Instant) {
        self.set_visible(!self.visible(s, now), now);
    }
    pub fn set_visible(&mut self, show: bool, now: Instant) {
        self.muted = !show;
        if show {
            if self.in_profile {
                self.profile_reveal = Some(now);
            } else {
                self.reveal = Some(now);
            }
            self.changed = Some(now);
        }
    }
    // Profile notifications must never extend the desktop's track deadline.
    #[allow(dead_code)]
    pub fn switch_profile(&mut self, active: bool, now: Instant) {
        self.in_profile = active;
        self.profile_reveal = None;
        if active && !self.muted && self.track.playing && has_media(&self.track) {
            self.profile_reveal = Some(now);
            self.changed = Some(now);
        }
    }
    pub fn elapsed(&self, now: Instant) -> u64 {
        self.changed.map_or(1000, |at| {
            now.saturating_duration_since(at).as_millis() as u64
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(name: &str) -> Snapshot {
        Snapshot {
            title: name.into(),
            playing: true,
            position: 1.,
            duration: 4.,
            ..Default::default()
        }
    }
    #[test]
    fn entering_a_game_reveals_once_and_respects_manual_hide() {
        let mut p = Playback::default();
        let cfg = Settings::default().preset("Gaming");
        let t = Instant::now();
        p.sample(song("A"), t);
        let later = t + Duration::from_secs(8);
        assert!(!p.visible(&cfg, later));
        p.switch_profile(true, later);
        assert!(p.visible(&cfg, later));
        assert!(!p.visible(&cfg, later + Duration::from_secs(5)));
        p.toggle(&cfg, later);
        p.switch_profile(true, later);
        assert!(!p.visible(&cfg, later));
    }

    #[test]
    fn restoring_desktop_preserves_original_track_deadline() {
        let mut p = Playback::default();
        let game = Settings::default().preset("Gaming");
        let base = Settings {
            seconds: 60,
            ..game.clone()
        };
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        p.sample(song("A"), start);
        p.switch_profile(true, at(40));
        p.switch_profile(false, at(46));
        assert!(p.visible(&base, at(59)));
        assert!(!p.visible(&base, at(60)));
        p.switch_profile(true, at(61));
        assert!(p.visible(&game, at(61)));
        assert!(!p.visible(&game, at(67)));
        p.switch_profile(false, at(67));
        assert!(!p.visible(&base, at(67)));
        p.switch_profile(true, at(70));
        p.sample(song("B"), at(72));
        p.switch_profile(false, at(80));
        assert!(p.visible(&base, at(131)));
        assert!(!p.visible(&base, at(132)));
    }

    #[test]
    fn explicit_menu_hide_after_timeout_stays_hidden_until_show() {
        let game = Settings::default().preset("Gaming");
        let mut p = Playback::default();
        let now = Instant::now();
        let later = now + Duration::from_secs(6);
        p.sample(song("A"), now);
        assert!(p.visible(&game, now));
        assert!(!p.visible(&game, later));
        p.set_visible(false, later);
        p.sample(song("B"), later);
        p.switch_profile(true, later);
        assert!(!p.visible(&game, later));
        let shown = later + Duration::from_secs(10);
        p.set_visible(true, shown);
        assert!(p.visible(&game, shown));
        p.switch_profile(false, shown);
        assert!(!p.visible(&game, shown));
    }

    #[test]
    fn clock_between_samples_honours_rate_pause_and_end() {
        let mut p = Playback::default();
        let now = Instant::now();
        for (rate, playing, expected) in [
            (0.5, true, 1.5),
            (2., true, 3.),
            (5., true, 4.),
            (2., false, 1.),
            (0., true, 2.),
        ] {
            p.sample(
                Snapshot {
                    rate,
                    playing,
                    ..song("x")
                },
                now,
            );
            assert_eq!(p.position(now + Duration::from_secs(1)), expected);
        }
    }

    #[test]
    fn deadline_is_not_reset_by_art_or_timeline() {
        let mut p = Playback::default();
        let t = Instant::now();
        let s = Settings {
            seconds: 1,
            ..Settings::default().preset("Gaming")
        };
        let mut song = song("A");
        p.sample(song.clone(), t);
        assert!(p.visible(&s, t));
        song.art = Some(image::RgbaImage::new(2, 2).into());
        song.duration = 8.;
        p.sample(song, t + Duration::from_millis(750));
        assert!(!p.visible(&s, t + Duration::from_secs(1)));
    }
    #[test]
    fn explicit_hide_survives_change_until_toggled() {
        let mut p = Playback::default();
        let t = Instant::now();
        let s = Settings::default().preset("Gaming");
        p.sample(song("A"), t);
        p.toggle(&s, t);
        p.sample(song("B"), t);
        assert!(!p.visible(&s, t));
        p.toggle(&s, t);
        assert!(p.visible(&s, t));
        p.sample(Snapshot::default(), t);
        assert!(!p.visible(&s, t));
        p.sample(song("B"), t);
        assert!(p.visible(&s, t));
    }
    #[test]
    fn paused_selection_waits_and_clock_is_clamped() {
        let mut p = Playback::default();
        let t = Instant::now();
        let s = Settings::default().preset("Gaming");
        let mut a = song("A");
        a.playing = false;
        p.sample(a, t);
        assert!(!p.visible(&s, t));
        assert_eq!(p.position(t + Duration::from_secs(1)), 1.);
        p.sample(song("A"), t);
        assert!(p.visible(&s, t));
        assert_eq!(p.position(t + Duration::from_secs(8)), 4.);
    }
}
