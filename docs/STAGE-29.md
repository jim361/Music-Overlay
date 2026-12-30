# 29 · 플레이어 호환성과 표지 복구

2026-12-30 · [진행표](TASKS-v0.8.md) · [미디어 엔진](NATIVE_MEDIA.md) · [빌드 및 검사](RELEASE.md)

## 재현한 문제와 변경점

| 재현 순서 | 이전 동작 | 이번 변경 |
| --- | --- | --- |
| Chrome의 고정 탭 종료 → 다음 세션의 정보가 늦게 도착 | 다음 읽기까지 이전 제목·표지가 남을 수 있음 | 선택 ID 변경이나 고정 종료가 확인된 시점에 이전 결과 제거. 같은 탭의 정렬 순서만 바뀌면 유지 |
| 빈 곡 정보 → 재생 상태 변경 → 곡 이벤트 지연 | 다음 정기 조회까지 제목 확인 지연 | 세션의 직전 재생 상태와 비교해 재생 시작 시 곧바로 곡 정보 조회 |
| 표지 디코딩 중 다른 곡 이벤트 도착 | 완료된 이전 이미지와 재시도 시각이 반영될 수 있음 | 게시 직전 요청 세대와 교체 이벤트 재검사. 오래된 결과와 재시도 상태를 함께 폐기 |

세 경우 모두 [모의 이벤트 검사](../native/tests/media.rs)에서 검증. Windows가 고정한 세션의 상태를 일시적으로 돌려주지 않는 경우는 종료와 구분. 고정 유지, 다른 앱으로 자동 대체 금지, 마지막 정상 응답 후 7초가 지나면 표시 정보 만료.

## 실제 앱별 결과

실행 중이던 세션만 읽기 전용으로 확인. 재생·일시정지, 탭 열기·닫기, 플레이어 실행, 로그인 조작 없음. 세션별 조회 시작부터 제목 수신과 대표 이미지 디코딩까지의 시간이며 사용자 조작부터 화면 갱신까지의 시간은 별도 측정 대상.

| 환경 | 제목 | 표지 | 전환·복구 | 판정 |
| --- | --- | --- | --- | --- |
| Chrome 1세션 | 16ms | 51ms | 고정·새로고침·해제 성공 | 현재 세션 조회 통과. 실제 탭 종료 미검증 |
| Spotify | 측정 불가 | 측정 불가 | Chrome과의 20회 교차 전환 준비 단계에서 중단 | 동시 세션 없음 |
| Edge | 측정 불가 | 측정 불가 | 미검증 | 해당 세션 없음 |
| YouTube Music 웹 | 별도 측정 없음 | 별도 측정 없음 | 미검증 | 브라우저 앱 ID로 사이트 판별 불가 |
| YouTube Music PWA | 별도 측정 없음 | 별도 측정 없음 | 미검증 | 설치 앱 여부를 앱 ID만으로 확정 불가 |

별도 [렌더링 검사](../native/tests/artwork.rs)에서 앨범명이 없는 실제 대표 이미지 표시 확인. 자동 소스 83ms, Chrome 지정 58ms. 조회와 렌더링 검사는 각각 독립 실행. 실제 곡 이름·가수·앱 ID·이미지 파일은 보고서에 기록하지 않음.

## 회귀 검사

- Spotify와 Chrome을 같은 제목, 다른 표지로 모의 전환 20회. 이전 요청의 늦은 이미지 차단, 모든 세션 종료 시 빈 결과 전달
- 동일 앱 탭 재정렬·고정 해제, 곡 정보보다 빠른 재생 신호, 표지 누락 → 잘린 이미지 → 정상 표지 → 교체 순서 검증
- [트레이 및 다시 보기](../native/src/tray.rs) · 세션 종료 → 곡 정보 대기 → 새 곡 표시 상태와 다시 보기 가능 여부 대조
- [10초 부하](../native/tests/media_burst.rs) · 재탐색 신호 100회 중 250ms 지연 읽기 34/34 완료, 만료 없음
- Windows 미디어 관리자 연결·이벤트 구독, 백그라운드 작업 종료 확인. 실제 플레이어 없이 재현할 수 있는 검사와 실기 검사는 분리

## 검사 명령

저장소 루트 PowerShell에서 실행. 앱별 진단은 [live_media](../native/tests/live_media.rs), 실제 두 플레이어 교차 검사는 [live_switch](../native/tests/live_switch.rs) 사용.

```powershell
. .\scripts\native-env.ps1
Set-Location native
cargo test --offline --locked --test media --test live_media -- --test-threads=1
cargo test --offline --locked --bin music-overlay -- tray::
cargo test --offline --locked --test media_burst -- --ignored --nocapture
cargo test --offline --locked --test live_media -- --ignored --nocapture
cargo test --offline --locked --test session_picker --test artwork -- --ignored --test-threads=1 --nocapture
# Spotify와 Chrome에 각각 제목과 표지가 있는 세션이 있을 때
cargo test --offline --locked --test live_switch -- --ignored --nocapture
```

진단 명령이 성공해도 출력의 앱별 판정은 따로 확인. `no_matching_session`은 실행 가능한 세션 부재, `missing`은 필드 미제공, `read_error`는 읽기 실패, `invalid`는 디코딩 불가, `late`는 수신까지 2초 초과. `track_changed`는 도중에 곡이 바뀌어 같은 곡의 측정값으로 묶을 수 없는 경우. 표지 누락 시 기존 재시도 간격으로 시작 후 5초 안에 예약 가능한 조회까지 검사.

## 실사용 확인표

파트 30에서 같은 빌드로 확인. 실제 곡명 대신 회차·앱·경과 시간·증상 기록. 미제공은 지연과 분리.

- [ ] Spotify 20곡 전환. 제목 2초 초과 __/20, 제공된 표지 2초 초과 __/__, 표지 미제공 __건, 다른 곡 오표시 __건
- [ ] Spotify와 Chrome 동시 실행 후 교차 전환 검사. 각 회차 2초 내 제목·표지 도착과 이전 소스 잔상 여부 확인
- [ ] Chrome에서 별도 세션으로 보이는 탭을 고정한 뒤 종료. 다른 탭으로 복귀, 모든 세션 종료 후 3초 내 이전 곡과 표지 제거 확인
- [ ] Edge, YouTube Music 웹, PWA를 각각 단독 재생. 세션 노출, 표지 제공 여부, 일시정지·재개, 종료 결과를 각각 기록
- [ ] 게임 화면 옵션을 켠 뒤 다른 배율의 화면으로 이동, 분리·재연결, Alt+Tab과 종료. 사용자 위치 보존, 알림 중복 및 입력 방해 여부 확인

정식 배포 판단은 미확인 환경, [실사용·장기 측정 및 업그레이드 계획](PLAN-v0.8.0.md)까지 종합한 뒤 진행.
