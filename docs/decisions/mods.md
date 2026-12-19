---
id: D-002
type: decision
status: active
authority: source
summary: 알파에서 기존 PC Python 모드를 실행하지 않는 범위를 기록한다.
owners: [src-tauri/src/mods.rs, docs/mods.md]
tags: [alpha, mods]
related: [spec-api, spec-app]
---

# D-002 기존 PC 모드의 호환 범위

저자: Shebern_Park / Maintainer

2026-12-19 기록 · APP-06 · API-01

알파는 정식 PC 앱의 Python 모드·플러그인과 호환되지 않는다. [기존 패키지 작성법](../mods.md)은 정식 PC 앱에 적용한다. 새 기능은 [공통 API 명세](../spec/api.md)에 맞춰 설계한다.

[알파 모드 처리 코드](../../src-tauri/src/mods.rs)의 `parse`는 `apiVersion`이 1인 매니페스트에서 허용된 동작을 읽는다. Python 진입점인 `entry`가 있으면 설치를 거부한다. `declarative_controls_load_and_python_packages_do_not` 테스트에서 구형 패키지와 허용되지 않은 동작을 함께 확인한다.
