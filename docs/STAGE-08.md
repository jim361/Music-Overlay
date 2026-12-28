# 08 · VC 런타임 없이 배포하기

[사전 점검](PRE_RELEASE_REVIEW-v0.7.0.md)에서 v0.7.0이 `VCRUNTIME140.dll`을 직접 불러오는 것을 확인했다. v0.7.1부터 [빌드 스크립트](../scripts/build_exe.ps1)에서 대상 아키텍처를 `x86_64-pc-windows-msvc`로 고정하고 대상 프로그램에 `-C target-feature=+crt-static`을 적용한다. 호스트 빌드 도구에는 적용하지 않으며 기존 환경 변수는 빌드 후 복원한다. [Windows Build](../.github/workflows/windows-build.yml)도 같은 스크립트를 호출한다.

## 확인 방법

저장소 루트에서 `./scripts/build_exe.ps1 -Offline -CheckOnly`를 실행하면 기존 배포용 파일을 교체하지 않고 빌드 검사까지 진행한다. 패키징할 때는 `-CheckOnly`를 뺀다. 일반 `cargo build`의 결과를 배포본으로 사용하지 않는다.

[검사 스크립트](../scripts/check_native.ps1)는 실행 파일의 버전을 Cargo.toml과 대조하고 MSVC의 dumpbin으로 x64 형식과 가져오는 DLL 목록을 검사한다. 빌드 도구의 PATH 또는 Visual Studio Installer의 vswhere로 dumpbin을 찾는다. 검사를 실행할 수 없거나 외부 VC 런타임이 감지되면 복사와 패키징을 중단한다.

## 검증

- 로컬 오프라인 릴리스 빌드와 x64·버전·의존성 검사를 통과했다. 빌드 전후 환경 변수 값이 같았다.
- 숨김 모드에서 예시 곡으로 2초 실행한 뒤 정상 종료했다.
- v0.7.0 실행 파일을 둔 채 v0.7.1 ZIP 패키징을 시도했을 때 버전 불일치로 중단됐다.
- VC 재배포 패키지가 없는 별도 Windows PC에서 설치·실행하는 항목은 [외부 테스트](TASKS.md)에서 확인한다.
