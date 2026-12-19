---
id: current-now
type: current
status: active
authority: derived
summary: 알파 배포 기준과 아직 확인해야 할 환경을 구분한다.
owners: [docs/next.md, docs/verification/alpha-104.md, docs/verification/alpha-107.md, docs/tasks/README.md, docs/verification/alpha-feedback-2026-12-19.md, docs/verification/alpha-107-feedback.md, docs/verification/biome-sessions.md, docs/verification/device-input.md, docs/verification/alpha-109-feedback.md, docs/verification/route-arrival.md]
tags: [dev, alpha]
related: [verify-biome-sessions, verify-device-input]
---

# 현재 개발 상태

저자: Shebern_Park / Maintainer

기록 기준은 2026-12-19의 `dev`, 알파 [#110 · 371df25](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-371df2535d5da7730137ee5ceee66c054ac9d131)다. [배포 파일과 업데이트 검증](../verification/route-arrival.md#배포와-자동-업데이트)에서 플랫폼별로 확인한 범위를 볼 수 있다.

**스폰 타일 이동**  [알파 #107](../verification/alpha-107.md)에서 출발점을 스폰으로 통일했다. 구버전의 길은 [새 절차](../next.md#스폰에서-길-지정)로 다시 지정한다. [구현 및 검증 범위](../decisions/spawn-tiles.md)를 기준으로 WP-008·009를 실기기에서 확인한다.

**알파 #110 검증**  [도착 저장과 스폰 대조](../verification/route-arrival.md)에서 임시 프로필을 다시 읽고 합성 지형과 조작 화면을 검사했다. 실제 게임의 판매 상호작용과 비가 올 때의 조작은 실기기 확인이 필요하다.

**#109 공지 이후**  [경로 기록과 이동 제보](../verification/alpha-109-feedback.md)를 바탕으로 PC에서 두 번째 장소 등록과 도착 시 저장을 먼저 확인한다. Android는 지형 변화에 따른 입력 중단과 목적지 선택 안내를 구분한다. Mac 한 대에서 권한 허용과 자동 보정이 작동했다는 보고가 있다. Windows와 Android 제보의 빌드는 미확인이다.

**이전 피드백**  [#107 공지 이후 조사](../verification/alpha-107-feedback.md)에서 재현한 이전 서버의 바이옴 멘션을 [#108](../verification/biome-sessions.md)에서 차단했다. [기기별 입력 검증](../verification/device-input.md)에 macOS 권한 판정, Android 접근성 재연결, 방향과 점프, 길 기록 중 짧은 지형 이탈을 나눠 기록했다. 실제 게임에서의 클릭과 이동은 [남은 검증](../tasks/README.md)을 참고한다.

- **PC**  #104부터 실행 시 새 알파를 검사한다. #103까지의 PC 알파 사용자는 자동 업데이트가 포함된 빌드를 한 번 직접 받아야 한다. 실행 중에는 작업을 이어 가며 새 버전을 알린다. [설치 안내](../next.md#pc-알파-자동-업데이트)와 [동작 결정](../decisions/updates.md)을 참고한다.
- **Android**  실행 중인 게임 위에서 알파 업데이트 소식을 확인할 수 있다. 기기별 알림 권한, 오버레이와 설치 승인 흐름은 실기기 확인 대상이다.
- **검증 범위**  Arch Linux에서 [#109 → #110 업데이트와 오프라인 재실행](../verification/route-arrival.md#배포와-자동-업데이트) 후 설정과 경로 보존을 확인했다. Windows와 macOS 전환, #103의 게임 내 복구 동작은 [남은 작업](../tasks/README.md)에 있다. [#102~104 검증 기록](../verification/alpha-104.md)을 확인한다.

[기능 명세](../spec/README.md)의 정식·알파 비교표는 알파 `8ea92cb` 당시의 관찰을 보존한다. 현재 코드를 찾을 때는 [기능별 소스 위치](../mocs/domains.md)에서 해당 플랫폼을 선택한다.
