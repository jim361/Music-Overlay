# 17 · 실사용 기록 검토

2026-12-29 · 분석 도구 검증 완료 · 실제 게임 및 4시간 사용 판정 대기

## 1. 기록과 분석

- [직접 확인표](STAGE-13-MANUAL.ko.md)에 따라 평소 사용하는 오버레이 하나를 실행한 뒤 PowerShell에서 `.\scripts\observe_overlay.ps1`을 한 번 실행
- 시작과 끝에 같은 프리셋으로 5분씩 대기. 게임 전환, 긴 제목 스크롤, 설정 창 조작, 절전과 증상 발생 시점을 별도 메모
- 측정이 끝나면 프로젝트 루트에서 Python 3.10 이상으로 [분석 도구](../scripts/summarize_overlay.py) 실행. 아래 예시 파일명은 실제 측정 파일명으로 변경

```powershell
python -B scripts\summarize_overlay.py .\probe-output\overlay-YYYYMMDD-HHMMSS-fff.csv
```

지정한 CSV 한 개를 읽어 터미널에 요약 출력. 앱 실행, 설정 변경, 파일 수정, 업로드 없음. Python은 개발용 분석에만 필요.

## 2. 결과 해석

| 출력 | 확인할 내용 |
|---|---|
| Samples, elapsed | 표본 수와 첫·마지막 경과 시간. 기본 30초 간격의 4시간 기록은 시작점을 포함해 통상 481개 |
| Sampling interval | 인접 표본 시간차의 중앙값과 최댓값. 최장 간격이 중앙값의 1.5배를 넘으면 절전 또는 누락 여부 확인 |
| Partial log | 첫 표본이 통상 간격 이상 늦게 시작하거나 14,400초에 도달하지 않은 기록 |
| working_set_mib | 공유 페이지를 포함한 전체 작업 집합. 기존 숨김 측정의 전용 작업 집합과 다른 지표 |
| private_commit_mib | 프로세스 전용 커밋 크기 |
| handles | 프로세스 핸들 수 |
| cpu_one_core_pct | 논리 코어 한 개 기준 구간 CPU 사용률. 첫 표본의 빈 값은 계산에서 제외 |
| First vs last | 최초·최종 각 5분의 중앙값과 차이. 기록이 10분 미만이거나 한쪽 구간이 2개 표본 미만이면 생략 |

CPU를 포함한 각 지표의 중앙값과 최댓값은 수집된 표본 기준. 절전·측정 누락 구간은 보간하지 않음. 일시적인 최댓값과 대기 상태에서 지속되는 증가를 구분하고 실제 사용 메모와 원본 CSV를 함께 검토. 이 도구는 누수나 출시 통과 여부를 자동 판정하지 않음.

## 3. 도구 검증

```powershell
python -B -m unittest discover -s scripts -p "test_summarize_overlay.py" -v
```

- [단위 검사](../scripts/test_summarize_overlay.py) 5건에 가상 4시간 기록, 짧은 기록과 소수점 쉼표, 측정 공백, 시작 누락, 잘못된 입력 포함
- 파트 13에서 생성한 5초·10초 기록은 모두 짧은 기록으로 표시. 분석 전후 원본 파일의 SHA-256 동일
- 가상 표본과 단기 기록은 도구 동작 확인용. 실제 게임 중 안정성 기록은 [인수 목록](TASKS.md)에서 별도 관리
