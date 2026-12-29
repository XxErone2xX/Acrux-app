---
id: tasks
type: current
status: active
authority: source
summary: 후속 검증의 선행 조건과 산출물, 완료 기준을 관리한다.
owners: [docs/spec/acceptance.md]
tags: [tasks, verification]
related: [verify-alpha-104, feedback-alpha-2026-12-19, feedback-alpha-107, verify-biome-sessions, verify-device-input, feedback-alpha-109, feedback-alpha-110, verify-runtime-cost, verify-tablet-tracking, verify-spawn-input, feedback-alpha-114, verify-alpha-114-fixes, feedback-alpha-115, verify-alpha-115-fixes, verify-route-learning, verify-window-input]
---

# 후속 검증 작업

저자: Shebern_Park / Maintainer

착수 시점의 조건과 완료를 판단할 증거를 구분한다. `complete`로 바꾸기 전에 해당 빌드의 검증 기록을 산출물에 연결한다.

## 이번 피드백의 우선순위

[12월 29일 조사](../verification/alpha-115-feedback.md)에서는 직접 보고된 증상 세 가지와 감지 의심·방향 문의를 구분했다. [알파 #116](../verification/alpha-115-fixes.md#배포-확인)에서 낚시와 Android 길 기록을 수정했다. 제보 기기에서 재검사할 때는 빌드 번호와 증상이 발생하기 직전 단계를 먼저 확인한다.

| 순서 | 대상 | 먼저 확인할 내용 |
| --- | --- | --- |
| P0 · WP-009 | Android 길 기록 중 터치 거부 | [갤럭시 S25에서 정지 뒤 방향 표시가 남은 현상](../verification/alpha-115-fixes.md#게임-내-길-기록)을 손가락으로 재검사한다. 제보 기기에서는 [중단 로그](../verification/alpha-115-fixes.md#android-길-기록)로 스폰 재설정과 기록 패드를 구분하고 거부·취소·시간 초과 여부를 확인한다. |
| P0 · WP-022 | Snowy에서 Fish 미클릭 | [갤럭시 S25에서 한 번의 투척으로 Exit 전환](../verification/alpha-115-fixes.md#snowy-한-판-재검사)을 확인했다. 제보 기기에서도 [입력 요청과 Exit 전환](../verification/alpha-115-feedback.md#투척과-결과)을 대조한다. |
| P1 · WP-022 | Snowy에서 미스 증가 | [릴링 보정 수정 후 한 판](../verification/alpha-115-fixes.md#snowy-한-판-재검사)에서 게임과 앱 모두 성공했다. 같은 조건의 일반 환경과 Snowy에서 여러 판의 투척·입질·릴링·결과 판독·집계를 비교한다. |
| P1 · WP-021 | Android의 Snowy 감지 의심 | [감시 상태](../verification/alpha-115-feedback.md#snowy-감지), 현재 표시, 실시간 변경과 알림 수신을 구분한다. |
| P1 · WP-008·013 | 스폰과 카메라 방향 | [같은 출발 방향](../verification/alpha-115-feedback.md#출발-방향)에서의 오차와 방향을 바꿨을 때의 차이를 구분한다. |

## 이전 제보의 실기기 검증

[12월 26일 조사](../verification/alpha-114-feedback.md)에서 보고된 Windows 시작·입력과 스폰 이동 오차 등은 [알파 #115 패치](../verification/alpha-114-fixes.md) 후에도 기기에서 재확인할 때까지 유지한다.

이전 제보는 [12월 19일](../verification/alpha-feedback-2026-12-19.md), [#107](../verification/alpha-107-feedback.md), [#109](../verification/alpha-109-feedback.md), [#110](../verification/alpha-110-feedback.md), [#111 태블릿](../verification/tablet-tracking.md), [#112 이후](../verification/spawn-input.md)를 참고한다.

| 순서 | 대상 | 먼저 확인할 이유 |
| --- | --- | --- |
| P0 · WP-003 | Windows 입력과 시작 | 채팅에 `/`가 들어가고 두 번 재설정된다는 제보가 반복됐다. F3으로 시작할 수 없지만 종료는 가능했다. 입력 순서와 시작 거절 사유를 따로 확인한다. |
| P0 · WP-009·016 | Android와 PC 길 기록 | Android와 이전 Mac 제보자 모두 기록 단계에서 막혔다. 각 기기의 OS와 마지막 성공 단계, 목적지별 저장 결과를 확인한다. |
| P0 · WP-008 | Windows·갤럭시탭 재생 | Windows는 이동 오차와 점프만 하는 경우를 구분한다. 갤럭시탭은 패드가 작동해도 반복 시 종점이 달랐다. 스폰 위치 변화는 가설이다. |
| P1 · WP-003 | Windows 복귀 테스트 | 기존 게임이 닫히지 않은 경우와 이미 닫혀 있어도 재실행되지 않은 경우를 나눠 확인한다. |
| P1 · WP-020 | Mac 낚시·포션 제작 | 두 기능의 실행 조건, 경로 이동과 실제 조작을 분리해 첫 실패 지점을 찾는다. |
| P1 · WP-021 | 바이옴 감시와 전체 정지 | 시작할 때 이전 게임을 나간 기록과 감시 대상에서 나간 기록을 구분한다. 자동 복귀 대기 중에도 전체 정지를 우선한다. |
| P1 · WP-019 | Windows 서버 복귀 | 비공개 서버에서 밤새 실행한 뒤 공개 서버에 있었다는 제보다. 기존 서버 이탈과 자동 재접속을 구분할 증거가 필요하다. |
| P1 · WP-017 | Windows 낚시 창 닫기 | 제목 쪽 오클릭을 판매 전후로 비교한다. |
| P1 · WP-012·013 | 판매 진입과 이동 안내 | 출발 방향을 유지한 채 판매 대화에 진입하는지, 첫 설정에서 스폰 대기와 보정 방법이 명확한지 확인한다. |
| P1 · WP-006·007·010·011 | Mac 권한과 Android 보정·낚시·화면 | Mac 한 대에서 #110의 권한 요청 버튼 동작이 확인됐다. 설정 복귀 후 재검사와 기존 기기별 항목은 계속 확인한다. |
| P1 · WP-018 | PC 트레이 | Windows와 macOS에서 닫기·복귀와 입력 해제를 실제 작업 중에 확인한다. |
| P2 · WP-014 | 캡처 연동 | 갤럭시에서 [작업 제거 후 접근성만 재연결](../verification/alpha-115-fixes.md#화면-공유-중-작업-제거)됐다. 재승인 후 게임 전환과 한 판 종료까지 공유가 유지됐다. [대기 중 버퍼 해제와 재연결](../verification/background.md), 작업 제거 중 오류를 따로 확인한다. |

[12월 20일 패치와 처리 시간](../verification/runtime-cost.md)에서 WP-003·008·009·016·017의 로컬 검사 범위를 확인한다. 재시험 시 빌드와 기기, 같은 장면에서 1분간의 프로세스 CPU 사용률을 남긴다. 새 경로는 재설정·입력 시작·구간 마감·입력 해제를 구분하고 출발 방향, 이동 속도, 시간 보정값과 실제 도착 지점을 함께 확인한다.

WP-005는 [바이옴 세션 검사](../verification/biome-sessions.md), WP-006~009·013·015는 [기기별 입력 검사](../verification/device-input.md)와 [설치 후 확인](../next.md#알파-설치-후-확인)에 결과를 기록했다. 실제 기기에서 아직 확인하지 못한 동작은 진행 중으로 유지한다.

WP-002와 WP-004는 새 빌드가 나올 때 확인한다.

## 작업 목록

| ID | 상태 | 관련 기능 | 선행 작업 | 시작 조건 | 산출물 | 완료 조건 |
| --- | --- | --- | --- | --- | --- | --- |
| WP-001 | complete | APP-06 | - | 서명된 PC 배포본과 격리된 Linux 프로필 | [#104 검증 기록](../verification/alpha-104.md) | 새 빌드를 받아 다시 실행한 뒤에도 사용자 설정이 남는다. |
| WP-002 | active | APP-06 | WP-001 | Windows와 macOS에 업데이트 가능한 구버전 및 더 높은 번호의 서명된 배포본 확보 | 운영체제별 설치 전후 빌드와 설정 비교 | 기존 아이콘으로 새 버전이 열리고, 건너뛰기와 네트워크 실패 시 기존 버전으로 계속할 수 있다. |
| WP-003 | active | APP-01, APP-02, MOVE-01, FISH-02, FISH-03, PS-02 | - | #103 이후의 PC·Android에서 테스트 환경 확보 | [시작과 복구](../verification/alpha-110-feedback.md#시작과-복구) 및 [12월 26일 반복 제보](../verification/alpha-114-feedback.md#시작과-복귀)의 단계별 로그 · [시작과 복귀 검사](../verification/alpha-114-fixes.md#시작과-복귀) | F3과 화면 버튼의 시작 또는 거절 사유를 비교한다. 한 번의 시작에 채팅 입력과 중복 리스폰이 없고 첫 투척까지 진행한다. 재접속 테스트는 입장 결과나 실패 단계를 남긴다. [#103 재검증 항목](../verification/alpha-feedback-2026-12-19.md#패치-뒤-재검증)에 따라 채팅 입력, 단축키, 점프, 입장·복귀, 위치 이탈과 정지 화면의 결과를 기록한다. |
| WP-004 | active | APP-06 | - | 설치된 Android 알파보다 새 빌드가 게시된 상태 | 권한 조합별 표시 결과 | OS 알림 허용·거부 양쪽에서 게임 위 알림과 작업 지속 여부를 확인하고 재실행 시 설치 승인 과정을 기록한다. |
| WP-005 | complete | BIO-01, BIO-02 | - | 안전 모드에서 이탈·서버 변경·재연결에 알림 끄기와 다시 켜기를 조합 | P0 · [바이옴 오발송](../verification/alpha-feedback-2026-12-19.md#바이옴-알림-재생)과 [복원 로그 검사](../verification/alpha-107-feedback.md#바이옴-알림과-재연결) · [수정 후 검증](../verification/biome-sessions.md) | 이전 세션의 대기·지연 로그와 복원 기록만으로 생성된 알림과 멘션이 0건이고 같은 서버에서 60초 유지된 정상 시작만 한 번 전송된다. |
| WP-006 | active | APP-02, FISH-01, MOVE-01 | - | macOS 새 설치와 업데이트 후 전면 창, 두 권한, Retina 배율 및 창 크기를 바꿔 확인 | P1 · [macOS 권한 판정](../verification/alpha-107-feedback.md#macos-설정-차단)과 클릭 전달 결과 | 두 권한이 유효하면 설정을 진행하고, 부족하면 해당 권한을 표시한다. 권한 요청 버튼과 설정 복귀 후 재검사를 확인한다. 수동 지정한 Fish 버튼을 누르고 선택한 목적지 타일이 실제 화면과 맞는다. 권한이나 포커스가 없으면 입력을 중단하고 사유를 보여 준다. |
| WP-007 | active | APP-01, APP-02, FISH-01 | - | Android에서 캡처·접근성·방해 금지 상태와 앱 전환을 바꿔 보정 시작 | P1 · Android 접근성 재연결과 보정 중단 원인 | 접근성을 껐다 켤 때 OS 제한과 서비스 연결 상태를 구분한다. 준비된 환경에서 보정을 계속한다. 실패하면 구체적인 사유가 화면에 남고 조건 복원 뒤 다시 시작할 수 있다. |
| WP-008 | active | MOVE-01, APP-02 | - | PC·Android에서 같은 출발 방향과 속도로 직진·대각선·점프·대기를 포함한 경로를 스폰부터 반복 | P0 · [입력 경로 검증](../verification/spawn-input.md)과 [반복 이동](../verification/alpha-114-feedback.md#기록과-재생)의 출발·종점 비교 · [이동 시각 검사](../verification/alpha-114-fixes.md#길-기록과-재생) | 바이옴·흐림·줌 변화가 기록과 이동을 막지 않는다. 각 시도의 실제 종점과 예상 종점 차이, 보정값을 남긴다. 정지와 게임 이탈 시 남은 입력이 없다. |
| WP-009 | active | MOVE-01, APP-02, APP-05 | - | 갤럭시탭 7 등 Android에서 조이스틱과 점프 위치를 지정하고 화면 캡처를 끈 채 경로를 기록 | P0 · [패드 입력과 재생](../verification/spawn-input.md) · [패드 검사](../verification/alpha-114-fixes.md#길-기록과-재생) · [실패 시각 및 원인 검사](../verification/alpha-115-fixes.md#android-길-기록) | 패드 표시와 함께 기록된다. 거부한 터치나 패드를 누른 시간은 거리로 쌓이지 않는다. 방향 전환·점프·도착·정지를 반복하고 자동 판매를 켰을 때 화면 확인과 복귀가 이어진다. |
| WP-010 | active | FISH-02, FISH-03 | - | Android 한 판 테스트와 연속 낚시에서 실패 결과창·닫기 지연 재생 | P1 · 낚시 실패 결과창 복구 | 실패를 한 번만 집계한다. 닫힘을 확인한 후 다음 투척으로 진행하거나 테스트를 끝내고, 복구 한도 초과 시 원인을 남긴다. |
| WP-011 | active | APP-04, DC-01, BIO-01 | - | Android 로그·봇 명령어·바이옴 탭에서 화면 회전, 복귀, 글꼴 배율 변경 | P1 · 탭 본문 압축 재현과 수정 | 각 탭의 본문과 버튼이 읽고 누를 수 있는 크기를 유지하며 마지막 항목까지 스크롤된다. |
| WP-012 | active | SELL-01, SELL-02 | - | 상점 열기부터 Sell All까지 PC OCR별 결과와 Android 설정 비교 | P1 · [판매 진입 조건](../verification/alpha-109-feedback.md#출발과-판매)과 판매 보정 | 두 경로와 좌표가 준비된 상태에서 도착 후 카메라 각도별 상호작용 표시와 대화 진입을 확인한다. 상점·탭·판매 버튼을 구별한다. 불명확하면 구매나 판매를 실행하지 않고 기존 좌표를 유지한다. |
| WP-013 | active | APP-03, APP-05, FISH-01, MOVE-01 | - | 작은 macOS 창과 Android 조작 창에서 처음 설정 | P1 · [스폰에서 길 지정](../next.md#스폰에서-길-지정)과 저장 결과 | 기존 경로의 재기록 안내, 출발 방향, 이동 거리 보정과 패드 정지 방법을 확인한다. 강조 영역이 실제 버튼에 맞고 저장 여부와 한 판 테스트 결과가 구분된다. |
| WP-014 | active | APP-02, APP-05 | - | Android 기기에서 캡처 승인 후 앱 전환·회전·조이스틱 탐색·알림 조작 | P2 · [캡처 상태와 알림](../verification/background.md) | 대기 중 버퍼를 해제하고 같은 승인으로 재개한다. 화면이 가려지면 입력을 보내지 않는다. 알림에서 앱 복귀·정지·캡처 종료가 구분되고 종료 후 다시 승인받는다. |
| WP-015 | complete | APP-06, API-01 | - | 설치 파일 선택과 빌드 번호 확인 과정 점검 | [알파 설치와 버전 확인](../next.md#알파-설치-후-확인) · [빌드 검증](../verification/device-input.md) | 플랫폼별 파일, 정식 앱과 별도 설치, 기존 모드 호환 범위, macOS 권한, PC #103 이하의 수동 갱신과 빌드 확인 방법을 한 곳에서 찾을 수 있다. #107에서는 일반 설정 유지와 이전 경로 재지정을 구분한다. |
| WP-016 | active | MOVE-01, APP-02 | - | PC에서 두 경로의 순서를 바꿔 기록하고 게임 창을 전환한 뒤 F6과 도착 버튼으로 각각 확정 | P0 · [저장과 호환성](../verification/spawn-input.md) · [도착 저장 검사](../verification/alpha-114-fixes.md#길-기록과-재생) | 창을 전환한 시간과 타 창의 키 입력이 경로에 포함되지 않는다. 두 방식 모두 선택한 장소만 저장하고 재실행 후에도 남는다. 키를 놓지 않은 경우와 파일 저장 실패 시 기존 경로를 보존한다. |
| WP-017 | active | FISH-02, FISH-03, SELL-01 | - | Windows에서 판매 전과 복귀 후에 낚시 창의 닫기 버튼이 선명하거나 흐리거나 사라진 화면 확보 | P1 · [닫기 위치](../verification/alpha-110-feedback.md#닫기-위치)의 후보와 최종 클릭 좌표 | 제목과 주변 UI에 대한 오클릭이 없다. 버튼이 보이면 정상적으로 닫고 불명확하면 입력을 보류한다. 닫힘을 확인한 뒤에만 다음 투척을 진행한다. |
| WP-018 | active | APP-01, APP-02, APP-04, APP-06 | - | Windows와 macOS에서 작업 중 설정을 바꾸고 창을 닫아 트레이로 복귀 | P1 · [PC 백그라운드 전환 검사](../verification/background.md) | 설정과 세션이 이어지고 복귀할 때 창이 하나만 보인다. 정지는 입력을 해제한다. 완전 종료 뒤 재실행할 때 업데이트를 확인한다. |
| WP-019 | active | PS-01, PS-02 | - | [Windows 야간 실행 제보](../verification/spawn-input.md)에서 빌드와 비공개 서버 사용 여부, 재접속 전후의 오류 및 상태 기록 확보 | 비식별화한 이탈·복귀 순서와 서버 종류 | 연결 끊김, 서버 판정, 자동 복귀 중 어디서 공개 서버로 바뀌었는지 분리한다. 비공개 링크나 초대 코드를 기록에 넣지 않는다. |
| WP-020 | active | MOVE-01, FISH-01, FISH-02, CRAFT-01 | - | Mac의 실제 빌드와 권한 상태, 낚시터·제작 장소별 경로 유무 확인 | [Mac 낚시·제작 제보](../verification/alpha-114-feedback.md#mac-기능-확인)의 실행 방식과 단계별 결과 · [모의 창 검사](../verification/alpha-114-fixes.md#검사-환경과-한계) | 한 판 테스트와 자동 낚시, 포션 제작 테스트와 알림 기반 제작을 구분한다. 각 시도의 시작 거절 사유 또는 이동·창 진입·조작 중 마지막 성공 단계와 첫 실패를 기록한다. |
| WP-021 | active | BIO-01, BIO-02, PS-02 | - | PC·Android의 현재 서버 및 저장한 비공개 서버에서 바이옴 감시를 시작하고 이탈과 로그 재연결을 각각 확인 | [로컬 검사](../verification/alpha-114-fixes.md#바이옴-감시) · [Snowy 표시와 이벤트](../verification/alpha-115-feedback.md#snowy-감지) · 기기별 감시·복귀 상태 및 멘션을 가린 임베드 결과 | 시작과 정지가 상호 배타적이다. 오로라와 시작·종료 색상을 확인한다. 현재 접속의 실제 이탈만 전체 실행과 복귀를 멈춘다. 중복 이탈에도 목적지마다 멘션 없이 `macro stop` 한 건만 보내며 목적지가 없어도 정지한다. |
| WP-022 | active | FISH-01, FISH-02, FISH-03 | - | 동일 기기·빌드·위치·낚싯대·보정으로 일반 환경과 Snowy의 낚시 화면 및 시도 횟수 확보 | [로컬 패치 결과](../verification/alpha-115-fixes.md#확인한-결과)와 실기기 [투척·미스 비교](../verification/alpha-115-feedback.md#투척과-결과) 및 단계별 건수 | Fish가 보일 때 입력이 버튼 안쪽을 가리키는지와 Exit 전환을 각각 확인한다. 투척된 판은 게임 결과와 앱 판정을 대조하고, 미클릭·릴링 실패·결과 미확인을 따로 집계한다. |
| WP-023 | active | MOVE-01, FISH-01, SELL-01 | - | 같은 기기·경로·속도·시작 방향으로 원본과 지름길을 비교하고 각 경로의 성공 표본을 직접 지정 | [지름길과 화면 보정 실기기 비교](../verification/route-learning.md#실기기에서-확인할-항목) | 화면 보정을 끄고 지름길 유무에 따른 도착률과 시간을 먼저 비교한다. 경로를 고정한 뒤 `fixed-v2`에서 화면 표시가 겹치거나 캡처 간격이 흔들리는 경우를 포함해 화면 보정 유무에 따른 도착·자동 표시·미확인·중단 횟수와 입력 지연을 비교한다. 화면 유실 시에도 계속 걷고 결과 입력과 공유 동의가 이동 계획과 보정량을 바꾸지 않는지 확인한다. |
| WP-024 | active | MOVE-02, MOVE-01 | - | 스폰 방향과 속도, 층이 같은 평지·낮은 턱·높은 벽 사례 확보 | [타일 높이 검증](../verification/route-learning.md#타일-높이)과 방향별 검증 목록 | PC와 Android에서 같은 방향의 실제 걷기·점프·착지 결과를 반복 확인한다. 반대 방향과 층이 겹치는 위치를 구분한다. 한 번의 실패와 화면 변화만으로는 확정하지 않는다. 검증한 구간만 공통 목록에 넣고 형식·점프 시각·원본 복귀를 다시 검사한다. |
| WP-025 | active | APP-02, APP-10 | - | Windows·macOS의 Roblox 또는 Linux의 X11·XWayland Sober와 별도 편집기 | [PC 창 전용 입력 실기기 검사](../verification/window-input.md#실기기에서-확인할-항목) | 가려진 상태에서 게임 화면과 투척·이동 결과를 확인한다. 편집기에 키와 클릭이 전달되지 않고 포인터가 유지되며 F7·최소화·종료 때 중지되는지 기록한다. 게임에서 입력을 무시하면 환경과 동작을 구분해 남긴다. |

[필수 인수 기준](../spec/acceptance.md#필수-인수-기준)과 [현재 개발 상태](../current/now.md)에서 범위를 확인한다.
