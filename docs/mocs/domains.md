---
id: domains
type: moc
status: active
authority: reference
summary: 기능 ID별로 정식판과 알파판에서 조사할 소스 위치를 연결한다.
owners: [docs/spec/README.md]
tags: [code, spec]
related: [current-now]
---

# 기능별 소스 위치

저자: Shebern_Park / Maintainer

[명세](../spec/README.md)의 ID로 [인수 기준](../spec/acceptance.md)과 아래 파일을 함께 찾는다. 표는 조사할 관련 코드를 가리킨다. iOS, 3D 이동, 모드 API 등은 설계나 빌드 준비 단계도 포함한다. 지원 여부는 [검증 기록](../verification/alpha-104.md)에서 확인한다.

## 기능과 구현

| 관련 기능 | 분야 | 정식 | 알파 |
| --- | --- | --- | --- |
| APP-01, APP-03 | 시작·입력·설정·기능 찾기 | [app.py](../../src/app.py) · [core.py](../../src/core.py) · [PC 화면](../../src/web/app.js) | [lib.rs](../../src-tauri/src/lib.rs) · [background.rs](../../src-tauri/src/background.rs) · [coordinator.rs](../../src-tauri/src/coordinator.rs) · [desktop.ts](../../frontend/desktop.ts) · [main.ts](../../frontend/main.ts) · [기능 찾기](../../frontend/finder.ts) · [PC 홈](../../src/web/app.js) · [PC 스타일](../../frontend/desktop.css) · [Android 메뉴와 제스처](../../frontend/mobile-ui.ts) · [모바일 스타일](../../frontend/style.css) |
| APP-04 | 상태·진단 정보·통계 | [app.py](../../src/app.py) · [core.py](../../src/core.py) | [lib.rs](../../src-tauri/src/lib.rs) · [background.rs](../../src-tauri/src/background.rs) · [coordinator.rs](../../src-tauri/src/coordinator.rs) · [desktop.ts](../../frontend/desktop.ts) · [main.ts](../../frontend/main.ts) · [diagnostics.rs](../../src-tauri/src/diagnostics.rs) · [discord.rs](../../src-tauri/src/discord.rs) · [biome.rs](../../src-tauri/src/biome.rs) |
| APP-02 | 작업 충돌·PC 창 전용 입력 | [app.py](../../src/app.py) · [core.py](../../src/core.py) | [lib.rs](../../src-tauri/src/lib.rs) · [coordinator.rs](../../src-tauri/src/coordinator.rs) · [desktop.ts](../../frontend/desktop.ts) · [설정](../../src/web/app.js) · [공통 처리](../../src-tauri/src/game_window.rs) · [Windows](../../src-tauri/src/windows_window.rs) · [Linux](../../src-tauri/src/linux_window.rs) · [macOS](../../src-tauri/src/macos.rs) · [macOS 이벤트](../../src-tauri/native/macos.m) |
| APP-05 | Android 조작 창 | [CaptureService.java](../../android/app/src/main/java/com/acrux/mobile/CaptureService.java) | [Overlay.kt](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt) · [CaptureService.kt](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/CaptureService.kt) · [CaptureMode.kt](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/CaptureMode.kt) · [TapService.kt](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt) · [AndroidSetup.kt](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/AndroidSetup.kt) · [main.ts](../../frontend/main.ts) |
| APP-06 | 설치·업데이트 | [launcher.py](../../launcher/launcher.py) · [Updater.java](../../android/app/src/main/java/com/acrux/mobile/Updater.java) | [install.rs](../../src-tauri/src/updates/install.rs) · [updates.rs](../../src-tauri/src/updates.rs) · [background.rs](../../src-tauri/src/background.rs) · [desktop.ts](../../frontend/desktop.ts) · [AlphaUpdates.kt](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/AlphaUpdates.kt) |
| APP-07, APP-08 | 타일·입력 | [core.py](../../src/core.py) | [tiles.rs](../../src-tauri/src/tiles.rs) · [vision.rs](../../src-tauri/src/vision.rs) · [macro_step.rs](../../src-tauri/src/macro_step.rs) |
| APP-09 | iOS 설계 | - | [apple.yml](../../.github/workflows/apple.yml) |
| APP-10 | Linux | - | [linux.rs](../../src-tauri/src/linux.rs) · [linux_window.rs](../../src-tauri/src/linux_window.rs) · [linux_wayland.rs](../../src-tauri/src/linux_wayland.rs) · [linux.sh](../../packaging/linux.sh) |
| API-01, API-02, API-03 | 모드·확장 설계 | [mods.py](../../src/mods.py) | [mods.rs](../../src-tauri/src/mods.rs) |
| FISH-01, FISH-02, FISH-03 | 낚시·보정 | [fishing.py](../../src/fishing.py) · [Fisher.java](../../android/app/src/main/java/com/acrux/mobile/core/Fisher.java) | [fishing.rs](../../src-tauri/src/fishing.rs) · [reel.rs](../../src-tauri/src/reel.rs) · [ocr.rs](../../src-tauri/src/ocr.rs) |
| MOVE-01, MOVE-02 | 경로·이동 설계 | [move.py](../../src/move.py) · [Mover.java](../../android/app/src/main/java/com/acrux/mobile/core/Mover.java) | [navigation.rs](../../src-tauri/src/navigation.rs) · [trail.rs](../../src-tauri/src/trail.rs) · [지름길](../../src-tauri/src/trail/shortcut.rs) · [타일 높이](../../src-tauri/src/trail/terrain.rs) · [장면 비교](../../src-tauri/src/trail/learning/screen.rs) · [위상 보정](../../src-tauri/src/trail/learning/phase.rs) · [오프라인 계수 선택](../../src-tauri/src/trail/learning/replay/calibration.rs) · [합성 재생 시험](../../src-tauri/src/trail/learning/replay.rs) · [화면·입력 후보](../../src-tauri/src/trail/learning/tiles.rs) · [검증 목록](../../src-tauri/src/trail/terrain/verified.json) · [화면 보정·결과 기록](../../src-tauri/src/trail/learning.rs) · [동의 기반 전송](../../src-tauri/src/trail/learning/collection.rs) · [이동 상세](../../src-tauri/src/trail/learning/detail.rs) · [수신](../../server/collector/service.mjs) · [수신 규격](../../server/collector/schema.mjs) · [로컬 보관](../../server/collector/store.mjs) · [건수](../../server/collector/status.mjs) · [자동 재전송 검사](../../server/collector/check-queue.mjs) · [기록 UI](../../frontend/route-learning.ts) · [첫 실행 팝업](../../frontend/route-consent.css) · [PC 이동](../../src-tauri/src/trail/desktop.rs) · [Android 기록](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt) · [패드 재생](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt) · [경로 공유](../../src-tauri/src/mobile_routes.rs) · [좌표 규격](../decisions/spawn-tiles.md) |
| SELL-01, SELL-02 | 판매 | [sell.py](../../src/sell.py) · [Seller.java](../../android/app/src/main/java/com/acrux/mobile/core/Seller.java) | [activities.rs](../../src-tauri/src/activities.rs) |
| ITEM-01, ITEM-02 | 아이템 | [macro.py](../../src/macro.py) | [items.rs](../../src-tauri/src/items.rs) · [mobile_items.rs](../../src-tauri/src/mobile_items.rs) |
| POP-01, BLOOD-01 | 팝핑·블러드 레인 | [popping.py](../../src/popping.py) | [activities.rs](../../src-tauri/src/activities.rs) · [items.rs](../../src-tauri/src/items.rs) |
| MERCH-01, CRAFT-01, MATCH-01 | 상점·제작·매치 | [merchant.py](../../src/merchant.py) · [crafter.py](../../src/crafter.py) · [memmatch.py](../../src/memmatch.py) | [activities.rs](../../src-tauri/src/activities.rs) |
| BIO-01, BIO-02 | 바이옴 | [biome.py](../../src/biome.py) | [biome.rs](../../src-tauri/src/biome.rs) · [biome.ts](../../frontend/biome.ts) |
| DC-01, PS-01, PS-02 | Discord·서버 | [rejoin.py](../../src/rejoin.py) · [DiscordLink.java](../../android/app/src/main/java/com/acrux/mobile/DiscordLink.java) | [discord.ts](../../frontend/discord.ts) · [discord.rs](../../src-tauri/src/discord.rs) · [server_check.rs](../../src-tauri/src/server_check.rs) |

파일 안의 호출자와 정의 위치는 [함수 맵](../db/README.md)에서 찾는다.
