# v0.6 네이티브 미디어 엔진

`native/src/media.rs`는 전용 MTA 스레드에서 Windows GSMTC를 읽는다. 재생을 제어하거나 곡 정보와 표지를 파일이나 로그에 남기지 않는다.

## UI 연결

`desktop.rs`에서 워커를 한 번 만들고 전역 미디어 정책을 적용한다. UI가 숨겨진 동안에도 결과를 주기적으로 확인한다.

```rust
use crate::media::MediaWorker;
use std::time::Instant;

// 초기화 후 Desktop에 보관한다.
let worker = MediaWorker::start(&store.active.source);
worker.configure(&store.active.source, &store.media);

// UI 타이머에서 호출한다.
if let Some(snapshot) = worker.try_recv() {
    playback.sample(snapshot, Instant::now());
}

// 설정을 적용한다. 같은 소스에 같은 정책을 다시 적용해도 세션 고정이 유지된다.
worker.configure(&next.source, &store.media);

// 트레이 메뉴를 열 때 목록을 보관하고, 항목을 선택하면 그 목록의 ID를 전달한다.
let sessions = worker.sessions();
if let Some(session) = sessions.get(menu_index) {
    worker.pin(Some(session.id));
}

// 세션 고정 해제 명령을 받았을 때 호출한다.
worker.pin(None);

// 별도의 수동 새로고침 명령을 받았을 때 호출한다.
worker.refresh();
```

`None`이면 표시를 유지한다. `Some(Snapshot::default())`이면 곡과 표지를 지운다. `source`는 앱의 원래 ID이고 시간은 초 단위이며 알 수 없는 값은 0이다. `art`는 백그라운드에서 디코딩한 이미지를 공유하는 `Option<Artwork>`다. 워커를 드롭하면 UI가 기다리지 않고 백그라운드에서 구독과 WinRT 자원을 정리한다.

## 세션 선택

- `auto`는 재생 중인 세션을 먼저 비교한다. 그중 `MediaPolicy.priority`에서 먼저 일치하는 앱이 우선한다. 기본 목록은 Spotify다. 순위가 같거나 재생 중인 세션이 없으면 Windows 현재 세션을 우선하고, 그다음은 열거 순서를 따른다. `excluded`는 자동 선택 후보에만 적용된다. 두 목록에는 소문자 `spotify`, `chrome`, `edge` 별칭이나 소문자로 정규화한 전체 앱 ID를 넣는다.
- 자동 모드에서 `sticky: true`이면 재생 중일 때 선택한 세션이 자격을 유지하는 동안 **그 세션을 계속 선택한다**. 일시정지한 경우와 계속 재생 중인 경우 모두에 적용된다. 이후 더 높은 우선순위의 앱이 재생을 시작하거나 Windows 현재 세션이 바뀌어도 선택은 유지된다. 기존 세션이 닫히거나 정지하거나 자동 제외 목록에 들어가면 기본 자동 순위를 다시 적용한다.
- `current`는 Windows가 지정한 세션만 선택한다. `spotify`, `chrome`, `edge`는 해당 앱의 세션으로 범위를 제한하고, 같은 앱에서 재생 중인 탭을 우선한다. 닫히거나 정지된 세션은 선택 후보에서 제외한다.
- 명시적으로 고정한 세션이 소스 설정과 자동 제외 규칙보다 우선한다. `pin(None)`으로 해제하거나 고정한 세션이 목록에서 사라지거나 닫히거나 정지하면 현재 소스 규칙으로 돌아간다. `configure`는 소스가 바뀔 때 고정을 해제하며, 정책만 바뀌면 기존 고정을 유지한다. `set_source`는 같은 소스로 호출해도 고정을 해제하고 재탐색한다.

## 세션 목록과 갱신

- `sessions()`는 워커에 조회를 요청하거나 기다리지 않고 캐시에서 `Vec<SessionInfo>`를 반환한다. 항목에는 `id`, 원래 앱 ID인 `app`, `title`, `playing`, `selected`, `pinned`가 들어 있다. 새 목록을 받기 전, 캐시가 만료됐거나 갱신 중인 경우에는 빈 목록이 반환될 수 있다.
- 세션 ID는 한 워커에서 같은 WinRT 객체가 연속으로 관찰되는 동안 유지된다. 같은 앱의 탭을 서로 다른 ID로 추적하며 목록 순서가 바뀌어도 ID가 움직이지 않는다. 목록에서 없어진 객체나 관리자 재연결 전의 ID는 무효가 된다. 오래된 메뉴의 ID로 고정을 요청하면 현재 목록에 있는 경우에만 적용한다. ID는 설정에 저장하지 않는다.
- 선택한 세션의 제목은 화면용 곡 정보에서 가져온다. 동일한 앱 ID의 다른 세션은 한 번에 하나씩 제목만 비동기로 조회하고, 시작 후 최대 1.5초까지 상태를 확인한다. 같은 탭의 보조 제목 조회에는 15초 간격을 둔다. 조회 전이나 제목이 없는 경우 트레이에서 빈 제목을 받을 수 있다.
- 목록·현재 세션·재생 상태 변경을 구독하고, 선택한 세션에서는 곡 정보와 시간 변경을 받는다. 평상시 3초마다 재탐색하고, 활성 세션이 없고 관리자 이벤트 구독이 정상일 때는 12초 간격으로 탐색한다. 재생 중에는 약 1초마다 위치를 보정한다. 요청은 종류별로 합치고 표시 결과는 최신 한 건만 보관한다. 소스·정책·고정 변경 전에 시작한 요청의 결과는 버린다.
- 선택한 콘텐츠의 [Windows Thumbnail](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmediaproperties.thumbnail?view=winrt-26100)을 최대 8 MiB까지 읽는다. 음악 앱의 앨범 재킷과 브라우저의 대표 이미지가 같은 필드로 전달된다. 앨범명이 필요하지 않으며 다른 세션의 이미지를 가져오지 않는다.
- 새 곡은 이전 표지를 지우고 텍스트를 먼저 전달한다. 같은 곡의 시간 보정과 정기 탐색에는 표지를 재사용하며 곡 정보 변경 이벤트나 수동 새로고침 때 다시 읽는다. 이미지가 없거나 손상됐거나 완전히 투명하면 같은 곡의 유효한 표지를 유지하고 0.35초, 1초, 3초, 10초, 이후 30초 간격으로 재시도한다.
- 비동기 작업은 각 1.5초 후 취소를 요청한다. 개별 세션의 조회 오류는 다른 세션과 격리한다. 선택한 세션의 곡 정보를 읽지 못하거나 제목·아티스트·앨범이 모두 비면 화면에 빈 결과를 보낸다. 관리자 연결이나 목록 전체 조회가 실패하면 캐시를 비우고 약 1초 뒤 다시 연결한다. 동기식 OS 호출은 강제 중단할 수 없어 마지막 유효 결과가 7초 이상 지나면 다음 `try_recv()`에서 화면을 비운다.

## 검증과 제한

저장소 루트에서 PowerShell로 미디어 자동 테스트를 실행한다.

```powershell
. .\scripts\native-env.ps1
Set-Location -LiteralPath native
cargo test --offline --locked --test media
```

자동 테스트는 선택 순위와 예외 정책, 세션 ID 수명, 고정 해제 조건, 오래된 요청 차단, 시간 보정, 합성 WinRT 스트림, 표지 재시도를 확인한다. 관리자 연결·이벤트 구독과 워커 종료를 확인하는 테스트 두 개는 대화형 Windows 환경이 필요하다. 별도의 `artwork` 통합 테스트는 표지가 있는 실제 세션이 필요하다.
