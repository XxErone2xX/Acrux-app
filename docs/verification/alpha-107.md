---
id: verify-alpha-107
type: history
status: historical
authority: historical
summary: 알파 #107에서 스폰 기반 타일 이동과 해상도별 목적지 계산을 확인한 범위를 기록한다.
owners: [.github/workflows/alpha.yml, src-tauri/src/trail.rs, src-tauri/src/navigation.rs, frontend/desktop.test.cjs]
tags: [alpha, verification, navigation]
related: [D-004, feedback-alpha-2026-12-19, tasks]
---

# 알파 #107 스폰 이동 검증

저자: Shebern_Park / Maintainer

2026-12-19 · MOVE-01, APP-02, APP-05 · [e29a9c1](https://github.com/XxErone2xX/Acrux-app/commit/e29a9c1de6437372ff7059daf1c2d2d5335a1c22)

## 배포 확인

[알파 #107 빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/50443507220)의 7개 작업이 모두 통과했다. [커밋별 배포본](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-e29a9c1de6437372ff7059daf1c2d2d5335a1c22)이 공개된 뒤 Windows EXE, Android APK, macOS 통합 ZIP, Linux x86_64의 DEB·RPM·tar.gz와 소스 묶음, 체크섬 파일이 모두 올라와 있는지 확인했다.

최신 알파의 `Acrux-Alpha.exe.version`, `Acrux-Alpha.apk.version`, `Acrux-Desktop.version`을 내려받아 세 파일에서 모두 빌드 번호 107과 동일한 커밋 `e29a9c1`을 확인했다. 기기별 업데이트 설치와 게임 입력은 별도로 검증한다.

## 확인한 결과

| 빌드 | 관련 기능 | 확인한 내용 | 남은 확인 | 근거 |
| --- | --- | --- | --- | --- |
| #107 · Linux | MOVE-01, APP-02 | Rust 단위 테스트 87개 통과. 스폰 확인 전과 화면을 받지 못한 상태에서 방향 입력이 차단됐다. 판매 후 복귀도 재설정과 지형 대조를 거쳤다. | 실제 탑뷰에서 지형을 다시 찾는지 확인 | [타일 탐색](../../src-tauri/src/trail.rs) · [이동 제어](../../src-tauri/src/navigation.rs) |
| #107 · PC | MOVE-01, APP-02 | 화면 빌드와 테스트 15개 통과. 이전 경로의 이동 버튼을 비활성화하고 재지정 안내를 표시했다. 새 기록은 도착 버튼으로 저장할 수 있었다. | 플랫폼별 포커스와 실제 입력 전달 | [데스크톱 화면 테스트](../../frontend/desktop.test.cjs) |
| #107 · Android | MOVE-01, APP-05 | arm64 Rust 검사와 Kotlin·Java 컴파일 성공. Android 단위 테스트 4개 통과. | 조작 창·점프·이동, 취소 후 손 떼기 | [빌드](https://github.com/XxErone2xX/Acrux-app/actions/runs/50443507220) |
| #107 · 배포 | APP-06 | 4개 플랫폼 배포 파일과 3개 버전 표시 확인. DocsDB 단위 테스트 13개와 색인 검사 통과. | 기기별 설치와 재실행 | [배포본](https://github.com/XxErone2xX/Acrux-app/releases/tag/alpha-e29a9c1de6437372ff7059daf1c2d2d5335a1c22) · [DocsDB](https://github.com/XxErone2xX/Acrux-app/actions/runs/50443507241) |

[D-004](../decisions/spawn-tiles.md)에 해상도별 회귀 검사와 스폰 판정 조건을 기록했다. 통합 확인에는 임시 합성 화면을 썼다. 1024×768에서 스폰보다 오른쪽으로 96픽셀 떨어진 바닥을 선택해 경로를 저장하고 다시 읽었다. 오른쪽으로 32픽셀씩 이동한 장면을 공급했을 때 Rust가 PC의 D 키와 Android의 오른쪽 조이스틱 입력을 각각 세 번 요청했다. 두 경우 모두 첫 이동 후보는 메이저 29, 마이너 2, 게임 좌표 (536, 392)였다. 이후 목적지 확인과 낚시 재개 신호까지 도달했다.

## 기기에서 남은 확인

- **WP-008**  도감 좌표가 비어 있는 상태로 스폰에서 시작한다. 낚시·판매·복귀와 PC의 제작·메모리 매치에서 재설정 뒤 실제 카메라 방향, 첫 타일과 목적지를 대조한다. 스폰이 보이지 않을 때 움직이지 않는지도 확인한다.
- **WP-009**  Android에서 목적지 선택과 수동 이동을 각각 확인한다. 가상 패드와 조작 창이 겹칠 때 방향·점프 입력, 취소와 복구를 확인한다.
- 실제 Roblox에서 완주, 턱 높이와 다리 위아래의 구별, 조명과 줌이 다른 화면에서의 인식률은 측정하지 않았다.
