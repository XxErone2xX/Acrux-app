---
id: current-now
type: current
status: active
authority: derived
summary: 정식 PC와 알파 배포 기준, 아직 확인해야 할 환경을 구분한다.
owners: [docs/next.md, docs/verification/alpha-104.md, docs/verification/alpha-107.md, docs/tasks/README.md, docs/verification/alpha-feedback-2026-12-19.md, docs/verification/alpha-107-feedback.md, docs/verification/biome-sessions.md, docs/verification/device-input.md, docs/verification/alpha-109-feedback.md, docs/verification/route-arrival.md, docs/verification/alpha-110-feedback.md, docs/verification/runtime-cost.md, docs/verification/tablet-tracking.md, docs/verification/background.md, docs/verification/spawn-input.md, docs/verification/alpha-114-feedback.md, docs/verification/alpha-114-fixes.md, docs/verification/alpha-115-feedback.md, docs/verification/alpha-115-fixes.md, docs/verification/route-learning.md, docs/verification/window-input.md, docs/verification/alpha-117-update.md, docs/verification/release-protection.md, docs/verification/alpha-121-fixes.md]
tags: [dev, alpha]
related: [verify-biome-sessions, verify-device-input, verify-spawn-input, feedback-alpha-114, D-004, verify-alpha-114-fixes, feedback-alpha-115, verify-alpha-115-fixes, verify-route-learning, verify-window-input, verify-alpha-117-update, verify-release-protection, verify-alpha-121-fixes]
---

# 현재 개발 상태

저자: Shebern_Park / Maintainer

2027년 1월 2일(한국 시간) 기준 정식 Windows는 [v3.3.16 · daaf183](https://github.com/XxErone2xX/Acrux-app/releases/tag/v3.3.16), 알파는 [#124 · b161d71](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-b161d71b7a4ad338bcf8cbfababb6227b20b81bc)이다. [정식판 배포](../verification/release-protection.md#정식판-배포)와 [알파 배포](../verification/alpha-117-update.md#알파-124-배포)에 플랫폼별 검사를 기록했다.

**알파 #124 · 이동 기록 공유**  [수집기와 앱 검증](../verification/route-learning.md#이동-상세와-동의-갱신)에서 동의 갱신, 스폰 기준 좌표와 화면 명암, 응답 유실과 기기 삭제를 확인했다. 사용자 기기의 자동 화면 기준 지정과 릴링 계수 학습을 제거했다.

**알파 #122 · 낚시와 길 기록**  [최근 제보와 검증 결과](../verification/alpha-121-fixes.md)에 Mac 길 기록 권한, 비공개 서버 전환, Android 릴링과 첫 성공 경로의 화면 기준을 정리했다. Mac의 실제 키 입력·업데이트 후 권한 유지와 Android의 바이옴별 낚시 성공률은 실기기에서 확인해야 한다.

**알파 #121 · 위상 보정**  PC와 Android에서 [두 장면의 시차를 비교](../verification/route-learning.md#위상-보정)해 걷는 시간을 조절한다. 기준 화면이 없거나 시차가 충돌하면 원래 입력을 이어 간다. 합성 재생과 기여 화면을 활용한 검사에서 보정 제안 수와 오차를 확인했다. 실기기 도착률은 미확인이다.

**알파 #120 · 걷기 보정**  PC와 Android에서 [같은 구간에 새 화면이 들어오면 다시 판단](../verification/route-learning.md#걷기-보정-재시도)하고 시간은 한 번만 바꾼다. Android는 캡처 시각을 쓴다. 결과 공유를 허용한 경우에만 보정 시도와 사유별 횟수를 함께 보낸다.

**알파 #119 · PC 업데이트 확인**  #118에서 앱 시작 시 [업데이트 확인 버튼이 보이지 않는 문제](../verification/alpha-117-update.md#확인-버튼-표시)를 수정했다. 홈 오른쪽 아래와 **기능 찾기**에서 버전을 확인할 수 있다. Arch Linux에서 #118 → #119 자동 업데이트와 오프라인 재실행을 확인했다. 제보 기기에서 설치 자체가 실패했는지는 확인되지 않았다.

**정식 Windows v3.3.16**  앱과 디스코드의 새 진단 문구에서 링크와 인증 정보를 가린다. 실행기 12에서 업데이트 주소와 파일 검사를 강화했다. 정식 Android는 이번에 배포하지 않았다.

**알파 #118 · 이동 기록 공유**  PC와 Android에서 처음 열 때 [이동 기록을 공유할지 한 번 묻는다](../verification/direct-collection.md#첫-실행-동의). #117에서 이동 결과나 타일 중 하나만 허용했다면 해당 범위를 유지한다.

**12월 31일 · 테스터 피드백**  [두 채널 조사](../verification/alpha-117-feedback.md)에서 #117을 명시한 Mac의 길 저장·감시·일반 실행 문제와 Galaxy Tab의 도착 지점 편차를 확인했다. 빌드 미상 제보 다섯 묶음, Android 자동 복귀 제안과 정식판 오로라 낚시 제보는 따로 구분했다. [실기기 확인 순서](../tasks/README.md#이번-피드백의-우선순위)에 반영했다.

**알파 #118 · 이동 기록 자동 전송**  #117에서 공유에 동의하고 전송을 기다리던 확정 기록을 새 이력과 별도로 보관하고 앱이 시작되거나 연결이 복구되면 자동으로 보낸다. [대기열 복구 검사](../verification/direct-collection.md#대기열-복구-검사)는 합성 자료로 진행했다.

**알파 #118 · 화면 개선**  [기능 찾기와 시작 안내](../verification/alpha-navigation.md)를 추가했다. PC는 홈에서 누락된 설정을 연다. Android는 Acrux의 카드와 버튼 디자인을 유지하고 기존 탭 8개를 왼쪽 메뉴로 옮겼다. 각 탭에서 보던 위치로 돌아갈 수 있다. 게임 위 조작 창은 접고 펼칠 수 있다.

**12월 30일 · 전용 수집기 가동**  알파 #117의 이동 결과와 타일 후보를 기존 주소에서 운영 PC의 전용 수집기로 직접 전달한다. 각 항목에 동의한 경우에만 앱이 전송한다. [합성 자료와 운영 연결 검사](../verification/direct-collection.md)에서 중복 수신과 로컬 저장을 확인했다. 실제 테스터 자료의 수신 여부와 모델 검증은 따로 확인한다.

**12월 30일 · 로그와 업데이트 보호**  [검증 기록](../verification/release-protection.md)에 정식 Python v3.3.15와 알파 #117 이후 수정본을 구분했다. 두 수정본에서 진단 문구를 가리고 설치 파일 출처를 제한했다. 공개 파일로 정상 다운로드를 확인했다. Windows에서 새 실행기 교체는 확인 전이다.

**12월 30일 · PC 자동 업데이트 수정본**  [#117 이후 검사](../verification/alpha-117-update.md)에서 트레이에 남은 #116이 다시 열리는 경우와 설치가 중단된 경우를 재현했다. 로컬 수정본에서 홈의 업데이트 확인, 유휴 상태 재시작, 설치 재시도와 설정 유지를 확인했다. 제보 기기의 원인과 Windows·macOS 실기기 동작은 미확인이다.

**알파 #117 · PC 창 전용 조작**  [Roblox 백그라운드 실행](../next.md#다른-앱을-쓰면서-roblox-조작하기-pc-실험-기능)은 사용자가 켜면 다른 앱으로 가린 게임 창의 캡처와 입력을 시도한다. 기본값은 꺼짐이며 모바일에는 추가하지 않았다. [Linux 가상 화면 확인](../verification/window-input.md)과 실제 Roblox 반응을 확인하는 WP-025를 구분한다.

**알파 #117 · 타일 높이**  [스폰 기준 방향별 높이](../decisions/spawn-tiles.md#방향별-타일-높이)를 평지 0, 점프 가능 1, 점프 불가 2로 구분한다. 이동 기록과 화면으로 만든 후보는 결과가 확정되면 기기에서 볼 수 있다. #117에서 좌표 공유는 별도로 동의했다. #118에서 처음 선택하는 경우는 이동 기록과 함께 안내한다. [공통 목록](../../src-tauri/src/trail/terrain/verified.json)에 실측 검증된 항목은 아직 없다. [모의 검사](../verification/route-learning.md#타일-높이)와 실제 지형 검증 WP-024를 구분한다.

**알파 #117 · 지름길**  PC와 Android에서 [되돌아간 거리와 가까운 직각 모퉁이](../decisions/spawn-tiles.md#지름길-시도)를 줄여 걷는다. 기본은 켜짐이다. 원래 길은 보존하며 지름길 시도와 화면 보정을 따로 끌 수 있다. 예상 단축 시간과 실제 도착은 따로 기록한다. 실기기에서 턱과 벽을 지날 수 있는지는 확인 전이다.

**알파 #117 · 이동 기록**  [스폰 경로의 화면 보정과 결과 수집](../decisions/spawn-tiles.md#화면-보정과-결과-수집)에 `fixed-v2`를 사용한다. 화면 두 장에서 같은 위치의 변화가 같은 순서로 나타날 때만 걷는 시간을 조정한다. 사용자가 화면 기준을 지정한 뒤에도 성공·실패 표시는 보정량을 바꾸지 않는다. 결과 공유에 따로 동의하면 이후 이동의 확정 결과 요약만 전송 대기열에 넣는다. 앱 공개 후 운영 PC에 수집기를 별도로 연결했다. [로컬 검사](../verification/route-learning.md)에서는 합성 화면과 시험 영상으로 시간 오차를 비교했고 두 버전의 결과 수신을 확인했다. 실제 도착률은 WP-023에서 비교한다.

**12월 29일 피드백**  [#115 공지 이후 조사](../verification/alpha-115-feedback.md)에서 Android 길 기록 중단과 Snowy의 Fish 미클릭·미스 증가를 구분했다. 빌드 번호는 미상이다. [후속 검증](../tasks/README.md#12월-29일-제보)에서는 Android 터치 거부가 발생한 단계와 투척 전후를 우선 확인한다. 바이옴 감지와 출발 방향은 별도 확인 항목이다.

**알파 #116 낚시와 Android 길 기록**  [알파 #115 이후 검사](../verification/alpha-115-fixes.md)에서 새 보정 시 Fish 투척 요청은 12/15장에서 15/15장으로, 결과창 닫기 위치 검출은 10/12장에서 12/12장으로 늘었다. Android 길 기록에서 터치 연장 실패 시 응답 대기 시간을 이전 이동에서 제외하고 중단 단계와 원인을 구분했다. 제보 기기의 터치 중단 원인은 확인 전이다.

**12월 29일 Android 기기 검사**  [갤럭시 S25 · Android 17](../verification/alpha-115-fixes.md#갤럭시-실기기-검사)에서 Rust 29개와 Android 21개가 통과했다. [Sol’s RNG 길 기록](../verification/alpha-115-fixes.md#게임-내-길-기록)에서는 앱 화면 캡처 없이 스폰에서 기록을 시작하고 이동·점프를 확인했다. ADB로 정지를 눌렀을 때 방향 표시가 한 차례 남아 다시 정지했다. 손가락 입력과 경로 저장·재생은 확인 전이다.

**12월 29일 릴링 보정 수정**  [릴링 창 오보정](../verification/alpha-115-fixes.md#릴링-창-오보정)으로 두 판을 놓쳐 창 크기·위치 검증과 이전 자동 보정 복구를 추가했다. [화면 공유를 다시 시작](../verification/alpha-115-fixes.md#화면-공유-중-작업-제거)한 뒤 갤럭시 S25에서 로컬 APK로 [Snowy 한 판](../verification/alpha-115-fixes.md#snowy-한-판-재검사)을 실행했다. 재보정 없이 입질 대기 중 오입력 0건, Flounder 획득, 성공 판정과 결과창 자동 닫기를 확인했다. 일반 환경과의 미스율 비교와 연속 실행 집계는 확인 전이다.

**알파 #115 바이옴 감시와 길 기록**  [두 채널의 증상 9묶음](../verification/alpha-114-feedback.md)과 바이옴 제안 4묶음을 [이번 패치](../verification/alpha-114-fixes.md)에 반영했다. 바이옴 감시 중 현재 서버에서 나간 것이 확인되면 전체 매크로와 자동 복귀를 정지한다. 직접 정지 버튼을 누르면 감시만 꺼진다. 일일 보상과 어비셜 장착은 제외했다. 제보 빌드는 모두 미상이라 [실기기 검증](../tasks/README.md#이번-피드백의-우선순위)을 계속한다.

**알파 #114 스폰 기준 길 기록**  [#112 이후 피드백과 검증](../verification/spawn-input.md)을 반영했다. 스폰에서 이동 입력을 타일 좌표로 누적하고 화면 대조 없이 기록·이동한다. #112 이하의 길은 목적지별로 [한 번 다시 기록](../next.md#스폰에서-길-지정)한다. 실제 도착과 장애물은 감지하지 못한다. PC·Android 실기기 이동은 WP-008·009·016, Windows에서 비공개 서버를 이탈했다는 별도 제보는 WP-019에 남겼다.

**알파 #112 지형 추적**  갤럭시탭 7의 #111 제보를 받아 [지형 추적과 연산 비용](../verification/tablet-tracking.md)을 다시 검사했다. 이전 영상에서 재현한 12초 초과 중단은 사라졌지만 일시 정지는 남았다. 제보 기기에서 스폰 등록부터 목적지 저장까지는 아직 확인하지 못했다.

**알파 #112 PC 트레이와 Android 캡처 대기**  [백그라운드 전환](../next.md#백그라운드-전환)을 추가했다. PC는 창을 닫아도 실행 상태가 유지된다. Android는 캡처 권한을 유지하고 대기 중에는 화면 버퍼를 해제한다. [배포 검사와 실기기 확인 범위](../verification/background.md)를 구분한다.

**스폰 타일 이동**  [알파 #107](../verification/alpha-107.md)부터 모든 출발점을 스폰으로 통일했다. #107~112의 지형 경로와 #113부터 쓰는 입력 기반 경로는 [D-004](../decisions/spawn-tiles.md)에서 구분한다.

**알파 #111 검증**  [입력과 화면 처리 검사](../verification/runtime-cost.md)에서 설정 저장 시 재시작, 낚시 결과창 오인, 태블릿 스폰 등록과 조작 패드 표시 후의 추적을 확인했다. 창이 없는 합성 화면을 1분간 검색할 때 테스트 프로세스의 평균 CPU 시간이 1.668초에서 0.963초로 줄었다. 태블릿 영상에서 추적이 일시 정지하는 경우가 남아 있다. 게임을 실행한 상태의 앱 전체 CPU 사용률과 입력 동작은 기기별 검증이 필요하다.

**알파 #110 검증**  [도착 저장과 스폰 대조](../verification/route-arrival.md)에서 임시 프로필을 다시 읽고 합성 지형과 조작 화면을 검사했다. 실제 게임의 판매 상호작용과 비가 올 때의 조작은 실기기 확인이 필요하다.

**12월 20일 피드백**  [#110 공지 이후 조사](../verification/alpha-110-feedback.md)에서 Windows의 반복 입력과 연속 리스폰, Android의 스폰 등록 실패와 기록 중 지형 유실을 [우선 확인 항목](../tasks/README.md)으로 정리했다. 두 플랫폼의 제보 빌드는 미확인이다. Mac 한 대에서 #110의 권한 요청 버튼이 작동했다. [#109 때 보고된](../verification/alpha-109-feedback.md) 경로 저장, 출발과 판매 문제는 항목별로 재확인한다.

**이전 피드백**  [#107 공지 이후 조사](../verification/alpha-107-feedback.md)에서 재현한 이전 서버의 바이옴 멘션을 [#108](../verification/biome-sessions.md)에서 차단했다. [기기별 입력 검증](../verification/device-input.md)에 macOS 권한 판정, Android 접근성 재연결, 방향과 점프, 길 기록 중 짧은 지형 이탈을 나눠 기록했다. 실제 게임에서의 클릭과 이동은 [남은 검증](../tasks/README.md)을 참고한다.

- **PC**  #104부터 실행 시 새 알파를 검사한다. #103까지의 PC 알파 사용자는 자동 업데이트가 포함된 빌드를 한 번 직접 받아야 한다. 실행 중에는 작업을 이어 가며 새 버전을 알린다. [설치 안내](../next.md#pc-알파-자동-업데이트)와 [동작 결정](../decisions/updates.md)을 참고한다.
- **Android**  실행 중인 게임 위에서 알파 업데이트 소식을 확인할 수 있다. 기기별 알림 권한, 오버레이와 설치 승인 흐름은 실기기 확인 대상이다.
- **검증 범위**  Arch Linux에서 [#109 → #110](../verification/route-arrival.md#배포와-자동-업데이트), [#110 → #111](../verification/runtime-cost.md#배포-확인), [#111 → #112](../verification/background.md#배포-확인), [#112 → #114](../verification/spawn-input.md#배포-확인), [#114 → #115](../verification/alpha-114-fixes.md#배포-확인), [#115 → #116](../verification/alpha-115-fixes.md#배포-확인) 업데이트와 오프라인 재실행 후 설정과 경로 보존을 확인했다. Windows와 macOS 전환, #103의 게임 내 복구 동작은 [남은 작업](../tasks/README.md)에 있다. [#102~104 검증 기록](../verification/alpha-104.md)을 확인한다.

[기능 명세](../spec/README.md)의 정식·알파 비교표는 알파 `8ea92cb` 당시의 관찰을 보존한다. 현재 코드를 찾을 때는 [기능별 소스 위치](../mocs/domains.md)에서 해당 플랫폼을 선택한다.
