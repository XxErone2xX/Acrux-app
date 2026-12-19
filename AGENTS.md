# Acrux 개발 기록

저자: Shebern_Park / Maintainer

- 작업을 시작할 때 [현재 상태](docs/current/now.md)와 [기능별 소스 위치](docs/mocs/domains.md)를 확인한다. 정식과 알파의 검증 범위를 구분한다.
- `python3 docs/db/refresh.py --lookup APP-06`처럼 기능 ID로 관련 파일과 합격 기준을 찾는다. 함수의 호출 범위는 `python3 docs/db/refresh.py --map '경로::함수' --direction both`로 확인한다.
- 동작이나 결정이 바뀌면 관련 Markdown을 수정하고 실제로 확인한 환경과 결과를 남긴다. 작성하는 문서의 제목 아래에는 `저자: Shebern_Park / Maintainer`를 표기한다.
- [문서 DB 사용법](docs/db/README.md)에 따라 소스와 기록 변경 후 `python3 docs/db/refresh.py`로 색인을 갱신하고 `python3 docs/db/refresh.py --check`로 검사한다. 생성된 JSON은 원본 변경과 함께 검토한다.
