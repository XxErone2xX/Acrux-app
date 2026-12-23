---
id: verify-spawn-input
type: history
status: historical
authority: historical
summary: 알파 114의 스폰 기준 길 기록, 플랫폼별 배포와 업데이트 호환성을 검사했다.
owners: [src-tauri/src/trail.rs, src-tauri/src/trail/tests.rs, src-tauri/src/trail/desktop.rs, src-tauri/src/navigation.rs, src-tauri/src/lib.rs, src-tauri/src/mobile_routes.rs, src-tauri/src/android.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt, src-tauri/gen/android/app/src/test/java/com/acrux/next/TileWalkTest.kt, frontend/desktop.test.cjs, frontend/mobile.test.cjs]
tags: [alpha, feedback, verification, navigation]
related: [current-now, tasks, D-004, verify-tablet-tracking, verify-background]
---

# 스폰 기준 입력 경로 검증

저자: Shebern_Park / Maintainer

2026-12-23 · [알파 #112 공지](background.md#배포-확인) 이후 두 테스터 채널을 확인했다. `dev`의 `363206c`에서 변경한 코드를 로컬에서 검사하고 [배포본](#배포-확인)을 별도로 확인했다. 정식 PC·Android의 이동 코드는 이번 검증 대상에서 제외했다.

## 테스터 피드백

- 바이옴이 바뀌거나 화면이 흐릴 때 길을 기록하지 못한다는 제보가 있었다. 정확한 기기와 빌드, 실패 단계는 확인되지 않았다. [기존 지형 추적](tablet-tracking.md)은 재설정 후 두 화면에서 지형을 맞춰야 기록을 시작했다. 기록 중 지형을 연속으로 놓치면 입력과 저장을 보류하다가 12초 후 중지했다. [새 방식](../decisions/spawn-tiles.md)은 이 조건들을 제거했다.
- Windows 노트북에서 비공개 서버로 시작해 밤새 실행한 뒤 공개 서버에 있었다는 별도 제보가 있었다. 실제 전환 시점과 재접속 여부는 불명확하다. 이번 이동 변경과 분리해 [WP-019](../tasks/README.md)에 남겼다. 서버 접속 로직은 바꾸지 않았다.

## 로컬 검사

- Linux x86_64에서 Rust 단위 테스트 118개가 통과했다. 수동 측정용 두 테스트는 일반 검사와 분리해 각각 실행했다. 화면이 한 장도 오지 않는 상태에서 기록과 이동을 시작하고, 각 구간의 목표 좌표와 완료 시각을 확인했다. 판매 창 확인과 낚시 단계에는 캡처가 필요하다.
- [좌표 검사](../../src-tauri/src/trail/tests.rs)에서 직진·대각선의 같은 속력, 음수 타일 번호, 역방향 복귀, 불규칙한 샘플 간격, 4,000회 전환과 누적 마감 시각을 대조했다. 이동 보정을 바꿔도 제자리 점프와 중간 정지의 길이는 유지됐다. 창을 전환한 시간은 재생 경로에 들어가지 않았다.
- [PC 드라이버](../../src-tauri/src/trail/desktop.rs)는 키 입력 대신 시각을 저장하는 함수로 검사했다. `walk_clock`에서 실제 단조 시계로 200구간을 실행하고 각 구간에 250µs의 처리 대기를 추가했다. 4,268,561µs 경로를 두 번 측정했다. 첫 측정의 마지막 키 해제 오차는 72µs였다. 방향 전환 직전의 지연 검사까지 추가한 뒤 키 해제 오차는 중앙값 57µs, 95백분위 68µs, 최대 185µs, 마지막 79µs였다. OS 키 전송·프레임 지연·실제 게임 좌표의 정확도를 측정한 값은 아니다.
- [Android 패드 검사](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/TileWalkTest.kt)에서 30ms의 짧은 마지막 방향 입력이 누락되는 경우를 재현하고 수정했다. 입력 마감 시각이 지난 뒤의 전환 차단, 패드 접촉과 거부된 터치, 점프만 먼저 해제하는 경우, 콜백 지연, 화면 가장자리와 대각선, 버퍼 분리를 검사했다. ARM64 디버그·릴리스 JVM 테스트가 각각 22개씩 통과했다. Gradle의 증분 컴파일에서 내부 클래스 참조 오류가 발생해 Kotlin 증분 컴파일과 설정 캐시를 끄고 다시 확인했다.
- Linux 실행 파일과 Android ARM64 네이티브 라이브러리를 로컬에서 빌드했다. Android의 기록·재생 관련 JNI 진입점 다섯 개를 확인했다. Windows x64 MSVC 대상 Rust 검사는 Linux에서 Clang과 Zig 제공 헤더로 실행했다. macOS ARM64는 AppKit SDK가 없어 임시 빌드 디렉터리에서 Objective-C 컴파일을 제외하고 Rust 타입만 검사했다.
- TypeScript 빌드와 프런트엔드 테스트 25개가 통과했다. 한국어·영어·일본어의 새 설정과 안내, 이전 경로의 재기록 표시, 정식 PC 화면의 기존 경로 구분을 확인했다. 이 단계에서는 실제 PC·태블릿 게임 플레이와 배포용 패키지 설치를 수행하지 않았다.

## 배포 확인

2026년 12월 23일 `dev`의 [6b9555d](https://github.com/XxErone2xX/Acrux-app/commit/6b9555dd48addac51dea294506f0a7f2f6254d61)로 [알파 #114](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-6b9555dd48addac51dea294506f0a7f2f6254d61)를 배포했다. [빌드와 게시](https://github.com/XxErone2xX/Acrux-app/actions/runs/51316176205) 일곱 작업과 [문서 검사](https://github.com/XxErone2xX/Acrux-app/actions/runs/51316175507)가 통과했다.

[알파 #113](https://github.com/XxErone2xX/Acrux-app/actions/runs/51310095484)은 Windows와 Android에 먼저 배포했다. 두 차례에 걸쳐 Mac용 ARM64 빌드 머신을 배정받지 못해 Mac과 Linux의 업데이트가 #112에 머물렀다. #114에서 [Mac 빌드 머신](../../.github/workflows/apple.yml)만 `macos-15-intel`로 바꿨다. [두 커밋의 앱 코드는 같다](https://github.com/XxErone2xX/Acrux-app/compare/7689564d8370356e99f625f69dc5aefe3fd11e79...6b9555dd48addac51dea294506f0a7f2f6254d61). #113에서 새로 기록한 길은 유지하고 #112 이하에서 기록한 길만 목적지별로 한 번 다시 기록한다.

- 커밋별 공개 배포본의 파일 7개와 SHA-256 목록을 대조했다. 소스 압축본의 파일 178개가 해당 커밋과 일치했다. Windows·Android 공용 다운로드도 같은 파일이었다. Windows·Android·데스크톱 공용 버전 파일 세 개가 모두 #114와 커밋 `6b9555d`를 가리켰다. PC 세 플랫폼은 업데이트 정보의 Ed25519 서명, 배포 파일 크기, 압축본과 실행 파일의 해시를 검사했다.
- Windows Rust 테스트 117개와 macOS Rust 테스트 113개가 통과했다. 각각 수동 측정 두 개를 제외했다. Intel Mac 빌드 머신에서 앱을 실행했고 공개 ZIP의 실행 파일에서 arm64와 x86_64를 확인했다. Linux DEB와 RPM에서 해당 커밋의 실행 파일을 확인했다.
- Android ARM64는 패키지 `com.acrux.next`, 버전 코드 `1000114`다. 릴리스 단위 테스트와 APK 서명 검사를 통과했고 인증서는 #112·#113과 같다. 라이브러리에 경로 기록과 이동을 연결하는 JNI 함수 다섯 개가 포함됐다.
- Arch Linux x86_64의 별도 Xvfb·D-Bus 세션에서 #112를 실행했다. 공개 업데이트로 #114가 설치됐고, 업데이트 서버 연결을 차단한 뒤 다시 실행해도 저장된 #114가 열렸다. 실행 파일은 공개 tar.gz에 담긴 파일과 일치했다. 재설정 대기 4.25초, 여유 시간 0.6초, 낚시터와 판매 장소의 지형 표본 80개씩과 구형 경로 한 개가 유지됐다. 이전 형식의 경로를 재생하려면 다시 기록해야 한다.
- 별도 Linux 프로필에 이전 형식의 경로와 직진·대각선 점프·정지·오른쪽 이동을 담은 새 테스트 경로를 함께 넣고 이동 거리 보정을 108%로 설정했다. #113 빌드에서 저장한 뒤 #114 공개 배포본과 동일한 실행 파일로 창 열기, 백그라운드 전환, 복귀, 정지, 종료를 확인했다. 새 경로와 기존 설정이 모두 유지됐다. 게임을 실행하거나 실제 도착 지점을 측정하지는 않았다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 알파 #114 · 배포 | APP-03, APP-06, MOVE-01 | 플랫폼별 배포 파일과 업데이트 정보, 서명, 설정 호환성 검사 | Windows·macOS의 실제 업데이트, Apple Silicon 실행, Android 기기 설치, 게임 내 경로 재기록과 종점 비교 | [배포 확인](#배포-확인) |
| 로컬 알파 · PC | MOVE-01, APP-02, APP-04 | WP-008·016. 스폰 재설정, 화면 없는 입력, 구간 마감, 실패 시 해제, 저장 오류 후 재시도와 목적지별 보존 | 같은 방향과 속도로 반복해 실제 종점 차이, F6과 도착 버튼, 창 이탈을 확인 | [이동과 저장](../../src-tauri/src/navigation.rs) |
| 로컬 알파 · Android | MOVE-01, APP-05, SELL-01 | WP-009·014. 캡처 없이 패드 기록과 이동, 지연·취소·짧은 전환, 혼합 버전 경로 공유 | 갤럭시탭 7에서 패드로 걸은 뒤 종점 비교, 판매 단계의 캡처 재연결과 낚시터 복귀 | [패드 테스트](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/TileWalkTest.kt) · [경로 공유](../../src-tauri/src/mobile_routes.rs) |
| #112 공지 이후 · 빌드 미확인 | PS-01, PS-02 | WP-019. Windows에서 공개 서버로 전환됐다는 제보를 분리했다. | 이탈과 자동 재접속의 순서 및 비공개 서버 판정 내역 | [테스터 피드백](#테스터-피드백) |
