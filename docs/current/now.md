---
id: current-now
type: current
status: active
authority: derived
summary: 알파 배포 기준과 아직 확인해야 할 환경을 구분한다.
owners: [docs/next.md, docs/verification/alpha-104.md, docs/verification/alpha-107.md, docs/tasks/README.md, docs/verification/alpha-feedback-2026-12-19.md, docs/verification/alpha-107-feedback.md]
tags: [dev, alpha]
related: []
---

# 현재 개발 상태

저자: Shebern_Park / Maintainer

기록 기준은 2026-12-19의 `dev`, 알파 [#107 · e29a9c1](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-e29a9c1de6437372ff7059daf1c2d2d5335a1c22)다. 새 배포를 확인하면 이 문서의 기준 빌드와 검증 링크를 함께 갱신한다.

**스폰 타일 이동**  [알파 #107](../verification/alpha-107.md)에서 출발점을 스폰으로 통일했다. 구버전의 길은 [새 절차](../next.md#스폰에서-길-지정)로 다시 지정한다. [구현 및 검증 범위](../decisions/spawn-tiles.md)를 기준으로 WP-008·009를 실기기에서 확인한다.

**12월 19일 우선 작업**  [#107 공지 이후 조사](../verification/alpha-107-feedback.md)에서 서버 이탈 후에도 전체 멘션이 생성되는 경로를 재현했다. Mac에서는 두 권한이 설정 화면에 켜져 있어도 설정 진행이 막혔다. [WP-005·006](../tasks/README.md#이번-피드백의-우선순위)을 먼저 확인한다. Android는 기록 패드가 나타난 뒤의 지형 추적 중단을 스폰 등록 실패와 구분한다.

- **PC**  #104부터 실행 시 새 알파를 검사한다. #103까지의 PC 알파 사용자는 자동 업데이트가 포함된 빌드를 한 번 직접 받아야 한다. 실행 중에는 작업을 이어 가며 새 버전을 알린다. [설치 안내](../next.md#pc-알파-자동-업데이트)와 [동작 결정](../decisions/updates.md)을 참고한다.
- **Android**  실행 중인 게임 위에서 알파 업데이트 소식을 확인할 수 있다. 기기별 알림 권한, 오버레이와 설치 승인 흐름은 실기기 확인 대상이다.
- **검증 범위**  Linux에서 다음 빌드로 전환하고 다시 열어 설정 유지를 확인했다. Windows와 macOS 전환, #103의 게임 내 복구 동작은 [남은 작업](../tasks/README.md)에 있다. [#102~104 검증 기록](../verification/alpha-104.md)를 확인한다.

[기능 명세](../spec/README.md)의 정식·알파 비교표는 알파 `8ea92cb` 당시의 관찰을 보존한다. 현재 코드를 찾을 때는 [기능별 소스 위치](../mocs/domains.md)에서 해당 플랫폼을 선택한다.
