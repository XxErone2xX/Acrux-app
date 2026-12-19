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
| #109 · Linux | APP-02, FISH-01, MOVE-01 | Rust 테스트 98개 통과. Mac 권한 네 조합, 스폰 대조와 기록 중단·복구, 방향·점프별 단계를 검사했다. | 실제 Mac에서 새 설치와 업데이트 후 권한 판정, Retina 클릭 | [권한 판정](../../src-tauri/src/mac_access.rs) · [기록](../../src-tauri/src/trail.rs) |
| #109 · 데스크톱 | APP-02, APP-05, MOVE-01 | TypeScript 빌드와 테스트 16개 통과. 권한이 없는 항목에만 요청 버튼을 표시했다. 포커스 복귀 시 상태만 읽고 게임 동작을 다시 실행하지 않았다. | macOS 설정 앱과 Finder 이동 및 게임 포커스 | [화면 테스트](../../frontend/desktop.test.cjs) |
| #109 · Android arm64 | APP-01, APP-02, MOVE-01 | Rust 대상 검사, Kotlin·Java 컴파일, 단위 테스트 11개 통과. 조이스틱 4방향의 800ms 경로, 이동 점프, 입력 취소 시 대기 중인 점프와 눌린 두 입력의 해제를 포함한다. | 기기별 접근성 재연결과 실제 캐릭터의 이동·점프, 조작 창에 가린 화면 | [제스처](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/StickPathTest.kt) · [해제](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/PilotCancelTest.java) |
| #109 · Chromium | APP-03, APP-05, APP-06, MOVE-01 | 임시로 Tauri 응답을 대체한 빌드에서 Mac 권한 창 350·500·780px, 모바일 이동 메뉴·안내 360px에서 저장된 길과 없는 길을 검사했다. 두 화면 모두 한국어·영어·일본어로 전환했다. 가로 넘침은 0px였다. | 실제 WebKit과 Android WebView의 표시 배율, 시스템 설정 화면 | [PC](../../frontend/desktop.ts) · [모바일](../../frontend/main.ts) |

## 배포 검사

[알파 #109](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-a71747dd0daa7900b99a528008b761c63d599e14) · [커밋 a71747d](https://github.com/XxErone2xX/Acrux-app/commit/a71747dd0daa7900b99a528008b761c63d599e14) · [빌드 작업 7개](https://github.com/XxErone2xX/Acrux-app/actions/runs/50456648655)와 [문서 검사](https://github.com/XxErone2xX/Acrux-app/actions/runs/50456648664)가 모두 통과했다.

[알파 #109의 macOS 작업](https://github.com/XxErone2xX/Acrux-app/actions/runs/50456648655/job/155686598106)에서 Rust 테스트, 통합 앱 빌드, arm64와 x86_64 확인, Apple Silicon에서 앱 시작을 통과했다. Android의 [APK 빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/50456648655/job/155686598190)와 [Linux 패키지 검사](https://github.com/XxErone2xX/Acrux-app/actions/runs/50456648655/job/155686658671)도 통과했다. CI에서는 게임이 실행되는 상태의 권한 전환과 터치 전달을 확인하지 않는다.

기존 모바일 번역 1,169행과 PC 번역 1,451행의 원문과 번역을 대조했다. 두 사전을 다시 생성한 뒤에도 기존 행이 빠지지 않았고, 같은 생성기를 한 번 더 실행해도 파일 내용은 동일했다.

### 게시된 파일

- 7개 파일을 내려받아 `SHA256SUMS`와 대조했다. 소스 묶음의 170개 파일이 해당 커밋의 배포 대상 파일과 일치했다. Windows EXE는 x64이고, 최신 배포 주소의 EXE와 APK는 각각 커밋별 파일과 바이트 단위로 동일했다.
- Windows·Android·공용 데스크톱 표식은 모두 `109 a71747d…`였다. Windows·macOS·Linux 자동 업데이트 정보에 앱의 공개 키로 서명을 검증하고 압축 파일 및 내부 실행 파일의 크기 또는 해시를 대조했다. Mac ZIP에 Intel·Apple Silicon 코드와 권한 조회 명령이, DEB와 RPM에 `usr/bin/acrux`가 들어 있었다.
- #108과 #109의 APK 서명이 유효하고 인증서와 패키지명 `com.acrux.next`가 같았다. 버전 코드는 `1000108`에서 `1000109`로 증가했고, 표시 이름은 `Acrux Mobile Alpha`로 바뀌었다. 선언된 권한은 동일했다. APK 안의 번역 파일 2개가 소스와 일치했고 길 기록과 터치에 쓰는 네이티브 함수 7개의 이름이 Android 코드와 라이브러리에 모두 들어 있었다. 실제 설치 승인은 기기에서 확인한다.

### Arch Linux 업데이트

Xvfb와 임시 사용자 폴더에서 #108 배포본을 실행했다. 언어는 한국어, 재설정 대기는 4.25초, 이동 후 여유는 0.5초로 설정했다. 두 지점이 있는 예제 스폰 경로와 구형 이동 기록을 함께 넣고 #108에서 저장한 PC 설정을 기준으로 삼았다.

1. 원래 #108 실행 파일을 열자 앱이 공개 배포 주소에서 #109를 받아 실행했다. 창의 `#109` 표시와 새 프로세스를 확인했다.
2. 업데이트 서버에 연결할 수 없도록 임시 프로필의 프록시를 설정한 뒤 같은 #108 실행 파일을 다시 열었다. 저장된 #109가 열렸고 실행 파일과 서명된 배포 정보는 공개본과 동일했다.
3. 두 실행 모두 PC 설정 전체와 저장된 경로 데이터가 같았다. 구형 경로는 보존되며 다시 지정하기 전까지 실행할 수 없다. Windows·macOS의 실제 업데이트와 Android 기기의 설치는 이번 검사에 포함하지 않았다.

## 확인 절차

1. **Mac**  게임 연결 → macOS 권한에서 현재 앱의 화면 기록과 손쉬운 사용을 대조한다. 자동 권한 요청을 반복하지 않는다. 화면 기록만 허용한 상태에서 화면 확인과 위치 지정을 시도하고, 둘 다 허용한 뒤에만 Fish 클릭을 테스트한다. 앱을 전환해 포커스가 없을 때 입력이 멈추는지도 확인한다.
2. **Android 연결**  정식판만 켜진 상태, 알파 연결 대기와 연결 완료를 구분한다. 접근성을 껐다 켤 때 예전 서비스의 늦은 종료가 새 서비스와 패드를 끊지 않는지 확인한다. [Android의 제한된 설정](https://support.google.com/android/answer/12623953?hl=ko)은 OS가 관리한다.
3. **제스처**  화면에서 손을 떼고 W → A → S → D를 각 0.8초씩, 점프는 제자리와 전진 순으로 확인한다. [Android 제스처](https://developer.android.com/reference/android/accessibilityservice/AccessibilityService#dispatchGesture(android.accessibilityservice.GestureDescription,%20android.accessibilityservice.AccessibilityService.GestureResultCallback,%20android.os.Handler))의 거부, 취소, 경로 오류, 패널 겹침을 구분한다. 입력 요청 완료만으로 게임 내 이동 성공을 단정하지 않는다.
4. **기록**  스폰이 확인되면 패드가 나타난다. 1024×768 합성 지형에서 빈 화면 후 3.5초에 지형을 다시 보여 주면 기록이 이어졌다. 전체 화면을 가리면 저장이 차단되고 불일치가 12초 지속되면 종료됐다. 화면 일부를 가린 조작 패드의 타일은 표본에 포함되지 않았다. 화면 안의 바닥 선택과 직접 걸은 뒤의 도착, 정지로 취소하는 동작을 각각 확인한다.

Mac 알파는 [빌드 작업](../../.github/workflows/apple.yml)에서 임시 서명한다. [Apple의 코드 식별 방식](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements/) 때문에 새 빌드도 이전과 동일한 권한을 가진다고 가정할 수 없다. 제보 영상만으로 당시 차단 원인을 확정할 수 없어 실행 중인 앱의 실제 판정과 위치를 표시한다.
