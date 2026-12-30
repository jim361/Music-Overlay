# Windows x64 빌드와 검증

저장소 루트에서 PowerShell을 사용한다. 새 PC에는 Rust stable MSVC, Visual Studio C++ 빌드 도구와 Windows SDK가 필요하다. 설치 마법사 생성에는 [Inno Setup 6](https://jrsoftware.org/isdl.php)이 필요하다. 이 프로젝트에서 검증한 조합은 Rust 1.100.1과 Inno Setup 6.7.4다. 메모리 측정 스크립트에만 Python 3.10 이상이 필요하다.

## 빌드

```powershell
. .\scripts\native-env.ps1
.\scripts\build_exe.ps1
.\scripts\package_release.ps1
.\scripts\build_installer.ps1
.\scripts\test_release.ps1
```

배포용 실행 파일은 `x86_64-pc-windows-msvc` 전용 타깃에서 VC 런타임을 정적으로 링크한다. 빌드와 패키징에서 MSVC dumpbin으로 아키텍처와 런타임 의존성을 검사한다. `-CheckOnly`로 실행 파일 복사를 생략할 수 있다. [실행 파일 검사](STAGE-08.md)를 참고한다.

`test_release.ps1`은 EXE와 설치본의 제품 버전, ZIP 항목 수와 각 파일의 SHA-256 일치를 검사한다. 설치 프로그램은 실행하지 않는다. 개발 브랜치의 CI에서는 `-Version dev-<커밋 해시>`를 전달한다. 설치 파일명과 별도로 제품 버전은 Cargo.toml의 값을 사용한다.

[파트 16](STAGE-16.md)부터 포터블 한영 설명서의 인라인 링크도 ZIP 내부에서 검사한다. 언어 간 이동은 ZIP에 포함된 파일명으로, 빌드 안내는 두 문서 모두 같은 GitHub 커밋의 `docs/RELEASE.md`로 연결한다. 새 버전에서 주소를 변경할 때는 대상 커밋의 GitHub 문서도 직접 확인한다. 패키지 검사에서는 네트워크에 접속하지 않는다.

`native-env.ps1`은 프로젝트 전용 `.tools\cargo`가 있으면 현재 PowerShell에서만 사용한다. 없으면 기존 PATH를 유지한다. 최초 빌드에서 Cargo가 종속성을 받는다. 이후 `build_exe.ps1 -Offline`으로 캐시를 사용할 수 있다. `ISCC.exe`는 프로젝트의 `.tools\inno`, PATH, Program Files의 Inno Setup 6 순서로 찾는다. CI는 [Inno Setup 6.7.4](https://github.com/jrsoftware/issrc/releases/tag/is-6_7_4)의 해시를 확인한 다음 [포터블 옵션](https://jrsoftware.org/inno-setup/documentation/topic_technotes.htm)으로 준비한다.

- `dist\native\MusicSkinOverlay.exe`는 단독 실행 파일이다.
- `artifacts\MusicSkinOverlay-v0.8.0-win-x64.zip`은 실행 파일, 라이선스, 한영 사용 설명서를 포함한다.
- `artifacts\MusicOverlaySetup-v0.8.0-win-x64.exe`는 기존 AppId를 유지한 설치 마법사다. 사용자 설정은 설치 디렉터리 밖에 저장된다. [파트 14](STAGE-14.md)는 구버전 정리 기준을, [파트 20](STAGE-20.md)은 새 설정 창이 포함된 로컬 빌드의 해시를 기록한다.

## 로컬 바탕화면 실행 파일

첫 복사 때 저장소 루트에서 `.\scripts\build_exe.ps1 -Desktop` 실행. 이후 **이 작업 폴더**에서 같은 스크립트를 실행하면 일반 빌드와 `-Offline` 빌드가 모두 바탕화면의 `MusicSkinOverlay.exe`를 갱신한다. Windows가 알려 주는 바탕화면 위치를 사용한다.

- 배포 후보로 교체하기 전에 실행 중인 바탕화면 앱은 트레이에서 종료. 빌드가 기존 앱을 강제로 종료하지 않음
- [복사 도구](../scripts/copy_desktop.ps1)가 임시 복사본을 검증한 뒤 이전 파일과 교체. 이 작업 폴더의 `.tools\desktop-copy.sha256`에 마지막 해시만 저장. 대상이 다른 파일·수정본·링크이면 보호하고 오류 표시
- 이번 빌드에서만 건너뛰려면 `-NoDesktop` 사용. 연동 해제는 위 기록 파일만 삭제. 새로 복제한 저장소, `-CheckOnly`, CI는 자동 복사하지 않음
- 로컬 빌드 편의 기능으로 제공. 설치 프로그램의 바탕화면 바로 가기 선택과 독립적이며 사용자가 앱을 실행할 때 GitHub에서 자동 다운로드하지 않음

## 테스트

```powershell
. .\scripts\native-env.ps1
$env:MUSIC_OVERLAY_EXE = (Resolve-Path .\dist\native\MusicSkinOverlay.exe).Path
Set-Location native
cargo fmt --all -- --check
cargo clippy --all-targets --locked --no-deps -- -D warnings
cargo test --locked --all-targets -- --test-threads=1
cargo test --locked --test media_burst -- --ignored --test-threads=1 --nocapture
```

화면을 사용할 수 있는 Windows 세션에서만 다음 추가 검사를 실행한다. 실제 오버레이를 먼저 닫는다. 단축키 검사 중 Ctrl+Alt+O와 Ctrl+Alt+Shift+F9~F11을 잠깐 점유한다. 수명 주기 검사 4건은 별도 앱과 임시 프로필로 설정 이관, 단축키 재시작과 현재 곡 다시 보기를 확인한다. `MUSIC_OVERLAY_071_EXE`에 검증한 이전 EXE 경로를 지정하면 v0.7.1에서 저장한 직후의 설정도 검사한다. 미지정 시 [구버전 표본](../native/tests/fixtures/v0.7.1-native.json)을 사용한다. 시작 프로그램 등록은 바꾸지 않는다.

```powershell
cargo test --locked --test media --test render --test session_picker --test artwork -- --ignored --test-threads=1 --nocapture
cargo test --locked --bin music-overlay live_game_rules -- --ignored --test-threads=1
cargo test --locked --bin music-overlay live_collision -- --ignored --test-threads=1
cargo test --locked --test window -- register_and_release --ignored --test-threads=1
cargo test --locked --test lifecycle -- --ignored --test-threads=1
Set-Location ..
```

세션 선택과 표지 검사는 대표 이미지가 있는 실제 미디어 세션을 준비한다. 활성 창 검사는 일반 앱 하나를 앞에 두고 진행한다. 테스트 창은 숨긴 상태로 전면 앱에만 임시 규칙을 적용한다. 설정 파일을 변경하거나 앱에 입력을 보내지 않는다.

저장소 루트에서 [플레이어별 읽기 검사](STAGE-29.md) 실행. 진단 명령의 성공 여부와 각 앱의 결과는 별개다. 모니터 2대 이상 연결 시 [숨김 창 이동 검사](STAGE-28.md)도 진행한다.

```powershell
cargo test --locked --manifest-path native/Cargo.toml --test live_media -- --ignored --nocapture
cargo test --locked --manifest-path native/Cargo.toml --test window -- move_hidden --ignored --test-threads=1
```

Spotify와 Chrome 양쪽에서 제목과 표지 정보가 제공되는 경우에만 저장소 루트에서 다음 검사를 추가 실행한다. 테스트용 미디어 워커의 세션 선택만 20회 바꾼다.

```powershell
cargo test --locked --manifest-path native/Cargo.toml --test live_switch -- --ignored --nocapture
```

`cargo test --locked --test render -- --ignored preview`는 네이티브 테스트 프레임을 `native\target\render-*.png`로 출력한다.

## 진단

- `--dummy --open-settings`로 실제 미디어 없이 설정과 예시 곡을 표시한다.
- `--probe --exit-after 5`는 숨겨진 창에서 5초간 동작한다. 사용자 설정을 읽거나 쓰지 않고 트레이와 단축키도 등록하지 않는다.
- 일반 실행에서 `--exit-after N`을 지정하면 N초 후 종료한다. 1에서 600까지 허용한다.

```powershell
python -B scripts\measure_memory.py dist\native\MusicSkinOverlay.exe
python -B scripts\measure_memory.py dist\native\MusicSkinOverlay.exe --dummy
```

`--seconds 120`처럼 5~599초를 지정할 수 있다. 처음 3초를 제외하고 작업 집합과 커밋은 중앙값, 최대 작업 집합은 최댓값을 출력한다. CPU 비율은 커널·사용자 CPU 시간의 합을 표본 간 경과 시간으로 나눈 논리 코어 1개 기준 값이다. 핸들은 첫 표본, 마지막 표본과 최댓값을 표시한다.

메모리 측정은 Windows 미디어 서비스 연결이 가능한 사용자 세션에서 실행한다. 샌드박스에서 연결이 차단되면 실제 환경과 직접 비교할 수 없다. [측정 결과](VALIDATION.md)

실제 사용 중인 오버레이 한 개를 관찰할 때는 저장소 루트에서 `.\scripts\observe_overlay.ps1 -ExpectedExe .\dist\native\MusicSkinOverlay.exe -Summarize` 실행. 기본 4시간, 30초 간격. 기본 대상 버전은 `native/Cargo.toml`에서 읽고 정식판 비교에는 `-ExpectedVersion 0.7.1`과 해당 EXE 경로 사용. CSV 이름에 실제 제품 버전과 실행 파일 해시 앞 12자리 포함. 짧은 확인은 `-Seconds 10 -Interval 2`로 지정. [실사용 확인표](STAGE-30-MANUAL.ko.md) 참고.

## 배포

[Windows Build](../.github/workflows/windows-build.yml)는 Node.js 24를 사용하는 [checkout v7.0.1](https://github.com/actions/checkout/releases/tag/v7.0.1), [upload-artifact v7.0.2](https://github.com/actions/upload-artifact/releases/tag/v7.0.2), [download-artifact v8.0.2](https://github.com/actions/download-artifact/releases/tag/v8.0.2)의 커밋을 고정한다. 버전을 올릴 때는 `action.yml`의 `runs.using`을 확인하고 다운로드 단계 두 곳을 함께 갱신한다.

`develop/v0.8`에 푸시하면 빌드가 끝난 뒤 업로드한 ZIP과 설치 프로그램을 임시 폴더로 다시 받는다. 다운로드 액션은 아카이브의 해시를 검증하고, .NET이 바깥쪽 압축만 푼다. 이렇게 하면 액션 내장 압축 해제 단계의 Node.js `Buffer()` 경고를 피하면서 원본 포터블 ZIP을 유지할 수 있다. 태그 배포도 같은 다운로드 설정과 압축 해제 코드를 사용한다.

개발 브랜치에서는 파일 개수, 이름과 SHA-256이 원본과 일치해야 한다. 실행 로그에서 두 파일의 `Verified download`와 Node.js 경고 유무를 확인한다. 이 검사는 릴리스를 생성하지 않는다.

`develop/v0.8` 푸시의 GitHub 호스팅 Windows 작업에서만 [설치 검사](../scripts/test_installer_ci.ps1)를 실행한다. 기존 공개 v0.3.0 설치본의 해시를 먼저 검증한다. 설치와 제거 후 설정과 사용자 파일의 해시가 다르거나, 원본 상태인 v0.3.0 위에 덮어쓴 뒤 지원 파일이 남으면 CI가 실패한다. [파트 21](STAGE-21.md)에서는 네이티브 재설치 전부터 있던 Python 파일과 LICENSE, 편집·잠금 파일 및 연결 지점 보호도 검사한다.

[파트 31](STAGE-31.md)부터 공개 v0.7.1 설치본도 해시 대조 후 별도 한글 경로에 설치. 원본 EXE 해시를 확인하고 기존 경로 자동 인식, 설정 유지, 복구·제거·재설치와 실제 두 EXE 간 설정 왕복을 검사한다. 로컬에서는 설치본을 실행하지 않고 [별도 폴더 복사 검사](../scripts/test_desktop_copy.ps1)와 포터블 검증을 진행한다.

버전은 `native/Cargo.toml`에서 관리하고 `Cargo.lock`을 함께 갱신한다. 빌드 시 실행 파일에 버전이 포함된다. ZIP과 설치 파일은 기본적으로 이 버전으로 이름을 짓는다. 이전 버전 산출물이 섞이지 않도록 패키징 전에 새로 빌드한다.

[Windows Build](../.github/workflows/windows-build.yml)는 브랜치 및 PR에서 네이티브 빌드, 테스트와 패키징을 수행한다. GitHub Release는 버전에 일치하는 v 태그를 원격에 푸시하는 경우만 생성한다. 공개 전 [미확인 항목](TASKS.md)과 코드 서명 여부를 검토한다. 로컬 빌드만으로는 외부에 공개되지 않는다.
