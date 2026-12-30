//! An active game can change presentation only. Never save its temporary
//! settings over the user's base profile, even when a game is closed abruptly.
use music_overlay::{
    config::{BUILTINS, Settings, Store},
    foreground::Foreground,
};
use std::time::Instant;
use windows_sys::Win32::Graphics::Gdi::HMONITOR;

#[derive(Debug, PartialEq, Eq)]
pub enum ProfileChange {
    Switch,
    Refresh,
    Reposition,
}

#[derive(Default)]
pub struct Profiles {
    foreground: Foreground,
    active: Option<String>,
    overlay: Option<Settings>,
    monitor: Option<HMONITOR>,
    refresh: bool,
}

impl Profiles {
    pub fn invalidate(&mut self) {
        self.foreground.reset();
        self.refresh = true;
    }

    pub fn poll(&mut self, store: &Store, now: Instant) -> Option<ProfileChange> {
        let target =
            self.foreground
                .poll(store.game_auto, &store.game_rules, &store.game_follow, now);
        let change = if target == self.active.as_deref() && !self.refresh {
            None
        } else {
            let target = target.map(str::to_owned);
            self.select(store, target)
        };
        self.update_monitor(self.foreground.monitor(), change)
    }

    fn update_monitor(
        &mut self,
        monitor: Option<HMONITOR>,
        change: Option<ProfileChange>,
    ) -> Option<ProfileChange> {
        let next = monitor.filter(|_| self.overlay().is_some_and(|s| s.corner != "free"));
        let moved = self.monitor != next;
        self.monitor = next;
        change.or_else(|| moved.then_some(ProfileChange::Reposition))
    }

    pub fn monitor(&self) -> Option<HMONITOR> {
        self.monitor
    }

    fn select(&mut self, store: &Store, target: Option<String>) -> Option<ProfileChange> {
        let refreshed = std::mem::take(&mut self.refresh);
        let old = self.active.take();
        self.overlay = target.as_deref().and_then(|name| {
            if name.is_empty() {
                return None;
            }
            let mut profile = if BUILTINS.contains(&name) {
                store.active.preset(name)
            } else {
                store.custom.get(name)?.clone()
            };
            profile.language.clone_from(&store.active.language);
            profile.source.clone_from(&store.active.source);
            Some(profile)
        });
        self.active = target.filter(|name| name.is_empty() || self.overlay.is_some());
        if self.active != old {
            Some(ProfileChange::Switch)
        } else {
            refreshed.then_some(ProfileChange::Refresh)
        }
    }

    pub fn name(&self) -> Option<&str> {
        self.active.as_deref()
    }
    pub fn hidden(&self) -> bool {
        self.name() == Some("")
    }
    pub fn overlay(&self) -> Option<&Settings> {
        self.overlay.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_the_same_game_only_repositions_and_exiting_restores_the_base() {
        let mut store = Store::default();
        store.active.corner = "free".into();
        store.active.x = -1280;
        let mut profiles = Profiles::default();
        let a = Some(1usize as HMONITOR);
        let b = Some(2usize as HMONITOR);
        let initial = profiles.select(&store, Some("Gaming".into()));
        assert_eq!(
            profiles.update_monitor(a, initial),
            Some(ProfileChange::Switch)
        );
        for target in [b, a, None, b] {
            assert_eq!(
                profiles.update_monitor(target, None),
                Some(ProfileChange::Reposition)
            );
            assert_eq!(profiles.update_monitor(target, None), None);
            assert_eq!(profiles.monitor(), target);
            assert_eq!(profiles.name(), Some("Gaming"));
        }
        let exit = profiles.select(&store, None);
        assert_eq!(
            profiles.update_monitor(b, exit),
            Some(ProfileChange::Switch)
        );
        assert!(profiles.monitor().is_none());
        assert_eq!(store.active.x, -1280);
    }

    #[test]
    fn updating_a_named_preset_reapplies_input_flags_without_changing_its_key() {
        let mut store = Store::default();
        store.save_preset("my game", Settings::default());
        let mut p = Profiles::default();
        assert_eq!(
            p.select(&store, Some("my game".into())),
            Some(ProfileChange::Switch)
        );
        assert!(!p.overlay().unwrap().click_through);
        store.save_preset(
            "my game",
            Settings {
                click_through: true,
                ..Settings::default()
            },
        );
        p.invalidate();
        assert_eq!(
            p.select(&store, Some("my game".into())),
            Some(ProfileChange::Refresh)
        );
        assert!(p.overlay().unwrap().click_through);
        assert_eq!(p.poll(&store, Instant::now()), Some(ProfileChange::Switch));
        assert!(p.overlay().is_none());
    }

    #[test]
    fn game_to_hidden_to_desktop_preserves_base_source_and_position() {
        let mut store = Store::default();
        store.active.source = "chrome".into();
        store.active.corner = "free".into();
        store.active.x = -1900;
        let custom = Settings {
            language: "en".into(),
            source: "spotify".into(),
            width: 654,
            ..Settings::default()
        };
        store.save_preset("Custom", custom);
        let original = store.clone();
        let mut profiles = Profiles::default();
        assert_eq!(
            profiles.select(&store, Some("Gaming".into())),
            Some(ProfileChange::Switch)
        );
        assert!(profiles.overlay().unwrap().click_through);
        assert_eq!(
            profiles.select(&store, Some("Custom".into())),
            Some(ProfileChange::Switch)
        );
        let cfg = profiles.overlay().unwrap();
        assert_eq!(
            (cfg.source.as_str(), cfg.language.as_str(), cfg.width),
            ("chrome", "ko", 654)
        );
        assert_eq!(
            profiles.select(&store, Some(String::new())),
            Some(ProfileChange::Switch)
        );
        assert!(profiles.hidden());
        assert!(profiles.overlay().is_none());
        assert_eq!(profiles.select(&store, None), Some(ProfileChange::Switch));
        assert!(!profiles.hidden());
        assert_eq!(store, original);
        assert!(profiles.overlay().is_none());
        assert_eq!(profiles.select(&store, Some("deleted".into())), None);
        assert!(profiles.name().is_none());
    }
}
