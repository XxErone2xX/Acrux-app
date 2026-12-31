# 정식 PC 앱의 로그와 업데이트 보호

저자: Shebern_Park / Maintainer

2026년 12월 30일 [정식 v3.3.15](https://github.com/XxErone2xX/Acrux-app/releases/tag/v3.3.15) 소스 `71e8ac4`을 기준으로 확인했다. 12월 31일 정식 PC v3.3.16 배포를 위해 실행기는 11에서 12로 올리고 런타임은 4로 유지했다.

## 진단 정보

[표시용 문자열 처리](../src/core.py)는 웹 주소, Roblox 이동 링크, 인증 헤더와 토큰 등 이름이 있는 민감한 값을 가린다. 값에 공백이 포함될 수 있으므로 민감한 항목부터 그 줄의 끝까지 숨긴다. [앱](../src/app.py)은 최근 로그와 상태 표시, 오류 파일, Discord에 전달할 로그와 작업 문구에 같은 규칙을 적용한다. 복귀 동작에는 원래 목적지를 전달한다.

새로 기록할 텍스트에 적용한다. 기존 파일을 삭제하거나 설정에 저장하는 값을 바꾸지 않는다. 화면 이미지나 식별 표시가 없는 임의 문자열은 이 처리가 가리지 않는다. 기준은 [OWASP의 로그 제외 항목](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html#data-to-exclude)을 참조했다.

## 설치 파일

[실행기](../launcher/launcher.py)는 정식 태그에서 공식 저장소의 파일 주소를 만들고 배포 정보의 버전과 대조한다. 요청과 리디렉션에 GitHub 배포용 HTTPS 주소만 허용한다. 배포 정보는 1 MiB, 다운로드는 파일당 256 MiB까지 읽고 SHA-256을 확인한다. 기존 인증서와 호스트 이름 확인을 유지한다. 업데이트 확인이 실패해도 설치된 앱은 유지한다.

## 검증

Arch Linux에서 Python 3.14로 기존 검사 35개와 추가 검사 8개가 통과했다. 배포 설정과 같은 `truststore 0.10.5`와 `certifi 2026.11.20`을 사용했다. 합성 메시지와 임시 파일로 [로그 보호](../tests/test_diagnostic_privacy.py)를 확인했고, 로컬 HTTPS 서버로 [인증서 및 배포 조건](../tests/test_launcher_tls.py)을 검사했다.

수정한 실행기가 받은 공개 `Acrux.exe` 12,982,493바이트, `app.zip` 5,079,938바이트, `runtime.zip` 89,819,151바이트의 SHA-256이 모두 같은 릴리스의 `release.json`과 일치했다. Windows의 Python 3.11 패키징과 실제 실행기 교체는 확인 전이다.
