---
id: verify-release-protection
type: history
status: historical
authority: historical
summary: "정식 Python v3.3.16과 알파 #118의 로그 보호 및 업데이트 파일 검사 결과"
owners: [src-tauri/src/diagnostics.rs, src-tauri/src/lib.rs, src-tauri/src/biome.rs, src-tauri/src/discord.rs, src-tauri/src/updates.rs, src-tauri/src/updates/install.rs]
tags: [verification, desktop, updates, privacy]
related: [current-now, spec-app, spec-acceptance, D-001, verify-alpha-117-update]
---

# 정식 PC 앱과 알파의 로그 및 배포 파일 보호 검사

저자: Shebern_Park / Maintainer

2026년 12월 30일 Arch Linux x86_64에서 [정식 v3.3.15](https://github.com/XxErone2xX/Acrux-app/releases/tag/v3.3.15) 태그 `71e8ac4`와 [알파 #117](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-cc5b54c73bd80d623e0a7a95f9bb1e6dcc7114e6) 이후의 로컬 `dev`를 구분했다. 정식판 수정과 검증 기록은 별도 커밋 `b7eeed1`에 보관했다. `dev`의 Python 파일은 이전 버전이다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 정식 Windows v3.3.16 | APP-04, APP-06 | Python 3.11 빌드와 실행기 인증서 검사 통과. 공개 파일 3개 검증과 임시 설치에서 v3.3.15 → v3.3.16 교체 확인 | Windows 실기기에서 설치된 앱 열기 | [정식판 배포](#정식판-배포) |
| Python v3.3.15 기반 · 로컬 | APP-04, APP-06 | 기존 35개와 추가 8개 통과. 로컬 인증서 검사와 모드 설치 제한, 메시지 가림, 파일 크기와 버전 확인 실패 시 설치 유지 검사 | Windows Python 3.11 빌드와 실행기 교체 | [정식판 검사](#정식판-검사) |
| 알파 #117 이후 · 로컬 | APP-04, APP-06 | Rust 197개 통과, 4개 제외. Linux 개발 빌드와 화면 빌드 및 테스트 통과. Windows x64와 macOS arm64의 Rust 코드·테스트, Android arm64 라이브러리 컴파일 검사 통과 | Windows·macOS에서 패키지 실행과 Android 화면 검사 | [알파 검사](#알파-검사) |

## 정식판 배포

2026년 12월 31일 09시 20분(한국 시간)에 `main`의 [daaf183](https://github.com/XxErone2xX/Acrux-app/commit/daaf1839502bec8979dbd8bd48bcaefa599cb0d7)을 [정식 v3.3.16](https://github.com/XxErone2xX/Acrux-app/releases/tag/v3.3.16)으로 공개했다. [Windows 빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/52869215666)에서 Python 3.11 테스트 43개, 실행기 재빌드와 인증서 묶음 확인이 통과했다. 정식 Android는 이번 배포에서 제외했다.

- Arch Linux에서 테스트 43개가 통과했다. 실행기 12로 최신 배포를 조회하고 `release.json`의 버전, 런타임 4와 실행기 번호를 확인했다. `Acrux.exe` 12,982,473바이트, `app.zip` 5,080,240바이트, `runtime.zip` 89,818,822바이트의 SHA-256이 모두 일치했다. 앱 압축본에 든 버전과 수정한 Python 파일을 공개 소스와 대조했다.
- 임시 폴더에 v3.3.15 설치 상태와 예시 데이터를 만들었다. 이전 실행기 11의 Python 업데이트 코드가 실제 공개 파일로 실행기와 앱을 교체했고 런타임과 데이터를 유지했다. Windows 실행 파일은 직접 실행하지 않았다.

## 정식판 검사

- Python 3.14에서 실행기와 같은 `certifi 2026.11.20`, `truststore 0.10.5`를 사용했다. v3.3.15의 실행기 번호는 11이다. 당시 수정본에서 실행기 번호를 12로 올렸다.
- 정식 태그와 배포 정보의 버전을 대조했다. GitHub의 배포용 HTTPS 주소만 허용하고 JSON은 1 MiB, 파일은 하나당 256 MiB로 제한했다. 공개 `Acrux.exe` 12,982,493바이트, `app.zip` 5,079,938바이트, `runtime.zip` 89,819,151바이트의 SHA-256이 모두 같은 릴리스의 `release.json`과 일치했다. 이 검사는 해당 배포 정보와의 일치 여부만 확인한다.
- 합성 문구로 화면 로그, 오류 파일과 Discord 응답에 표시할 문구를 검사했다. 복귀 시 원본 목적지는 운영체제 호출에만 전달하고 로그에는 동작명만 남겼다. 운영체제 호출은 모의 처리했다.

## 알파 검사

- [진단 문구 처리](../../src-tauri/src/diagnostics.rs)를 일반 로그, 바이옴 로그와 Discord의 작업 표시 및 로그 응답에 적용했다. [OWASP 로그 제외 항목](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html#data-to-exclude)을 참고했다. 링크와 인증 정보는 가리고 오류 번호와 다른 줄의 타일 좌표는 보존했다.
- [버전 확인](../../src-tauri/src/updates.rs)과 [설치](../../src-tauri/src/updates/install.rs)에 같은 HTTPS 목적지 제한을 적용했다. 임시 복사본에서 공개 #117의 버전 파일과 서명된 배포 정보의 빌드 번호 및 커밋을 비교했다. Linux 압축본 12,804,021바이트의 크기와 SHA-256도 확인했다. 다운로드한 패키지는 실행하지 않았다.
- macOS는 Apple SDK가 필요한 네이티브 빌드를 제외하고 별도 복사본에서 Rust만 검사했다. Windows와 Android의 실기기 동작은 검사하지 않았다.

## 적용 범위

두 수정본은 새로 생성되는 텍스트에서 웹 주소, Roblox 이동 링크, 인증 헤더와 이름이 있는 토큰 필드를 가린다. 기존 로그, 설정 파일, 이미지나 식별 표시가 없는 임의의 값은 이 처리의 대상에서 제외한다. 실제 계정 정보나 사용자의 로그를 테스트에 사용하지 않았다. Roblox 서비스의 보안 상태를 판정하는 검사는 진행하지 않았다.
