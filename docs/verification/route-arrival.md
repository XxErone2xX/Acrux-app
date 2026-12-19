---
id: verify-route-arrival
type: history
status: historical
authority: historical
summary: 알파 #109 피드백 이후 도착 요청의 대기와 재시도, 지형 밝기 변화와 판매 장소의 카메라 조정을 검사했다.
owners: [src-tauri/src/trail.rs, src-tauri/src/navigation.rs, src-tauri/src/lib.rs, src-tauri/src/macos.rs, src-tauri/src/windows.rs, src-tauri/src/android.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/PositionPicker.kt, frontend/desktop.test.cjs]
tags: [alpha, navigation, verification]
related: [current-now, tasks, feedback-alpha-109, D-004]
---

# 경로 저장과 스폰 대조 검증

저자: Shebern_Park / Maintainer

2026년 12월 19일 Arch Linux에서 [#109 제보의 재현 조건](alpha-109-feedback.md)을 알파 코드에 적용했다. 정식판은 이번 검증 범위에서 제외했다. 경로 형식은 [기존 스폰 타일 형식](../decisions/spawn-tiles.md)을 유지한다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| #110 · PC | MOVE-01, APP-02 | WP-016. 0.71초 지난 화면에서는 도착 처리를 보류하고 정상 화면을 다시 받은 뒤 확정했다. 3초가 지난 요청과 이동 입력으로 취소한 요청은 남지 않았다. 임시 저장소를 사용할 수 없을 때 기존 경로가 유지됐고 재시도 후 파일에서 판매 경로를 다시 읽었다. | Windows와 Mac에서 F6 누름, 앱 전환 중 도착 버튼, 실제 재실행 | [저장 검사](../../src-tauri/src/navigation.rs) · [저장 처리](../../src-tauri/src/lib.rs) |
| #110 · 공통 | MOVE-01, APP-05 | WP-008·009. 1024×768 합성 화면에서 RGB를 각 20씩 낮춰도 가로 변위 0·48·64px의 스폰 대조와 첫 방향 입력이 성공했다. 112px 차이는 거절했다. | 비 효과, 가림과 카메라 회전이 섞인 실제 화면에서 연속 조작 | [지형과 입력 검사](../../src-tauri/src/trail.rs) |
| #110 · PC | MOVE-01, SELL-01 | WP-012. 낚시·판매 경로를 하나씩 뺐을 때 누락된 장소를 구분했다. 판매 경로 이동 후 시야 조정과 대화 입력 순서를 확인했고 복귀 경로에 같은 조정이 없었다. | 시야 조정량, NPC 버튼 표시와 대화 진입, 실제 판매 후 낚시터 복귀 | [판매 순서](../../src-tauri/src/navigation.rs) |
| #110 · Android | MOVE-01, APP-05 | WP-013. 합성 화면의 중앙과 오른쪽 가장자리를 서로 다른 사유로 거절하고 같은 기록에서 유효한 바닥을 다시 선택했다. | 기기별 화면 여백과 선택 안내의 일치, 조작 패드 복귀 | [위치 지정](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/PositionPicker.kt) · [패드](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt) |
| #110 · PC UI | APP-02, MOVE-01 | WP-006·016. Tauri 응답을 대체한 검사에서 도착 대기·실패·성공과 Mac 권한 요청 후 여전히 미허용일 때의 설정 열기를 구분했다. | 실제 시스템 권한 창과 포커스 복원 | [화면 테스트](../../frontend/desktop.test.cjs) |

## 검사 환경

- Rust 라이브러리 검사 103개, TypeScript 빌드와 PC 화면 테스트 17개가 통과했다. 실시간 게임 조작 없이 합성 화면과 임시 프로필을 사용했다.
- Android arm64 Rust 대상 검사, Gradle의 Kotlin·Java 컴파일과 단위 테스트 11개가 통과했다. 실제 Android 화면에 비가 올 때의 인식률은 측정하지 않았다.
- 배포 커밋 `371df25`의 Rust 이동 코드를 임시 테스트에서 재검사했다. 1024×768 합성 화면을 매번 16px씩 이동하면서 밝기를 0·10·20·24단계씩 번갈아 낮추고, 41px 간격의 폭 1px짜리 밝은 사선을 움직였다. 조작 패드 영역 두 곳을 가린 Android 기록 작업에 0.2초 간격으로 60장을 입력한 결과 일시 정지는 0회였다. 이후 검은 화면 6장에서 일시 정지했고 마지막 위치의 지형을 다시 보여 주자 해제됐다. 실제 비의 색과 움직임은 별도 확인이 필요하다.
- 같은 사선과 밝기 변화가 있는 화면에서 낚시 경로를 보존한 채 두 번째 판매 경로를 등록했다. 처음 화면과 48px·64px 차이가 나는 경우 각각 24장의 이동 화면을 거쳐 경로를 만들었다. 112px 차이는 등록 전 스폰 검사에서 거절됐다.
- Chromium에서 Tauri 호출을 대체하고 모바일 이동 안내를 확인했다. 한국어·영어·일본어 세 언어 모두 360px와 500px 너비에서 안내 카드와 본문의 가로 넘침은 0px였다. Android 접근성 오버레이의 실제 표시 범위는 별도로 확인해야 한다.

## 배포와 자동 업데이트

[알파 #110](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-371df2535d5da7730137ee5ceee66c054ac9d131) 배포 커밋은 `371df25`다. [GitHub Actions](https://github.com/XxErone2xX/Acrux-app/actions/runs/50474444591)에서 네 플랫폼 빌드가 성공했다. Mac은 arm64와 x86_64 포함 여부, 임시 서명과 앱 실행을 검사했다.

- 공개 패키지 7개의 SHA-256과 변경된 소스 15개의 내용을 확인했다. Windows·Linux·macOS 업데이트의 공개키 서명, 빌드 번호, 커밋, 압축 파일과 내부 실행 파일의 해시가 모두 일치했다.
- Android APK의 패키지는 `com.acrux.next`, 버전 코드는 `1000110`이다. APK 서명 검증을 통과했고 #109와 같은 인증서였다. 실제 기기에서의 설치와 실행은 확인하지 못했다.
- Arch Linux와 Xvfb에서 #109의 임시 프로필에 재설정 대기 4.25초, 이동 여유 0.6초, 낚시와 판매의 스폰 경로 2개와 구형 경로 1개를 저장했다. 원래 실행 파일을 열자 공개 배포본으로 업데이트되어 #110이 실행됐다. 프록시로 업데이트 서버 연결을 차단한 뒤 원래 파일로 재실행했을 때도 #110이 열렸다. 두 번 모두 설정 전체와 경로가 보존됐고 실행 파일과 서명된 업데이트 정보가 공개본과 일치했다.
