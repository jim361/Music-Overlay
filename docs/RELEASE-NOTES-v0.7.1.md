# Music Overlay v0.7.1 · Windows x64

[English](#english) · [설치 파일 / Installer](https://github.com/jim361/Music-Overlay/releases/download/v0.7.1/MusicOverlaySetup-v0.7.1-win-x64.exe) · [포터블 / Portable ZIP](https://github.com/jim361/Music-Overlay/releases/download/v0.7.1/MusicSkinOverlay-v0.7.1-win-x64.zip)

## 한국어

게임을 하면서 창을 전환하지 않고 곡 제목과 앨범 표지를 확인할 수 있는 Windows 오버레이. v0.3.0 이후 Python과 PySide6로 만든 앱을 Rust와 Win32로 다시 구현.

### 파일 선택

| 파일 | 용도 |
|---|---|
| `MusicOverlaySetup-v0.7.1-win-x64.exe` | 처음 설치하거나 설치된 v0.3.0을 업데이트할 때 |
| `MusicSkinOverlay-v0.7.1-win-x64.zip` | 설치 없이 사용하거나 기존 포터블을 교체할 때. 압축 해제 후 `MusicSkinOverlay.exe` 실행 |

- Python 설치 불필요. VC 런타임을 실행 파일에 정적으로 포함
- 실행 파일과 설치 프로그램은 미서명 상태이며 Windows에서 경고가 표시될 수 있음

### 사용과 변경 사항

- **게임 중** — 트레이에서 Gaming 선택. 곡이 바뀌면 5초간 표시하고 카드 아래로 클릭 전달
- **게임별 전환** — 설정에서 실제 게임 실행 파일에 프리셋 또는 숨김 규칙 연결. 다른 앱으로 전환하면 평소 설정 복귀
- **재생 앱 선택** — Spotify와 브라우저의 우선순위 조절, 세션 고정, 앨범 표지와 미디어 대표 이미지 표시
- **재생 재개** — 알림 전에 곡 정보 재조회. 제목이 그대로여도 표지 주기적 확인. 반복해서 손상된 표지를 받으면 재시도 간격 연장
- **가독성** — 글자 정렬, 자동 대비 외곽선, 두께와 그림자 조절. `Ctrl+Alt+O`로 직접 숨긴 카드는 다시 켤 때까지 숨김 유지
- **설정 창** — 왼쪽 메뉴 7개와 현재 화면 강조, 방향키 탐색, 작은 화면용 축소형과 Windows 고대비 모드용 기본 컨트롤. 기존 설정과 프리셋 유지
- **편집 중 게임 복귀** — 편집 값을 유지한 채 저장된 게임 규칙과 표시 단축키 복원. 파일 쓰기 실패 시 창에서 바로 재시도 가능. 미디어 목록별 32개 한도 안내

### v0.3.0에서 업데이트

1. 트레이에서 기존 오버레이 종료
2. 설치본은 기존 경로에 덮어쓰기. 포터블은 새 폴더에 압축 해제
3. 첫 실행 후 위치와 프리셋 확인. 새 설정이 없으면 기존 `settings.json`에서 호환되는 항목을 가져오고 원본 유지

사용자 설정은 `%LOCALAPPDATA%\Music Skin Overlay`에 저장. 설치본과 포터블은 같은 설정을 공유함. 등록된 v0.3.0을 같은 경로에서 직접 업데이트할 때만 원본과 일치하는 구버전 지원 파일 정리. 편집한 테마, 추가한 파일, 기존 LICENSE와 설치 후 수정한 LICENSE 보존. 네이티브 버전 재설치 시 남아 있는 Python 파일 유지. 구버전 테마의 자동 적용은 미지원. 포터블 폴더는 자동 정리 대상에서 제외.

### 지원 범위

창 모드와 테두리 없는 전체 화면 권장. 독점 전체 화면에서는 표시되지 않을 수 있음. Windows가 여러 탭을 한 미디어 세션으로 제공하면 개별 탭 선택 불가. Radeon 실기기, YouTube Music 웹·PWA, 게임 중 장시간 사용은 추가 검증 대상.

## English

See the current track and cover art without leaving your game. This version replaces the Python and PySide6 app from v0.3.0 with a native Rust and Win32 overlay.

### Choose a download

| File | Use |
|---|---|
| `MusicOverlaySetup-v0.7.1-win-x64.exe` | Install the overlay or upgrade an existing v0.3.0 installation |
| `MusicSkinOverlay-v0.7.1-win-x64.zip` | Run without installation. Extract the ZIP and start `MusicSkinOverlay.exe` |

- No Python installation required. The executable includes the statically linked VC runtime.
- The executable and installer are unsigned. Windows may display a warning.

### Highlights

- **Gaming** — Choose Gaming in the tray for a five-second notification on track changes. Clicks pass through to the game.
- **Game rules** — Assign a preset or hide the overlay for a game executable. Switch away to restore your usual settings.
- **Media selection** — Set player priorities, pin a session and display cover art or the media thumbnail supplied by the player.
- **Playback** — The overlay checks track details before showing a notification on resume. It periodically checks for new artwork even if the title stays the same and spaces out retries for damaged images.
- **Readability** — Adjust alignment, outline contrast, thickness and shadows. A card hidden with `Ctrl+Alt+O` stays hidden until you show it again.
- **Settings** — Use the arrow keys to navigate seven sidebar pages. Small work areas get a compact layout. Windows high contrast uses system controls. Existing settings and presets carry over.
- **Editing** — Switch back to a game to use saved rules and the visibility shortcut while keeping your edits. Retry failed writes in the same window. Each media list shows a warning when it reaches 32 apps.

### Upgrade from v0.3.0

1. Quit the old overlay from the system tray.
2. Run the installer in the existing location, or extract the portable ZIP into a new folder.
3. Check the position and preset on first launch. If no native settings exist, the overlay imports compatible options from `settings.json` and keeps the original.

Installed and portable copies share settings in `%LOCALAPPDATA%\Music Skin Overlay`. Only a direct upgrade of a registered v0.3.0 installation in the same folder removes matching legacy support files. Reinstalling the native version leaves leftover Python files in place. Edited themes, added files and pre-existing or edited LICENSE files are preserved. Legacy themes are not automatically applied. Portable folders are outside the installer’s cleanup scope.

### Compatibility

Use windowed or borderless mode. Exclusive fullscreen may hide the overlay. Tabs grouped into a single Windows media session cannot be pinned separately. Further testing is pending on Radeon hardware, with YouTube Music web and PWA, and during extended gaming sessions.
