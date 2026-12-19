---
id: D-001
type: decision
status: active
authority: source
summary: 알파의 실행 중 알림과 시작 시 설치를 분리하고 실패 시 기존 버전을 유지한다.
owners: [docs/next.md, src-tauri/src/updates.rs, src-tauri/src/updates/install.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/AlphaUpdates.kt]
tags: [alpha, updates]
related: [spec-app]
---

# D-001 알파를 업데이트하는 시점

저자: Shebern_Park / Maintainer

2026-12-19 기록 · APP-06 · 알파 #102, #104

게임을 조작하는 도중 프로세스를 재시작하면 진행 상황을 잃을 수 있다. 반대로 매번 설치 파일을 직접 받게 하면 테스터별 빌드가 달라져 같은 문제를 재현하기 어렵다.

<!-- acrux:block id=blk-f168b7500104 revision=1 -->
**실행 중**에는 5분 간격으로 새 빌드를 확인해 앱 안에서 알린다. OS 알림은 허용된 경우에 보낸다. 알림이 떠도 진행 중인 작업은 계속한다.

**PC 알파를 다시 열 때**는 배포 정보와 파일을 검증한 뒤 새 빌드를 실행한다. 사용자가 건너뛰거나 확인에 실패하면 기존 빌드로 계속한다. 사용자 설정은 보존한다. Android에서는 기기의 설치 승인 절차를 따른다.
<!-- /acrux:block -->

새 버전으로 넘어가는 시점이 바뀌면 [호출 경로](../flows/desktop-update.md), [설치 안내](../next.md), [검증 조건](../tasks/README.md)을 함께 확인한다.
