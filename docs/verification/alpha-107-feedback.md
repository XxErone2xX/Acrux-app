---
id: feedback-alpha-107
type: history
status: historical
authority: historical
summary: 알파 #107 공지 이후 제보에서 macOS 권한 차단을 영상으로 확인하고 바이옴 멘션과 길 기록 중단 조건을 오프라인에서 재현했다.
owners: [docs/verification/alpha-107.md, src-tauri/src/biome.rs, src-tauri/src/macos.rs, src-tauri/native/macos.m, src-tauri/src/navigation.rs, src-tauri/src/trail.rs, src-tauri/src/android.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/LogService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt]
tags: [alpha, feedback, verification]
related: [tasks, current-now, D-004, feedback-alpha-2026-12-19]
---

# 알파 #107 공지 이후 피드백 · 2026-12-19

저자: Shebern_Park / Maintainer

12월 19일 13시 45분 [알파 #107](alpha-107.md) 공지 이후 15시 13분까지 두 테스트 채널의 메시지 173건을 검토했다. 같은 제보자가 두 채널에 올린 내용은 한 사례로 묶었다. **#107을 화면에서 확인한 기기는 Mac이다.** Android의 설치 빌드는 확인되지 않았다. 새벽 바이옴 제보는 [이전 조사](alpha-feedback-2026-12-19.md)에서 다룬 사건에 대한 추가 설명이다. 시각은 모두 한국 시간이다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| #107 코드 · 제보 빌드 미상 | BIO-01, BIO-02 | WP-005. 서버를 떠난 뒤 알림을 껐다 켜도 대기 중이던 DREAMSPACE 전체 멘션이 생성됐다. | 실제 제보 당시 연결과 감시 상태, 스위치 변경 원인, 로그 순서 | [합성 로그 재생](#바이옴-알림과-재연결) |
| macOS #107 | APP-02, FISH-01, MOVE-01 | WP-006. 화면 기록과 손쉬운 사용을 켠 상태에서도 앱이 권한 안내를 반복했다. 설정과 매크로 테스트를 진행할 수 없다는 제보가 있다. | 실행 중인 앱의 두 권한 판정과 실제 클릭 전달 여부 | [영상과 권한 확인 경로](#macos-설정-차단) |
| Android · 빌드 미상 | APP-01, APP-02 | WP-007. 사용자가 접근성을 끈 뒤 다시 켤 때 간헐적으로 권한을 다시 풀어야 한다고 했다. | OS의 제한 안내와 접근성 서비스의 재연결을 분리해 확인 | [접근성 서비스](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt) |
| #107 코드 · Android 빌드 미상 | MOVE-01, APP-02 | WP-008. 기록 패드가 나타난 뒤 탑뷰 안내와 함께 사라졌다는 제보가 있다. 합성 화면에서 마지막 지형 일치 후 3초를 넘기면 기록이 끝났다. | 패드 표시 전후의 화면 간격과 지형 일치 여부 | [기록 시간 경계](#android-길-기록과-입력) |
| Android · 빌드 미상 | MOVE-01, APP-05 | WP-009. 방향 테스트에서 전진만 되고 점프 테스트에서도 터치 관련 안내가 나왔다고 했다. | 처음 실패한 제스처와 취소 사유, 조작 창 겹침 | [입력 처리](../../src-tauri/src/android.rs) · [터치 서비스](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt) |
| PC·Android | APP-03, APP-05, APP-06, MOVE-01 | WP-013·015. 스폰 기준에 대한 호평과 함께 도감 필요 여부, 목적지 지정, 카메라 방향 및 재설정 범위에 관한 질문이 있었다. | 앱 안에서 처음 길을 지정할 때의 안내와 설치 후 빌드 표시 | [길 지정 절차](../next.md#스폰에서-길-지정) · [저장 형식](../decisions/spawn-tiles.md) |

## 바이옴 알림과 재연결

제보자는 새벽 1시 11분경 낚시와 로그 연결을 확인했고, 일반 바이옴 기록이 비는 동안 스위치가 바뀌었다고 했다. 1시 44분경 예상과 다른 서버의 DREAMSPACE 전체 멘션이 온 뒤 기록이 이어졌다고 했다. 제보만으로는 앱이 스위치를 자동으로 바꿨는지, 실제로 어느 서버에 접속했는지 확인할 수 없다.

[바이옴 처리](../../src-tauri/src/biome.rs)와 [Android 로그 수집](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/LogService.kt)은 #104와 #107에서 동일했다. Linux에서 #107의 Rust 코드를 임시 복사해 `enqueue`를 메모리 기록으로 대체했다. 안전 모드, 소유 확인과 감시 조건을 충족시키고 `line`, `configure`, `status`를 호출했다. 아래 수치는 시작 알림에 포함된 전체 멘션 수다. 실제 Discord 전송은 0건이다.

| 합성 입력 | 결과 |
| --- | --- |
| 서버 A에 접속한 지 4초에 DREAMSPACE를 관측하고 접속 61초에 상태 조회 | 1건. 상태를 다시 조회해도 추가 생성되지 않았다. |
| 위와 같이 보류한 뒤 A에서 이탈하거나 B로 전환하고 알림을 껐다 켬 | 각각 1건. 이탈 상태에서도, B에서 다시 관측하지 않은 경우에도 A의 알림이 남았다. |
| 이탈 후 알림을 계속 끔, 또는 희귀 바이옴 입력 없이 껐다 켬 | 각각 0건. 스위치 조작만으로는 희귀 알림이 생기지 않았다. |
| 접속 80초에 RAINY 기록이 있는 상태에서 껐다 켜고, 같은 서버의 복원용 DREAMSPACE 로그만 입력 | 새 실시간 관측 없이 즉시 1건. 직전 바이옴이 비어 있으면 0건이었다. |
| 같은 복원 순서에서 새 서버 B의 접속 기록을 먼저 입력 | 복원 시점에는 0건, B 접속 61초에 상태를 조회하자 1건이 생성됐다. |

`configure`는 알림을 끌 때 대기 건을 항상 지우지 않는다. `release_held`는 접속 종료 여부를 검사하지 않으며, `ingest`는 이전 바이옴이 있으면 복원 로그도 변화로 처리할 수 있다. **WP-005**에서 서버 교체, 감시 재시작, 복원과 실시간 관측을 구분한다. 정상 시나리오의 시작 1건도 함께 검사한다.

## macOS 설정 차단

녹화에서 손쉬운 사용(00:17), 앱 버전 `V0.1.0 #107`, 화면 및 시스템 오디오 기록(00:51), 손쉬운 사용(01:03)을 확인했다. 두 설정에 표시된 Acrux 스위치는 모두 켜져 있었다. 01:05에도 앱이 권한 허용을 요청했다. 제보자는 바이옴 감지는 가능하다고 했다.

[게임 창 활성화](../../src-tauri/src/macos.rs)의 `focus_game`은 [네이티브 권한 검사](../../src-tauri/native/macos.m)의 두 결과를 합친 값만 받는다. 영상의 안내만으로는 실패한 항목을 알 수 없다. **WP-006**은 새 설치와 업데이트 후 각각 실행한 앱의 위치, 화면 기록 결과와 손쉬운 사용 결과를 먼저 대조한다. 두 검사를 통과하면 이전 클릭 무반응을 전면 창과 Retina 배율별로 확인한다.

## Android 길 기록과 입력

- **패드가 뜨기 전**에는 [스폰 등록](../../src-tauri/src/navigation.rs)에서 두 화면을 대조한다. 6초를 초과하면 등록이 중단된다. [패드 표시](../../src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt)는 기록 단계에 들어간 뒤에만 시작된다.
- **패드가 뜬 뒤**에는 [지형 추적](../../src-tauri/src/trail.rs)의 `Recording::sample`이 새 화면을 읽기 전에 마지막 성공 시각을 검사한다. 1024×768 합성 지형 뒤에 빈 화면을 넣고 원래 지형을 다시 주면 2.9초와 3.0초에는 이어지고 3.01초와 3.5초에는 중단됐다. 같은 지형을 매초 주면 6초 뒤에도 유지됐다. 기기에서는 화면 수신 지연과 지형 대조 실패를 구분해 기록한다.
- **방향·점프**는 길 기록과 따로 확인한다. 전진부터 각 방향을 0.8초씩 요청하므로 첫 입력 중 취소되면 나머지 방향까지 가지 못할 수 있다. 제자리 점프와 이동 점프도 구분한다. 정확한 오류 문구와 취소된 단계는 미확인이다.
- **접근성**은 사용자가 수동으로 껐다가 다시 켠 경우를 재현한다. 정식과 알파를 함께 설치한 영향은 가설이다. **길 안내**에는 도감 없이 시작하고, 같은 탑뷰와 줌을 유지하며, 보이는 바닥은 **목적지 타일**로 선택하고 화면 밖 목적지는 패드로 걸어간 후 **도착**으로 저장하는 두 절차를 구분한다.

[후속 작업과 완료 조건](../tasks/README.md#이번-피드백의-우선순위)에서 패치 후 실기기 검증을 추적한다.
