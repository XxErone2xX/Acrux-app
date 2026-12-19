---
id: meta-schema
type: reference
status: active
authority: source
summary: 문서 머리말, 문단, 기능과 작업, 정적 호출 맵의 저장 규격이다.
owners: [docs/db/vault.py, docs/db/callgraph.py, docs/db/refresh.py]
tags: [docsdb, schema]
related: [docsdb]
---

# 개발 기록 형식

저자: Shebern_Park / Maintainer

`docs/` 아래 Markdown마다 다음과 같이 머리말과 저자를 쓴다. 경로는 저장소 루트를 기준으로 하고 ID는 파일을 옮겨도 유지한다.

```markdown
---
id: flow-example
type: flow
status: active
authority: derived
summary: 업데이트 화면에서 설치 상태를 확인하는 경로를 설명한다.
owners: [frontend/desktop.ts, src-tauri/src/lib.rs]
tags: [alpha, updates]
related: [D-001]
---

# 업데이트 화면

저자: Shebern_Park / Maintainer
```

| 항목 | 의미 |
| --- | --- |
| `type` | 목차 `moc`, 현재 상태 `current`, 분야 `domain`, 흐름 `flow`, 결정 `decision`, 이력 `history`, 참고 `reference` |
| `status` | `active`, `blocked`, `complete`, `historical`, `deprecated` 중 하나 |
| `authority` | 원본 `source`, 자동 생성 `generated`, 요약 `derived`, 과거 기록 `historical`, 참고 `reference` |
| `summary` | UTF-8로 240바이트 이내인 한 줄 요약 |
| `owners` | 내용의 근거가 있는 저장소 상대 파일 경로 목록 |
| `tags`, `related` | 검색용 표지와 연관 문서 ID의 목록. 비어 있으면 `[]` |

## 원본과 색인

- [문서 색인](vault-index.json)의 `notes`는 본문 링크, `owners`의 문서와 `related`를 합쳐 `outbound`와 역방향 `inbound`에 중복 없이 기록한다. 로컬 파일과 문서의 절 링크를 검사한다.
- [고정 문단](block-index.json)은 별도 참조가 필요한 문단에만 쓴다. [예시](../decisions/updates.md)처럼 `<!-- acrux:block id=blk-012345abcdef revision=1 -->`과 `<!-- /acrux:block -->`을 각각 한 줄에 둔다. 본문의 줄바꿈을 LF로 통일해 SHA-256과 줄 범위를 기록한다. 본문을 바꿀 때는 같은 ID의 revision을 올린다.
- [기능 색인](../db/index.json)의 `requirements`는 `docs/spec/`의 `## APP-01 제목` 같은 기능 제목에서 만든다. 기능을 추가할 때는 [소스 위치 표](../mocs/domains.md)와 [필수 인수 기준](../spec/acceptance.md)에도 ID를 등록한다. `comparison`은 기존 비교표에 기록한 시점에만 해당한다. `decisions`는 결정 문서, `verification`은 `docs/verification/`의 ‘확인한 결과’ 표에서 가져온다.
- [작업 색인](task-index.json)은 [작업 목록](../tasks/README.md)의 `WP-` ID, 기능, 상태, 선행 작업, 시작 조건, 산출물과 완료 조건을 기록한다. 선행 작업이 없으면 `-`를 사용한다. 여러 ID는 쉼표로 구분한다. `complete` 행은 완료한 선행 작업과 검증 문서 링크를 요구한다.
- [함수 맵](function-map.json)은 `files`에 언어와 구문 오류 여부, `functions`에 정의 줄, `calls`에 호출자별 대상과 호출 줄을 담는다. `counts`는 연결한 호출과 대상을 확정하지 못한 호출을 구분한다. 분석 대상과 한계는 [도구 안내](../db/README.md)를 참고한다.
