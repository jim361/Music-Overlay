<p align="center">
  <img src="docs/portfolio/logo.svg" height="40" width="40" alt="Music Overlay" align="middle" />
  &nbsp; <a href="https://github.com/jim361"><strong>jim361</strong></a> &nbsp;·&nbsp; 개인 프로젝트 &nbsp;·&nbsp; Windows x64 &nbsp;·&nbsp; Rust + Win32
  &nbsp;&nbsp; <strong>한국어</strong> &nbsp; / &nbsp; <a href="docs/portfolio/README.en.md">English</a>
</p>

<h1 align="center"><img src="docs/portfolio/banner.png" width="100%" alt="Music Overlay" /></h1>

**Alt+Tab 없이 게임 화면 위에서 확인하는 곡 제목과 앨범 아트**

[Rust 소스](https://github.com/jim361/Music-Overlay/tree/develop/v0.7/native) · [사용 가이드](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/README.ko.md) · [성능 측정](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/VALIDATION.md) · [Windows 빌드](https://github.com/jim361/Music-Overlay/actions/runs/52282249680)

> **개발 버전** [v0.7.1](https://github.com/jim361/Music-Overlay/tree/develop/v0.7) · Rust + Win32　 **공개 배포본** [v0.3.0](https://github.com/jim361/Music-Overlay/releases/tag/v0.3.0) · Python + PySide6

## 게임 중에는 5초만, 데스크톱에서는 계속

| 실제 렌더링 예시 | 프리셋별 동작 |
| --- | --- |
| <img src="docs/portfolio/gaming.png" width="336" alt="투명 배경에 외곽선을 넣은 제목과 가수, 앨범" /> | **Gaming**<br>곡이 바뀔 때 오른쪽 위에 5초간 표시<br>위치 잠금과 클릭 통과로 게임 조작 유지 |
| <img src="docs/portfolio/desktop.png" width="336" alt="표지와 재생 시간, 진행률을 포함한 전체 카드" /> | **Desktop**<br>표지, 곡명, 가수, 앨범, 재생 시간을 상시 표시<br>드래그로 카드 위치 조정 |
| <img src="docs/portfolio/minimal.png" width="336" alt="표지와 제목만 남긴 작은 카드" /> | **Minimal**<br>재생 중에만 표지와 곡명 표시<br>일시정지 시 자동 숨김 |

*세 예시 모두 앱의 Rust 렌더러로 생성 · 가상 곡 `DEMO TRACK 01`과 전용 표지 사용*

- **밝은 게임 배경** — 글자색에 맞춰 줄마다 흰색 또는 검은색 외곽선 적용. 두께, 그림자, 정렬 직접 조절
- **여러 플레이어** — Spotify와 브라우저 중 원하는 세션 고정. 세션 종료 시 자동 선택으로 복귀
- **게임별 설정** — 활성 게임에 따라 프리셋 전환 또는 카드 숨김. 게임을 벗어나면 기존 설정 복원

<details>
<summary><strong>v0.7.1 설정 창 보기</strong> · 한영 메뉴 7개와 키보드 탐색</summary>

![한국어 설정 창의 일반 화면과 표시 모드, 표시 시간 및 시작 옵션](docs/images/settings.ko.png)

[설정 창 동작과 검증](docs/NATIVE_PANEL.md) · [Rust 구현](native/src/panel.rs)

</details>

## 미디어 세션에서 화면까지

![Windows 미디어 세션과 활성 창 정보를 결합해 카드를 그리고 Win32 투명 창으로 표시하는 과정](docs/portfolio/architecture.ko.svg)

- **곡 정보 수집** — [미디어 전용 스레드](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/media.rs)에서 Windows 미디어 세션(GSMTC)의 곡 정보와 대표 이미지 조회. UI에는 최신 결과 한 건만 전달
- **표시 상태 결정** — [활성 게임 규칙](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/profiles.rs)과 [재생 상태](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/playback.rs)를 조합해 카드의 모양과 표시 시간 결정
- **화면 출력** — [카드 렌더러](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/render.rs)에서 만든 프레임을 [Win32 투명 창](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/src/shell.rs)에 출력. 창 모드와 테두리 없는 전체 화면 지원, 게임 프로세스에 코드 주입 없음

## Rust 전환 전후의 메모리 사용량

- **목표** — 게임 내내 켜 두는 앱의 상주 메모리 절감
- **접근** — Python과 PySide6로 만든 미디어 처리부와 UI를 Rust와 Win32로 재구현
- **숨김 실행 결과** — v0.3.0과 v0.5.0 비교 시 전용 작업 집합 중앙값 **37.04 → 2.80 MiB** (92.4% 감소)

![v0.3.0에서 v0.5.0으로 전환 시 전용 작업 집합 중앙값 37.04에서 2.80 MiB로 92.4% 감소, 전체 작업 집합 79.23에서 22.11 MiB로 72.1% 감소](docs/portfolio/memory.ko.svg)

- **전용 작업 집합** — 앱만 사용하는 물리 메모리. 공유 페이지까지 포함한 값은 전체 작업 집합
- **[비교 조건](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/VALIDATION.md)** — 같은 PC에서 창을 숨기고 실제 미디어에 연결. 빌드별 21초씩 1회 실행, 4~20초에 수집한 17개 표본의 중앙값
- **해석 범위** — Qt 오프스크린과 Rust `--probe`의 실행 조건 차이, 곡과 세션 수 미고정. 게임 중 메모리는 별도 검증 대상
- **[v0.7.1 별도 측정](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-13.md)** — 포터블 빌드 8분 숨김 실행, 전용 작업 집합 중앙값 **2.55 MiB** (477개 표본)

## 문제 해결과 검증

### 다른 앱의 알림이 쌓일 때 사라지던 곡 정보

- **재현** — 250ms 걸리는 곡 조회 도중 100ms마다 세션 목록 변경 알림 발생. 조회가 매번 취소돼 약 7초 뒤 곡 정보 만료
- **수정** — 목록을 다시 확인하는 신호와 현재 곡이 바뀌는 신호를 구분해 진행 중인 조회 유지
- **[10초 모의 부하 검사](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/native/tests/media_burst.rs)** — 수정 전 완료 0건 → [수정 후 첫 실행](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-10.md)에서 **34건 모두 완료**, 곡 정보 유지

### 덮어쓰기 설치 후 남던 구버전 파일

- **재현** — v0.3.0에서 업그레이드한 뒤 Python 지원 파일 **221개, 156.4 MiB** 잔존
- **[설치 프로그램 수정](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/packaging/installer.iss)** — 상대 경로, 파일 크기, SHA-256이 기존 배포본과 일치하는 지원 파일만 삭제
- **[Windows 설치 검사](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-14.md)** — 기본 설치의 잔여 파일 **0개**. 수정한 테마와 잠긴 아이콘이 있는 경우 219개만 삭제. 기존 설정과 사용자 파일 보존 확인

## 로컬에서 실행하기

- **환경** — Windows x64, Git, PowerShell, Rust stable MSVC, Visual Studio C++ 빌드 도구, Windows SDK
- **예시 곡으로 실행** — 개발 브랜치 빌드 후 설정 창 열기

```powershell
git clone --branch develop/v0.7 https://github.com/jim361/Music-Overlay.git
Set-Location Music-Overlay
.\scripts\build_exe.ps1
.\dist\native\MusicSkinOverlay.exe --dummy --open-settings
```

- **실제 곡 표시** — 트레이 메뉴에서 종료 후 `MusicSkinOverlay.exe`를 옵션 없이 재실행
- **표시 전환** — `Ctrl+Alt+O` 또는 트레이 아이콘 클릭

[빌드와 테스트](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/RELEASE.md) · [개발 기록](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/ROADMAP.md) · [실사용 확인표](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/docs/STAGE-13-MANUAL.ko.md) · [MIT License](https://github.com/jim361/Music-Overlay/blob/develop/v0.7/LICENSE)
