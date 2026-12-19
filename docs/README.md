---
id: docs-home
type: moc
status: active
authority: derived
summary: 기능, 구현, 결정, 검증 결과를 찾아가는 개발 기록의 시작점이다.
owners: [docs/spec/README.md, docs/current/now.md]
tags: [docsdb]
related: []
---

# Acrux 개발 기록

저자: Shebern_Park / Maintainer

처음 참여한다면 [현재 상태](current/now.md)에서 알파가 어디까지 배포됐고 어떤 검증이 남았는지 확인한다. 코드를 바꾸기 전에는 [기능별 소스 위치](mocs/domains.md)에서 정식판과 알파판의 진입점을 구분한다.

| 찾는 내용 | 먼저 열 문서 | 이어서 볼 근거 |
| --- | --- | --- |
| 기대하는 동작과 합격 조건 | [기능 명세](spec/README.md) | [인수 기준](spec/acceptance.md) |
| 업데이트를 설치하는 시점 | [결정 기록](decisions/updates.md) | [시작과 실행 중의 호출 경로](flows/desktop-update.md) |
| 모드 호환과 개인정보 | [기존 모드의 범위](decisions/mods.md) | [Android 오류 보고 동의](decisions/report-consent.md) |
| 최근에 바뀐 동작 | [빌드별 검증](verification/alpha-104.md) | [남은 작업과 완료 조건](tasks/README.md) |
| 실행 및 패키징 | [알파 개발 안내](next.md) | [정식 PC 모드](mods.md) |
| 기록 작성과 검색 | [문서 DB 사용법](db/README.md) | [형식과 검사 규칙](_meta/schema.md) |

예를 들어 업데이트 창에서 건너뛰기를 눌렀을 때의 동작을 바꾼다면 `APP-06`을 찾는다. 명세에서 설정 유지 조건을 읽고, 호출 맵에서 `desktop_update_status`를 부르는 화면과 설치 코드를 확인한다. 수정 후에는 어떤 빌드와 운영체제에서 설정 유지를 확인했는지 검증 기록에 남긴다.
