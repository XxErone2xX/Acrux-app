---
id: verify-window-input
type: history
status: historical
authority: historical
summary: "알파 #117의 PC 창 전용 조작과 플랫폼별 배포, Linux 업데이트 및 실기기 확인 범위"
owners: [src-tauri/src/game_window.rs, src-tauri/src/game_window_test.rs, src-tauri/src/linux_window.rs, src-tauri/src/linux_window_test.rs, src-tauri/src/windows_window.rs, src-tauri/src/macos.rs, src-tauri/native/macos.m, src-tauri/src/lib.rs, src-tauri/src/trail/desktop.rs, src/web/app.js, frontend/desktop.test.cjs]
tags: [alpha, desktop, verification]
related: [spec-app, spec-acceptance, current-now, tasks]
---

# PC에서 가려진 Roblox 창의 캡처와 입력 검사

저자: Shebern_Park / Maintainer

2026년 12월 29일(UTC) Arch Linux x86_64에서 [APP-02](../spec/app.md#app-02-화면-입력과-기능-충돌)를 검사했다. 정식판과 알파 #116에는 이 기능이 없다. [Acrux 창을 닫는 기능](background.md)은 별도로 유지한다. 로컬 검사와 [공개 #117의 결과](#배포-확인)를 구분한다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 알파 #117 · 배포 | APP-02, APP-06, MOVE-01, MOVE-02 | 플랫폼별 공개 파일과 업데이트 서명, Linux #116 → #117 자동 업데이트와 오프라인 재실행, 가려진 모의 창에서 F3·F7 확인 | 실제 Roblox의 창 전용 입력 수신, Windows·macOS 기기 업데이트, Android 설치 확인 | [배포 확인](#배포-확인) |
| dev · Linux Xvfb + XComposite | APP-02, APP-10 | 테스트용 Sober 창을 다른 창으로 완전히 가렸다. 뒤쪽 창의 색을 바꾸자 미리보기는 바뀐 색을 읽고 화면에는 앞쪽 창의 색이 유지됐다. 실제 작업 루프의 Play 클릭과 키·문자 이벤트는 대상에만 도착했고 포인터와 포커스는 바뀌지 않았다. 창을 숨긴 뒤 키를 해제하고 작업을 중지했다. PID를 바꾸자 캡처와 입력이 거절됐다. | 실제 Sober의 X11·XWayland 화면과 입력 수신 | [linux_window_test.rs](../../src-tauri/src/linux_window_test.rs) |
| dev · 공통 Rust | APP-02 | 경계 검사를 포함한 기본 테스트 189개와 Linux 개발 빌드 통과. 기본 꺼짐, 실행 중 설정 변경 거절, 기록 시 전경 유지, 잘못된 좌표·크기·문자와 취소 중 입력 해제를 검사했다. 무시된 4개 중 위 Xvfb 검사는 별도로 통과했다. | 실제 F7 정지와 실제 게임 반응 | [game_window_test.rs](../../src-tauri/src/game_window_test.rs) |
| dev · Windows x86_64 MSVC | APP-02 | Windows Graphics Capture와 창 메시지를 포함한 Rust 코드와 테스트의 교차 컴파일 검사 통과 | 테두리·배율별 캡처 범위와 게임 입력 수신 | [windows_window.rs](../../src-tauri/src/windows_window.rs) |
| dev · macOS arm64 | APP-02 | 별도 복사본에서 Apple 네이티브 빌드 단계를 제외한 Rust 코드와 테스트의 교차 컴파일 검사 통과 | Apple SDK로 [Objective-C 코드](../../src-tauri/native/macos.m) 컴파일·링크, 화면 기록과 손쉬운 사용 권한, 게임 입력 수신 | [macos.rs](../../src-tauri/src/macos.rs) |
| dev · 설정과 모바일 | APP-02, APP-03 | 프런트엔드 빌드 및 테스트 33개, Android arm64 Rust 검사 통과. 빌드한 설정 코드에서 켜기·끄기와 저장 거절 시 스위치 복원을 모의 검사했다. | Android와 iOS에 창 전용 조작을 제공하지 않는다. | [desktop.test.cjs](../../frontend/desktop.test.cjs) |

## 배포 확인

2026년 12월 30일 07시 25분(한국 시간)에 [커밋 cc5b54c](https://github.com/XxErone2xX/Acrux-app/commit/cc5b54c73bd80d623e0a7a95f9bb1e6dcc7114e6)의 [알파 #117](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-cc5b54c73bd80d623e0a7a95f9bb1e6dcc7114e6)을 공개했다. [Alpha 작업 7개](https://github.com/XxErone2xX/Acrux-app/actions/runs/52624291492)와 [문서 검사](https://github.com/XxErone2xX/Acrux-app/actions/runs/52624291500)가 통과했다. 정식판과 운영 수집 서버는 변경하지 않았다.

- 공개 파일 7개가 모두 `SHA256SUMS`와 일치했다. 소스 압축본의 파일 196개를 커밋의 빌드 입력과 대조했다. 공용 Windows·Android 파일도 커밋별 공개 파일과 같았다. 버전 파일 3개가 모두 #117과 `cc5b54c`을 가리켰다. PC 세 플랫폼의 업데이트 정보에서 Ed25519 서명, 파일 크기, 패키지와 실행 파일의 SHA-256을 확인했다.
- Windows Rust 테스트 189개, macOS Rust 테스트 184개가 통과했다. 각 플랫폼에서 별도 검사 3개를 제외했다. macOS 15 Intel 실행기는 Objective-C 코드를 포함한 통합 앱을 빌드하고 임시 서명한 뒤 실행 5초 후 프로세스를 확인했다. 공개 ZIP에도 arm64·x86_64가 모두 들어 있다. Apple Silicon에서 직접 실행하지 않았다.
- Android ARM64 릴리스 단위 테스트와 APK 서명 검사가 통과했다. 패키지는 `com.acrux.next`, 버전 코드는 `1000117`이다. #116과 서명 인증서·요청 권한 12개가 같았다. Kotlin 네이티브 메서드 36개가 ARM64 라이브러리에 모두 있었다. 모바일에는 Roblox 백그라운드 조작을 제공하지 않는다.
- Linux 패키지 3종의 실행 파일은 Tauri 배포 형식 표시 3바이트만 달랐다. Arch Linux에서 Xvfb와 별도 D-Bus 세션, 임시 프로필로 공개 #116을 열어 #117 자동 업데이트를 확인했다. 업데이트 서버 연결을 차단하고 #116을 다시 실행했을 때도 저장된 #117이 열렸다. 두 번 모두 실행 파일과 업데이트 정보가 공개본과 같았다.
- 창 복귀·백그라운드 전환·정지·완전 종료 뒤에 낚시 보정값, 입질 대기 52초, 클릭 간격 53ms, 재설정 대기 4.25초와 직진·대각선 점프·우측 이동 경로를 대조했다. 기존 프로필의 백그라운드 조작은 기본 꺼짐으로 유지됐다.
- 공개 tar.gz와 동일한 Linux 빌드에서 별도 프로필로 창 전용 조작을 켰다. 다른 창으로 완전히 가린 모의 Sober 창만 F3 시작 후 Esc·R·Enter 입력을 받았다. 다시 시작해 Esc 직후 F7을 누르면 R·Enter가 전송되지 않았다. 앞쪽 창의 포커스와 포인터 위치가 유지됐다. 실제 게임에서 투척·이동을 확인하는 WP-025는 남아 있다.

## 실기기에서 확인할 항목

1. [사용 방법](../next.md#다른-앱을-쓰면서-roblox-조작하기-pc-실험-기능)에 따라 게임을 편집기로 가린 뒤 화면 확인에서 게임만 보이는지 확인한다. Windows 배율과 macOS 화면 크기, Linux X11·XWayland 여부를 남긴다.
2. 편집기에 입력하는 동안 낚시를 한 번 실행하고 저장한 짧은 경로를 재생한다. 운영체제의 이벤트 전송 결과와 실제 게임의 투척·이동 결과를 따로 적는다. 포인터가 이동하거나 편집기에 문자·클릭이 전달되면 즉시 중지한다.
3. F7, 최소화, 게임 종료, 창 교체를 각각 시험한다. 이전 명령이 재개되지 않는지 확인하고 서버 복귀를 명시적으로 실행했을 때 새 창에 연결되는지 확인한다. 게임이나 브라우저를 새로 열 때는 운영체제가 해당 창을 앞으로 가져올 수 있다.
4. 설정을 껐다가 켜고 앱을 다시 열어 상태가 보존되는지 확인한다. 직접 위치 지정·경로 기록, 트레이 전환과 완전 종료도 확인한다.
