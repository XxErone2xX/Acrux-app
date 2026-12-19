---
id: tasks
type: current
status: active
authority: source
summary: 후속 검증의 선행 조건과 산출물, 완료 기준을 관리한다.
owners: [docs/spec/acceptance.md]
tags: [tasks, verification]
related: [verify-alpha-104]
---

# 후속 검증 작업

저자: Shebern_Park / Maintainer

착수 시점의 조건과 완료를 판단할 증거를 구분한다. `complete`로 바꾸기 전에 해당 빌드의 검증 기록을 산출물에 연결한다.

## 작업 목록

| ID | 상태 | 관련 기능 | 선행 작업 | 시작 조건 | 산출물 | 완료 조건 |
| --- | --- | --- | --- | --- | --- | --- |
| WP-001 | complete | APP-06 | - | 서명된 PC 배포본과 격리된 Linux 프로필 | [#104 검증 기록](../verification/alpha-104.md) | 새 빌드를 받아 다시 실행한 뒤에도 사용자 설정이 남는다. |
| WP-002 | active | APP-06 | WP-001 | Windows와 macOS에 업데이트 가능한 구버전 및 더 높은 번호의 서명된 배포본 확보 | 운영체제별 설치 전후 빌드와 설정 비교 | 기존 아이콘으로 새 버전이 열리고, 건너뛰기와 네트워크 실패 시 기존 버전으로 계속할 수 있다. |
| WP-003 | active | APP-01, FISH-02, FISH-03, PS-02 | - | #103 이후의 PC·Android에서 테스트 환경 확보 | 조작과 복구 단계별 결과 | 단축키와 입장 테스트, 낚시 결과 지연 및 정지 화면을 재현해 정상 복귀와 실패 처리를 기록한다. |
| WP-004 | active | APP-06 | - | 설치된 Android 알파보다 새 빌드가 게시된 상태 | 권한 조합별 표시 결과 | OS 알림 허용·거부 양쪽에서 게임 위 알림과 작업 지속 여부를 확인하고 재실행 시 설치 승인 과정을 기록한다. |

[필수 인수 기준](../spec/acceptance.md#필수-인수-기준)과 [현재 개발 상태](../current/now.md)에서 범위를 확인한다.
