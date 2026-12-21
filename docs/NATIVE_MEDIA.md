# v0.3.1 네이티브 미디어 엔진

`native/src/media.rs`는 전용 MTA 스레드에서 Windows GSMTC를 읽는다. 재생을 제어하거나 곡 정보와 표지를 파일이나 로그에 남기지 않는다.

## UI 연결

`main.rs`의 `mod media;`로 연결하고 `desktop.rs`에서 워커를 한 번만 만든다. UI가 숨겨진 동안에도 주기적으로 결과를 확인한다.

```rust
use crate::media::MediaWorker;
use std::time::Instant;

// 초기화 후 Desktop에 보관한다.
let worker = MediaWorker::start(&store.active.source);

// UI 타이머에서 호출한다.
if let Some(snapshot) = worker.try_recv() {
    playback.sample(snapshot, Instant::now());
}

// 소스 설정을 변경할 때 호출한다. 재탐색도 함께 요청된다.
worker.set_source(&next.source);

// 별도의 수동 새로고침 명령을 받았을 때 호출한다.
worker.refresh();
```

`None`이면 표시를 유지한다. `Some(Snapshot::default())`이면 곡과 표지를 지운다. `source`는 앱의 원래 ID이고 시간은 초 단위이며 알 수 없는 값은 0이다. `art`는 백그라운드에서 디코딩한 이미지를 공유하는 `Option<Artwork>`다. 워커를 드롭하면 UI가 기다리지 않고 백그라운드에서 구독과 WinRT 자원을 정리한다.

## 선택과 갱신

- `auto`는 재생 중인 Spotify, 다른 재생 세션, Windows 현재 세션 순으로 선택한다. 같은 순위에서는 현재 세션을 우선하고 나머지는 열거 순서를 따른다. `current`는 Windows가 지정한 세션만 사용한다.
- `spotify`, `chrome`, `edge`는 앱 ID를 대소문자 구분 없이 비교한다. 같은 앱에서는 재생 중인 탭이 일시 정지된 탭보다 우선한다. 닫히거나 정지된 세션은 제외한다. 해당 세션이 없거나 제목·아티스트·앨범이 모두 비면 빈 결과를 보낸다.
- 목록·현재 세션·재생 상태 변경을 구독하고 선택한 세션에서 곡 정보와 시간 변경을 받는다. 3초마다 전체 목록을 재탐색하고 재생 중에는 약 1초마다 위치를 보정한다. 요청은 종류별로 합치고 결과는 최신 한 건만 보관한다. 소스 전환 전에 시작한 요청의 결과는 버린다.
- 선택한 콘텐츠의 [Windows Thumbnail](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmediaproperties.thumbnail?view=winrt-26100)을 최대 8 MiB까지 읽는다. 음악 앱의 앨범 재킷과 브라우저의 대표 이미지가 같은 필드로 전달된다. 앨범명이 필요하지 않으며 다른 세션의 이미지를 가져오지 않는다.
- 새 곡은 이전 표지를 지우고 텍스트를 먼저 전달한다. 같은 곡의 시간 보정과 정기 탐색에는 표지를 재사용하며 곡 정보 변경 이벤트나 수동 새로고침 때 다시 읽는다. 이미지가 없거나 손상됐거나 완전히 투명하면 같은 곡의 유효한 표지를 유지하고 0.35초, 1초, 3초, 10초, 이후 30초 간격으로 재시도한다.
- 비동기 작업은 각 1.5초 후 취소를 요청한다. 관리자 연결이나 조회 실패 시 빈 결과를 보내고 약 1초 후 재연결한다. 동기식 OS 호출은 강제 중단할 수 없어 마지막 유효 결과가 7초 이상 지나면 다음 `try_recv()`에서 화면을 비운다.

## 검증과 제한

저장소 루트에서 PowerShell로 실행한다.

```powershell
. .\scripts\native-env.ps1
Set-Location -LiteralPath native
cargo test --offline --locked --test media
cargo test --offline --locked --test media live_manager_connects_and_registers_both_events -- --ignored --exact
cargo test --offline --locked --test artwork live_thumbnail_reaches_card -- --ignored --exact --nocapture
```

이미지 검사는 표지가 있는 실제 Windows 세션이 필요하다. Spotify와 앨범명이 없는 Chrome에서 대표 이미지가 기본 아이콘을 대체하는지 렌더링 결과를 비교했다.

일반 테스트 14개에서 선택 순위, 잔상 제거, 시간 보정, WinRT 메모리 스트림, 표지 재시도, 이벤트 병합, 종료를 확인했다. 별도 연결 검사 1개는 GSMTC 접근이 가능한 Windows 사용자 세션에서 관리자 연결, 이벤트 등록과 결과 전달을 확인했다. 빈 세션도 정상 결과다. 샌드박스에서는 연결이 차단될 수 있다. 실제 플레이어의 곡 전환, 여러 브라우저 탭의 동시 재생, 표지 지연은 실기기로 재현하지 않았다.
