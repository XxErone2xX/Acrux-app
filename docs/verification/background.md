---
id: verify-background
type: history
status: historical
authority: historical
summary: PC 트레이와 명령행 제어, Android 캡처 대기의 로컬 검증과 실기기 확인 범위를 기록한다.
owners: [src-tauri/src/background.rs, src-tauri/src/lib.rs, src-tauri/src/linux.rs, src-tauri/src/macos.rs, src-tauri/src/windows.rs, src-tauri/src/updates/install.rs, frontend/desktop.ts, frontend/main.ts, src/web/app.js, src-tauri/gen/android/app/src/main/java/com/acrux/next/CaptureMode.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/CaptureService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/MainActivity.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt]
tags: [alpha, verification]
related: [current-now, spec-app, spec-acceptance, tasks, alpha-guide]
---

# 백그라운드 실행과 창 복귀

저자: Shebern_Park / Maintainer

2026-12-21 · `dev`의 `ebab5d3`과 [태블릿 대응 변경](tablet-tracking.md)을 포함한 로컬 알파에서 [백그라운드 전환](../next.md#백그라운드-전환)을 검사했다. 배포 기준은 계속 [#111](runtime-cost.md#배포-확인)이다. 정식 PC 및 Android 앱은 실행하지 않았다.

## PC 검증

- Arch Linux의 Xvfb와 격리한 D-Bus 세션에서 임시 프로필로 검사했다. 실행 중인 앱이 없을 때 `--stop`은 설정 파일을 만들지 않았다. `--background`로 시작해 설정 창과 WebKit 웹 프로세스가 없음을 확인했다.
- `--show`, 창 닫기 요청, 앱 재실행, `--background`, `--stop`, 홈의 **백그라운드 전환**과 재실행을 차례로 검사했다. 같은 PID에서 보이는 창은 0개와 1개를 오갔다. 홈의 **완전 종료** 뒤 종료 코드는 0이었다.
- 별도 세션에서 임시 StatusNotifierWatcher에 등록된 트레이 메뉴를 D-Bus로 조회했다. **Acrux 열기**로 창이 복귀하고 **매크로 정지** 후 창이 유지됐다. 창을 닫고 **완전 종료**를 선택한 뒤 프로세스가 끝났다. 새 세션에서 `--quit`도 종료 코드 0을 확인했다.
- 유휴 상태에서 앱과 하위 프로세스의 CPU 시간을 `/proc`에서 각각 한 번 읽어 구간별 차이를 비교했다. 창을 연 4.01초 동안 0.41초, 닫은 4.02초 동안 0.22초였다. 창 해제 직후 WebKit 하위 프로세스가 남는 경우가 있었다. 게임과 입력 장치가 없는 가상 화면에서 측정했으므로 실제 게임 중의 성능이나 메모리 절감량을 추정하지 않았다.
- Linux에서 `cargo test --lib` 120개 통과, 별도 성능 측정 1개 제외. Windows MSVC 대상은 Clang과 Zig의 Windows 헤더로 `cargo check --lib`를 통과했다. Windows 실행 파일 연결과 알림 영역 클릭, macOS 빌드와 메뉴 동작은 미확인이다.

## 설정 화면과 Android 검증

- `npm run build`와 `node --test --test-isolation=none frontend/*.test.cjs`를 실행했다. PC 23개와 모바일 1개가 통과했다. 저장 대기 중 닫기 중복 방지와 실패 처리, 같은 세션에서 닫은 업데이트 알림 유지, 숨겨진 모바일 화면의 타이머 취소와 늦게 도착한 응답을 확인했다.
- Android ARM64 대상 `cargo check --lib`와 Gradle `:app:testArm64ReleaseUnitTest -x rustBuildArm64Release`를 각각 오프라인으로 실행했다. JVM 테스트 14개가 통과했다. [캡처 모드 검사](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/CaptureModeTest.kt)는 Roblox 표시 여부, 작업 실행 여부와 조이스틱 요청의 여덟 가지 조합을 확인한다. 실제 화면 버퍼 연결, 회전과 알림 조작은 기기에서 확인해야 한다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 로컬 알파 · PC | APP-01, APP-02, APP-04, APP-06 | WP-018. Linux 창 해제와 복귀, 트레이 메뉴와 명령행 제어, 설정 저장 대기 및 업데이트 알림 처리 | Windows와 macOS 트레이, 게임 중 단축키와 입력 해제, 설치된 버전의 자동 업데이트 | [PC 검증](#pc-검증) |
| 로컬 알파 · Android | APP-02, APP-05 | WP-014. 캡처 필요 조건과 숨긴 설정 화면의 조회 중지 | 실기기에서 서비스 유지, 프레임 재개, 알림 복귀·정지와 캡처 종료 | [Android 검증](#설정-화면과-android-검증) |
