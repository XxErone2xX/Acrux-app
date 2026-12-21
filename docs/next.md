---
id: alpha-guide
type: reference
status: active
authority: source
summary: 알파 설치, 자동 업데이트, 빌드 및 이식 이력을 설명한다.
owners: [.github/workflows/alpha.yml, src-tauri/src/updates.rs]
tags: [alpha]
related: [current-now]
---

# Acrux 알파 (Tauri)

저자: Shebern_Park / Maintainer

실험(알파) 버전입니다. 정식 버전은 PC V2.5.x (`src/`) · 모바일 V1.4.x (`android/`) 이고, 알파는 정식 앱의 배포 · 자동 업데이트와 따로 움직입니다.

- 코드: `src-tauri/` (Rust 엔진 · 기기별 입력 · 캡처 · Android 셸) · `frontend/` (TypeScript 화면)
- 번역: `frontend/main.ts` 가 `android/app/src/main/assets/i18n/` 의 tsv 를 읽음 → 번역은 `android/tools/mobile_i18n.py` 에 행을 추가하고 tsv 를 다시 만들어서 같이 커밋
- 정식 앱 로직 (낚시 · 이동 · 바이옴 · 판매) 을 바꾼 커밋은 제목에 `[port]` → 알파에도 옮긴 뒤 아래 '옮긴 커밋' 에 적기

## 받기

- [Acrux-Alpha.apk](https://github.com/XxErone2xX/Acrux-app/releases/download/alpha/Acrux-Alpha.apk) — Android (arm64) · 패키지 `com.acrux.next` (정식 앱과 따로 깔림)
- [Acrux-Alpha.exe](https://github.com/XxErone2xX/Acrux-app/releases/download/alpha/Acrux-Alpha.exe) — Windows
- `src-tauri/` · `frontend/` 가 바뀐 커밋이 dev 에 들어오면 `.github/workflows/alpha.yml` 이 자동으로 다시 빌드 (실패 기록은 `alpha-build-log` 릴리스)
- 서명: 비밀값 `ACRUX_ALPHA_KEYSTORE_B64` · `ACRUX_ALPHA_KEYSTORE_PASS` 를 넣으면 그 키로 · 없으면 CI 가 캐시한 디버그 키 (7일 넘게 빌드가 없으면 키가 바뀌어서 한 번 지우고 다시 깔아야 함)

### 같은 커밋의 플랫폼별 패키지

`dev`의 빌드가 모두 성공하면 GitHub Releases에 `alpha-<전체 커밋 SHA>` 미리보기와 `SHA256SUMS`가 게시됩니다. `Acrux-source.tar.gz`에는 Rust·TypeScript 코드, 잠금 파일, 네이티브 프로젝트, 번역과 리소스가 들어갑니다. Node.js 24와 npm을 준비하고 압축을 푼 디렉터리에서 `npm ci`를 실행합니다.

| 대상 | 배포 파일 |
| --- | --- |
| Windows x64 | `Acrux-Alpha.exe` |
| Android arm64 | `Acrux-Alpha.apk` |
| macOS Intel · Apple Silicon | `Acrux-macos-universal.zip` 안의 `Acrux.app` (임시 서명) |
| Debian · Ubuntu x86_64 | `Acrux-linux-x86_64.deb` |
| RHEL 계열 x86_64 | `Acrux-linux-x86_64.rpm` |
| Arch 등 Linux x86_64 | `Acrux-linux-x86_64.tar.gz` |

Linux에서는 GTK 3와 WebKitGTK 4.1이 필요합니다. CI는 Ubuntu 22.04에서 한 번 컴파일한 후 세 형식으로 묶습니다. 각 배포판에서 실행하려면 해당 빌드와 호환되는 glibc 및 라이브러리가 필요합니다. 직접 빌드할 때는 `npm run package:linux`를 실행합니다. 결과는 `out/packages/linux-<아키텍처>/`에 생성됩니다.

첫 [개발 패키지(ec79d0b)](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-ec79d0bdab89a11d680725e197384732986abe51)는 Debian 12와 AlmaLinux 10에서 설치 및 라이브러리 연결을 확인했습니다. RHEL 10 계열에서 RPM을 설치할 때는 [EPEL의 WebKitGTK 4.1](https://packages.fedoraproject.org/pkgs/webkitgtk/webkit2gtk4.1/)을 사용할 수 있어야 합니다. AlmaLinux 10에서는 CRB와 EPEL을 활성화해 검사했습니다. Arch Linux에서는 배포된 압축본으로 데스크톱 창이 열리는 것까지 확인했습니다.

Arch에서 CLI로 받으려면 아래의 `<전체 커밋 SHA>`를 원하는 미리보기의 커밋으로 바꿉니다.

```sh
tag='alpha-<전체 커밋 SHA>'
base="https://github.com/XxErone2xX/Acrux-app/releases/download/$tag"
curl -fLO "$base/Acrux-linux-x86_64.tar.gz" &&
curl -fLO "$base/SHA256SUMS" &&
grep -E '  Acrux-linux-x86_64\.tar\.gz$' SHA256SUMS | sha256sum -c - &&
tar -xzf Acrux-linux-x86_64.tar.gz &&
./Acrux/acrux
```

## 알파 설치 후 확인

위 표에서 해당 기기의 파일을 한 개만 받으세요. 정식판과 알파는 각각 설치하고 업데이트합니다. 기존 PC용 Python 모드는 알파에서 불러올 수 없습니다. PC 알파 #103 이하는 새 알파를 한 번 직접 설치해야 합니다.

- **빌드 확인**  PC는 창 상단의 Acrux macro 옆, Android는 홈 상단이나 설정 → 업데이트의 버전 옆에서 `#번호`를 확인하세요. 제보할 때 기기, 운영체제, 빌드 번호와 마지막으로 표시된 단계를 알려 주세요.
- **업데이트**  같은 알파를 업데이트하면 일반 설정과 #107부터 만든 스폰 경로는 유지됩니다. #106 이하의 시간 기반 길은 이동 메뉴에서 목적지별로 다시 기록하세요. 설정 초기화는 필요 없습니다.
- **Mac**  게임 연결 → **macOS 권한**에서 실행 중인 앱의 상태를 확인하세요. 화면 기록을 허용하면 게임 화면과 위치를 확인할 수 있습니다. 자동 입력에는 손쉬운 사용도 필요합니다. 시스템 설정과 표시가 다르면 **Finder에서 앱 보기**로 실행 중인 사본을 확인하고 그 앱의 권한을 검토하세요. 필요하면 앱을 완전히 종료하고 다시 엽니다. 권한을 확인한 뒤 원하는 작업을 직접 다시 시작하세요.
- **Android**  접근성 설정에서 **Acrux Mobile Alpha**를 확인하세요. 홈은 정식판만 켜진 상태, 알파의 연결 대기와 연결 완료를 구분합니다. Android가 접근성을 제한하면 앱 정보에서 OS 안내를 확인하세요. 앱은 권한을 스스로 변경하지 않습니다.

- **PC 시작**  F3으로 시작하지 못하면 표시된 사유를 확인하세요. 자동 낚시를 켰다면 낚시 장소의 스폰 경로를 기록하고 낚시 버튼과 릴링 영역을 지정하거나 자동 보정하세요.
- **복귀 테스트**  복귀 탭에 입력한 비공개 서버 링크를 사용합니다. Play와 Click to skip 두 위치를 모두 지정하면 자동으로 입장을 시도합니다. 위치가 빠져 있으면 게임 창에서 직접 입장하세요.

## 현재 상태

### 백그라운드 전환

알파 #112부터 사용할 수 있습니다. [플랫폼별 확인 범위](verification/background.md)에서 검사한 환경을 볼 수 있습니다.

- **PC**  창의 × 또는 홈 오른쪽 아래 **백그라운드 전환**을 누르면 설정을 저장하고 창을 닫습니다. 실행 중인 작업은 이어집니다. Windows에서는 알림 영역의 Acrux 아이콘을 왼쪽 클릭하면 창이 다시 열립니다. 오른쪽 클릭 메뉴에서 **Acrux 열기**, **매크로 정지**, **완전 종료**를 선택할 수 있습니다.
- **Mac**  메뉴 막대의 Acrux 아이콘을 클릭하면 창이 열리고, 보조 클릭하면 열기·정지·종료 메뉴가 뜹니다. Dock에서 앱을 다시 열어도 기존 세션으로 돌아갑니다.
- **다시 열기**  Linux에서는 트레이 메뉴의 **Acrux 열기**를 사용하세요. 트레이가 보이지 않으면 같은 앱을 다시 실행해도 기존 세션이 열립니다. 트레이를 만들지 못한 환경에서는 창을 최소화합니다. 홈의 **완전 종료**를 누르면 작업과 앱을 함께 종료합니다.
- **내부 CLI**  알파 #112 이상의 PC 실행 파일에 인수 하나를 붙입니다. Linux에서 #111 실행 파일을 통해 자동 업데이트한 경우, 그 파일로 앱을 다시 열 수 있지만 새 명령행 인수는 전달되지 않습니다. `--background`는 창 없이 시작하거나 현재 창을 닫고, `--show`는 창을 엽니다. `--stop`은 매크로를 정지하고 `--quit`은 앱까지 종료합니다. 이 두 명령은 실행 중인 앱이 없으면 세션을 만들지 않습니다. 백그라운드 전환만으로 새 작업을 시작하지 않습니다.
- **Android**  화면 캡처를 허용한 뒤 설정 화면에서 뒤로 가기를 누르면 세션이 유지됩니다. 캡처 알림을 누르면 앱이 열립니다. 작업 중 **매크로 정지**를 누르면 캡처 대기로 돌아갑니다. **캡처 종료**는 캡처 세션도 끝내므로 다음에 다시 허용해야 합니다.
- **입력 대상**  PC와 Android 모두 Roblox가 화면에 보이고 입력 대상인 동안에만 게임을 조작합니다. Android에서 화면 캡처 권한을 철회하거나 시스템이 서비스를 종료하면 세션이 끝납니다.

### 스폰에서 길 지정

모든 경로는 스폰에서 시작합니다. 도감을 열 필요가 없습니다. 캐릭터 바로 위에서 지면을 내려다보고, 기록할 때와 이동할 때 카메라의 방향과 줌을 같게 유지하세요.

1. PC는 원하는 기능의 이동 설정에서, Android는 Acrux 창의 ⚙ → 길에서 **길 기록**을 누릅니다. Android는 조이스틱과 스폰 재설정 버튼을 먼저 지정합니다.
2. 재설정이 끝나고 스폰이 확인될 때까지 기다립니다. 목적지에 서게 될 바닥을 고릅니다. 캐릭터 바로 주변과 화면 가장자리는 피하세요. PC는 이동 전에 바닥을 클릭하고 F6을 누릅니다. Android에서는 **목적지 타일**을 누르고 어둡게 표시된 부분을 피해 바닥에 포인터를 맞춘 뒤 확인합니다.
3. 화면 밖이거나 타일 선택이 어려우면 직접 걸어갑니다. PC는 WASD와 Space, Android는 패드를 씁니다. 목적지에서 멈춘 뒤 **도착** 또는 PC의 F6을 누릅니다. PC에 도착 확인 중이라고 뜨면 게임 화면을 유지합니다. 최대 3초 뒤에도 저장되지 않으면 기록이 진행 중인지 확인하고 안내에 따라 다시 시도하세요.
4. 목적지 이동을 실행해 봅니다. 지형이 일치하지 않으면 먼저 탑뷰와 줌을 확인하세요. 판매를 사용한다면 낚시터와 상점 경로를 따로 저장합니다. PC에서 내려다보기 설정을 사용하면 판매 장소 도착 후 대화를 위해 카메라 각도가 조금 돌아옵니다.

Android에서 W는 위, A는 왼쪽, S는 아래, D는 오른쪽입니다. 방향을 한 번 누르면 계속 이동하고 다시 누르면 멈춥니다. **■**는 이동만 멈추고 **정지**는 저장하지 않고 기록을 취소합니다. 조이스틱 테스트는 각 방향에 0.8초씩 입력합니다. 점프 테스트는 제자리와 전진 중 점프를 차례로 보냅니다. 테스트 중에는 화면에서 손을 떼고 캐릭터의 반응을 확인하세요.

기록 중 패드가 흐려지면 조작을 멈추고 마지막으로 확인한 지형에서 카메라를 맞추세요. 같은 지형을 다시 찾은 뒤 방향을 새로 눌러 이동합니다. 12초 동안 계속 지형을 찾지 못하면 이번 기록을 중단하며 기존 경로는 유지합니다.

[스폰과 경로의 판정 방식](decisions/spawn-tiles.md)

### 화면과 빌드

Android와 Windows는 기존 앱별 화면을 따릅니다. Android의 TypeScript 화면은 기존 모바일 탭과 카드를 재현하고, Windows는 기존 HTML·CSS·화면 동작을 가져와 TypeScript를 통해 Tauri에 연결합니다. 두 앱은 `src-tauri/`의 Rust 낚시·이동·바이옴 엔진을 공유합니다. 현재 이식 기준은 모바일 1.4.1과 PC 2.5.4 (`02977ec`)입니다.

- `npm ci` 후 `npm run build`로 화면을 빌드합니다.
- Windows에서는 `npm run tauri -- dev`로 실행하거나 `npm run tauri -- build`로 패키징합니다.
- Android에서는 JDK 17, Android SDK 36, NDK와 Rust의 `aarch64-linux-android` 타깃을 준비한 뒤 `npm run tauri -- android build --apk --target aarch64 --debug`를 실행합니다. 테스트 패키지 `com.acrux.next`는 기존 앱과 별도로 설치됩니다.

미리보기에는 낚시와 이동·판매, 바이옴 감시·디스코드 알림 흐름이 들어 있습니다. 이동 중에는 다음 타일을 다시 찾고, 목적지 지형을 확인한 뒤 낚시나 판매를 시작합니다. 두 앱 모두 직접 지정한 판매 위치를 사용할 수 있습니다. Android에서는 Captain Flarg 앞에서 대화를 연 뒤 판매 위치를 자동 보정할 수도 있습니다.

Android의 바이옴 기능은 앱 내부 무선 디버깅 페어링과 로그 수집을 사용합니다. 로그 재연결 시 이어 읽기와 2분 정체 감지, 웹후크별 순차 전송·429 재시도를 포함합니다. 사용자 수는 `https://acruxmacro.com/api/`에서 읽습니다.

나머지 PC 전용 자동화와 기존 설정 이전은 아직 이식 전입니다. Roblox 안에서 이동과 판매가 동작하는지는 별도 검증이 필요합니다.

### PC 알파 자동 업데이트

자동 업데이트가 들어간 PC 알파를 한 번 설치하면 다음 배포부터 기존 아이콘으로 앱을 다시 열 때 새 빌드를 받습니다. #103까지의 PC 알파는 [배포 목록](https://github.com/XxErone2xX/Acrux-app/releases)에서 새 버전을 한 번 직접 받아 주세요.

시작 화면에서 진행률을 볼 수 있습니다. **이번에는 건너뛰기**를 누르거나 연결 또는 검증에 실패하면 현재 버전으로 시작합니다. 관리자 권한으로 실행하거나 직접 빌드한 앱에서는 자동 설치를 생략합니다.

앱은 배포 정보의 Ed25519 서명, 대상 플랫폼, 빌드 번호, 파일 크기와 SHA-256을 확인합니다. 새 앱이 시작된 뒤에만 다음 실행에 사용할 버전을 바꿉니다. 업데이트 파일은 사용자별 앱 데이터 폴더의 `com.acrux.next/alpha-updates` 아래에 저장합니다. Windows EXE, Mac 앱, Linux의 DEB·RPM·압축본은 원래 위치에 두고 계속 실행할 수 있습니다. Linux 패키지 관리자가 표시하는 버전은 그대로 유지됩니다.

### 실행 중 업데이트 알림

배포된 알파는 약 5분마다 해당 플랫폼의 새 빌드를 확인합니다. 확인할 때는 빌드 번호와 커밋만 읽습니다. 새 버전이 있어도 매크로를 멈추거나 설치 화면을 열지 않습니다. 시스템 알림을 허용한 경우 알림도 보냅니다.

- Windows·macOS·Linux에서는 Acrux 창 안에 안내가 나타납니다. 작업을 마치고 앱을 완전히 종료한 뒤 다시 열면 자동 업데이트를 시작합니다. 트레이가 있는 버전에서는 **완전 종료**를 사용하세요. **릴리스 보기**를 누르면 해당 배포 페이지가 열립니다. **닫기**를 누르면 이번 실행 중 같은 빌드의 안내는 다시 나타나지 않습니다.
- Android에서는 Roblox 화면 위에 터치를 가로채지 않는 안내가 10초간 표시됩니다. 다른 화면에서 새 버전을 확인하면 다음에 Roblox로 돌아올 때 표시합니다. 작업을 마친 뒤 설정에서 직접 업데이트하거나 시작 시 자동 업데이트를 이용할 수 있습니다.

Windows와 Android는 각 파일 게시 후, macOS와 Linux는 커밋별 패키지 게시 후 알림 대상이 됩니다. 배포 번호가 없는 로컬 빌드는 업데이트 알림을 보내지 않습니다.

### Apple 빌드 확인

Mac은 기존 데스크톱 화면을 사용합니다. macOS와 Xcode에서 Intel·Apple Silicon Rust 타깃을 설치한 뒤 `npm run build:macos`로 통합 앱을 만듭니다. CI에서는 두 아키텍처를 확인하고 Apple Silicon 실행기에서 앱이 시작되는지 검사한 후 ZIP으로 묶습니다. Apple Developer ID 서명과 공증은 별도 단계입니다.

iOS는 배포 서명을 준비한 뒤 진행합니다. 이전에 커밋 `48a590a`에서 iOS 시뮬레이터 시작과 실기기용 무서명 IPA 생성을 확인했습니다. Apple 화면 캡처·게임 입력 연결은 별도로 검증해야 합니다. [당시 Apple 검사 결과](https://github.com/XxErone2xX/Acrux-app/actions/runs/42742068421)

### Android 메모리 측정

UI 재현 전 Android 16 (SM-S931N)에서 각 앱을 화면에 띄워 PSS를 세 번 측정한 중앙값입니다. Tauri 빌드는 앱과 전용 WebView 렌더러를 합산했습니다.

| 상태 | 기존 1.1.0 | Tauri 기본 렌더링 | Tauri 소프트웨어 렌더링 |
| --- | ---: | ---: | ---: |
| 화면 대기 | 118.7 MiB | 176.6 MiB | 117.6 MiB |
| 화면 캡처 대기 | 126.6 MiB | 187.5 MiB | 125.0 MiB |

미리보기의 Android 화면에는 소프트웨어 렌더링을 적용했습니다. 새 UI와 Roblox에서 낚시 중인 메모리는 별도 검증이 필요합니다.

## 옮긴 커밋

- `02977ec` Mobile V1.4.1 (길 기록 · 재생 · 바이옴 이어 읽기) — 이식 기준
- `23f2118` PC V3.3.2 (바이옴 보호, 어두운 화면 낚시)
- `495aca7..86c2b57` 후속 변경 중 Discord 연결과 서버 확인·복귀, PC 시작 재설정 재시도, Android 릴링 반응 학습·결과창 감지·낚시 테스트·디버깅 표시·판매 자동 보정과 OCR 보완을 이식
