---
id: verify-alpha-114-fixes
type: history
status: historical
authority: historical
summary: 알파 114 이후 제보 9묶음과 바이옴 제안 4묶음의 로컬 변경, 재현 범위와 실기기 확인 방법을 기록했다.
owners: [src-tauri/src/lib.rs, src-tauri/src/coordinator.rs, src-tauri/src/navigation.rs, src-tauri/src/trail/desktop.rs, src-tauri/src/desktop_ui.rs, src-tauri/src/windows.rs, src-tauri/src/linux.rs, src-tauri/src/macos.rs, src-tauri/native/macos.m, src-tauri/src/server_check.rs, src-tauri/src/biome.rs, src-tauri/src/android.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/LogService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/BiomeLog.kt, frontend/desktop.ts, frontend/main.ts, src/web/app.js]
tags: [alpha, feedback, verification, navigation, connections]
related: [current-now, tasks, feedback-alpha-114, verify-spawn-input, verify-biome-sessions, D-004, spec-connections, spec-acceptance]
---

# 알파 #114 이후 로컬 패치 검사

저자: Shebern_Park / Maintainer

2026년 12월 26일 `dev`의 `29bcce0`에서 [두 테스터 채널의 증상 9묶음](alpha-114-feedback.md#확인한-결과)을 조사했다. 여섯 제안 중 바이옴 관련 네 가지를 반영했다. 일일 보상과 어비셜 장착은 제외했다. 제보자가 사용한 빌드는 미상이다. 이 검사는 공개 배포본 #114와 정식판의 동작을 보증하지 않는다.

## 시작과 복귀

- PC의 기능 선택은 바로 저장하고 F3 시작이 거절되면 원인을 표시한다. 잘못된 판매 좌표와 판매 대기 값이 남아 있으면 낚시를 꺼도 시작하지 못하는 경우를 재현했다. 경로 기록·재생과 낚시를 끈 실행에서는 판매 설정을 읽지 않는다. 판매 입력에는 유효한 설정이 필요하다.
- 낚시나 첫 메모리 매치 경로가 재설정할 때는 별도 시작 재설정을 넣지 않는다. 창을 못 찾은 경우에만 첫 키를 보내기 전 최대 다섯 번까지 시도한다. Esc·R·Enter 중 하나라도 보낸 뒤 중단되면 처음부터 반복하지 않는다. 가상 입력으로 첫 메모리 매치 이동까지 이 세 키가 한 번씩 나온 것을 확인했다.
- Windows는 이동과 재설정에 물리 키 위치를 쓰고 게임 창의 키보드 배열로 기록한다. 채팅 키와 슬래시가 포함된 문자열 전송을 차단한다. 실제 채팅에 `/`가 나타난 원인은 미확인이다.
- 복귀 테스트는 복귀 탭 링크 하나를 검사한다. Windows에서 보이는 Roblox 플레이어 창을 찾고 해당 창의 종료를 최대 10초 기다린다. 실행 연결을 열지 못할 때만 같은 서버의 웹 주소를 연다. 링크 처리기가 성공을 반환해도 실제 입장은 별도 확인한다. 창 종료 대기와 링크 열기 단계를 구분해 기록한다.

## 길 기록과 재생

- PC는 게임 창 활성화에 성공한 뒤 경로 작업을 시작한다. 도착과 삭제는 설정 저장에 성공한 뒤 메모리의 길도 바꾼다. 저장 실패 뒤 재시도와 재시작 없는 즉시 재생을 검사했다. macOS에서 F6을 처리하기 전에 마지막 이동 키 상태를 반영한다.
- Android는 패드 표시 실패와 입력 거부를 구분하며 실패한 패드를 정리한다. 도착 버튼과 중단 신호는 현재 기록 작업에만 적용한다. 별도 길 기록과 재생 중에는 화면 캡처를 꺼도 입력을 유지한다. 게임이 전면을 벗어나거나 정지하면 입력을 중단한다.
- 재설정 입력이 늦게 완료되면 완료 시각부터 다음 대기를 보장한다. PC에서는 4ms짜리 키 겹침을 전면 창 확인이 5ms 늦어져 놓친 상황을 재현했다. [D-004](../decisions/spawn-tiles.md#기록과-이동)의 조건에서만 다음 방향으로 잇는다. 점프 경계나 별개의 방향을 놓치면 중단한다.
- Android에서 손을 떼는 시각에 응답 지연을 더해 기록하던 문제를 고쳤다. 모의 패드의 340ms 점프 종료가 357ms로 밀리던 사례에서 응답을 0·7·12·16·22ms 늦춰도 340ms에 해제하도록 요청했다. 마지막 짧은 회전과 점프 종료도 따로 검사했다. 앱의 요청 시각만 확인했다. 실제 스폰 위치와 캐릭터의 속도는 측정하지 않았다.

## 바이옴 감시

- PC 홈·설정과 Android 앱·조작 창에서 시작과 정지를 분리했다. 실행 중에는 정지만 가능하다. 바이옴 설정의 링크가 비어 있으면 현재 서버를 감시한다. 링크가 있으면 명시적인 시작에서 한 번 열고 이전 세션의 로그를 제외한다. 감시 시작 자체로 게임을 강제 종료하지 않는다.
- 감시 중 현재 접속을 확인한 주 로그에서 실시간 이탈을 읽으면 전체 실행과 예약 복귀를 취소하고 감시 꺼짐을 저장한다. [세부 조건](../spec/connections.md#bio-01-바이옴-감시)과 [알림 색상](../spec/connections.md#bio-02-웹후크멘션안전-모드)을 참고한다. 수동으로 감시만 끄는 동작과 구분한다.
- 임시 Sober 로그로 과거 이탈, 본인 접속, `The Aurora`, 두 번에 나뉘어 기록된 이탈 한 줄, 중복 이탈을 순서대로 넣었다. 60초 안전 모드에서 대기하던 알림은 취소되고 멘션 없는 빨간 `macro stop` 한 건만 모의 목적지에 남았다. 목적지가 없을 때도 정지한다. 다른 계정, 뒤늦은 보조 로그, 이전 접속 및 로그 읽기 실패는 전체 정지로 처리하지 않는다.

## 검사 환경과 한계

Arch Linux에서 Rust 1.95.0, Node.js 26.15.1을 사용했다. 외부 웹후크나 실제 게임에는 연결하지 않았다.

- Linux Rust 단위 검사 133개와 별도 시간 측정 2개를 최적화 빌드에서 모두 통과했다. 모의 키 입력 200구간의 목표 길이는 4,268,561µs였다. 두 차례 측정한 해제 시각 오차는 각각 중앙값 69·67µs, 95백분위 95·90µs, 최대 139·178µs, 마지막 68·66µs였다. 게임 종점 오차로 해석할 수 없다.
- 프런트엔드 빌드와 테스트 27개를 통과했다. 임시 Chromium 화면에서 연속 클릭, 입력 직후 시작, 실행 중 버튼 상태와 외부 정지 후 갱신을 확인했다. PC에서는 한국어·영어·일본어로 서버 이탈 안내가 표시됐다. 정식 PC와 공유하는 웹 화면은 모의 응답으로 기존 스위치의 표시와 켜기·끄기 저장을 확인했다. 정식 앱 자체는 실행하지 않았다.
- Windows x64 MSVC 대상 Rust 테스트 코드를 검사했다. macOS ARM64는 Apple SDK가 없어 임시 복사본에서 네이티브 빌드 단계를 제외하고 Rust 타입만 검사했다. Linux에서 Mac용 Rust 코드에 모의 창과 입력을 연결해 동시 캡처, 클릭 좌표, 검색어 선택·삭제·입력, 프로세스 변경과 정지 후 입력 차단을 검사했다. Objective-C와 실제 이벤트 전달은 미검증이다.
- Android ARM64 Rust 라이브러리를 빌드했다. Android 단위 검사 29개를 통과했고 컴파일한 앱의 네이티브 메서드 34개가 ARM64 라이브러리의 공개 심벌과 일치했다. 패드 표시 권한, 기록·재생의 실거리, 감시 서비스 전환과 실제 로그 형식은 기기 확인이 필요하다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 로컬 알파 · PC | APP-01, APP-02, PS-02 | WP-003. F3 설정과 첫 재설정, 복귀 링크 선택 및 대체 열기 | Windows에서 채팅과 키 순서, 게임 실행·종료 상태별 실제 재접속 | [시작과 복귀](#시작과-복귀) |
| 로컬 알파 · PC·Android | MOVE-01, APP-05 | WP-008·009·016. 저장과 재시도, 짧은 키 전환과 터치 마감 | 같은 스폰 방향과 속도로 직선 3회와 점프 경로 3회의 종점 비교 | [길 기록과 재생](#길-기록과-재생) |
| 로컬 알파 · macOS | FISH-01, FISH-02, CRAFT-01 | WP-020. 권한 분리, 창 선택, 입력 실패 처리와 모의 검색 | Mac의 실제 낚시 한 판·자동 낚시와 제작 장소 이동·검색·제작 | [검사 환경](#검사-환경과-한계) |
| 로컬 알파 · 공통 | BIO-01, BIO-02, PS-02 | WP-021. 시작과 정지, 이탈, 오로라, 임베드 색상 | 기기별 실제 로그·비공개 서버 입장·등록한 목적지에서 수신 확인 | [바이옴 감시](#바이옴-감시) |
