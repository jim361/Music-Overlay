# 게임 중 오버레이 입력과 위치

`native/src/main.rs`에서 `mod game;`으로 연결한다. 창 생성, 표시 상태, 드래그와 위치 잠금, 미재생 숨김, 설정 저장은 호출 측에서 처리한다.

## 창과 단축키

UI 스레드에서 `WS_EX_LAYERED | WS_EX_NOACTIVATE`를 지정해 창을 만든 뒤 `game::apply_input(hwnd, settings.click_through)?;`를 호출한다. 옵션이 바뀔 때도 같은 함수를 쓴다. 기존 확장 스타일 중 `WS_EX_TRANSPARENT`만 바뀐다.

창을 만든 뒤 [Hotkeys](../native/src/hotkeys.rs)가 동작별로 단축키를 등록한다. 키를 길게 눌러도 반복 입력을 받지 않는다. 등록에 실패하면 설정과 트레이에 실제 상태를 표시한다. `WM_HOTKEY`의 식별자와 키 조합을 현재 등록과 대조한다. 창 파괴 전 등록 해제와 변경 실패 시 복구는 [파트 25](STAGE-25.md) 참고.

## 위치 복원

```rust
let layout = game::Placement::new(
    &settings.corner, POINT { x: settings.x, y: settings.y },
    profiles.monitor(), shell.dpi(),
);
let frame = renderer.draw(settings, &content, layout.dpi, elapsed);
let (left, top) = layout.place(settings.margin, frame.width, frame.height);
```

- `tl`, `tr`, `bl`, `br`의 기본값은 주 모니터 작업 영역. [게임별 화면 옵션](STAGE-28.md)이 켜진 활성 규칙은 게임 창 기준. 설정 미리보기에는 게임 화면을 전달하지 않음
- 그리기 전에 화면과 배율을 결정하고 카드 크기와 여백에 같은 DPI 사용. 좌표와 최종 창 크기는 물리 픽셀. 모니터 DPI 조회 실패 시 오버레이 창 DPI, 모니터 정보 조회 실패 시 주 화면 기준으로 복귀
- `free`는 저장한 좌측 상단에 가장 가까운 모니터를 선택한다. 음수 좌표도 유지하며 작업 영역을 벗어나는 만큼만 이동한다. 창이 더 큰 축은 작업 영역의 시작점에 맞추고 창 크기는 유지한다.

## 로그인 시 자동 시작

`game::startup_enabled()`는 읽기 전용이다. `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 아래 `MusicSkinOverlay` 값이 큰따옴표로 감싼 현재 실행 파일 경로와 일치할 때만 참이다. 실행 파일을 옮겼거나 읽기에 실패하면 거짓이다. Windows의 시작 앱 차단 상태는 확인하지 않는다.

사용자가 직접 옵션을 바꾼 이벤트에서만 `game::set_startup(checked)?;`를 호출한다. 켜면 해당 값에 인수 없는 UTF-16 명령을 `REG_SZ`로 기록한다. [Windows Run 명령 길이 제한](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys)에 맞춰 큰따옴표 포함 260 UTF-16 코드 단위를 넘으면 오류를 반환한다. 끄면 해당 값만 삭제하며 이미 없으면 성공한다.

## 검증

저장소 루트에서 PowerShell로 실행한다.

```powershell
. .\scripts\native-env.ps1
Set-Location -LiteralPath native
cargo test --offline --locked --test game
cargo clippy --offline --locked --test game --no-deps -- -D warnings
```

독립 테스트 9개와 Clippy를 통과했다. 스타일 비트, 단축키 상수, 모니터 조회와 위치 계산, 실행 경로 인용과 길이를 검증했다. 음수 좌표 및 모니터 분리 상황은 가상 작업 영역으로 검사했다.

통합 테스트에서 숨겨진 실제 오버레이의 클릭 통과 비트 전환과 위치 잠금을 확인했다. Windows 사용자 세션에서 `cargo test --locked --test window -- --ignored --test-threads=1`로 Ctrl+Alt+O 등록과 해제를 두 차례 확인했다. 이 검사는 해당 키를 잠깐 점유하므로 기본 테스트에서 제외한다. 게임 속 실제 마우스 입력과 자동 시작 등록·삭제 및 로그인 동작은 별도 검증 대상이다.
