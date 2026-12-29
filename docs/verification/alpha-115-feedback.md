---
id: feedback-alpha-115
type: history
status: historical
authority: historical
summary: 알파 115 공지 뒤 Android 길 기록 중단과 Snowy 낚시 제보 두 건을 분리했다. 기여 화면 87장으로 투척 요청과 버튼 좌표를 검사했다.
owners: [src-tauri/src/android.rs, src-tauri/src/navigation.rs, src-tauri/src/vision.rs, src-tauri/src/fishing.rs, src-tauri/src/biome.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/Joy.java, src-tauri/gen/android/app/src/main/java/com/acrux/next/BiomeLog.kt]
tags: [alpha, feedback, navigation, fishing, verification]
related: [current-now, tasks, feedback-alpha-114, verify-alpha-114-fixes, D-004, spec-fishing, spec-connections, verify-alpha-115-fixes]
---

# 알파 #115 공지 이후 피드백

저자: Shebern_Park / Maintainer

2026년 12월 26일 22시 53분 46초 공지 직후부터 29일 06시 13분까지 한국 시간 기준으로 두 테스터 채널을 읽었다. 공지를 제외하고 테스터 대화 채널 19건, 빌드 채널 1건이다. [직전 조사](alpha-114-feedback.md)가 끝난 26일 21시 15분부터 공지 전까지 추가 글은 없었다. 이 기간에 확인할 공개 스레드도 없었다.

일반 대화와 후속 답글을 합친 20건에서 **직접 제보된 증상 3가지, 감지 이상 의심 1건, 출발 방향 문의 1건**을 구분했다. 새 기능 요청은 없었다. 실행 빌드 번호가 명시된 제보는 없었다. Android 첨부 화면의 감시 시작·정지 버튼은 [#115](alpha-114-fixes.md#배포-확인)와 일치하지만 화면에 번호가 없다. 다른 제보자의 동의 답글에는 어떤 증상이 같았는지 명시되지 않았다.

이후 [로컬 패치 검사](alpha-115-fixes.md)에서 낚시와 Android 길 기록을 다시 확인했다. 아래 내용은 수정 전 배포본을 기준으로 한다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| Android · 번호 미상 | APP-02, APP-05, MOVE-01 | WP-009. 접근성을 켰다고 보고한 기기에서 길 기록이 중단됐다. 첨부 화면에 터치 요청 거부 안내가 있다. | 기록 패드가 열린 뒤인지, 마지막 조작과 터치 전송·응답 상태 | [길 기록 중단](#길-기록-중단) |
| OS·번호 미상 | FISH-01, FISH-02 | WP-022. Snowy에서 Fish 버튼을 누르지 않았다는 제보다. | 버튼 후보 검출, 실제 입력 요청과 Exit 전환 여부 | [투척과 결과](#투척과-결과) |
| OS·번호 미상 | FISH-02, FISH-03 | WP-022. 다른 제보자가 Snowy에서 성공률 하락과 미스 증가를 느꼈다. | 시도 수, 미스 발생 단계, 게임 결과와 앱 통계 | [투척과 결과](#투척과-결과) |
| Android · 번호 미상 | BIO-01 | WP-021. 길 기록 제보자가 눈 바이옴 감지를 의심했다. 첨부 화면에는 감시 상태만 보인다. | 감시 시작 시점, 현재 바이옴 표시, 새 이벤트 및 알림 여부 | [Snowy 감지](#snowy-감지) |
| Android 문의 · PC 과거 경험 | MOVE-01, APP-03 | WP-008·013. 도감 조작 없이 기록하면 보는 방향이 달라질 수 있는지 문의했다. PC에서는 예전에 방향 차이로 문제가 있었다는 설명이 있다. | 기록·재생의 출발 방향을 맞췄을 때와 바꿨을 때의 종점 | [출발 방향](#출발-방향) |
| 알파 #115 · Arch Linux 정지 화면 | FISH-01, FISH-02 | WP-022. Fish 화면 15장 중 새 보정에서 12장, 같은 묶음의 보정값으로 13장에서 투척 요청이 나왔다. Snowy 한 장에서 새 보정 좌표가 버튼 아래쪽 테두리에 걸렸다. | 실제 입력 수신, Exit 전환과 Snowy 릴링 | [기여 화면 검사](#기여-화면-검사) |

## 길 기록 중단

12월 26일 23시 56분의 사진은 [터치 거부 안내](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/android.rs#L317)에 해당한다. 접근성 설정이 켜져 있어도 바로 그 시점의 제스처가 성공했다는 보장은 없다.

- 패드가 열리기 전에는 [일반 터치](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/gen/android/app/src/main/java/com/acrux/next/TapService.kt#L405) 요청을 Android가 받지 않으면 같은 안내가 나올 수 있다.
- 패드가 열렸다면 [입력 기록](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt#L61)과 [기록 중단 조건](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/gen/android/app/src/main/java/com/acrux/next/RouteDriver.kt#L87)을 확인한다. 패드 접촉으로 설명되지 않는 실패가 성공 없이 3회 누적되면 중단한다. 가림 여부에 따라 안내가 달라진다. [제스처 처리](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/gen/android/app/src/main/java/com/acrux/next/Joy.java#L41)는 전송 실패, 취소, 응답 시간 초과 등을 한 가지 실패 값으로 돌려준다.

먼저 재설정·패드 열림·직진·회전·점프·도착 중 어디까지 됐는지 구분한다. 같은 기기에서 일반 환경과 Snowy를 비교한다. 길 기록 자체는 지형을 인식하지 않으므로 눈이 직접 중단시켰다는 근거는 없다.

## 투척과 결과

12월 26일 23시 32분에는 미스 증가, 27일 17시 24분에는 Fish 미클릭이 보고됐다. 두 제보 모두 화면이나 횟수가 없어 같은 원인인지 알 수 없다.

1. 같은 기기·빌드·해상도·낚싯대·위치·보정 상태에서 일반 환경과 Snowy를 비교한다. [버튼 후보](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/vision.rs#L149), 저장한 타일, 자동 좌표일 때 패널 표시, [다음 프레임의 재확인과 입력 요청](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/fishing.rs#L1217), Exit 전환을 순서대로 확인한다.
2. 실제로 투척된 판에서 입질과 릴링, 게임 결과와 [앱 집계](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/fishing.rs#L764)를 구분한다. 한 판 테스트는 통계를 바꾸지 않는다. 자동 낚시에서 결과를 확인하지 못한 판은 PC에서는 성공으로 집계되고 Android에서는 성공에 더하지 않는다. 투척 전 미클릭을 릴링 실패에 합산하지 않는다.

## Snowy 감지

[녹색 표시](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/gen/android/app/src/main/java/com/acrux/next/Overlay.kt#L104)는 [감시가 켜진 상태](../../src-tauri/src/biome.rs#L228)를 나타낸다. Snowy를 읽었는지는 알 수 없다. [Android 로그](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/gen/android/app/src/main/java/com/acrux/next/BiomeLog.kt)와 [공통 처리](../../src-tauri/src/biome.rs#L506)에서 시작 시 복원한 기록은 현재 표시만 갱신한다. 실시간 변경 이력과 웹후크 도착 여부는 별도로 확인한다.

## 출발 방향

[스폰 재설정과 대기](../../src-tauri/src/navigation.rs#L191)는 원점을 정한다. 카메라 방향은 자동으로 맞추지 않는다. [입력 기반 경로](../decisions/spawn-tiles.md#출발점과-저장-형식)를 기록할 때와 같은 방향과 속도로 직선을 세 번 재생한 뒤, 방향만 바꾼 대조 실행과 비교한다. PC 과거 사례를 #115에서 새로 발생한 오류로 집계하지 않았다.

## 로컬 대조

Arch Linux에서 알파 `bbb7045`의 코드를 사용했다. 실제 기기의 화면·입력이나 정식판은 시험하지 않았다.

- JVM에서 모의 입력을 [RecordedHand](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/gen/android/app/src/main/java/com/acrux/next/TileWalk.kt#L32)에 전달했다. 패드를 직접 누른 중단은 실패 횟수에 더해지지 않았다. 이후 거부 3회 동안 이동이 기록되지 않았고 성공 직후 횟수는 0이 됐다. 실제 기기의 거부 원인은 미확인이다.
- Android의 `BiomeLog`를 거친 합성 로그를 Rust의 [바이옴 파서](../../src-tauri/src/biome.rs#L648)에 넣었다. 기존 기록 복원, 새 이벤트, 따옴표를 이스케이프한 이벤트 모두 `SNOWY`로 읽혔다. 실제 로그 수신과 알림 전송은 미검증이다.
- 1280×720 합성 화면 중앙에서 [버튼 후보](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/vision.rs#L183)를 검사했다. 검사 영역 1,425픽셀 중 파란색 45픽셀을 고정했을 때 어두운 픽셀 642개에서는 후보가 나왔고 641개에서는 사라졌다. 어두운 픽셀 642개를 고정했을 때 파란색 15개는 통과하고 14개는 통과하지 못했다. 이 실험은 인식 기준인 45%와 1%의 경계만 확인했다.

## 기여 화면 검사

2026년 12월 29일 Arch Linux에서 알파 #115의 Rust 코드(`bbb7045`)로 검사했다. 11월 29일~12월 3일에 기여받은 12개 게시물의 사진 87장은 이번 제보보다 앞선 자료다. 같은 게시물의 비슷한 구도도 포함하므로 사진별 결과를 실제 낚시 성공률로 환산할 수 없다. 원본과 분류표는 로컬에만 보관한다.

화면을 Fish 15장, Exit 12장, Ready 7장, 릴링 3장, 성공 10장, 실패 2장, 기타 38장으로 분류했다. Snowy 표기가 선명한 2장과 일부만 읽히는 7장 중 **Fish가 보이는 장면은 PC 한 장(083)**이다. Snowy 입질·릴링·결과 화면은 없었다.

Windows 제목 표시줄과 작업 표시줄이 보이는 9장은 [게임 창 내부](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/windows.rs#L446)를 추정해 원본의 23행부터 671행까지 사용했다. 전체 화면 대조 9장은 집계에서 제외했다. 크기를 바꾸지 않고 같은 화면을 0.1초 간격으로 최대 4회 전달했다. 투척 대기 상태에서 입력 요청을 반환했는지 확인했으며 실제 클릭은 보내지 않았다.

| 검사 조건 | Fish에서 투척 요청 | 나머지 화면에서 투척 요청 |
| --- | --- | --- |
| 매번 [자동 보정](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/fishing.rs#L849) 시작 | 12/15 | 0/72 |
| 같은 게시물·같은 화면 크기에서 처음 인식한 Fish 또는 Exit의 보정값으로 시작 | 13/15 | 0/70 |

두 번째 조건은 사용자 설정을 모의한 실험이다. 기준 화면 자체도 포함하며 크기가 다른 081과 087에는 적용하지 않았다. 두 차례 실행에서 전체 96건의 출력이 일치했다.

| 화면 | 관찰한 차이 |
| --- | --- |
| 083 · Snowy | 게임 영역 1279×649에서 어두운 픽셀은 1,311개 중 1,101개였다. 새 보정의 [타일 선택](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/vision.rs#L183)은 메이저 35, 마이너 59의 `(551, 506)`을 골랐다. 파란 아래쪽 테두리도 [글자 색 조건](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/vision.rs#L426)에 맞는다. 082의 Exit 보정값으로는 7픽셀 안쪽인 `(551, 499)`을 골랐다. |
| 055 · 일반 | 3120×1440에서 [패널 탐색](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/fishing.rs#L737)이 실패했다. 색상과 마름모 검사를 생략해도 가로세로 비율에 맞는 창 후보가 없었다. 054의 Exit 보정값으로는 `(1289, 1079)`에 투척을 요청했다. |
| 068 · Windy, 069 · 일반 | 밝은 물이 보이는 두 장 모두 패널 모양과 마름모는 검출됐다. [버튼 검사](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/vision.rs#L149)에서 어두운 픽셀은 5,865개 중 각각 968개(16.5%), 175개(3.0%)로 기준 45%에 미달했다. 같은 묶음의 067은 63.2%로 통과했다. 067의 보정값을 써도 두 장에서는 투척 요청이 없었다. |

결과 화면 12장에서 개별 판독 함수를 호출하면 성공·실패 제목은 모두 분류와 일치했다. [닫기 위치 탐색](https://github.com/XxErone2xX/Acrux-app/blob/bbb7045ee9f320807e692191e88a2a56eb95d1ec/src-tauri/src/vision.rs#L332)은 030과 052에서 후보를 반환하지 않았다. 실제로 결과 창이 닫혔는지와 앱 통계는 별도 확인이 필요하다.

다음 실기기 검사에서는 패널을 못 찾은 경우와 테두리로 입력을 요청한 경우를 구분하고, 입력 직후 Exit로 전환되는지 기록한다. 이 자료만으로 제보자의 미클릭 원인, Snowy 미스 증가, Android 길 기록 중 터치 거부를 확정할 수 없다.
