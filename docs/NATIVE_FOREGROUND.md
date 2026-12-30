# 07 · 게임별 자동 전환

**설정 → 게임**에서 자동 전환을 켜고 파일 이름과 표시 방식을 고른다. **추가 / 변경**으로 목록에 반영한 다음 **확인**으로 저장한다. **취소** 시 이번에 편집한 목록은 버린다. 사용자 프리셋 삭제는 즉시 적용되며 해당 프리셋에 연결된 규칙도 제거된다. 기본값 복원은 목록을 보존하고 자동 전환을 끈다.

규칙은 파일 이름을 기준으로 한다. 런처와 본 게임의 이름이 다르면 실제 플레이 창의 실행 파일을 등록한다. 같은 이름의 다른 프로그램에도 적용된다. **트레이 → 게임별 자동 전환**으로 목록을 유지하면서 잠시 끌 수 있다.

## Desktop 연결

- [Desktop](../native/src/desktop.rs)의 UI 스레드에서 [Profiles](../native/src/profiles.rs)가 [Foreground](../native/src/foreground.rs)를 조회한다. 설정 창이 활성 상태일 때만 미리보기가 우선한다. 최소화하거나 다른 앱으로 전환하면 편집 값은 보관하고 저장된 게임 규칙을 다시 조회한다. 미리보기와 드래그 중에는 전환을 보류한다. 자동 전환을 끄거나 규칙이 비면 기본 설정으로 복귀한다.
- 규칙을 입력받을 때 `normalize_exe`로 키를 정규화한다. 예를 들어 `C:\Games\Maple.EXE`에서 `maple.exe`를 얻는다. 파일명과 경로는 파일 시스템 접근 없이 검사하며, 확장자는 `.exe`여야 한다.
- 반환값은 매 호출 시점의 규칙이다. `None`은 저장된 기본 표시 설정을 복원하고, `Some("")`은 오버레이를 숨긴다. 그 밖의 값은 `Gaming`, `Desktop`, `Minimal` 또는 현재 존재하는 사용자 프리셋 이름으로 Desktop에서 확인하고 적용한다.
- 전환 대상이 바뀌거나 설정을 다시 읽을 때 표시 상태와 클릭 통과를 갱신한다. 프리셋의 소스와 언어에는 기존 값을 적용한다. 게임 규칙이 활성화되면 위치 드래그와 트레이의 수동 프리셋·입력 설정을 잠근다. 숨김 규칙은 단축키보다 우선한다. 직접 숨겨 둔 상태는 게임 전환이나 설정 적용으로 풀리지 않는다. 같은 프리셋의 새 값은 알림을 연장하지 않고 반영한다. [게임 진입 알림과 기본 알림](STAGE-11.md)은 만료 시각이 독립적이다.

## 조회 정책

- [게임 화면 옵션](STAGE-28.md)을 선택한 EXE는 전경 프로세스 이름을 재사용하는 주기에도 창의 PID와 모니터를 다시 확인. 모니터만 바뀌면 `Reposition`으로 위치만 갱신하고 기존 알림 기한 유지

- 모듈은 일반 호출에서 Win32 조회를 600ms 간격으로 제한한다. `reset()`을 호출하면 다음 활성 폴링에서 즉시 재조회한다. 규칙 값 추가, 편집, 삭제는 현재 스냅샷에 매 호출 반영한다.
- `GetForegroundWindow`와 `GetWindowThreadProcessId`로 전면 창의 PID를 얻는다. 같은 살아 있는 프로세스에는 기존 파일명을 재사용한다. 새 PID는 `OpenProcess`로 제한된 조회 및 동기화 권한만 얻어 `QueryFullProcessImageNameW`로 검사한다. 경로에서 파일명만 남기며, 프로세스 핸들은 교체하거나 상태를 비울 때 닫힌다. [프로세스 접근 권한](https://learn.microsoft.com/en-us/windows/win32/procthread/process-security-and-access-rights) · [이미지 이름 조회](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew)
- 자체 창이 전면에 오면 직전 외부 프로세스가 살아 있는 동안 그 스냅샷을 유지한다. `WaitForSingleObject(handle, 0)`으로 종료를 확인하면 다음 상태를 선택하기 전에 종료된 프로세스를 버린다. [대기 시간 0의 동작](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject)
- 규칙 없는 앱이 식별되면 해당 조회에서 기본 설정으로 복귀한다. 창 전환 중 PID나 이미지 이름을 한 번 확인하지 못하면 깜빡임을 줄이기 위해 이전 스냅샷을 유지한다. 두 번 연속 미확인이면 기본 설정으로 복귀하고 다음 조회에서도 감지를 계속한다.
- 자동 전환 시에는 전면 창만 조회. [실행 중인 앱](STAGE-27.md)을 눌렀을 때만 별도로 최상위 창 목록을 조회. 전체 경로는 이름 추출용 임시 버퍼에서만 사용하며 창 제목은 읽지 않음

## 검증

`native` 폴더에서 `cargo test --locked --lib foreground`로 파일명, 조회 간격, 게임 전환, 식별 실패 및 실제 테스트 프로세스 종료를 검사한다. `cargo test --locked --bin music-overlay profiles::`로 프리셋 변경과 원래 설정 보존을 검사한다.

Windows에서 전면 앱을 유지하고 `cargo test --locked --bin music-overlay live_game_rules -- --ignored`를 실행한다. 숨긴 테스트 창에서 실제 전면 앱에 임시로 Gaming과 숨김을 적용한 뒤 자동 전환을 끈다. 클릭 통과, 드래그 방지, 프레임 생성 중단, 기본 입력과 그리기 복원을 확인했다. 앱 이름을 출력하거나 저장하지 않았다. 실게임의 Alt+Tab과 게임 종료 시 화면 검증은 [인수 체크리스트](TASKS.md)에 남겼다.
