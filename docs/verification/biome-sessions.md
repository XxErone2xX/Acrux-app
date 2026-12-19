---
id: verify-biome-sessions
type: history
status: historical
authority: historical
summary: 서버 이탈 뒤 보류 알림과 복원 기록의 재발송을 막는 검사와 Android 로그 감시의 검증 범위를 기록한다.
owners: [src-tauri/src/biome.rs, src-tauri/gen/android/app/src/main/java/com/acrux/next/LogService.kt, src-tauri/gen/android/app/src/main/java/com/acrux/next/BiomeLog.kt, src-tauri/gen/android/app/src/test/java/com/acrux/next/BiomeLogTest.kt]
tags: [alpha, verification, biome]
related: [feedback-alpha-107, tasks, spec-connections]
---

# 바이옴 알림과 서버 전환 검증

저자: Shebern_Park / Maintainer

2026-12-19 · [#107 조사](alpha-107-feedback.md#바이옴-알림과-재연결)에서 확인한 WP-005를 합성 로그로 재검사했다. 실제 Discord 발송은 0건이다.

## 배포와 추가 검증

[알파 #108 빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/50454163962)의 7개 작업과 문서 검사가 통과했다. [커밋별 배포본](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-b959ceef0656fe6233d5abff84ba2cf607dafebe)의 7개 파일, 체크섬 목록과 Windows·Android·데스크톱 공통 업데이트 표식을 확인했다. 세 표식은 모두 `108 b959cee…`였다. 데스크톱용 업데이트 정보 3개의 서명과 Linux 실행 파일의 체크섬을 검증했다.

#109 소스의 동일한 발송 함수로 로컬 서버를 이용한 추가 검사를 했다. 임시 테스트에서 DREAMSPACE 알림 전송 요청에 서버가 `429`와 `Retry-After 0.5`를 반환하게 했다. 같은 세션에서는 한 번 재시도해 성공했다. 첫 응답 직후 서버 이탈, 다른 서버 접속, 알림 껐다 켜기, 감시 중단을 각각 적용하자 재시도는 모두 0건이었다. 모든 요청은 루프백에서 처리했고 Discord로 전송하지 않았다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| #108 · Linux | BIO-01, BIO-02 | 59초까지 보류, 60초에 시작 1건을 확인했다. 서버 이탈과 교체, 계정 변경, 감시 종료, 알림 껐다 켜기 이후 이전 멘션은 0건이었다. | 실제 로그에서 계정 확인과 서버 전환 순서 | [상태와 회귀 검사](../../src-tauri/src/biome.rs) |
| #108 · Android | BIO-01, BIO-02 | 로그의 마지막 접속 경계와 그 뒤의 바이옴만 복원했다. 새 접속 이전의 기록과 복원 시각의 중복 이벤트를 걸렀다. | 실기기에서 장시간 감시와 무선 연결 복구 확인 | [로그 경계 검사](../../src-tauri/gen/android/app/src/test/java/com/acrux/next/BiomeLogTest.kt) |

- Rust 단위 테스트 93개, Android 단위 테스트 7개, PC 화면 테스트 15개가 통과했다. Android arm64 Rust 검사와 Kotlin·Java 컴파일, TypeScript 빌드를 확인했다.
- 알림 발송 대기열과 재시도는 전송 직전까지 유효한 세션인지 확인한다. 이미 외부로 보낸 요청은 취소할 수 없다. 회귀 검사에 세션 취소를 넣고, 로컬 서버로 재시도 직전의 취소도 별도로 확인했다.
- 복원 로그는 화면 표시만 갱신한다. 실제 접속 종료 뒤에는 새 접속 기록을 기다린다. Android는 파일을 바꿀 때 과거 줄을 다시 읽지 않는다. 앱의 항목별 저장은 동시에 열린 조작 창의 켜짐 상태를 유지한다.
- 기기에서는 로그 경로와 이벤트의 상대 시각을 대조한다. 제보 기기에서 스위치가 바뀐 원인은 미확정이다.
