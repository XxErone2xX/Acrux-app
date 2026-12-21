---
id: verify-background
type: history
status: historical
authority: historical
summary: 알파 112의 PC 트레이와 Android 캡처 대기, 플랫폼별 배포와 Linux 업데이트 검증 결과를 기록한다.
owners: [src-tauri/src/background.rs, src-tauri/src/lib.rs, src-tauri/src/linux.rs, src-tauri/src/macos.rs, src-tauri/src/windows.rs, src-tauri/src/updates/install.rs, frontend/desktop.ts, frontend/main.ts, src/web/app.js, src-tauri/gen/android/app/src/main/java/com/acrux/next/CaptureMode.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/CaptureService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/MainActivity.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt]
tags: [alpha, verification]
related: [current-now, spec-app, spec-acceptance, tasks, alpha-guide]
---

# 백그라운드 실행과 창 복귀

저자: Shebern_Park / Maintainer

2026-12-21 · `dev`의 `ebab5d3`과 [태블릿 대응 변경](tablet-tracking.md)을 포함한 로컬 알파에서 [백그라운드 전환](../next.md#백그라운드-전환)을 검사했다. 이 변경을 [#111](runtime-cost.md#배포-확인) 다음 알파 빌드인 #112로 배포했다. 정식 PC 및 Android 앱은 실행하지 않았다.

## PC 검증

- Arch Linux의 Xvfb와 격리한 D-Bus 세션에서 임시 프로필로 검사했다. 실행 중인 앱이 없을 때 `--stop`은 설정 파일을 만들지 않았다. `--background`로 시작해 설정 창과 WebKit 웹 프로세스가 없음을 확인했다.
- `--show`, 창 닫기 요청, 앱 재실행, `--background`, `--stop`, 홈의 **백그라운드 전환**과 재실행을 차례로 검사했다. 같은 PID에서 보이는 창은 0개와 1개를 오갔다. 홈의 **완전 종료** 뒤 종료 코드는 0이었다.
- 별도 세션에서 임시 StatusNotifierWatcher에 등록된 트레이 메뉴를 D-Bus로 조회했다. **Acrux 열기**로 창이 복귀하고 **매크로 정지** 후 창이 유지됐다. 창을 닫고 **완전 종료**를 선택한 뒤 프로세스가 끝났다. 새 세션에서 `--quit`도 종료 코드 0을 확인했다.
- 유휴 상태에서 앱과 하위 프로세스의 CPU 시간을 `/proc`에서 각각 한 번 읽어 구간별 차이를 비교했다. 창을 연 4.01초 동안 0.41초, 닫은 4.02초 동안 0.22초였다. 창 해제 직후 WebKit 하위 프로세스가 남는 경우가 있었다. 게임과 입력 장치가 없는 가상 화면에서 측정했으므로 실제 게임 중의 성능이나 메모리 절감량을 추정하지 않았다.
- Linux에서 `cargo test --lib` 120개 통과, 별도 성능 측정 1개 제외. Windows MSVC 대상은 Clang과 Zig의 Windows 헤더로 `cargo check --lib`를 통과했다. Windows 실행 파일 연결과 알림 영역 클릭, macOS 빌드와 메뉴 동작은 미확인이다.

## 설정 화면과 Android 검증

- `npm run build`와 `node --test --test-isolation=none frontend/*.test.cjs`를 실행했다. PC 23개와 모바일 1개가 통과했다. 저장 대기 중 닫기 중복 방지와 실패 처리, 같은 세션에서 닫은 업데이트 알림 유지, 숨겨진 모바일 화면의 타이머 취소와 늦게 도착한 응답을 확인했다.
- Android ARM64 대상 `cargo check --lib`와 Gradle `:app:testArm64ReleaseUnitTest -x rustBuildArm64Release`를 각각 오프라인으로 실행했다. JVM 테스트 14개가 통과했다. [캡처 모드 검사](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/CaptureModeTest.kt)는 Roblox 표시 여부, 작업 실행 여부와 조이스틱 요청의 여덟 가지 조합을 확인한다. 실제 화면 버퍼 연결, 회전과 알림 조작은 기기에서 확인해야 한다.

## 배포 확인

2026-12-21에 `dev`의 [53c3af5](https://github.com/XxErone2xX/Acrux-app/commit/53c3af56c0947efde0e7b099aec126f936f2fb3f)로 [알파 #112](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-53c3af56c0947efde0e7b099aec126f936f2fb3f)를 배포했다. [빌드와 게시 작업](https://github.com/XxErone2xX/Acrux-app/actions/runs/50715874272) 일곱 개와 [문서 검사](https://github.com/XxErone2xX/Acrux-app/actions/runs/50715874288)가 모두 통과했다.

- 공개한 파일 7개의 SHA-256과 소스 압축본의 파일 174개를 확인했다. Windows·Android 공용 다운로드는 커밋별 배포본과 일치했고 세 버전 파일에 모두 #112와 같은 커밋이 기록됐다. Windows·macOS·Linux의 업데이트 정보는 Ed25519 서명, 파일 크기, 압축본 및 실행 파일의 해시를 대조했다.
- Windows Rust 테스트 119개와 macOS Rust 테스트 115개가 통과했다. 두 작업에서 별도 성능 측정은 각각 1개씩 제외했다. macOS 빌드 머신은 arm64 및 x86_64를 포함한 앱을 임시 서명하고 실행했다. 공개 ZIP의 실행 파일에서도 두 아키텍처를 확인했다. Windows 알림 영역과 Mac 메뉴 막대에서의 클릭 동작은 실기기에서 확인해야 한다.
- Android ARM64의 패키지는 `com.acrux.next`, 버전 코드는 `1000112`다. APK 서명 검사를 통과했고 #111과 같은 인증서다. 기기에서의 설치, 캡처 재개와 알림 동작은 확인하지 않았다.
- Linux DEB와 RPM에 `/usr/bin/acrux`가 포함됐다. Arch Linux에서 Xvfb와 별도 D-Bus 세션을 사용해 #111 압축본에서 #112로 자동 업데이트했다. 업데이트 서버 연결을 막고 다시 #111 파일을 실행해도 설치된 #112가 열렸다. 캐시의 실행 파일과 업데이트 정보가 공개본과 일치했다.
- 첫 비교에서는 테스트 경로를 모바일 전용 위치에 넣어 PC 저장 시 초기화됐다. PC의 `macro_settings.move.places`에 넣고 #111에서 기준 프로필을 다시 만들었다. 업데이트와 오프라인 재실행 전후에 재설정 대기 4.25초, 이동 여유 0.6초, 낚시·판매 기준점 각 80개, 구형 경로 1개를 포함한 전체 설정 JSON 값이 같았다.
- 창 닫기 후 #111 파일을 다시 열면 동일한 #112 프로세스에서 창이 복귀했다. #111 파일은 새 명령행 인수를 전달하지 않아 `--background`로 전환되지 않았다. #112 실행 파일에 직접 `--background`, `--stop`, `--show`, `--quit`을 전달해 창 해제, 정지 기록, 복귀, 프로세스 종료를 확인했다. 게임 입력은 시험하지 않았다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 알파 #112 · 배포 | APP-01, APP-03, APP-06 | 플랫폼별 파일, 서명과 버전 정보를 대조하고 Linux에서 업데이트 후 창 복귀와 설정 보존을 확인했다. | Windows·macOS의 실제 업데이트와 트레이 조작, Android 기기 설치 | [배포 확인](#배포-확인) |
| 로컬 알파 · PC | APP-01, APP-02, APP-04, APP-06 | WP-018. Linux 창 해제와 복귀, 트레이 메뉴와 명령행 제어, 설정 저장 대기 및 업데이트 알림 처리 | Windows와 macOS 트레이, 게임 중 단축키와 입력 해제, 설치된 버전의 자동 업데이트 | [PC 검증](#pc-검증) |
| 로컬 알파 · Android | APP-02, APP-05 | WP-014. 캡처 필요 조건과 숨긴 설정 화면의 조회 중지 | 실기기에서 서비스 유지, 프레임 재개, 알림 복귀·정지와 캡처 종료 | [Android 검증](#설정-화면과-android-검증) |
