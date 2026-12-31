---
id: verify-alpha-117-update
type: history
status: historical
authority: historical
summary: "알파 #117의 트레이 복귀와 설치 중단을 재현하고 수정본과 공개 #118 배포 파일을 검사했다."
owners: [src-tauri/src/updates.rs, src-tauri/src/updates/install.rs, src-tauri/src/background.rs, src-tauri/src/lib.rs, frontend/desktop.ts, frontend/desktop.test.cjs]
tags: [alpha, desktop, updates, verification]
related: [D-001, flow-desktop-update, verify-window-input, tasks]
---

# 알파 #117 이후 PC 자동 업데이트 검사

저자: Shebern_Park / Maintainer

2026년 12월 30일. 다시 실행하고 설치 파일을 다시 받아도 백그라운드 실행 설정을 찾지 못했다는 제보가 있었다. 당시 기기와 빌드 번호, 오류 기록은 확인할 수 없었다. 아래 결과는 별도 환경에서 재현한 경우다. 정식 앱과 모바일의 업데이트는 변경하지 않았다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 공개 알파 #118 · PC | APP-03, APP-06, APP-10 | PC 업데이트 3종 서명, Mac 통합 앱의 두 아키텍처, Linux #117 → #118 자동 전환과 오프라인 재실행 확인 | Windows·Mac 실기기 자동 업데이트 | [알파 118 배포](#알파-118-배포) |
| 공개 알파 #118 · Windows·Android | APP-03, APP-06 | 두 앱의 버전과 SHA-256, Windows 업데이트 서명, Android 앱 서명과 권한 대조 | Windows와 Android 실기기 업데이트 | [알파 118 배포](#알파-118-배포) |
| 공개 알파 #117 | APP-06 | Windows·macOS·Linux 배포 정보의 서명, Windows 실행 파일 크기와 SHA-256 일치. Linux #116에서 #117로 자동 전환 후 일반 설정에 Roblox 백그라운드 실행 표시 | 제보 기기의 실제 빌드와 실행 권한 | [공개 파일 검사](#공개-파일-검사) |
| 로컬 수정본 · Linux | APP-06 | 트레이 복귀, 닫은 알림 다시 열기, 재시작 후 설치, 설치 중단 복구, 오프라인 실행과 설정 보존 확인 | Windows·macOS 실기기에서 같은 순서로 검사 | [실행 검사](#실행-검사) |
| 로컬 수정본 · 공통 | APP-06 | Linux Rust 193개 통과, 4개 제외. 프런트엔드 빌드와 테스트 36개 통과. Windows x64 MSVC와 macOS arm64 대상 Rust 코드 및 테스트의 컴파일 검사 통과 | Apple SDK를 사용하는 네이티브 빌드와 실제 설치 확인 | [인수 작업 WP-002](../tasks/README.md#작업-목록) |

## 알파 118 배포

2026년 12월 31일(한국 시간) [dev의 df06b92](https://github.com/XxErone2xX/Acrux-app/commit/df06b928124ceea75d2fef9219eade345bd7cf7c)에서 [알파 #118](https://github.com/XxErone2xX/Acrux-app/actions/runs/52869084565)을 빌드했다. 09시 33분에 [전체 패키지](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-df06b928124ceea75d2fef9219eade345bd7cf7c)를 공개했다. [기능 찾기와 시작 안내](alpha-navigation.md), [이동 기록 공유](direct-collection.md#첫-실행-동의), [진단 정보와 설치 파일 확인](release-protection.md)이 포함됐다.

- Arch Linux에서 앱 빌드와 화면 검사 4개 파일, Rust 202개가 통과했다. 기본 제외 5개 중 수신 확인 검사는 따로 실행해 이동 결과 17건, 타일 후보 17묶음을 중복 없이 받았다. 수집기 검사 5개도 통과했다. 수신에는 임시 서버와 합성 기록을 사용했다.
- Windows와 Android의 공개 업데이트 번호가 모두 #118과 같은 커밋을 가리켰다. Windows x64 실행 파일 20,094,976바이트의 SHA-256과 업데이트 서명, Android arm64 APK 50,083,073바이트의 SHA-256과 앱 서명을 확인했다.
- Android의 패키지는 `com.acrux.next`, 버전 코드는 `1000118`이다. #117과 서명 인증서 및 요청 권한 12개가 같았다. Kotlin에 선언한 네이티브 메서드 36개가 배포 라이브러리에 모두 들어 있었다.
- Windows Rust 검사 201개, Mac 195개가 통과했다. 각 플랫폼에서 기본 제외 4개다. Android arm64 릴리스 단위 테스트도 통과했다. macOS 15 Intel 빌드에서 임시 서명 후 앱을 열고 5초 뒤 프로세스를 확인했다. Mac ZIP에는 arm64와 x86_64가 들어 있다.
- 전체 패키지 파일 7개가 `SHA256SUMS`와 일치했다. 각 플랫폼의 업데이트 번호와 커밋, Windows·Mac·Linux 업데이트의 Ed25519 서명, 크기, 압축본과 실행 파일의 SHA-256을 확인했다. Linux DEB와 RPM의 실행 파일은 압축본과 비교해 패키지 표시 3바이트만 달랐다. 정식 최신 버전은 v3.3.16으로 유지됐다.
- Arch Linux에서 임시 사용자 폴더와 Xvfb로 공개 #117을 실행해 #118로 자동 업데이트했다. 실제로 실행 중인 파일과 설치 기록이 공개 #118과 일치했다. 한국어, 입질 대기 57초, 클릭 간격 54ms와 접속 통계 공유 꺼짐을 유지했다. 첫 화면에서 이동 기록 공유를 Esc로 닫았다. 네트워크를 차단한 뒤 기존 #117 파일로 다시 실행해도 #118이 열리고 공유 선택을 다시 묻지 않았다. 게임을 실행하거나 이동 기록을 전송하지 않았다.

## 공개 파일 검사

알파의 Windows, 데스크톱, Android 버전 파일은 모두 [#117 · cc5b54c](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-cc5b54c73bd80d623e0a7a95f9bb1e6dcc7114e6)를 가리켰다. 데스크톱 세 플랫폼의 서명을 [공개 키](../../packaging/alpha-public.hex)로 확인했다. Windows 실행 파일은 20,075,520바이트였고 서명된 해시와 일치했다. Windows와 macOS에서는 앱을 직접 실행하지 않았다. macOS의 Rust 검사는 별도 복사본에서 Objective-C 빌드 단계를 제외했다.

## 실행 검사

Arch Linux x86_64에서 Xvfb와 D-Bus 세션, 앱 설정과 데이터 폴더를 격리했다. 공개 [#116](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-2cf1b4fd1f28f5589ad4ac33bbb9db987f470990)과 #117 Linux 압축본은 각 배포의 체크섬과 대조했다. 수정본은 로컬에서 이전 빌드 번호와 커밋을 부여해 서명된 공개 #117을 받도록 했다.

1. **공개 앱에서 시작**  빈 프로필로 #116을 열어 #117 실행 경로와 설치 기록을 확인했다. 인터넷 연결을 차단하고 기존 아이콘으로 다시 열어도 #117이 실행됐다. 홈 설정에서 추가 기능 → Acrux → Acrux 설정 → 일반을 열어 새 스위치를 확인했다.
2. **트레이 복귀**  업데이트 서버에 연결할 수 없는 상태에서 #116을 백그라운드로 열고 #117 파일을 실행했다. #116과 같은 프로세스가 창을 열었다. 창을 다시 닫고 열어도 같은 프로세스가 유지됐다.
3. **중단된 설치**  새 실행 파일과 배포 정보, 인계 파일만 있고 설치 확정 기록이 없는 상태를 만들었다. 공개 #116은 기존 버전으로 시작했고, 같은 조건에서 수정본은 #117을 실행해 설치를 확정했다. 단위 테스트에서 변조된 파일, 다른 배포 정보, 잠긴 인계 파일, 이미 재시도한 디렉터리와 Linux 심볼릭 링크를 거부했다.
4. **사용자 선택**  수정본에서 시작 시 건너뛰고 알림을 닫은 뒤 트레이로 보냈다. #117 실행 파일을 열자 기존 프로세스로 돌아왔다. 홈에서 새 버전 있음 → 재시작 후 업데이트를 선택해 #117로 전환했다. 오프라인으로 다시 열어 한국어, 사용자 수 집계 해제와 게임 백그라운드 실행 설정을 확인했다. 설치 이력이 없는 오프라인 프로필에서는 홈에 확인 실패와 연결 안내가 표시됐다.
5. **작업 보호**  자동 테스트에서 설정 저장 실패, 매크로 실행, 길 기록, 복귀 대기, 바이옴 감시 중에는 재시작 요청을 보내지 않도록 확인했다. Rust에서도 실행 상태를 다시 검사한다. 이 검사에서 실제 게임은 실행하지 않았다.
