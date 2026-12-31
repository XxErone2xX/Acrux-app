---
id: feedback-alpha-117
type: history
status: historical
authority: historical
summary: "알파 #117을 명시한 Mac과 Galaxy Tab의 증상 네 묶음, 빌드 미상 다섯 묶음, 이동 기록과 결과 공유에 대한 혼선을 구분했다."
owners: [src-tauri/src/macos.rs, src-tauri/src/lib.rs, src-tauri/src/navigation.rs, src-tauri/src/biome.rs, src-tauri/src/items.rs, src-tauri/src/trail/learning.rs, frontend/desktop.ts, frontend/main.ts, frontend/route-learning.ts, src/web/app.js]
tags: [alpha, feedback, navigation, macos, android, verification]
related: [current-now, tasks, feedback-alpha-115, verify-window-input, verify-alpha-117-update, verify-alpha-navigation, verify-direct-collection, D-004, spec-connections, spec-automation]
---

# 알파 #116·117 테스터 피드백

저자: Shebern_Park / Maintainer

[직전 조사](alpha-115-feedback.md) 직후인 2026년 12월 29일 06시 13분부터 31일 08시 20분까지 한국 시간 기준이다. 두 테스터 채널의 메시지 53건과 5건에서 배포 공지 4건을 제외한 54건을 검토했다. #116 공지 전 1건, 두 공지 사이 8건, #117 공지 후 45건이다. 대화와 답글도 포함했다. 기간 내 첨부 파일이나 별도 공개 스레드는 없었다.

같은 사람의 후속 글과 중복 게시를 합쳐 **#117 명시 4묶음, 빌드 미상 5묶음**으로 분류했다. 이는 증상 단위다. Mac의 일반 실행과 백그라운드 실행은 한 제보에서 설명한 공통 실패로 묶었다. [#117 배포 소스](https://github.com/XxErone2xX/Acrux-app/tree/cc5b54c73bd80d623e0a7a95f9bb1e6dcc7114e6)와 로컬 개발판을 Arch Linux에서 대조했다. 이번 조사에서는 기기로 재현하거나 앱 동작을 변경하지 않았다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| macOS · MacBook Air 24GB · #117 | MOVE-01, APP-02 | 기록이 시작되지만 F6으로 끝나지 않아 저장할 수 없다는 제보 | 키를 놓은 뒤 F6과 도착 버튼 각각의 결과 | [Mac](#mac) |
| 같은 Mac · #117 | BIO-01 | 비공개 서버 입장 뒤에도 바이옴 감시가 꺼짐으로 표시됨 | 현재 게임에서 시작할 때와 링크 입장 후 감시 상태 비교 | [Mac](#mac) |
| 같은 Mac · #117 | APP-01, APP-02 | 일반 실행과 백그라운드 실행 모두 불가. 자동 보정은 개선됐다는 평가 | 기능명, 일반 실행에서 마지막으로 성공한 단계, 창을 가렸을 때의 차이 | [Mac](#mac) |
| Android · Galaxy Tab · #117 | MOVE-01, MOVE-02 | 같은 길을 재생해도 도착 지점이 달라짐. 두 채널의 설명과 빌드 정정은 한 사례 | 출발 위치·방향, 이동 속도와 첫 이탈 지점 | [태블릿과 이동 안내](#태블릿과-이동-안내) |
| #117 공지 후 · 번호 미상 | BIO-01 | Android 시험을 문의한 사람이 바이옴 시작 직후 Roblox가 종료됐다고 보고 | 실제 기기, 서버 전환과 앱 종료 구분 | [번호가 없는 제보](#번호가-없는-제보) |
| #117 공지 후 · 번호 미상 | APP-03, APP-06 | 재실행과 재설치 뒤에도 백그라운드 설정을 찾지 못함 | OS와 실행 중인 빌드, 설정 위치 | [기존 업데이트 조사](alpha-117-update.md) |
| #116 공지 후 · 번호 미상 | MOVE-01 | W를 3초 기록했을 때 1초만 이동했다는 예시 | 기록된 시간과 출력 시간, 게임 반응 비교 | [번호가 없는 제보](#번호가-없는-제보) |
| #116 공지 후 · 번호 미상 | ITEM-01, ITEM-02 | Strange Controller를 검색한 뒤 사용하지 않음 | 결과 선택, 이름과 수량 확인, 사용 중 첫 실패 단계 | [번호가 없는 제보](#번호가-없는-제보) |
| #116 공지 후 · 번호 미상 | BIO-01 | 앱을 켠 후 간헐적으로 감지되지 않음 | 감시 시작, 현재 상태와 이벤트 수신, 알림 발송 구분 | [번호가 없는 제보](#번호가-없는-제보) |

## Mac

12월 31일 04시 19분 제보다. [Mac의 F6 처리](https://github.com/XxErone2xX/Acrux-app/blob/cc5b54c73bd80d623e0a7a95f9bb1e6dcc7114e6/src-tauri/src/macos.rs#L542-L582)와 앱의 도착 버튼은 [같은 저장 함수](../../src-tauri/src/lib.rs)를 호출한다. 저장 실패 시 기록이 계속될 수 있다. 도착 버튼으로 저장할 수 있는지와 오류 안내가 남는지를 확인해야 키 입력과 저장 실패를 가를 수 있다.

링크를 열어 입장한 시점과 감시가 켜진 시점을 나눠 확인한다. [바이옴 감시](../spec/connections.md#bio-01-바이옴-감시)에서 설정이 켜졌는지, 본인 로그가 연결됐는지, 서버 전환 때 정지했는지는 제보만으로 알 수 없다. 일반 실행에서 막힌 기능이 무엇인지 먼저 확인해야 [창 전용 입력](window-input.md#실기기에서-확인할-항목)의 영향도 판단할 수 있다.

## 태블릿과 이동 안내

12월 30일 09시 42분 제보와 09시 43분의 추가 설명을 합쳤다. 스폰 위치와 카메라 차이는 제보자가 제시한 설명이다. [스폰 기준 이동](../decisions/spawn-tiles.md#출발점과-저장-형식)은 출발 방향을 자동으로 맞추지 않는다. 도감 조작은 필수가 아니다. 같은 방향과 속도로 시작하고 기록 중 카메라를 돌리지 않는 조건부터 비교한다.

Android에서 지름길의 위치, 판매 장소를 기록할 때 시점이 돌아가는 경우, 어떤 실패를 표시해야 하는지 문의가 있었다. 지름길은 기본으로 켜져 있다. 실제로 목적지에 도착했는지를 기준으로 결과를 표시한다. [성공·실패 표시](../decisions/spawn-tiles.md#화면-보정과-결과-수집)는 다음 실행을 즉시 바꾸지 않는다. 화면 기준 지정과 결과·타일 후보 공유도 각각 별도 선택이다.

반복 입력을 설명한 대화는 30일 12시 55분으로 [전용 수집기 연결](direct-collection.md)보다 앞선다. 31일 08시 19분 운영 저장소에는 결과 0건, 타일 후보 0묶음이 있었다. 공유 동의나 기기별 대기 여부는 알 수 없다. 로컬 개발판의 [자동 재전송](direct-collection.md#대기열-복구-검사)과 [기능 찾기](alpha-navigation.md)는 #117에서 쓸 수 없다.

## 번호가 없는 제보

- 30일 15시 24분의 Roblox 종료 제보와 Mac의 감시 꺼짐은 별개다. 21시 59분의 설정 문의는 [트레이와 업데이트 조사](alpha-117-update.md#실행-검사)에 이미 포함됐다. Linux의 재현 결과를 해당 기기의 원인으로 확정하지 않았다.
- 29일의 간헐적인 감지 누락, [아이템 검색 후 미사용](../spec/automation.md#item-01-공통-인벤토리-동작), 이동 시간 단축은 모두 #117 공개 전 제보다. 특히 W 입력 시간 차이는 새 지름길 기능 공개보다 앞선다.

## 별도 요청과 정식판

- 다른 서버에 들어갔을 때 내 서버로 자동 복귀해 달라는 Android 제안이 있었다. 다른 서버로 판정한 경우와 [감시 중 실제 이탈](../spec/connections.md#bio-01-바이옴-감시)을 구분해야 한다. 이탈이 확인되면 자동 복귀까지 중단하는 기존 결정을 유지한다.
- 오로라에서 낚시가 되지 않는다는 제보는 정식판이라고 명시했다. 기기와 버전, 실패 단계는 미상이며 알파 증상 수에서 제외했다.
