# Music Overlay 개발 현황

Windows x64용 [v0.7.1 정식 릴리스](https://github.com/jim361/Music-Overlay/releases/tag/v0.7.1) · [사용법](../README.ko.md) · [검증 기록](VALIDATION.md)

[다음 버전 v0.8.0 계획](PLAN-v0.8.0.md) · [파트별 개발 진행표](TASKS-v0.8.md) · 개발 브랜치 `develop/v0.8`

**v0.8.0 배포 후보** · [주요 변경점](RELEASE-NOTES-v0.8.0.md) · [자원 비교](STAGE-30.md) · [업그레이드 검사](STAGE-31.md) · [실사용 확인표](STAGE-30-MANUAL.ko.md)

## 제품 기준

게임 중 창을 전환하지 않고 현재 곡을 확인한다. 첫 화면부터 읽을 수 있어야 한다. 음악이 사라지거나 사용자가 숨기면 이전 곡이 남지 않아야 한다. 오버레이가 게임 입력을 가로채지 않도록 Gaming 프리셋을 제공한다.

## 개발 세션과 결과

| 세션 | 책임과 결과 | 코드 | 기록 |
|---|---|---|---|
| 01 · v0.3.1 | 미디어 감지, 다중 재생 우선순위, 종료 처리, 표지 재시도 | [media.rs](../native/src/media.rs) | [미디어](NATIVE_MEDIA.md) |
| 02 · 렌더링 | 첫 프레임, 한영 글꼴, 크기, 정렬, 표지 색, 긴 제목 | [render.rs](../native/src/render.rs) | [렌더링](NATIVE_RENDER.md) |
| 03 · v0.4.0 | 클릭 통과, 위치 잠금, 모니터 복구, 단축키와 시작 옵션 | [game.rs](../native/src/game.rs) | [게임 모드](NATIVE_GAME.md) |
| 04 · v0.5.0 | 설정 창, 즉시 미리보기, 세 가지 기본 프리셋과 사용자 프리셋 | [panel.rs](../native/src/panel.rs) | [설정](NATIVE_PANEL.md) |
| 05.1 · v0.5.1 | 대기 중 재검색, 재생 배속, 제목 스크롤과 설정 창 반복 검사 | [playback.rs](../native/src/playback.rs) | [안정화](STAGE-05-1.md) |
| 06 · v0.6.0 | 미디어 우선순위, 제외 목록, 일시정지 유지와 세션 고정 | [media.rs](../native/src/media.rs) | [소스 선택](STAGE-06.md) |
| 07 · v0.7.0 | 활성 앱별 프리셋·숨김, 전환 해제와 기존 설정 복귀 | [profiles.rs](../native/src/profiles.rs) · [게임 설정](../native/src/panel/games.rs) | [게임별 전환](NATIVE_FOREGROUND.md) |
| 08 · 배포 | VC 런타임 정적 링크와 패키징 전 의존성 검사 | [빌드](../scripts/build_exe.ps1) | [파트 08](STAGE-08.md) |
| 09 · 설정 | 언어·소스 보존, 트레이 잠금, 저장 실패 복구 | [설정](../native/src/panel.rs) | [파트 09](STAGE-09.md) |
| 10 · 미디어 | 세션 고정과 조회 취소, 표지 교체와 시계 보정 | [미디어](../native/src/media.rs) | [파트 10](STAGE-10.md) |
| 11 · 게임 | 만료 시각 분리, 명시적 숨김, 배경 자동 포인트 | [알림](../native/src/playback.rs) | [파트 11](STAGE-11.md) |
| 12 · v0.7.1 | 설정 창 종료 오류 수정, 반복·부하·패키지 검증 | [배포 검사](../scripts/test_release.ps1) | [파트 12](STAGE-12.md) |
| 13 · 배포 테스트 | Windows 빌드, 설치·제거와 설정 이관, 실제 세션 교차 선택과 장시간 기록 도구 | [설치 검사](../scripts/test_installer_ci.ps1) | [검증 결과](STAGE-13.md) · [직접 확인](STAGE-13-MANUAL.ko.md) |
| 14 · 설치 정리 | v0.3.0 원본 지원 파일 정리, 사용자 설정·추가 파일·수정 테마 보존 | [설치 코드](../packaging/installer.iss) | [정리 기준과 결과](STAGE-14.md) |
| 15 · Windows 빌드 | Node.js 24 지원 액션 고정 및 다운로드한 파일 대조 | [워크플로](../.github/workflows/windows-build.yml) | [빌드 검증](RELEASE.md) |
| 16 · 포터블 문서 | 한영 가이드의 빌드 문서 링크 복구 및 ZIP 내부 링크 검사 | [검사 코드](../scripts/test_release.ps1) | [파트 16](STAGE-16.md) |
| 17 · 실사용 분석 준비 | 관찰 CSV의 구간별 중앙값, 최댓값과 측정 공백 확인. 실사용 판정 대기 | [분석 코드](../scripts/summarize_overlay.py) | [파트 17](STAGE-17.md) |
| 18~19 · 배포 준비 | 한영 릴리스 노트와 업데이트 안내 | [배포 검사](RELEASE.md) | [릴리스 노트](RELEASE-NOTES-v0.7.1.md) |
| 20 · 설정 창 | 메뉴 7개, 키보드 탐색, 축소형과 고대비 지원 | [설정 창](../native/src/panel.rs) | [파트 20](STAGE-20.md) |
| 21 · 설치 파일 보존 | v0.3.0 직접 업그레이드 확인, 기존 Python 파일과 수정한 LICENSE 보존 | [설치 검사](../scripts/test_installer_ci.ps1) | [파트 21](STAGE-21.md) |
| 22 · 재생과 설정 복구 | 재생 재개 시 곡 정보 조회, 표지 재시도 간격 조절, 설정 저장 실패 후 재시도와 게임 복귀 | [앱](../native/src/desktop.rs) · [미디어](../native/src/media.rs) | [파트 22](STAGE-22.md) |
| PM · 통합 | 설정 이관, 가시성, 트레이, 창·메시지 처리, 테스트와 패키징 | [main.rs](../native/src/main.rs) · [desktop.rs](../native/src/desktop.rs) | [검증 기록](VALIDATION.md) · [빌드](RELEASE.md) |

## 단계별 결정

1. **v0.3.1 안정화**. 기존 Python 배포본을 보존하고 Rust로 Windows 미디어 엔진과 카드 렌더러를 구성했다. 실제 사용자 세션의 숨김 테스트에서 시제품의 전용 작업 집합이 기존 대비 절반 이하라 네이티브 전환을 진행했다. 기준 커밋은 `d0c418e`다.
2. **v0.4.0 게임 모드**. 게임 프로세스에 연결하지 않는 레이어 창과 Win32 입력·위치 제어를 추가했다. 단축키와 트레이로 숨기고 복구할 수 있다. 기준 커밋은 `174b9ca`다.
3. **v0.5.0 개인화**. 필요한 동안만 생성하는 한영 설정 창을 연결했다. Gaming, Desktop, Minimal과 사용자 프리셋, 설정 이관을 통합했다. 기준 커밋은 `6ca8c72`다. 설치 및 포터블 패키징과 문서 갱신은 별도 커밋으로 분리했다.

4. **v0.5.1 안정화**. 숨김 상태에서 타이머 호출을 줄이고 미디어가 바뀌면 메시지로 깨운다. 배속을 반영하고 실제로 제목이 넘칠 때 스크롤한다. 기준 커밋은 `4c64808`이다.
5. **v0.6.0 미디어 선택**. 앱 단위 자동 선택 규칙은 저장한다. 한 세션을 직접 고정한 정보는 현재 실행 중에만 유지한다. 기준 커밋은 `bf9d110`이다.
6. **v0.7.0 게임별 설정**. 자동 전환은 사용자가 켜고 규칙을 추가해야 동작한다. 파일명만 저장한다. 임시 표시 상태는 기본 설정·미디어 선택과 분리한다.
7. **v0.7.1 배포 전 안정화**. [사전 점검 결과](PRE_RELEASE_REVIEW-v0.7.0.md)에 따라 파트 08~12를 진행했다. 파트 13의 설치 검사에서 v0.3.0 덮어쓰기 후 잔여 파일 156.4 MiB를 확인했다. 파트 14에서 원본 파일 정리와 변경된 사용자 파일 보존을 검증했다. 게임에서 입력과 표시를 확인하는 실사용 테스트는 별도로 진행한다.

![표지 색상을 반영한 테스트 카드](images/artwork.png)

## 다음 검증 순서

[인수 체크리스트](TASKS.md)에서 테두리 없는 게임과 다른 창 사이 전환, 동시에 열린 브라우저 탭, 장시간 CPU·메모리 추이를 먼저 확인한다. Radeon 실기기 검증은 이후로 보류한다. 계정 로그인, 재생 제어, 가사 연동, 독점 전체화면 지원은 이번 버전의 범위에서 제외한다.

[최초 기획서](Music%20Overlay%20project.md), [기존 MVP](MVP_SPEC.md)와 [초기 GSMTC 검증](GSMTC_VALIDATION.md)은 과거 기록으로 남긴다. 현재 기능과 검증 상태는 이 문서와 검증 기록을 우선한다.
