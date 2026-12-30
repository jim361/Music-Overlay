# 31 · v0.8.0 업그레이드 검사와 배포 후보

2026-12-30 · [진행표](TASKS-v0.8.md) · [실사용 확인표](STAGE-30-MANUAL.ko.md) · [한영 릴리스 노트 초안](RELEASE-NOTES-v0.8.0.md)

## 판정

**개발 브랜치에서 후보판 테스트 진행, 정식 배포 보류.** [파트 30](STAGE-30.md)의 단기 비용은 조사 기준 이내. 실제 게임의 입력·포커스, 4시간 자원 추세와 플레이어 전환은 확인 대기. 혼합 배율에서 이동과 분리·재연결을 검증하지 못하면 게임 모니터 자동 추적의 공개 범위를 재검토. Radeon 실기 결과 없음.

최종 후보 커밋의 [Windows Build](https://github.com/jim361/Music-Overlay/actions/workflows/windows-build.yml?query=branch%3Adevelop%2Fv0.8)에서 설치 검사 및 내려받은 산출물 대조까지 성공해야 함. 태그 발행과 main 반영은 별도 결정. 현재 정식판은 [v0.7.1](https://github.com/jim361/Music-Overlay/releases/tag/v0.7.1).

## 업그레이드 검증

기존 v0.3.0 이전 검사에 v0.7.1에서 바로 업데이트하는 경로 추가. 로컬 설치본과 사용자 프로필을 건드리지 않도록 실제 설치·제거는 개발 브랜치의 일회용 GitHub Windows 환경에서만 실행.

| 검사 | 통과 조건 |
| --- | --- |
| [v0.3.0 → 후보](../scripts/test_installer_ci.ps1) | 원본 지원 파일 221개 잔여 0개. 변경·잠금·연결 지점이 있는 경우 원본 218개만 정리. 사용자 추가 파일과 두 설정 파일 유지 |
| v0.7.1 → 후보 | 공개 설치본과 설치된 EXE의 SHA-256 대조. 한글 경로에 설치한 뒤 경로를 다시 지정하지 않고도 업그레이드·복구. 등록된 위치, 버전, 설치 EXE, LICENSE 대조 |
| 제거 및 재설치 | 설치 파일과 등록 정보 제거. 설정, 메모, 하위 폴더의 사용자 프리셋 해시 유지. 같은 경로에 재설치·재제거 후 재검사 |
| [두 버전 설정 창](../native/tests/lifecycle.rs) | 임시 프로필의 [v0.7.1 설정](../native/tests/fixtures/v0.7.1-native.json)을 실제 이전 버전에서 저장. 후보판의 취소·저장·재시작 후 사용자 프리셋, 음수 위치, 미디어 우선순위, 게임 규칙 3개 유지. 새 단축키와 화면 옵션 기본값 확인 |
| 배포 파일 | ZIP의 EXE와 두 가이드, LICENSE 대조. 설치 파일 및 ZIP 해시 검증. CI 업로드 후 다시 내려받아 검증 |

## 로컬 재현

저장소 루트에서 [빌드와 패키징 절차](RELEASE.md) 사용. 이전 EXE 경로는 검증한 공식 ZIP의 압축 해제 위치로 변경. 실행 중인 오버레이가 없는 상태에서 진행.

```powershell
. .\scripts\native-env.ps1
.\scripts\build_exe.ps1 -Offline
.\scripts\test_desktop_copy.ps1
$env:MUSIC_OVERLAY_071_EXE = (Resolve-Path '.\probe-output\stage-30\baseline\MusicSkinOverlay.exe').Path
$env:MUSIC_OVERLAY_EXE = (Resolve-Path '.\dist\native\MusicSkinOverlay.exe').Path
cargo test --locked --offline --manifest-path native/Cargo.toml --test lifecycle -- --ignored --test-threads=1
```

- 로컬 Rust 기본 145건, 별도 임시 프로필 EXE 4건, 관찰 자료 분석 7건 통과. 실제 정식판과 후보판의 설정 창 왕복 포함
- 환경별 검사 17건 중 16건 통과. 위 EXE 검사 4건 포함. 전역 키 충돌·해제, 미리보기 이미지 생성, GDI 정리와 실제 미디어 연결 확인. 10초 부하에서 250ms 읽기 34건 모두 완료. Spotify와 Chrome을 함께 사용하는 실세션 전환 1건은 세션 부족으로 미검증
- 한글 경로에 ZIP을 풀어 EXE 해시 일치 및 임시 프로필 검사 4건 재확인. 두 사용 설명서의 빌드 링크를 [후보판 절차](https://github.com/jim361/Music-Overlay/blob/79511f73e329da15053390b3bb37940769f79588/docs/RELEASE.md)로 변경. 해당 GitHub 문서와 로컬 원본의 Git 객체 일치 확인
- [바탕화면 복사](../scripts/copy_desktop.ps1)는 작업 폴더별 첫 빌드에서 `-Desktop`으로 선택. 이후 같은 이름의 파일 한 개만 갱신. [임시 폴더 검사](../scripts/test_desktop_copy.ps1)에서 최초 복사·동일 파일 유지·외부 수정 보호·이전 빌드 교체 확인
- [한국어](../README.ko.md)와 [영어](../README.en.md) 가이드에 설정 백업 위치와 구버전 재저장 주의사항 추가. 코드 서명 없는 개발 빌드이므로 실사용 테스트는 기존 앱을 종료한 뒤 포터블 한 개만 실행 권장
