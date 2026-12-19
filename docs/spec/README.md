---
id: spec-home
type: moc
status: active
authority: derived
summary: 정식과 알파의 명세 기준 시점과 분야별 문서를 안내한다.
owners: [docs/spec/acceptance.md]
tags: [spec]
related: [domains]
---

# Acrux 매크로 기능 명세

저자: Shebern_Park / Maintainer

Acrux는 Roblox의 Sol’s RNG에서 지정한 화면과 게임 로그를 읽어 낚시, 이동, 판매, 아이템 사용과 기타 매크로 기능을 실행한다. 이 문서는 사용자가 기능을 켰을 때 어떤 일이 일어나고, 어떤 조건에서 입력·저장·알림이 발생하는지 정의한다.

이 작업에서 작성하거나 수정하는 모든 문서는 제목 아래에 같은 저자 표기를 사용한다.

[개발 기록](../README.md)에서 최신 검증 결과와 남은 작업을 찾을 수 있다.

## 읽는 순서

| 문서 | 다루는 기능 |
| --- | --- |
| [내장 기능과 모드의 공통 API](api.md) | 화면 관측, 세그멘테이션, 타일 타게팅, DUA 실행·보정, 이벤트, 모더용 키 발급, TypeScript UI 확장 |
| [앱과 공통 동작](app.md) | 시작·정지, 화면 권한, 보정, 입력 충돌, 상태와 설정, 설치·업데이트 |
| [낚시·이동·판매](fishing.md) | 자동 보정, 한 판의 흐름, 경로 기록, 판매, 복구, 디버깅 |
| [아이템과 PC 자동화](automation.md) | 오토 아이템, 레어 바이옴 팝핑, 블러드 레인, 상인 구매, 제작, 메모리 매치 |
| [바이옴·Discord·서버 복귀](connections.md) | 로그 감시, 웹후크, 계정 연결, 서버 체크, Play 자동 입장 |
| [인수 기준과 결정 사항](acceptance.md) | 기능별 합격 조건, 정식과 알파 간 차이, 구현 전 확정할 항목 |

## 범위

- 제품 동작의 기준은 정식 `main` [`160a7ca`](https://github.com/XxErone2xX/Acrux-app/tree/160a7ca)이다. Windows V3.3.9와 Android V1.8.7의 동작을 참고했다.
- 구현 상태의 비교 기준은 알파 `dev` [`8ea92cb`](https://github.com/XxErone2xX/Acrux-app/tree/8ea92cb)이다. 빌드와 패키지 현황은 [알파 개발 문서](../next.md)를 참고한다.
- 본문에서 **공통**은 Windows·Android 양쪽의 동작이다. 한쪽에만 해당하는 조건에는 플랫폼 이름을 붙인다. dev 재구현의 지원 목표에는 iOS와 Linux 데스크톱(RHEL, Debian, Arch Linux)이 포함된다. 플랫폼별 검증 범위는 [앱 명세](app.md)에 둔다. macOS는 알파의 지원 범위를 따르며 기존 정식판과의 기능 동등성은 Windows와 Android에서 판단한다.
- 기능별 완료 기준은 [인수 기준](acceptance.md)에 둔다. 정식과 알파에서 다른 동작이나 확인되지 않은 정책은 해당 표에서 추적한다.
- Discord 봇은 앱 연결·조회·서버 명령에 필요한 동작만 포함한다. 정식 PC 모드 개발 방법은 [모드·플러그인 문서](../mods.md)에, dev 재구현의 공통 API 요구사항은 [API 명세](api.md)에 있다.

## 기능 지도

| 기능 | Windows 정식 | Android 정식 |
| --- | --- | --- |
| 낚시·이동·판매, 바이옴 감시, Discord 연결 및 서버 체크 | 지원 | 지원 |
| 오토 아이템 사용 | 지원 | V1.8.6부터 지원 |
| 레어 바이옴 자동 팝핑, 블러드 레인, 상인 구매, 포션 제작, 메모리 매치 | 지원 | 해당 없음 |
| 모드·플러그인, Play·Click to skip 자동 입장 | 지원 | 해당 없음 |
| 떠 있는 조작 창, 화면 위 디버깅, 매크로 중 방해 금지 | 해당 없음 | 지원 |

[설치와 다운로드](../../README.md) · [정식 PC 릴리스 노트](https://github.com/XxErone2xX/Acrux-app/blob/160a7ca/RELEASE_NOTES.md) · [정식 Android 릴리스 노트](https://github.com/XxErone2xX/Acrux-app/blob/160a7ca/android/RELEASE_NOTES.md)
