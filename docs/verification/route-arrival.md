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
| dev · PC | MOVE-01, APP-02 | WP-016. 0.71초 지난 화면에서는 도착 처리를 보류하고 정상 화면을 다시 받은 뒤 확정했다. 3초가 지난 요청과 이동 입력으로 취소한 요청은 남지 않았다. 임시 저장소를 사용할 수 없을 때 기존 경로가 유지됐고 재시도 후 파일에서 판매 경로를 다시 읽었다. | Windows와 Mac에서 F6 누름, 앱 전환 중 도착 버튼, 실제 재실행 | [저장 검사](../../src-tauri/src/navigation.rs) · [저장 처리](../../src-tauri/src/lib.rs) |
| dev · 공통 | MOVE-01, APP-05 | WP-008·009. 1024×768 합성 화면에서 RGB를 각 20씩 낮춰도 가로 변위 0·48·64px의 스폰 대조와 첫 방향 입력이 성공했다. 112px 차이는 거절했다. | 비 효과, 가림과 카메라 회전이 섞인 실제 화면에서 연속 조작 | [지형과 입력 검사](../../src-tauri/src/trail.rs) |
| dev · PC | MOVE-01, SELL-01 | WP-012. 낚시·판매 경로를 하나씩 뺐을 때 누락된 장소를 구분했다. 판매 경로 이동 후 시야 조정과 대화 입력 순서를 확인했고 복귀 경로에 같은 조정이 없었다. | 시야 조정량, NPC 버튼 표시와 대화 진입, 실제 판매 후 낚시터 복귀 | [판매 순서](../../src-tauri/src/navigation.rs) |
| dev · Android | MOVE-01, APP-05 | WP-013. 합성 화면의 중앙과 오른쪽 가장자리를 서로 다른 사유로 거절하고 같은 기록에서 유효한 바닥을 다시 선택했다. | 기기별 화면 여백과 선택 안내의 일치, 조작 패드 복귀 | [위치 지정](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/PositionPicker.kt) · [패드](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt) |
| dev · PC UI | APP-02, MOVE-01 | WP-006·016. Tauri 응답을 대체한 검사에서 도착 대기·실패·성공과 Mac 권한 요청 후 여전히 미허용일 때의 설정 열기를 구분했다. | 실제 시스템 권한 창과 포커스 복원 | [화면 테스트](../../frontend/desktop.test.cjs) |

## 검사 환경

- Rust 라이브러리 검사 103개, TypeScript 빌드와 PC 화면 테스트 17개가 통과했다. 실시간 게임 조작 없이 합성 화면과 임시 프로필을 사용했다.
- Android arm64 Rust 대상 검사, Gradle의 Kotlin·Java 컴파일과 단위 테스트 11개가 통과했다. 실제 Android 화면에 비가 올 때의 인식률은 측정하지 않았다.
