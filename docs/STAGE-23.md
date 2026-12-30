# 23 · v0.8 개발 기준과 회귀 검사

2026-12-30 · [진행표](TASKS-v0.8.md) · [빌드 절차](RELEASE.md)

## 기준 변경

- [v0.7.1 정식 태그](https://github.com/jim361/Music-Overlay/releases/tag/v0.7.1)의 e142d18에서 `develop/v0.8` 분기. Cargo 제품 버전 0.8.0, Actions 개발 파일명은 `dev-<SHA>`
- [워크플로](../.github/workflows/windows-build.yml)의 설치·재다운로드·압축 해제·해시 비교 4단계와 [설치 검사](../scripts/test_installer_ci.ps1)의 허용 브랜치 일치. 설치와 제거는 GitHub 호스팅 Windows에서 해당 브랜치의 push 및 커밋별 개발 빌드만 허용. 공개 작업은 버전 태그 전용
- [관찰 도구](../scripts/observe_overlay.ps1)는 기본 버전을 Cargo.toml에서 가져오고 CSV 이름에 실제 버전을 기록. 이전 빌드 비교 시 명시적으로 버전 지정

## v0.7.1 정식판 기준 측정

공개 ZIP의 실행 파일과 Windows 미디어를 연결해 [숨김 모드](../scripts/measure_memory.py)로 120초씩 3회 실행. 매회 첫 3초를 제외한 117개 표본. 메모리는 회차별 중앙값, CPU는 논리 코어 한 개 기준 구간 사용률이다.

| 회차 | 전용 작업 집합 MiB | 전체 작업 집합 MiB | 전용 커밋 MiB | CPU | 핸들 처음 → 끝 |
| --- | ---: | ---: | ---: | ---: | --- |
| 1 | 2.35 | 22.35 | 3.00 | 0.027% | 202 → 203 |
| 2 | 2.38 | 21.59 | 3.02 | 0.094% | 196 → 211 |
| 3 | 2.30 | 21.48 | 2.92 | 0.216% | 196 → 197 |
| 회차 중앙값 | 2.35 | 21.59 | 3.00 | 0.094% | — |

개발 작업과 병행했고 세션 및 곡을 고정하지 않았다. 세 번째 실행 중 5초간 관찰 도구 연결도 확인했다. 이 수치는 비교 시작점이며 게임 실사용·장시간 측정은 파트 30에서 별도 진행한다.

## 확인

두 PowerShell 스크립트 구문, 설치 도구의 로컬 실행 차단, 4개 브랜치 조건, 분석 도구 단위 검사 5건 통과. 관찰 도구가 v0.7.1 프로세스를 기본값으로 거부하고 아래처럼 지정했을 때 CSV 4개 표본을 생성하는지 확인했다. 짧은 기록으로 판정되는 것이 정상이다.

```powershell
.\scripts\observe_overlay.ps1 -ExpectedVersion 0.7.1 -Seconds 5 -Interval 2
```

[개발 브랜치 Actions](https://github.com/jim361/Music-Overlay/actions/workflows/windows-build.yml?query=branch%3Adevelop%2Fv0.8)에서 설치 단계와 두 파일의 `Verified download`, publish 건너뜀을 확인한다. v0.7.1에서 직접 업그레이드하는 시나리오 추가는 파트 31 범위다.
