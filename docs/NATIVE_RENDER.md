# Windows 오버레이 렌더링

`native/src/main.rs`에서 `mod render;`로 연결한다. `desktop.rs`에서 `use crate::render::{Content, Renderer};`로 가져온 뒤 창마다 `Renderer::new()`를 한 번 호출한다. 같은 인스턴스에 현재 설정 `s: &Settings`, 미디어 스냅숏 `t: &Snapshot`, 보간된 재생 위치 `position`을 전달한다.

```rust
let content = Content {
    title: &t.title,
    artist: &t.artist,
    album: &t.album,
    position,
    duration: t.duration,
    playing: t.playing,
    art: t.art.as_ref(),
};
let dpi = self.shell.dpi();
let elapsed_ms = self.playback.elapsed(now);
let frame = self.renderer.draw(s, &content, dpi, elapsed_ms);
let pos = game::place(&s.corner, s.margin, s.x, s.y, frame.width, frame.height, dpi);
self.shell.paint(pos, frame.width, frame.height, &frame.bgra, alpha)?;
```

`position`과 `duration`은 초 단위이고 `elapsed_ms`는 곡 전환부터 지난 밀리초다. 프레임은 위에서 아래 순서의 premultiplied BGRA이며 행 길이는 `width * 4`바이트다. 창 위치와 표시 여부, `UpdateLayeredWindow`의 전체 창 알파 `alpha`는 호출 측에서 처리한다. 평상시에는 255를 전달한다.

## 표시 규칙

- `width`는 텍스트 영역의 논리 픽셀 너비다. 숨긴 행과 빈 행의 여백을 제거한다. 표지만 켜면 96 DPI에서 100×100 크기이고, 표지를 끄면 텍스트 영역과 양쪽 여백만 남는다. 표시할 요소가 전혀 없으면 투명한 1×1 프레임을 반환한다.
- 제목·아티스트·앨범이 모두 비었고 제목이나 상세 표시가 켜져 있으면 시간과 진행 막대를 생략하고 ‘재생 중인 미디어 없음’ 또는 ‘No media playing’을 표시한다. 재생 길이가 0 이하이거나 유한하지 않으면 전체 시간에 `--:--`를 표시하고 진행 막대를 비운다.
- `opacity`는 카드 배경과 테두리에만 적용한다. 글자와 표지는 자체 알파를 유지한다. 글꼴에 한글 글리프가 없으면 해당 줄에 맑은 고딕을 사용한다. 텍스트와 시간 단독 표시는 `align`에 따라 정렬한다.
- 기본값은 한 줄 말줄임이다. `scroll`이 켜져 있고 재생 중일 때만 넘치는 제목이 양 끝에서 1.2초씩 멈추며 초당 32 논리 픽셀로 왕복한다. 호출 측이 프레임을 갱신해야 움직인다.
- PNG·JPEG·WebP·BMP 표지를 중앙 정사각형으로 잘라 축소 또는 확대한다. 표지가 없거나 손상됐거나 완전히 투명하면 레코드와 파형 아이콘을 그린다.
- `auto_accent`는 표지의 채도와 색상별 면적을 고려해 진행 막대와 배경에 쓸 색을 고른다. 제목만 표시하고 표지와 진행 막대를 꺼도 배경 불투명도가 0%보다 크면 배경에 반영한다. 적합한 색이 없으면 기본 배경을 유지하고 진행 막대에는 설정한 포인트 색을 사용한다.

## 캐시와 제한

글자 외곽선은 `outline_half_px`(0~6)에 0.5px과 배율을 곱한 두께다. 0이면 생성하지 않는다. `outline_auto`는 각 줄의 글자 색에서 sRGB 상대 휘도를 계산해 검정과 흰색 중 대비가 큰 색을 고른다. 화면 캡처가 필요하지 않다. 수동 모드에서는 `outline_color`를 사용한다.

글자 마스크의 가장자리에서 두 방향으로 거리를 계산해 외곽선 마스크를 만든다. 같은 글자·글꼴·배율·두께에서는 마스크를 재사용하고 색만 바꿀 수 있다. `shadow_enabled`를 켜면 외곽선이 포함된 모양을 `shadow_distance`(1~6px)만큼 오른쪽과 아래로 옮겨 `shadow_color`와 `shadow_opacity`(0~100%)로 그린다. 그림자, 외곽선, 본문 순서로 모든 줄을 합성하고 스크롤 중인 쪽은 같은 경계에서 흐리게 처리한다.

예시 곡으로 확인한 [자동 외곽선](images/outline.png)과 [수동 외곽선 및 그림자](images/shadow.png)는 192 DPI에서 생성한 투명 PNG다.

공유 이미지의 참조와 출력 변 길이를 비교해 한 장만 메모리에 캐시한다. 같은 곡에서 늦게 도착하거나 길이가 같은 다른 표지로 교체돼도 갱신한다. 표지를 숨긴 경우 자동 포인트를 껐거나 진행 막대와 배경이 모두 보이지 않으면 표지 캐시 갱신을 건너뛴다. 배경과 네 줄의 글자 마스크도 재사용한다. GDI 메모리 DC, 글꼴, DIB는 마스크 생성 직후 해제한다.

표지는 인코딩된 크기 8 MiB, 가로·세로 각각 4096픽셀까지 받는다. 디코더에 96 MiB 할당 제한을 요청한다. 백그라운드에서 디코딩한 뒤 최대 512×512픽셀을 공유하며 UI는 이를 표시 크기로 조절한다. 한 줄은 UTF-8 기준 4096바이트, 스크롤 마스크는 8192 물리 픽셀까지 사용한다. DPI는 72~480으로 제한하며 0이면 96을 사용한다.

## 검증

저장소 루트에서 PowerShell로 실행한다.

```powershell
. .\scripts\native-env.ps1
Set-Location native
cargo test --offline --locked --test render
cargo test --offline --locked --test render -- --ignored --test-threads=1 --nocapture
cargo clippy --offline --locked --test render --no-deps -- -D warnings
```

Windows에서 일반 테스트 9개와 별도 테스트 2개가 통과했다. 표시 조합 32종, 픽셀 순서와 알파, 한영 안내, 정렬과 스크롤, 네 가지 표지 형식, 늦은 표지 교체, 포인트 색과 진행률을 확인했다. 제목만 표시할 때는 표지 교체·제거에 따른 배경색 변화와 불필요한 표지 캐시 갱신 생략도 검사한다. 효과는 96·144·192 DPI의 두께별 면적, 실제 그림자 위치와 강도, 자동·수동 외곽선, 원래 글자 색 보존을 검사한다. `native/target/render-*.png`에는 예시 곡으로 만든 투명 배경과 그림자 예시가 포함된다.
