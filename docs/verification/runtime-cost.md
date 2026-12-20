---
id: verify-runtime-cost
type: history
status: historical
authority: historical
summary: 알파 110 이후의 화면 탐색, 지형 추적과 설정 처리 비용을 비교하고 입력과 복귀 동작을 검증했다.
owners: [src-tauri/src/lib.rs, src-tauri/src/navigation.rs, src-tauri/src/trail.rs, src-tauri/src/vision.rs, src-tauri/src/fishing.rs, src-tauri/src/windows.rs, src-tauri/src/macos.rs, src-tauri/native/macos.m, src-tauri/src/server_check.rs, src-tauri/src/android.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/CaptureService.kt, frontend/desktop.ts, frontend/desktop.test.cjs, src/web/app.js]
tags: [alpha, feedback, verification]
related: [current-now, tasks, D-004, feedback-alpha-110, verify-route-arrival]
---

# 화면 처리 비용과 입력 검증

저자: Shebern_Park / Maintainer

2026년 12월 20일 [알파 #110 공지 이후 제보](alpha-110-feedback.md)를 바탕으로 `dev`에서 조사했다. 정식판은 변경하거나 시험하지 않았다. Windows·Android의 제보 빌드는 미확인이다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 알파 · PC | APP-01, APP-02, FISH-01 | WP-003. 일반 설정을 저장할 때 실행 중인 경로를 다시 시작하지 않는다. 단축키로 중지한 뒤 일반 설정만으로 재시작하지 않는다. F3 시작 실패를 한 번 알리고 경로와 보정이 없으면 재설정 전에 거절한다. | 실제 Windows에서 채팅 활성 여부와 첫 투척, 연속 리스폰 횟수 | [화면 테스트](../../frontend/desktop.test.cjs) · [시작 검사](../../src-tauri/src/lib.rs) |
| 알파 · 낚시 | FISH-02, FISH-03, SELL-01 | WP-017. 1280×720 합성 화면에서 닫기 버튼 밝기를 255→140→0→255로 바꾸자 정상 위치를 클릭한 뒤 두 번 보류하고 원래 위치를 다시 찾았다. 제목의 X는 선택되지 않았다. | 실제 판매 복귀 직후 창의 위치와 닫힘, 다음 투척 | [결과창 검사](../../src-tauri/src/fishing.rs) |
| 알파 · PC | PS-02 | WP-003. 링크 저장이 끝날 때까지 기다리고 저장 실패 시 호출을 중단했다. 한국어·영어 지역 경로를 포함한 링크를 인식했다. Play·Skip 위치가 불완전하면 직접 입장을 안내하고 클릭하지 않았다. | 기존 창 종료와 링크 열기, 새 로그로 입장 확인 | [링크와 입력](../../src-tauri/src/server_check.rs) · [저장 대기](../../src/web/app.js) |
| 알파 · 공통 | MOVE-01, APP-05 | WP-008·009. 조작 영역을 늦게 가린 화면과 어두운 화면에서 기록이 이어졌다. 단색과 전체 가림에서는 기록을 확정할 수 없었다. | 기기 캡처에서 가림 영역과 실제 입력, 비·밤·Null 조건별 성공률 | [태블릿 영상 재생](#태블릿-영상-재생) |
| 알파 · PC | MOVE-01, SELL-01, APP-02 | WP-016·012. 두 번째 장소 저장과 재시도, 판매 장소에서만 시야 조정 후 상호작용을 보내는 순서를 검사했다. Mac 카메라 드래그를 최대 20픽셀 단위로 나누고 상대 이동량을 전달하도록 변경했다. | Mac 실기기에서 F6 저장, 첫 이동과 대화창 표시, 판매 후 복귀 | [이동 검사](../../src-tauri/src/navigation.rs) · [Mac 입력](../../src-tauri/src/macos.rs) |

[Windows 입력](../../src-tauri/src/windows.rs)은 키를 유지하는 동안 33ms마다 누름을 다시 보내던 동작을 제거했다. 자동 입력의 슬래시 키와 슬래시로 시작하는 문자열을 차단한다. 기존 코드에서 슬래시를 명시적으로 요청한 지점은 확인되지 않았다. 설정 저장에 따른 재시작과 중복 키 입력이 실제 제보의 원인이었는지는 실기기에서 확인해야 한다.

## 처리 시간

Arch Linux, Core i7-12700K, Rust 1.95.0 릴리스 프로필에서 #110의 앱 코드와 변경한 코드를 비교했다. [frame_cost](../../src-tauri/src/lib.rs)는 준비 후 5회 측정하고 각 회의 평균 중 중앙값을 출력한다. 화면 캡처, OS 입력, 파일 저장, 전력과 앱 전체의 CPU 사용률은 포함하지 않았다.

| 검사 | 회당 반복 | #110 | 변경 후 |
| --- | ---: | ---: | ---: |
| 1920×1080에서 낚시 창이 없는 화면 검색 | 12 | 10.781 ms | 2.769 ms |
| 1024×768에서 동일 지형 기록 한 번 | 160 | 0.601 ms | 0.350 ms |
| 경로 2개, 경로당 기준점 80개를 저장한 상태에서 실행 루프 한 번 | 500 | 0.354 ms | 0.013 ms |

```sh
cargo test --manifest-path src-tauri/Cargo.toml --release --locked --lib frame_cost -- --ignored --nocapture
```

- [창 탐색](../../src-tauri/src/vision.rs)은 밝기 임계값 두 개에 같은 표본을 사용하고 모서리 후보만 검사한다. 별도 합성 화면 96장(6가지 크기, 밝기·잡음·테두리 변화)에서 두 버전 모두 66장의 창을 찾았으며 반환 좌표를 누적한 값이 일치했다.
- [경로 추적](../../src-tauri/src/trail.rs)은 매 관측에서 가로·세로 표본의 타일 위치를 먼저 계산해 625개 이동 후보에서 재사용한다. PC는 경로 작업의 다음 관측 시각 전에는 캡처를 생략한다.
- [실행 루프](../../src-tauri/src/lib.rs) 비교는 기존 Windows의 4ms 간격을 가정했다. 기존에는 매번 설정 전체와 바이옴 상태를 읽었다. 변경 후에는 25번 중 한 번씩 타이머와 바이옴을 확인하는 비용을 포함했다. 실제로는 100ms 간격으로 확인하며 새 설정과 시작은 다음 검사 시각을 초기화한다. 입력·정지 처리는 이 간격을 기다리지 않는다.
- Android에서 입질 대기·기록 등의 화면 처리 최소 간격을 30ms로 두고 릴링과 자동 보정은 8ms를 유지한다. Mac은 게임 캡처 버퍼를 재사용하며 경로 기록 중 단축키는 캡처와 따로 확인한다.

## 태블릿 영상 재생

[첫 조사](alpha-110-feedback.md#촬영-화면-재생)와 같은 제보 영상에서 초당 4장을 추출하고 태블릿 경계를 다시 추정했다. 같은 RGB 데이터를 두 버전의 `Recording`에 입력했다. 저장된 경로는 없으며 촬영 화면에서 앱 패널과 조작 패드의 사각형을 근사해 가렸다.

| 재생 크기 | 첫 영상의 12초 연속 유실로 인한 종료 | 두 번째 영상의 기준점 생성 실패 | 두 번째 영상의 연속 일치 시각 |
| --- | --- | --- | --- |
| 1024×640 | 25.625초 → 없음 | 11/40 → 0/40 | 13.875초 → 13.375초 |
| 1920×1200 | 25.625초 → 없음 | 40/40 → 0/40 | 없음 → 13.375초 |
| 2560×1600 | 25.625초 → 없음 | 32/40 → 0/40 | 16.625초 → 13.375초 |

첫 영상은 13.125~30.875초에서 비교했다. 패드가 뜬 뒤 지형을 다시 찾았으나 세 크기 모두 16.625초에 일시 정지가 있었다. 11.125초부터 시작한 대조군은 두 버전 모두 시간 초과가 없었다. 두 번째 영상은 13.125~22.875초 구간을 재생했다. 120개 판정에 사용한 원본은 같은 40장이다. 이 결과만으로 실제 태블릿의 경로 완주율을 추정할 수 없다.

## 검사 환경

- Arch Linux에서 디버그·릴리스 Rust 단위 테스트 각각 110개, PC 화면 테스트 20개가 통과했다. 별도의 시간 측정은 릴리스에서 실행했다. TypeScript 빌드도 통과했다.
- Android arm64 Rust 대상 검사를 통과했다. Kotlin 증분 캐시 사용 시 내부 클래스 접근 오류가 나서 증분 캐시를 끄고 다시 컴파일했다. Gradle 단위 테스트 11개가 통과했다.
- 로컬 Windows 교차 검사는 MSVC용 C 헤더가 없어 완료하지 못했다. Windows와 Mac의 네이티브 빌드와 실제 게임 검사는 구분한다.
