use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: String, // ko, en
    pub source: String,   // auto, current, spotify, chrome, edge
    pub display: String,  // always, on_change
    pub seconds: u32,
    pub click_through: bool,
    pub locked: bool,
    pub hide_idle: bool,
    pub corner: String, // tl, tr, bl, br, free
    pub margin: i32,
    pub x: i32,
    pub y: i32,
    pub show_art: bool,
    pub show_title: bool,
    pub show_details: bool,
    pub show_time: bool,
    pub show_progress: bool,
    pub width: i32,   // 180..760 text width in logical px
    pub opacity: u32, // 0..100 background percentage
    pub font: String,
    pub align: String,    // left, center, right
    pub title_size: i32,  // 9..32
    pub detail_size: i32, // 8..28
    pub meta_size: i32,   // 8..24
    pub title_color: u32, // 0xRRGGBB
    pub detail_color: u32,
    pub meta_color: u32,
    pub outline_half_px: u32, // 0..6, in half-pixel steps
    pub outline_auto: bool,
    pub outline_color: u32,
    pub shadow_enabled: bool,
    pub shadow_color: u32,
    pub shadow_opacity: u32,
    pub shadow_distance: i32,
    pub accent: u32,
    pub auto_accent: bool,
    pub scroll: bool,
    pub animate: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "ko".into(),
            source: "auto".into(),
            display: "always".into(),
            seconds: 6,
            click_through: false,
            locked: false,
            hide_idle: false,
            corner: "tl".into(),
            margin: 32,
            x: 80,
            y: 80,
            show_art: true,
            show_title: true,
            show_details: true,
            show_time: true,
            show_progress: true,
            width: 300,
            opacity: 92,
            font: "Segoe UI".into(),
            align: "left".into(),
            title_size: 16,
            detail_size: 13,
            meta_size: 11,
            title_color: 0xf4f6fa,
            detail_color: 0xbfc6d3,
            meta_color: 0x99a4b5,
            outline_half_px: 3,
            outline_auto: true,
            outline_color: 0,
            shadow_enabled: false,
            shadow_color: 0,
            shadow_opacity: 65,
            shadow_distance: 2,
            accent: 0xfcd535,
            auto_accent: false,
            scroll: false,
            animate: false,
        }
    }
}

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

pub const BUILTINS: [&str; 3] = ["Gaming", "Desktop", "Minimal"];

impl Settings {
    pub fn normalized(mut self) -> Self {
        if !matches!(
            self.source.as_str(),
            "spotify" | "chrome" | "edge" | "current" | "auto"
        ) {
            self.source = "auto".into()
        }
        if self.display != "on_change" {
            self.display = "always".into()
        }
        if self.language != "en" {
            self.language = "ko".into()
        }
        if !matches!(self.align.as_str(), "left" | "center" | "right") {
            self.align = "left".into()
        }
        if !matches!(self.corner.as_str(), "tl" | "tr" | "bl" | "br" | "free") {
            self.corner = "tl".into()
        }
        self.seconds = self.seconds.clamp(1, 60);
        self.margin = self.margin.clamp(0, 300);
        self.x = self.x.clamp(-100_000, 100_000);
        self.y = self.y.clamp(-100_000, 100_000);
        self.opacity = self.opacity.min(100);
        self.width = self.width.clamp(180, 760);
        self.title_size = self.title_size.clamp(9, 32);
        self.detail_size = self.detail_size.clamp(8, 28);
        self.meta_size = self.meta_size.clamp(8, 24);
        self.outline_half_px = self.outline_half_px.min(6);
        self.shadow_opacity = self.shadow_opacity.min(100);
        self.shadow_distance = self.shadow_distance.clamp(1, 6);
        if self.font.trim().is_empty()
            || self.font.contains('\0')
            || self.font.encode_utf16().count() > 31
        {
            self.font = Self::default().font;
        }
        for color in [
            &mut self.title_color,
            &mut self.detail_color,
            &mut self.meta_color,
            &mut self.outline_color,
            &mut self.shadow_color,
            &mut self.accent,
        ] {
            *color &= 0xffffff;
        }
        if !(self.show_art
            || self.show_title
            || self.show_details
            || self.show_time
            || self.show_progress)
        {
            self.show_title = true;
        }
        self
    }

    /// Preserve language and playback choice when switching a visual profile.
    pub fn preset(&self, name: &str) -> Self {
        let mut s = Self {
            source: self.source.clone(),
            language: self.language.clone(),
            ..Self::default()
        };
        match name {
            "Gaming" => {
                s.display = "on_change".into();
                s.seconds = 5;
                s.corner = "tr".into();
                s.margin = 24;
                s.click_through = true;
                s.locked = true;
                s.hide_idle = true;
                s.width = 240;
                s.opacity = 0;
                s.title_color = 0xffffff;
                s.show_time = false;
                s.show_progress = false;
                s.auto_accent = true;
                s.animate = true;
            }
            "Minimal" => {
                s.width = 210;
                s.show_time = false;
                s.show_progress = false;
                s.show_details = false;
                s.title_size = 14;
                s.opacity = 72;
                s.hide_idle = true;
            }
            _ => {}
        }
        s
    }

    pub fn tr<'a>(&self, ko: &'a str, en: &'a str) -> &'a str {
        if self.language == "ko" { ko } else { en }
    }

    fn legacy(json: &str) -> Option<Self> {
        let doc: serde_json::Value = serde_json::from_str(json).ok()?;
        let mut s = Self::default();
        let o = &doc["overlay"];
        if !o.is_object() {
            return None;
        }
        let media = &doc["media"];
        s.source = match media["selection_mode"].as_str() {
            Some("fixed") => media["preferred_source"].as_str().unwrap_or("auto"),
            Some("current") => "current",
            _ => "auto",
        }
        .to_string();
        if let (Some(x), Some(y)) = (doc["window"]["x"].as_i64(), doc["window"]["y"].as_i64()) {
            s.corner = "free".into();
            s.x = x as i32;
            s.y = y as i32;
        }
        macro_rules! option{
            ($($field:ident=$key:literal),*)=>{$(
                if let Ok(value)=serde_json::from_value(o[$key].clone()){s.$field=value;}
            )*};
        }
        option!(
            language = "language",
            display = "display_mode",
            seconds = "auto_hide_seconds",
            show_art = "show_album_art",
            show_title = "show_title",
            show_details = "show_details",
            show_time = "show_time",
            show_progress = "show_progress_bar",
            font = "font_family",
            title_size = "title_size",
            detail_size = "detail_size",
            meta_size = "meta_size",
            width = "text_width"
        );
        if let Some(v) = o["background_opacity"].as_f64() {
            s.opacity = (v * 100.).round() as u32;
        }
        for (target, key) in [
            (&mut s.title_color, "title_color"),
            (&mut s.detail_color, "detail_color"),
            (&mut s.meta_color, "meta_color"),
            (&mut s.accent, "accent_color"),
        ] {
            if let Some(v) = o[key]
                .as_str()
                .and_then(|v| v.strip_prefix('#'))
                .filter(|v| v.len() == 6)
                .and_then(|v| u32::from_str_radix(v, 16).ok())
            {
                *target = v
            }
        }
        Some(s.normalized())
    }
}

/// Selection rules are global, independent of the visual preset. These
/// contain app IDs only, never song titles, session handles or window titles.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct MediaPolicy {
    pub priority: Vec<String>,
    pub excluded: Vec<String>,
    pub sticky: bool,
}

impl Default for MediaPolicy {
    fn default() -> Self {
        Self {
            priority: vec!["spotify".into()],
            excluded: Vec::new(),
            sticky: false,
        }
    }
}

impl MediaPolicy {
    pub const APP_LIMIT: usize = 32;

    pub fn app_list(text: &str) -> Vec<String> {
        let mut result = Self::draft_app_list(text);
        result.truncate(Self::APP_LIMIT);
        result
    }

    /// Keep one extra distinct ID to detect overflow while editing. The
    /// dialog retains the original text until the user resolves the limit.
    pub fn draft_app_list(text: &str) -> Vec<String> {
        let mut result = Vec::new();
        for item in text.split([',', ';', '\n']) {
            let item = item.trim().to_ascii_lowercase();
            if !item.is_empty()
                && item.len() <= 512
                && !item.chars().any(char::is_control)
                && !result.contains(&item)
            {
                result.push(item);
            }
            if result.len() > Self::APP_LIMIT {
                break;
            }
        }
        result
    }
}

#[derive(Default, Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Store {
    pub active: Settings,
    pub shortcuts: crate::shortcut::Shortcuts,
    pub custom: BTreeMap<String, Settings>,
    pub media: MediaPolicy,
    pub game_auto: bool,
    pub game_rules: BTreeMap<String, String>,
}

fn allowed(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 64
        && !name.chars().any(char::is_control)
        && !BUILTINS.iter().any(|b| b.eq_ignore_ascii_case(name.trim()))
}

impl Store {
    pub fn normalize_rules(&mut self) {
        self.game_rules = std::mem::take(&mut self.game_rules)
            .into_iter()
            .filter(|(_, name)| {
                name.is_empty()
                    || BUILTINS.contains(&name.as_str())
                    || self.custom.contains_key(name)
            })
            .filter_map(|(exe, name)| Some((crate::foreground::normalize_exe(&exe)?, name)))
            .collect();
    }

    pub fn remove_preset(&mut self, name: &str) {
        if self.custom.remove(name).is_some() {
            self.game_rules.retain(|_, p| p != name);
        }
    }

    pub fn choices(&self) -> Vec<(String, Settings)> {
        BUILTINS
            .into_iter()
            .map(|n| (n.to_string(), self.active.preset(n)))
            .chain(self.custom.clone())
            .collect()
    }
    pub fn save_preset(&mut self, name: &str, value: Settings) -> bool {
        let name = name.trim();
        if !allowed(name) {
            return false;
        }
        self.custom.insert(name.to_string(), value.normalized());
        true
    }
    pub fn path() -> io::Result<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(|base| {
                PathBuf::from(base)
                    .join("Music Skin Overlay")
                    .join("native.json")
            })
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA"))
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(json) => {
                let mut store: Self = serde_json::from_str(&json)?;
                store.active = store.active.normalized();
                store.shortcuts.sanitize();
                store.media.priority = MediaPolicy::app_list(&store.media.priority.join(","));
                store.media.excluded = MediaPolicy::app_list(&store.media.excluded.join(","));
                store.custom.retain(|name, s| {
                    *s = std::mem::take(s).normalized();
                    allowed(name)
                });
                store.normalize_rules();
                Ok(store)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let legacy = path.with_file_name("settings.json");
                let active = fs::read_to_string(legacy)
                    .ok()
                    .and_then(|v| Settings::legacy(&v))
                    .unwrap_or_default();
                Ok(Self {
                    active,
                    ..Default::default()
                })
            }
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let bytes = serde_json::to_vec_pretty(self)?;
        let result = fs::write(&temp, bytes).and_then(|_| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate() {
        let s=Settings::legacy(r##"{"media":{"selection_mode":"fixed","preferred_source":"chrome"},
        "window":{"x":-480,"y":30},"overlay":{"language":"en","display_mode":"on_change","background_opacity":0.75,"show_album_art":false,"accent_color":"#ABCDEF"}}"##).unwrap();
        assert_eq!(s.source, "chrome");
        assert_eq!(s.x, -480);
        assert_eq!(s.opacity, 75);
        assert!(!s.show_art);
        assert_eq!(s.accent, 0xabcdef);
        assert_eq!(s.display, "on_change");
    }
    #[test]
    fn existing_transparent_cards_get_automatic_outlines_without_recolouring() {
        let old = r#"{"active":{"opacity":0,"title_color":987135,"font":"Arial Black"},
            "custom":{"old":{"opacity":0,"detail_color":16777215}}}"#;
        let store: Store = serde_json::from_str(old).unwrap();
        let s = store.active;
        assert_eq!((s.opacity, s.title_color), (0, 0x0f0fff));
        assert_eq!(s.font, "Arial Black");
        for profile in [&s, &store.custom["old"]] {
            assert!(profile.outline_auto && !profile.shadow_enabled);
            assert_eq!(profile.outline_half_px, 3);
        }
        let s = Settings {
            outline_half_px: 999,
            outline_color: 0xff224466,
            shadow_color: 0xffaabbcc,
            shadow_opacity: 300,
            shadow_distance: -1,
            ..s
        }
        .normalized();
        assert_eq!(
            (s.outline_half_px, s.shadow_opacity, s.shadow_distance),
            (6, 100, 1)
        );
        assert_eq!((s.outline_color, s.shadow_color), (0x224466, 0xaabbcc));
    }

    #[test]
    fn legacy_store_defaults_and_media_rules_roundtrip() {
        let mut store: Store = serde_json::from_str(r#"{"active":{"source":"edge"}}"#).unwrap();
        assert_eq!(store.media, MediaPolicy::default());
        store.media = MediaPolicy {
            sticky: true,
            priority: MediaPolicy::app_list("Chrome, spotify; CHROME, , package!Music"),
            excluded: MediaPolicy::app_list("Edge"),
        };
        assert_eq!(store.media.priority, ["chrome", "spotify", "package!music"]);
        let path = std::env::temp_dir().join(format!("music-rules-{}.json", std::process::id()));
        store.save(&path).unwrap();
        assert_eq!(Store::load(&path).unwrap(), store);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn game_rules_are_opt_in_and_pruned_with_their_preset() {
        let mut s: Store = serde_json::from_str(r#"{"active":{"width":321}}"#).unwrap();
        assert!(!s.game_auto && s.game_rules.is_empty());
        s.save_preset("Racing", Settings::default());
        s.game_auto = true;
        s.game_rules = BTreeMap::from([
            (r"C:\Games\RACE.EXE".into(), "Racing".into()),
            ("missing.exe".into(), "deleted".into()),
            ("invalid".into(), "Gaming".into()),
            ("hide.exe".into(), String::new()),
            ("main.exe".into(), "Gaming".into()),
        ]);
        s.normalize_rules();
        assert_eq!(s.game_rules.len(), 3);
        assert_eq!(s.game_rules["race.exe"], "Racing");
        s.remove_preset("Racing");
        assert_eq!(s.game_rules.len(), 2);
        assert!(s.game_rules["hide.exe"].is_empty());
        assert_eq!(s.active.width, 321);
        let path = std::env::temp_dir().join(format!("overlay-games-{}.json", std::process::id()));
        s.save(&path).unwrap();
        assert_eq!(Store::load(&path).unwrap(), s);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn guardrails() {
        let s = Settings {
            show_title: false,
            show_art: false,
            show_details: false,
            show_time: false,
            show_progress: false,
            seconds: 0,
            width: 9000,
            margin: -80,
            ..Default::default()
        }
        .normalized();
        assert!(s.show_title);
        assert_eq!((s.seconds, s.width, s.margin), (1, 760, 0));
    }
    #[test]
    fn profiles() {
        let mut store = Store::default();
        let s = store.active.preset("Gaming");
        assert!(s.click_through && s.locked && s.hide_idle);
        assert!(!store.save_preset("gaming", s.clone()));
        assert!(store.save_preset("레이싱", s.clone()));
        assert_eq!(store.choices().len(), 4);
        let path =
            std::env::temp_dir().join(format!("overlay-{}-profiles.json", std::process::id()));
        store.save(&path).unwrap();
        store.active = s;
        store.save(&path).unwrap();
        assert_eq!(Store::load(&path).unwrap(), store);
        fs::remove_file(path).unwrap();
    }
}
