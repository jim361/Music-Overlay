# 네이티브 설정 창

## 연결

`native/src/main.rs`에 `mod panel;`을 선언한다. UI 스레드에서 채널을 한 번 만들고, 설정 창을 열 때만 `open`을 호출한다. 이미 열려 있으면 기존 `HWND`를 활성화한다.

```rust
// open_settings(app: &mut Desktop, hwnd: &mut HWND, tx: &mpsc::Sender<panel::Action>)
let settings = app.store.active.clone();
match panel::open(
    &app.store,
    app.media_apps(),
    game::startup_enabled(),
    tx.clone(),
) {
    Ok(handle) => {
        *hwnd = handle;
        app.preview(Some(settings));
    }
    Err(error) => shell::warn(&error),
}
```

`open`은 `Result<HWND, String>`을 반환한다. 메시지 루프에서 창이 살아 있는 동안 `IsDialogMessageW(hwnd, &msg)`를 먼저 호출하고, 처리되지 않은 메시지만 번역·배포한다. 매 반복에서 채널의 `rx.try_iter()`를 순서대로 처리한다.

| 이벤트 | 호출 측 처리 |
| --- | --- |
| `Preview(s)` | 임시 오버레이에만 반영한다. |
| `Apply(s, rules)` | 전역 규칙과 표시 설정을 함께 검사하고 적용·저장한다. |
| `SavePreset(name, s)`, `DeletePreset(name)` | 사용자 프리셋을 즉시 변경하고 저장한다. |
| `Startup(on)` | 사용자가 직접 토글한 경우에만 시작 프로그램 등록을 변경한다. |
| `Closed` | 보관한 창 핸들을 비우고 `app.preview(None)`으로 확정된 설정을 표시한다. |

## 동작

- **일반**에서 한글·영어, 소스, 표시 모드, 유휴 시 숨김, 시작 시 실행을 고른다. 곡 변경 시 표시 시간은 1~60초다.
- **미디어**에서는 자동 선택에 쓸 우선순위와 제외 목록을 쉼표로 입력한다. 앱 목록에서 선택한 항목을 추가하면 반대 목록에서 제거된다. 앱 ID는 소문자 기준으로 중복을 제거하며 각 목록은 32개까지다. 일시정지 유지도 이 페이지에 있다. 확인하면 전역 규칙을 저장하고 취소하면 버린다. 프리셋은 전역 규칙을 바꾸지 않는다.
- **레이아웃**에서 다섯 표시 항목 중 하나 이상을 선택한다. 모서리·자유 배치, 여백 0~300, 텍스트 폭 180~760, 불투명도 0~100%, 위치 잠금, 클릭 통과, 제목 스크롤과 애니메이션을 조절한다. 자유 배치 좌표와 드래그는 호출 측에서 관리한다.
- **글꼴과 색**에서 설치된 글꼴과 왼쪽·가운데·오른쪽 정렬을 선택한다. 제목·상세·시간 크기는 각각 9~32, 8~28, 8~24다. 색상은 `#RRGGBB` 또는 Windows 색 선택창으로 지정한다. 자동 포인트를 켜면 수동 포인트 색은 보존하고 입력만 끈다.
- **글자 효과**에서 외곽선 두께를 끄기 또는 0.5~3px로 선택한다. 자동 색상은 줄별로 적용한다. 자동 선택을 해제하면 수동 색상을 편집할 수 있다. 그림자 표시를 켜면 색과 강도, 거리를 조절할 수 있다. 효과를 꺼도 수동 색상은 보존한다.
- **프리셋**을 선택하면 전달받은 설정 전체를 미리 본다. Gaming, Desktop, Minimal은 새 이름으로 저장할 수 있다. 사용자 이름은 앞뒤 공백을 제거한 뒤 1~64자로 제한한다. 저장·덮어쓰기·삭제는 창의 목록에도 즉시 반영한다.

값을 바꾸면 미리보기를 전송한다. 숫자는 범위 안으로 보정하고, 비어 있는 숫자와 미완성 색상은 포커스가 떠날 때 마지막 유효값으로 복원한다. 초기화는 `Settings::default()`를 미리 본다. 확인은 `Apply` 후 `Closed`를 전송한다. 취소·Esc·X는 `Closed`만 전송한다. 이미 처리한 프리셋 변경과 시작 설정은 유지된다.

## 검증과 제한

```powershell
. .\scripts\native-env.ps1
Set-Location -LiteralPath native
cargo test --offline --locked --test panel
cargo clippy --offline --locked --test panel --no-deps -- -D warnings
rustfmt --edition 2024 --check src/panel.rs tests/panel.rs
```

Win32 창 테스트 6개가 입력과 이벤트 순서, 키보드 탐색, 프리셋 변경, 시작 설정 분리, 창 파괴와 반복 개폐를 검사한다. 글자 효과 테스트는 두 언어, 수동 색상 입력, 잘못된 값 복원, 적용 후 별도 파일 저장, 재개방 및 취소를 확인한다. 디버그 테스트에서 한 번 발생한 접근 오류와 재검사 결과는 [검증 기록](VALIDATION.md)에 남겼다.

창은 시스템 대화상자 단위와 글꼴을 사용하며 DPI 인식은 호스트의 설정을 따른다. 서로 다른 배율의 모니터 사이 이동은 실기 검증하지 않았다. 파일 저장과 시작 프로그램 등록은 호출 측 책임이며, 저장 실패를 창의 로컬 목록에 되돌려 전달하는 채널은 없다.
