# v0.8.0 개발 진행표

[전체 계획](PLAN-v0.8.0.md) · [v0.7.1 인수 기록](TASKS.md) · [개발 빌드](https://github.com/jim361/Music-Overlay/actions/workflows/windows-build.yml?query=branch%3Adevelop%2Fv0.8)

체크 표시는 구현 및 로컬 회귀 검사 범위. GitHub 설치 검사는 커밋별 Windows Build 로그에서 별도로 확인한다.

- [x] [23 · 개발 기준과 회귀 검사](STAGE-23.md)
- [x] [24 · 트레이 표시 상태 안내](STAGE-24.md)
- [x] [25 · 전역 단축키 설정](STAGE-25.md)
- [x] [26 · 현재 곡 다시 보기](STAGE-26.md)
- [x] [27 · 실행 중인 게임 목록에서 등록](STAGE-27.md)
- [x] [28 · 게임 화면 따라가기](STAGE-28.md) · 실제 혼합 배율과 분리·재연결은 추가 확인
- [x] [29 · 실제 플레이어 호환성](STAGE-29.md) · Chrome 실측. Spotify·Edge·YouTube Music 및 실제 탭 종료 미확인
- [x] [30 · 입력 회귀와 자원 비교](STAGE-30.md) · [실제 게임·4시간 확인표](STAGE-30-MANUAL.ko.md) 별도
- [x] [31 · 업그레이드 검사 및 배포 후보](STAGE-31.md) · [한영 릴리스 노트 초안](RELEASE-NOTES-v0.8.0.md)

### 별도 인수 확인

- [ ] [실제 게임 입력, 다중 화면, 4시간 측정](STAGE-30-MANUAL.ko.md)
- [ ] [Spotify와 Chrome 동시 재생, 탭 종료, Edge 및 YouTube Music](STAGE-29.md#실사용-확인표)
- [ ] 최종 후보의 Windows Build와 실사용 결과를 검토한 뒤 정식 배포 결정

정식 릴리스는 v0.7.1 유지. v0.8.0 후보판과 정식 설치본의 사용자 설정 공유. 개발 브랜치 업로드와 정식 배포는 별도 진행.
