# Music Overlay v0.8.0 · Windows x64

배포 후보 · Release candidate · [English](#english) · [한국어 안내](../README.ko.md) · [User guide](../README.en.md) · [공개 정식판 v0.7.1](https://github.com/jim361/Music-Overlay/releases/tag/v0.7.1)

## 한국어

### 게임을 떠나지 않고 현재 곡 확인

- **실행 중인 앱**에서 게임 EXE 선택. 실행 파일 이름만 등록하고 창 제목과 전체 경로는 저장하지 않음
- **게임이 열린 모니터에 표시**로 선택한 게임의 모서리 배치 자동 이동. 기존 규칙은 주 화면 유지. 자유 배치는 저장 좌표 우선
- **현재 곡 다시 보기**로 사라진 알림을 다시 표시. Gaming 기본 5초. 여러 번 눌러도 다음 곡 알림 유지. 직접 숨김과 게임별 숨김 우선
- **설정 → 단축키**에서 두 전역 키 변경·해제. 기존 표시 전환은 Ctrl+Alt+O, 다시 보기는 기본 미지정
- 트레이에서 적용된 게임 규칙·미디어 소스·표시 상태 확인. 고정 탭 종료 시 이전 곡과 표지 제거, 재생 시작·지연 표지 복구 개선

### 설치와 이전

1. 기존 앱을 트레이에서 종료. 설치본은 기존 위치에 업데이트하고 포터블은 새 폴더에 압축 해제
2. 설치본과 포터블의 사용자 설정 공유. 백업 위치는 `%LOCALAPPDATA%\Music Skin Overlay`. 구버전에서 다시 저장하면 새 단축키와 모니터 옵션이 사라질 수 있음
3. v0.3.0 설치본을 직접 업그레이드하면 변경하지 않은 기존 지원 파일만 정리. v0.7.1의 사용자 프리셋·게임 규칙·저장 위치 유지

코드 서명 없음. 창 모드·테두리 없는 전체 화면 권장. Windows가 여러 탭을 한 세션으로 제공하면 개별 구분 불가. 실제 게임 입력과 4시간 사용, 혼합 배율 및 일부 플레이어 검증은 [실사용 확인표](STAGE-30-MANUAL.ko.md) 참고.

## English

### Check the current track while playing

- Choose a game in **Running apps**. Rules store the executable name only.
- Enable **Use game monitor for corner positions** per game. Existing rules use the primary display. Free placement keeps its saved coordinates.
- Use **Show current track again** to restart a notification for the configured duration. Gaming uses five seconds by default. Manual and per-game hiding take priority.
- Edit or disable both global keys in **Settings → Shortcuts**. Visibility keeps Ctrl+Alt+O. The new action starts unassigned.
- See the current rule, media source and display status in the tray. When a pinned tab closes, the previous title and cover clear while the next session loads. Playback start and delayed artwork handling have also been improved.

### Installation and migration

1. Quit the app from its tray menu. Upgrade the installed version in place or extract the portable ZIP into a fresh folder.
2. Both editions share settings under `%LOCALAPPDATA%\Music Skin Overlay`. Back up this folder before testing. Saving with an older version may discard new shortcut and monitor preferences.
3. An in-place v0.3.0 upgrade removes unchanged legacy support files. Existing v0.7.1 presets, rules and saved positions carry over.

Unsigned Windows x64 binaries. Use windowed or borderless games. Tabs sharing one Windows media session cannot be selected individually. Real-game input, four-hour usage, mixed scaling and some player combinations still need confirmation.
