# Music Overlay

Windows에서 게임이나 작업 화면 위에 현재 곡을 띄웁니다. Spotify와 브라우저가 Windows에 전달한 곡 정보를 읽으며 로그인이나 별도 플러그인이 필요 없습니다.

A native Windows now-playing card for borderless games and desktop work. It uses Windows media sessions and leaves playback controls to the player.

![표지와 현재 곡을 표시한 예시](docs/images/artwork.png)

[한국어 사용법](README.ko.md) · [English guide](README.en.md) · [개발 현황](docs/ROADMAP.md) · [빌드와 검증](docs/RELEASE.md)

## v0.7.1

이번 안정화 버전은 VC 런타임을 실행 파일에 포함합니다. 기본 프리셋을 선택할 때 언어와 소스를 유지하고, 표지 지연과 게임 전환에 따른 시간 표시 문제를 수정했습니다. [파트별 검증 기록](docs/STAGE-12.md)을 확인하세요.

This build includes the VC runtime, preserves the current language and source when choosing built-in presets, and keeps playback time and notification deadlines stable across artwork updates and game switches.

v0.3.0 설치본을 업데이트하려면 앱을 종료하고 같은 위치에 새 버전을 설치하세요. 설치 프로그램이 원본과 일치하는 구버전 지원 파일을 정리합니다. [설정과 사용자 파일 보존 기준](docs/STAGE-14.md)을 확인하세요.

To upgrade v0.3.0, exit the overlay and install to the same folder. Setup removes matching legacy support files and keeps settings, edited themes and personal files.

**설정 → 게임**에서 실행 파일별로 프리셋이나 숨김을 지정할 수 있습니다. 자동 전환은 기본적으로 꺼져 있습니다. **설정 → 미디어**에서 앱 우선순위와 제외 목록을 지정하고, 트레이의 **세션 고정**으로 원하는 곡을 선택하세요.

Use **Settings → Games** to switch presets or hide the card when a game has focus. This is off by default. **Settings → Media** controls automatic selection. **Pin session** in the tray follows one Windows media session until it closes.

- **Gaming** shows a short, click-through notification on a track change.
- **Desktop** keeps the full card visible.
- **Minimal** shows the cover and title while music is playing.

Open the tray menu to switch presets or change settings. **Ctrl+Alt+O** toggles the overlay. Launching the app again opens settings.

[GitHub Releases](https://github.com/jim361/Music-Overlay/releases) lists published builds. Check the version before downloading. The instructions here describe the Rust version in this branch. The v0.3.0 release uses Python and PySide6.

## Build on Windows x64

Install stable Rust for MSVC, Visual Studio C++ build tools and the Windows SDK. From PowerShell at the repository root, run

```powershell
.\scripts\build_exe.ps1
.\dist\native\MusicSkinOverlay.exe
```

The resulting EXE runs on its own. See [LICENSE](LICENSE) for the MIT license.
