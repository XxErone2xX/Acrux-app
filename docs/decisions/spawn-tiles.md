---
id: D-004
type: decision
status: active
authority: source
summary: 스폰을 원점으로 이동 입력의 거리와 방향을 타일 좌표에 누적한다. 경로 기록과 이동은 화면 대조 없이 실행한다.
owners: [src-tauri/src/trail.rs, src-tauri/src/trail/desktop.rs, src-tauri/src/navigation.rs, src-tauri/src/mobile_routes.rs, src-tauri/src/lib.rs, src-tauri/src/android.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt]
tags: [alpha, navigation, tiles]
related: [spec-fishing, spec-app, spec-acceptance, tasks, verify-tablet-tracking, verify-spawn-input, verify-alpha-114-fixes]
---

# D-004 스폰에서 시작하는 타일 이동

저자: Shebern_Park / Maintainer

2026-12-23 · [알파 #114](../verification/spawn-input.md#배포-확인)의 MOVE-01. PC와 Android의 길 기록, 목적지 이동, 판매 후 복귀, 낚시 위치 복구에 적용한다. 정식판과 [알파 #112](../verification/tablet-tracking.md)는 이 변경 이전의 코드다.

## 출발점과 저장 형식

- 새 길과 각 이동은 캐릭터를 재설정하고 설정된 대기 시간이 끝나는 순간을 원점 (0, 0)으로 삼는다. PC는 Esc → R → Enter를 보내고 Android는 사용자가 지정한 메뉴·재설정·확인 위치를 누른다. 스폰 도달이나 바라보는 방향을 화면에서 추정하지 않는다. 같은 방향과 같은 이동 속도로 시작해야 한다.
- [이동 격자](../../src-tauri/src/trail.rs)의 +X는 오른쪽, +Y는 뒤쪽이다. 전속력 1초를 마이너 8칸으로 정한다. 축별 속도는 방향 벡터를 길이 1로 정규화한 뒤 곱한다. 대각선도 직진과 같은 총거리를 갖는다. 게임의 물리 단위와 무관한 입력 거리다.
- 메이저 한 칸은 마이너 8×8칸이다. 메이저 좌표는 부호가 있으며 마이너 번호는 그 안에서 왼쪽 위부터 가로 순서로 1~64다. 음수에서도 내림과 양의 나머지를 쓴다. 예를 들어 원점에서 앞으로 1칸은 (0, −1), 메이저 (0, −1), 마이너 57이다. [화면 버튼의 픽셀 격자](../../src-tauri/src/tiles.rs)는 독립적으로 유지한다.
- `spawn-tiles-v2`의 `legs`에는 입력 상태가 바뀔 때까지 누적한 절대 끝점 `x, y`와 `jump`를 기록한다. 좌표는 마이너 한 칸의 100만분의 1 단위 정수다. 내부 누적값은 저장용 반올림과 분리한다. 제자리 점프와 중간 대기만 `holdUs`로 지속 시간을 남긴다. 출발 전과 도착 후의 단순 대기는 생략한다.
- [기존 경로](../verification/route-arrival.md)의 `spawn-tiles-v1` 좌표는 지형을 찾기 위한 화면상의 탐색 위치였다. 거리와 점프 시점을 복원할 수 없어 새 형식으로 자동 변환하지 않는다. 기존 입력 목록도 실행하지 않는다. 이전 자료는 해당 길을 교체하거나 지울 때까지 보존한다.

## 기록과 이동

[경로 제어](../../src-tauri/src/navigation.rs)는 입력 준비, 재설정, 대기, 기록 또는 이동, 완료 순으로 진행한다. 지형 표본, 바닥 선택, 프레임 연속 일치, 탑뷰·줌 조정과 도착 이미지 확인은 없다.

1. PC에서는 게임 창이 활성화되어 있을 때 WASD와 Space의 상태 변화를 단조 시계로 기록한다. 다른 창으로 전환하면 키를 놓은 것으로 처리하고 그 창에 머문 시간은 경로에서 뺀다. [Android 패드](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt)는 Android가 받아들인 조이스틱과 점프 입력의 시작·변경·끝 시각을 쓴다. 실패한 터치는 이동 거리로 쌓지 않는다.
2. 이동을 멈추고 도착을 누르면 방향, 좌표, 점프, 대기, 기록 한도와 쓰기 결과를 확인한다. 움직인 구간이 최소 하나 필요하다. 기록 제한은 5분, 최대 4,096구간이다. 저장 실패와 취소 시 기존 길을 유지한다. [Android 길 공유](../../src-tauri/src/mobile_routes.rs)는 검증된 길만 복사하고, 붙여넣을 때는 모든 항목을 먼저 검증한 뒤 포함된 목적지만 교체한다.
3. 재생 시 매 끝점의 좌표 차로 방향과 거리를 복원한다. 이동 거리 보정은 50~150%이며 기본 100%다. 누적 이동 시간에 보정을 곱하고 제자리 대기를 더해 각 구간 종료 시각을 정한다. 이동 중 점프는 보정된 구간과 함께 실행하고 제자리 점프와 중간 대기는 원래 길이를 유지한다.
4. [PC 입력](../../src-tauri/src/trail/desktop.rs)은 바뀐 키만 누르거나 놓는다. [Android 입력](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt)은 조이스틱과 점프 손가락을 구분하고 남은 시간만큼만 터치를 잇는다. 시작 시각 하나를 기준으로 다음 마감을 계산해 이전 구간 처리 시간을 매번 더하지 않는다.
5. 입력 드라이버가 완료를 알린 뒤 다음 단계로 넘어간다. 도중 정지, 게임 전환, 입력 실패, 화면 크기 변경, 심한 지연 시 남은 입력을 중단한다. 이동 중 Android는 캡처 버퍼를 분리한다. 낚시·상점 등 화면 판정 단계에 돌아가면 캡처를 다시 사용한다.

[12월 26일 보완](../verification/alpha-114-fixes.md#길-기록과-재생)에서는 재설정 입력의 완료 시각부터 다음 대기 시간을 보장한다. PC에서 이미 지나간 8ms 이하의 중간 키 상태는 앞뒤가 서로 다른 이동이고 각각 키 하나씩만 바뀌며 점프가 같을 때 한 구간만 건너뛸 수 있다. 50ms를 넘는 지연, 연속 누락, 별도 방향이나 점프 누락은 이동을 중단한다. Android는 손가락을 떼는 시각과 응답을 받은 시각을 나눠 기록한다. 회전이 끝나는 구간에서도 조이스틱과 점프를 각각 해제한다.

## 한계와 검증

좌표 로그는 입력으로 계산한 **목표**다. 벽에 막힘, 착지 실패, 속도 효과, 카메라 회전이나 재설정 실패를 감지하지 못한다. 완료는 입력을 끝냈다는 뜻이다. 구매·판매 등 후속 동작의 화면 확인은 그대로 수행한다. 반복해서 같은 길이만큼 모자라거나 지나칠 때만 거리 보정을 쓴다.

[배포 검사 및 실기기 확인 범위](../verification/spawn-input.md)와 [사용 절차](../next.md#스폰에서-길-지정)를 함께 본다.
