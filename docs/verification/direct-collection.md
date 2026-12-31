---
id: verify-direct-collection
type: history
status: historical
authority: historical
summary: "알파 #117에서 동의한 이동 결과와 타일 후보를 운영 PC의 전용 수집기로 직접 전달하고 두 SQLite 파일에 저장하는 경로를 확인했다."
owners: [src-tauri/src/trail/learning.rs, src-tauri/src/trail/learning/collection.rs, src-tauri/src/trail/learning/tests.rs, src-tauri/src/lib.rs, frontend/main.ts, frontend/mobile.test.cjs, src/web/app.js, frontend/route-learning.ts, frontend/route-consent.css, frontend/route-learning.test.cjs, server/collector/Dockerfile, server/collector/main.mjs, server/collector/schema.mjs, server/collector/service.mjs, server/collector/store.mjs, server/collector/status.mjs, server/collector/test.mjs, server/collector/check-queue.mjs]
tags: [verification, navigation, tiles, collection]
related: [current-now, D-004, verify-route-learning, spec-acceptance, spec-fishing]
---

# 이동 결과와 타일 후보의 전용 수집기

저자: Shebern_Park / Maintainer

2026년 12월 30일 23시 49분(한국 시간)에 Arch Linux 운영 PC에 연결했다. 알파 #117의 [앱 전송 코드](../../src-tauri/src/trail/learning/collection.rs)와 정식판은 변경하지 않았다. 공개 전에 만든 [웹 저장소 실험](route-learning.md)은 별도 시험 기록이다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| 알파 #117 · 운영 PC | MOVE-01, MOVE-02 | 앱에서 쓰는 두 HTTPS 주소에 합성 자료를 각각 두 번 전송했다. 두 번 모두 1건을 확인했고 각 로컬 파일에 한 건씩 저장됐다. 시험 행만 지웠다. | 실제 테스터의 전송과 기기 대기열 해소 | [운영 확인](#운영-확인) |
| 로컬 dev · Arch Linux | MOVE-01, MOVE-02 | 앱 학습 모듈 검사 17개와 수집기 검사 5개가 통과했다. | 실제 재부팅 이후의 수신 | [저장과 조회](#저장과-조회) |
| #117 이후 로컬 dev | MOVE-01, MOVE-02 | 이전 형식의 미전송 기록을 보존하고 연결 복구 후 중복 없이 자동 전송했다. | 실제 테스터 기기에서 업데이트 후 전송 확인 | [대기열 복구 검사](#대기열-복구-검사) |
| #117 이후 로컬 dev | APP-03, MOVE-01, MOVE-02 | 첫 실행에서 공유와 거절을 저장하고 이전에 허용한 범위를 유지했다. | Windows·macOS와 Android 실기기 | [첫 실행 동의](#첫-실행-동의) |

## 첫 실행 동의

2026년 12월 31일 Arch Linux에서 로컬 개발판을 검사했다. 정식판과 공개 알파 #117에는 이 팝업이 없다. 이번 검사에서는 운영 서버에 데이터를 보내지 않았다.

- 외부 연결을 차단하고 임시 사용자 환경에서 Linux 앱을 실행했다. **공유하기**, **공유 안 함**, Esc를 각각 시험했다. 세 경우 모두 설정 파일에 선택이 남았고 두 번째 실행에는 바로 홈이 열렸다.
- Chromium의 PC·모바일 모의 화면에서 한국어·영어·일본어로 표시되는지, 화면이 좁거나 가로일 때 내용이 잘리는지 확인했다. 뒤로 가기, 설정에서 다시 켜기와 끄기, 저장 실패, #117에서 한 항목만 허용한 경우까지 8개 시나리오가 통과했다.
- UI 빌드와 데스크톱 검사, 프런트엔드 검사 50개가 통과했다. Rust 라이브러리 검사 202개 통과, 기본 제외 5개다. 동의 전 출발한 이동의 제외, 이동 중 철회와 대기열 취소, 기존 설정 복원도 확인했다.

## 대기열 복구 검사

2026년 12월 31일 Arch Linux에서 확인했다. 아래 변경은 알파 개발판에만 적용했다. 공개된 #117은 앱이 시작되거나 재시도 시간이 되면 기기에 남은 동의 기록을 전송한다. 수집기에서 각 기기의 파일을 조회할 수는 없다.

- 한국 시간 01시 33분에 `node server/collector/status.mjs`로 확인한 운영 저장소는 이동 결과 0건, 타일 후보 0묶음이었다. 운영 PC의 앱 설정 폴더에도 이동 기록 파일이 없었다. 테스터 기기에 남은 수량은 알 수 없다.
- #117 형식의 합성 기록으로 결과 64건과 타일 후보 64묶음을 준비했다. 이동을 65번 더 기록하고 파일을 다시 열어도 전송 번호가 유지됐다. 결과 수신과 후보 철회가 서로의 기록을 지우지 않았다. 자동 재시도 간격과 이동 중 전송 보류도 검사했다.
- `node server/collector/check-queue.mjs`로 이 PC 안에서만 열리는 임시 수집기에 앱의 실제 전송 코드를 연결했다. 첫 저장 직후 응답을 유실시켜도 타일 후보는 계속 도착했다. 연결 복구 신호 뒤 두 저장소에 결과 17건과 후보 17묶음이 중복 없이 남았고, 앱을 다시 열었을 때 미전송 건은 없었다. 이 자료는 운영 주소로 보내지 않았다.
- `cargo test --manifest-path src-tauri/Cargo.toml --lib --offline`에서 200개 통과, 기본 제외 5개 중 위 수집기 검사는 별도로 통과했다. UI 빌드와 프런트엔드 검사 48개, 수집기 검사 5개도 통과했다. Chromium에서 PC 1150×765와 모바일 360×760 화면을 모의 실행해 설정창을 열기 전 재연결 알림, 이동 상세 펼치기, 기록 삭제 전 안내와 취소를 확인했다. Android 실기기와 PC 설치판 확인은 [WP-027](../tasks/README.md#작업-목록)에 남겼다.

## 운영 확인

- 기존 공개 도메인과 HTTPS 터널을 유지했다. 운영 PC의 AcruxMacroWeb 저장소에 있는 `compose.override.yaml`과 `deploy/collector.Caddyfile`이 두 경로를 분리한다. [Compose 네트워크](https://docs.docker.com/compose/how-tos/networking/)에서 터널은 `tunnel-entry`에 있는 게이트웨이로 연결된다. [Caddy의 경로별 전달](https://caddyserver.com/docs/caddyfile/directives/reverse_proxy)로 두 주소는 전용 수집기에, 나머지는 기존 웹 앱에 전달한다. 이때 수집기에는 웹 로그인 쿠키와 인증 헤더를 전달하지 않는다. 수집기에는 호스트 공개 포트가 없다.
- `POST /api/route-results`는 목적지 종류와 결과, 실행 통계를 받는다. `POST /api/tile-candidates`는 스폰 기준 두 좌표와 높이 후보를 최대 8개씩 받는다. 공개 #117은 각 항목에 따로 동의한 뒤 시작한 이동에서만 전송한다. [동의와 전송 범위](../decisions/spawn-tiles.md#동의와-전송-범위)에 포함되지 않은 원본 화면, 계정, 채팅, 자유 입력은 수집하지 않는다.
- 기존 도메인의 두 경로에서 GET은 405, 빈 묶음은 400이었다. 실제 앱과 같은 HTTP 식별자로 보낸 합성 자료는 200, 응답은 `{"accepted":1}`이었다. 홈페이지와 기존 접속 통계는 200을 반환했다. 웹 앱 컨테이너가 교체되지 않았음을 확인했다. 웹 앱의 로컬 전용 포트 8787로 직접 보내면 수집기를 거치지 않는다.
- `acrux-web.service`의 자동 시작과 수집기·게이트웨이·터널의 재시작 설정을 확인했다. PC를 재부팅하지는 않았다. 수집기만 새로 반영할 때는 AcruxMacroWeb에서 `docker compose up -d --build --wait --no-deps collector`를 사용한다. 빌드 경로는 인접한 Acrux-app 저장소의 [수집기 Dockerfile](../../server/collector/Dockerfile)이 있는 폴더다.
- 전환 전 운영 웹에는 수집 모듈이 없었다. 이전 기록을 서버에서 복구할 수 없으며, 앱에 동의한 건이 전송 대기 중이라면 기존 재시도 규칙을 따른다.

## 저장과 조회

운영 계정의 `~/.local/share/acrux-collector/` 아래 `route-results.sqlite`와 `tile-candidates.sqlite`에 각각 저장한다. 디렉터리 권한은 0700, 파일 권한은 0600이다. 저장소 루트에서 `node server/collector/status.mjs`를 실행하면 로컬 자료의 건수만 읽는다. 사용자 수나 전체 이동 성공률로 해석할 수 없다.

수집기는 8 KiB 이하의 요청에서 최대 8건을 검사한다. 전송 번호로 중복을 제거하고 같은 번호를 다시 받으면 원래 자료를 보존한다. 한 건이라도 규격에 맞지 않으면 전체 요청을 거부한다. 입력 시각 대신 만료일을 기록하며, 종류별로 최대 90일과 최근 5만 건 중 먼저 도달한 기준으로 지운다. 요청 출처별 처리량 제한은 10분 단위의 임시 키로 메모리에서 처리한다. 출처의 IP 주소를 결과 파일에 넣지 않는다. 공개 제출이라 자료 자체가 실제 게임 결과임을 보장하지 않는다. 검증을 거친 후에만 공통 모델이나 타일에 반영한다.

`node server/collector/test.mjs`로 필드 제한, 결과와 타일 분리, 재시작 후 중복 수신, 저장 실패 시 전체 취소, 처리량 제한과 보관 기한을 검사했다. 운영 이미지와 같은 Node 22와 로컬 Node 26에서 통과했다. `cargo test --manifest-path src-tauri/Cargo.toml --lib trail::learning::tests`로 앱의 독립 동의와 철회, 재전송을 검사했다.
