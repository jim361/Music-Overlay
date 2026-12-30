# 25 · 전역 단축키 설정

[진행표](TASKS-v0.8.md) · [설정 UI](../native/src/panel/shortcuts.rs) · [저장 모델](../native/src/shortcut.rs) · [등록과 복구](../native/src/hotkeys.rs)

## 동작

- 한영 설정의 단축키 메뉴에서 표시 전환과 현재 곡 다시 보기 조합을 편집. 실제로 등록된 키, 등록 실패, 꺼진 키, 저장 전 변경을 구분
- Ctrl·Alt·Shift 중 둘 이상과 A~Z, 0~9, F1~F11 조합 지원. 길게 누른 키의 반복 입력 무시. 동작별 해제·기본값 복원과 중복 검사
- `native.json` 최상위 `shortcuts.toggle`과 `shortcuts.peek`에 저장. 기존 파일은 Ctrl+Alt+O와 미지정으로 시작. 명시적 해제는 JSON의 null로 유지. 언어·게임·프리셋 변경과 분리. 다시 보기 동작 연결은 파트 26
- 실제 키를 바꾸는 시점은 확인 버튼으로 저장할 때다. 탭·언어 변경이나 취소로 기존 등록이 바뀌지 않는다.

## 장애 처리

현재 사용 중인 키는 계속 유지하고 필요한 새 키를 먼저 확보한다. 두 키의 자리를 바꿀 때는 기존 등록을 재사용한다. 충돌 또는 파일 쓰기 실패 시 새로 확보한 키만 반환하고 재편집을 허용한다. 저장이 끝나면 교체한 키의 등록을 해제한다.

시작 시 다른 앱이 일부 키를 사용하면 나머지 키는 등록하고 실패 상태를 안내한다. 기존의 등록 실패가 무관한 설정 저장을 막지 않는다. 사용 중인 앱을 닫고 확인을 다시 누르거나 다른 키를 선택할 수 있다.

## 검사

- Clippy 통과. 라이브러리 16건, 앱 19건, 게임 9건, 설정 창 25건, 창 2건 통과. 기본형·축소형과 시스템 기본 컨트롤을 강제로 선택한 경우의 배치와 키보드 이동 포함
- 임시 파일 쓰기 차단 시 기존 파일 바이트, 표시 설정, 활성 키 유지. 차단 해제 후 다시 저장해 복원
- Windows 테스트 창에서 Ctrl+Alt+Shift+F9~F11 충돌, 임시 키 해제, 교환, 종료 후 재등록 확인. 사용자 키 입력 전송 없음
- 별도 앱과 임시 설정으로 취소·적용·재시작 및 이전 설정 이관 2건 통과. 실제 게임의 키 충돌은 실사용 검사에 포함

```powershell
. .\scripts\native-env.ps1
Set-Location -LiteralPath native
cargo test --offline --locked --test panel -- --test-threads=1
cargo test --offline --locked --bin music-overlay live_collision -- --ignored --test-threads=1
```
