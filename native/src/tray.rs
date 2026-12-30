//! Resolve tray hints from the same playback policy used by the card.
//! Only the menu-open path formats these strings. No new polling or media IO.
use crate::{
    media::SessionInfo,
    playback::{Playback, Visibility, has_media},
};
use music_overlay::config::Settings;
use std::time::Instant;

fn short(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(32).collect()
}

pub fn status(
    s: &Settings,
    playback: &Playback,
    rule: Option<&str>,
    previewing: bool,
    sessions: &[SessionInfo],
    pin: Option<u64>,
    now: Instant,
) -> [String; 2] {
    let tr = |ko, en| s.tr(ko, en);
    let session = sessions.iter().find(|row| match pin {
        Some(id) => row.id == id,
        None => row.selected,
    });
    let app = match session {
        Some(row) => short(&row.app),
        None if pin.is_none() => short(&playback.track.source),
        None => String::new(),
    };
    let source = if pin.is_some() {
        tr("고정", "Pinned")
    } else {
        match s.source.as_str() {
            "spotify" => "Spotify",
            "chrome" => "Chrome",
            "edge" => "Edge",
            "current" => "Windows",
            _ => tr("자동", "Auto"),
        }
    };
    let mode = match rule {
        _ if previewing => tr("설정 미리보기", "Preview").to_owned(),
        None => tr("기본 설정", "Base settings").to_owned(),
        Some("") => tr("게임 숨김", "Game hidden").to_owned(),
        Some(name) => format!("{} · {}", tr("게임 규칙", "Game rule"), short(name)),
    };
    let mut line = format!("{mode}  ·  {source}");
    if !app.is_empty() && !app.eq_ignore_ascii_case(source) {
        line.push_str(" → ");
        line.push_str(&app);
    }
    let has_track = has_media(&playback.track);
    let visibility = playback.visibility(s, now);
    let reason = if previewing {
        tr(
            "미리보기 중 · 설정 창을 벗어나면 복귀",
            "Previewing · switch away to resume",
        )
    } else if rule == Some("") {
        tr(
            "게임 규칙으로 숨김 · 게임별 자동 전환 끄기",
            "Hidden by game rule · turn off auto-switch",
        )
    } else if visibility == Visibility::Muted {
        tr(
            "직접 숨김 · 표시를 선택하세요",
            "Manually hidden · choose Show",
        )
    } else if pin.is_some() && (!has_track || session.is_none_or(|row| !row.selected)) {
        tr(
            "고정 세션 대기 · 세션 고정 → 고정 해제",
            "Waiting for pin · Pin session → Follow source",
        )
    } else if !has_track {
        if session.is_some() {
            tr(
                "곡 정보 대기 · 새로고침을 시도하세요",
                "Waiting for track · try Refresh",
            )
        } else if sessions.is_empty() {
            tr(
                "세션 없음 · 플레이어에서 재생하세요",
                "No session · start playback",
            )
        } else {
            tr(
                "선택된 세션 없음 · 미디어 소스 확인",
                "No matching session · check Source",
            )
        }
    } else {
        match visibility {
            Visibility::Shown => tr("카드 표시 중", "Card visible"),
            Visibility::Paused => tr(
                "일시정지로 숨김 · 재생을 재개하세요",
                "Hidden while paused · resume playback",
            ),
            Visibility::Expired => tr(
                "알림 종료 · 현재 곡 다시 보기 선택",
                "Notification ended · choose Show current track again",
            ),
            Visibility::Waiting => tr(
                "알림 대기 · 재생을 시작하세요",
                "Waiting for playback · start the player",
            ),
            Visibility::NoMedia | Visibility::Muted => unreachable!(),
        }
    };
    [line, reason.into()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Snapshot;
    use std::time::Duration;

    #[test]
    fn menu_tracks_visibility_deadline_pause_and_override_precedence() {
        let mut p = Playback::default();
        let s = Settings::default().preset("Gaming");
        let now = Instant::now();
        let tip = |p: &Playback, rule, preview, secs| {
            status(
                &s,
                p,
                rule,
                preview,
                &[],
                None,
                now + Duration::from_secs(secs),
            )[1]
            .clone()
        };
        assert!(tip(&p, None, false, 0).starts_with("세션 없음"));
        p.sample(
            Snapshot {
                title: "track".into(),
                playing: true,
                ..Default::default()
            },
            now,
        );
        assert!(tip(&p, Some("Gaming"), false, 4).contains("표시 중"));
        assert!(tip(&p, Some("Gaming"), false, 5).contains("알림 종료"));
        p.track.playing = false;
        assert!(tip(&p, None, false, 6).contains("일시정지"));
        p.muted = true;
        assert!(tip(&p, None, false, 6).contains("직접 숨김"));
        assert!(tip(&p, Some(""), false, 6).contains("게임 규칙"));
        assert!(tip(&p, Some(""), true, 6).contains("미리보기"));
    }

    #[test]
    fn session_exit_clears_replay_until_the_replacement_has_metadata() {
        let mut p = Playback::default();
        let s = Settings::default().preset("Gaming");
        let now = Instant::now();
        let row = SessionInfo {
            id: 2,
            app: "Chrome".into(),
            title: String::new(),
            playing: true,
            selected: true,
            pinned: false,
        };
        let hint = |p: &Playback, rows: &[SessionInfo]| {
            status(&s, p, Some("Gaming"), false, rows, None, now)[1].clone()
        };
        let song = |title: &str| Snapshot {
            title: title.into(),
            source: "Chrome".into(),
            playing: true,
            ..Snapshot::default()
        };
        p.sample(song("A"), now);
        assert!(p.can_peek(&s));
        p.sample(Snapshot::default(), now);
        assert!(!p.peek(&s, now));
        assert!(hint(&p, &[]).starts_with("세션 없음"));
        let rows = [row];
        assert!(hint(&p, &rows).starts_with("곡 정보 대기"));
        p.sample(song("B"), now);
        assert!(p.can_peek(&s));
        assert!(hint(&p, &rows).contains("표시 중"));
    }

    #[test]
    fn pin_wait_is_distinct_from_idle_and_source_filter_in_english() {
        let s = Settings {
            language: "en".into(),
            ..Default::default()
        };
        let p = Playback::default();
        let row = SessionInfo {
            id: 4,
            app: "Chrome\n".into(),
            title: "private".into(),
            playing: false,
            pinned: true,
            selected: false,
        };
        let rows = [row];
        let read = |rows: &[SessionInfo], pin| {
            status(&s, &p, Some("Gaming"), false, rows, pin, Instant::now())
        };
        assert!(read(&[], None)[1].starts_with("No session"));
        assert!(read(&rows, None)[1].starts_with("No matching"));
        assert!(read(&[], Some(4))[1].contains("Waiting for pin"));
        let hint = read(&rows, Some(4));
        assert_eq!(hint[0], "Game rule · Gaming  ·  Pinned → Chrome");
        assert!(hint[1].contains("Follow source"));
        assert!(!hint.join("").contains("private"));
    }
}
