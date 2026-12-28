# Music Overlay 네이티브 구조

v0.7.1은 Windows x64에서 Rust 단일 실행 파일로 동작한다. 종전 Python 버전의 아키텍처는 `git show v0.3.0:docs/TECHNICAL_DESIGN.md`로 확인할 수 있다. 저장소의 `main.py`, `app/`과 PyInstaller 설정은 기존 버전 참조용이다.

## 데이터와 화면 흐름

```text
Windows GSMTC
  → MediaWorker (WinRT MTA, event subscriptions, timed rescan)
  → Snapshot (latest only)
  → Playback (clock, mute, track-change deadline)
  → Renderer (text masks, artwork, premultiplied BGRA)
  → Shell (UpdateLayeredWindow, tray, Win32 messages)

Foreground → Profiles → Desktop → Renderer / input flags
Settings panel → preview / apply → Desktop → Store → native.json
```

- [main.rs](../native/src/main.rs)는 메시지 루프와 모델리스 설정 창을 연결한다. 일반 실행은 세션별 단일 인스턴스다. 두 번째 실행은 기존 창에 설정 열기 메시지를 보낸다.
- [media.rs](../native/src/media.rs)는 Windows 객체를 백그라운드 스레드에 둔다. UI는 최신 결과 한 건을 가져온다. 같은 곡의 텍스트와 표지는 측정 시각을 공유하고 수신 시 배속과 지연을 반영한다. 변경 신호를 묶고 선택한 세션만 표지를 읽는다. 자동 선택 규칙과 일시적인 세션 고정을 분리한다. 새 결과가 대기할 때 창에 메시지를 보낸다. [세부 정책](NATIVE_MEDIA.md)
- [playback.rs](../native/src/playback.rs)는 앨범아트 도착과 시간 보정이 곡 변경 알림을 연장하지 않도록 한다. 일반 곡 알림과 게임 진입 알림은 만료 시각을 분리한다. 수동 숨김은 사용자가 다시 표시할 때까지 유지된다.
- [desktop.rs](../native/src/desktop.rs)는 유휴·재생 상태를 판단하고 표시할 프레임을 결정한다. 숨겨지면 화면 그리기를 중단한다. 알파 전환이나 제목 스크롤이 필요할 때 갱신 주기를 단축한다. [갱신 주기와 배속](STAGE-05-1.md)
- [foreground.rs](../native/src/foreground.rs)는 사용자가 자동 전환을 켜고 규칙을 추가한 경우에만 전면 앱을 조회한다. [profiles.rs](../native/src/profiles.rs)는 그 앱에 대응하는 임시 표시 상태를 관리한다. 설정 창 미리보기가 최우선이며 게임 규칙으로 기본 위치·언어·미디어 소스를 덮어쓰지 않는다. [전환과 복구](NATIVE_FOREGROUND.md)
- [render.rs](../native/src/render.rs)는 GDI 글꼴 마스크를 이용하고 CPU에서 투명도를 합성한다. 표지와 텍스트를 캐시한다. 전체 화면을 그리는 Direct2D 장치나 별도 웹뷰가 필요하지 않다. [artwork.rs](../native/src/artwork.rs)에서 선택한 세션의 표지를 백그라운드로 디코딩하고 검증한다. [렌더링과 한계](NATIVE_RENDER.md)
- [shell.rs](../native/src/shell.rs)는 처음에 창을 숨기고 완성된 비트맵과 크기를 한 번에 적용한 후 표시한다. 창 콜백에서 상태를 다시 빌리지 않도록 명령을 큐로 넘긴다. 클릭 통과, 위치, 단축키와 실행 등록은 [game.rs](../native/src/game.rs)가 담당한다. [게임 모드](NATIVE_GAME.md)
- [panel.rs](../native/src/panel.rs)는 필요할 때만 생성한다. 확인 전에는 임시 설정으로 그리며 창 파괴 시 미리보기를 해제한다. [설정 화면](NATIVE_PANEL.md)

## 저장과 복구

[config.rs](../native/src/config.rs)의 Store는 `active`, `custom`, `media`, `game_auto`, `game_rules`를 UTF-8 JSON으로 저장한다. 위치는 `%LOCALAPPDATA%\Music Skin Overlay\native.json`이다. 저장할 때 같은 폴더의 임시 파일을 쓴 후 교체한다. 교체가 성공하면 메모리와 미디어 워커에 적용하고 실패하면 이전 값으로 복구한다. 읽기 오류가 난 네이티브 파일은 자동으로 덮어쓰지 않는다. 네이티브 파일이 없을 때만 기존 `settings.json`의 표시, 언어, 위치, 소스와 스타일을 읽는다.

색은 0xRRGGBB 정수이고 폰트 폭과 여백은 배율 보정 전 단위다. 자유 배치 좌표는 가상 데스크톱 픽셀이다. 설정 필드를 추가할 때 기본값과 정규화, 이전 버전 이관, 패널, 렌더링 및 테스트를 함께 확인한다. 자동 시작은 개별 사용자가 명시적으로 변경하는 별도 Windows 설정이다. 프리셋에 저장되지 않는다.

## 작업 경계

독점 전체화면 후킹, 게임 프로세스 조작, 재생 제어, 웹 API 인증을 사용하지 않는다. 미디어 메타데이터와 앨범아트는 일반 실행 중 파일로 저장하지 않는다. 사용자 프리셋과 기본 설정은 로컬에만 유지한다.
