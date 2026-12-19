---
id: verify-device-input
type: history
status: historical
authority: historical
summary: 알파 #107 피드백에 따른 macOS 권한 분리와 Android 접근성·제스처·길 기록 복구의 검증 범위를 기록한다.
owners: [src-tauri/src/mac_access.rs, src-tauri/src/macos.rs, src-tauri/native/macos.m, frontend/desktop.ts, frontend/main.ts, src-tauri/src/android.rs, src-tauri/src/navigation.rs, src-tauri/src/trail.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/AndroidSetup.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/StickPath.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/RecPad.java, src-tauri/gen/android/app/src/main/java/com/acrux/next/Pilot.java]
tags: [alpha, verification, macos, android]
related: [feedback-alpha-107, verify-biome-sessions, D-004, alpha-guide, tasks]
---

# 기기별 권한과 스폰 경로 입력 검증

저자: Shebern_Park / Maintainer

2026-12-19 · [#107 공지 후 조사](alpha-107-feedback.md)에서 확인한 WP-006~009·013·015의 코드와 로컬 검증 결과다. WP-005는 [바이옴 세션 검사](biome-sessions.md)에 분리했다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| dev · Linux | APP-02, FISH-01, MOVE-01 | Rust 테스트 98개 통과. Mac 권한 네 조합, 스폰 대조와 기록 중단·복구, 방향·점프별 단계를 검사했다. | 실제 Mac에서 새 설치와 업데이트 후 권한 판정, Retina 클릭 | [권한 판정](../../src-tauri/src/mac_access.rs) · [기록](../../src-tauri/src/trail.rs) |
| dev · 데스크톱 | APP-02, APP-05, MOVE-01 | TypeScript 빌드와 테스트 16개 통과. 권한이 없는 항목에만 요청 버튼을 표시했다. 포커스 복귀 시 상태만 읽고 게임 동작을 다시 실행하지 않았다. | macOS 설정 앱과 Finder 이동 및 게임 포커스 | [화면 테스트](../../frontend/desktop.test.cjs) |
| dev · Android arm64 | APP-01, APP-02, MOVE-01 | Rust 대상 검사, Kotlin·Java 컴파일, 단위 테스트 11개 통과. 조이스틱 4방향의 800ms 경로, 이동 점프, 입력 취소 시 대기 중인 점프와 눌린 두 입력의 해제를 포함한다. | 기기별 접근성 재연결과 실제 캐릭터의 이동·점프, 조작 창에 가린 화면 | [제스처](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/StickPathTest.kt) · [해제](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/PilotCancelTest.java) |
| dev · Chromium | APP-03, APP-05, APP-06, MOVE-01 | 임시로 Tauri 응답을 대체한 빌드에서 Mac 권한 창 350·500·780px, 모바일 이동 메뉴·안내 360px의 한국어·영어·일본어, 저장된 길과 없는 길을 검사했다. 가로 넘침은 0px였다. | 실제 WebKit과 Android WebView의 표시 배율, 시스템 설정 화면 | [PC](../../frontend/desktop.ts) · [모바일](../../frontend/main.ts) |

## 확인 절차

1. **Mac**  게임 연결 → macOS 권한에서 현재 앱의 화면 기록과 손쉬운 사용을 대조한다. 자동 권한 요청을 반복하지 않는다. 화면 기록만 허용한 상태에서 화면 확인과 위치 지정을 시도하고, 둘 다 허용한 뒤에만 Fish 클릭을 테스트한다. 앱을 전환해 포커스가 없을 때 입력이 멈추는지도 확인한다.
2. **Android 연결**  정식판만 켜진 상태, 알파 연결 대기와 연결 완료를 구분한다. 접근성을 껐다 켤 때 예전 서비스의 늦은 종료가 새 서비스와 패드를 끊지 않는지 확인한다. [Android의 제한된 설정](https://support.google.com/android/answer/12623953?hl=ko)은 OS가 관리한다.
3. **제스처**  화면에서 손을 떼고 W → A → S → D를 각 0.8초씩, 점프는 제자리와 전진 순으로 확인한다. [Android 제스처](https://developer.android.com/reference/android/accessibilityservice/AccessibilityService#dispatchGesture(android.accessibilityservice.GestureDescription,%20android.accessibilityservice.AccessibilityService.GestureResultCallback,%20android.os.Handler))의 거부, 취소, 경로 오류, 패널 겹침을 구분한다. 입력 요청 완료만으로 게임 내 이동 성공을 단정하지 않는다.
4. **기록**  스폰이 확인되면 패드가 나타난다. 1024×768 합성 지형에서 빈 화면 후 3.5초에 지형을 다시 보여 주면 기록이 이어졌다. 전체 화면을 가리면 저장이 차단되고 불일치가 12초 지속되면 종료됐다. 화면 일부를 가린 조작 패드의 타일은 표본에 포함되지 않았다. 화면 안의 바닥 선택과 직접 걸은 뒤의 도착, 정지로 취소하는 동작을 각각 확인한다.

Mac 알파는 [빌드 작업](../../.github/workflows/apple.yml)에서 임시 서명한다. [Apple의 코드 식별 방식](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements/) 때문에 새 빌드도 이전과 동일한 권한을 가진다고 가정할 수 없다. 제보 영상만으로 당시 차단 원인을 확정할 수 없어 실행 중인 앱의 실제 판정과 위치를 표시한다.
