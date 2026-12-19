---
id: flow-desktop-update
type: flow
status: active
authority: derived
summary: 시작 시 설치, UI 상태 조회, 실행 중 알림의 연결 지점을 추적한다.
owners: [frontend/desktop.ts, src-tauri/src/lib.rs, src-tauri/src/updates.rs, src-tauri/src/updates/install.rs]
tags: [alpha, updates]
related: [D-001]
---

# PC 알파 업데이트 호출 경로

저자: Shebern_Park / Maintainer

APP-06의 [동작 결정](../decisions/updates.md)을 확인한 뒤 아래 경로를 따라간다. 줄 번호는 [함수 맵](../db/README.md)에서 현재 체크아웃에 맞춰 조회한다.

1. [앱 시작](../../src-tauri/src/lib.rs)에서 `run`이 `updates::forward`로 설치된 새 빌드를 먼저 찾는다. 현재 프로세스에서 시작하면 `updates::start`로 확인을 시작한다.
2. [설치 코드](../../src-tauri/src/updates/install.rs)의 `check`는 `activate`로 기존 다운로드를 확인한다. 배포 정보를 받을 때 `Release::verify`에서 서명을 검증한다.
3. [시작 화면](../../frontend/desktop.ts)의 `startup`은 Tauri 명령 `desktop_update_status`로 진행률을 조회하거나 건너뛰기를 요청한다. Rust 명령은 `updates::status`로 전달한다.
4. 기존 빌드에서 서비스를 시작하면 `resume`이 [알림 감시](../../src-tauri/src/updates.rs)의 `watch`를 호출한다. 실행 중에는 새 빌드 번호를 확인해 알림을 표시한다.

```sh
python3 docs/db/refresh.py --map 'src-tauri/src/lib.rs::desktop_update_status' --direction both
python3 docs/db/refresh.py --map 'src-tauri/src/updates/install.rs::check' --direction calls
```
