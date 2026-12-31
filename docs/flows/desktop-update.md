---
id: flow-desktop-update
type: flow
status: active
authority: derived
summary: 시작 시 설치, UI 상태 조회, 실행 중 알림의 연결 지점을 추적한다.
owners: [frontend/desktop.ts, src-tauri/src/lib.rs, src-tauri/src/background.rs, src-tauri/src/updates.rs, src-tauri/src/updates/install.rs]
tags: [alpha, updates]
related: [D-001]
---

# PC 알파 업데이트 호출 경로

저자: Shebern_Park / Maintainer

APP-06의 [동작 결정](../decisions/updates.md)을 확인한 뒤 아래 경로를 따라간다. 줄 번호는 [함수 맵](../db/README.md)에서 현재 체크아웃에 맞춰 조회한다.

1. [앱 시작](../../src-tauri/src/lib.rs)에서 `run`이 `updates::forward`로 설치된 새 빌드를 먼저 찾는다. 현재 프로세스에서 시작하면 `updates::start`로 확인을 시작한다.
2. [설치 코드](../../src-tauri/src/updates/install.rs)의 `check`는 새 프로세스에서 `activate`로 설치를 확정한다. 배포 정보 요청이 연결 오류로 실패하면 한 번 재시도한다. `Release::verify`로 서명을 검증한 뒤 `stage_update`로 새 파일을 준비한다. 대상 경로가 이미 있으면 `retry_handoff`가 서명된 배포 정보와 실행 파일을 다시 대조한다. 이전 실행이 인계 파일을 남겼다면 잠금을 얻고 재시도 표시를 한 번만 만든다.
3. [시작 화면](../../frontend/desktop.ts)의 `startup`은 Tauri 명령 `desktop_update_status`로 진행률을 조회하거나 건너뛰기를 요청한다. Rust 명령은 `updates::status`로 전달한다. 준비가 끝나면 `openDesktop`에서 `addSessionActions`로 홈 버튼을 먼저 만든다. [화면 스크립트](../../src/web/app.js)가 첫 상태를 요청하기 전에 완료해야 한다.
4. `resume`이 시작 결과를 [알림 감시](../../src-tauri/src/updates.rs)의 `watch`로 넘긴다. [창 복귀](../../src-tauri/src/background.rs)의 `dispatch`와 홈의 **업데이트 확인**은 `refresh`로 같은 감시 작업을 깨운다. `Report::finish`는 서버 확인 실패와 새 버전을 구분한다. `Runtime::status`에서 이 정보를 받아 `showUpdate`가 버튼과 알림을 갱신한다.
5. **재시작 후 업데이트**를 누르면 `requestClose`가 예약된 설정 저장을 마친다. `desktop_window`의 `Update` 요청은 `exit_session`에서 설치 가능 여부와 `update_idle`을 검사한다. 통과하면 앱을 재시작해 1단계부터 진행한다. 알림에 쓰인 버전 파일로 설치를 승인하지 않는다.

```sh
python3 docs/db/refresh.py --map 'src-tauri/src/lib.rs::desktop_update_status' --direction both
python3 docs/db/refresh.py --map 'src-tauri/src/updates/install.rs::check' --direction calls
```
