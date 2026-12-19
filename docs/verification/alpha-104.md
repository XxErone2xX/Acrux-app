---
id: verify-alpha-104
type: history
status: historical
authority: historical
summary: 알파 #102부터 #104까지 공개 빌드와 직접 확인한 범위를 구분해 기록한다.
owners: [.github/workflows/alpha.yml]
tags: [alpha, verification]
related: [D-001]
---

# 알파 #102–104 검증 기록

저자: Shebern_Park / Maintainer

2026-12-19 정리. 아래 근거는 각 빌드에 고정한다. 다음 검증은 새 기록에서 빌드 번호, 플랫폼, 확인한 결과와 남은 조건을 함께 적는다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| #102 | APP-06 | 데스크톱과 Android에 실행 중 업데이트 알림을 추가했다. | 실제 기기에서 권한별 알림 표시와 작업 지속 여부 | [406a723](https://github.com/XxErone2xX/Acrux-app/commit/406a72353b63aea4fdffdc0cab0dbae5526034ef) · [빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/50271451281) |
| #103 | APP-01, FISH-02, FISH-03, PS-02 | 조작, 입장 테스트, OCR과 낚시 복구를 수정했다. Rust 79건, 데스크톱 11건, Android 4건을 확인했다. | 실제 게임에서 단축키, 복구와 재시도 | [f5d911c](https://github.com/XxErone2xX/Acrux-app/commit/f5d911c48dcb933734fa98e3018433e99fe6f142) · [빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/50279855034) |
| #104 | APP-06 | Rust 84건과 데스크톱 13건을 확인했다. Linux 임시 프로필에서 낮은 빌드 번호를 부여한 실행기로 배포본을 받아 다시 열고 설정 유지를 확인했다. | Windows·macOS의 기존 아이콘에서 실제 업데이트 전환 | [f168b75](https://github.com/XxErone2xX/Acrux-app/commit/f168b75563d1072d40f7e3919afa361207c754f9) · [빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/50289676997) |

#104의 Windows·macOS 산출물은 빌드와 배포 서명 검증까지 확인했다. [후속 작업](../tasks/README.md)에 실기기 검증 조건을 적었다. 테스트 개수는 당시 확인한 결과다.
