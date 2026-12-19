---
id: D-003
type: decision
status: active
authority: source
summary: Android 알파에서 사용자가 오류 보고를 활성화한 뒤에만 전송하는 기준이다.
owners: [src-tauri/gen/android/app/src/main/java/com/acrux/next/BugReport.java, src-tauri/gen/android/app/src/test/java/com/acrux/next/ReportConsentTest.java]
tags: [android, reporting]
related: [spec-app]
---

# D-003 Android 오류 보고 동의

저자: Shebern_Park / Maintainer

2026-12-19 기록 · APP-04

오류 보고에는 로그와 게임 화면이 포함될 수 있다. Android 알파에서 오류 보고는 처음에 꺼져 있고, 사용자가 직접 켠 이후에만 전송한다. 기능을 껐다가 다시 켜도 이전 동의 기간에 만든 보고서는 보내지 않는다.

[전송 코드](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/BugReport.java)에서 기본값과 동의 시점을 확인한다. [동의 상태 테스트](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/ReportConsentTest.java)는 최초 실행, 동의 취소와 재활성화에 따른 전송 가능 여부를 검사한다.
