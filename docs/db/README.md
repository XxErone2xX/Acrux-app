---
id: docsdb
type: reference
status: active
authority: source
summary: 설치, 문서와 함수 검색, 변경 기록 갱신 및 검사 명령을 설명한다.
owners: [docs/db/refresh.py, docs/db/vault.py, docs/db/callgraph.py, .github/workflows/docsdb.yml]
tags: [docsdb]
related: [meta-schema]
---

# 문서 DB 사용법

저자: Shebern_Park / Maintainer

원본은 [개발 문서](../README.md)와 저장소의 소스다. 색인은 커밋에 포함하므로 기존 기록을 **조회**할 때는 Python 표준 라이브러리만 있으면 된다. 모든 예시는 저장소 루트에서 실행한다.

## 변경 전에 조사하기

```sh
python3 docs/db/refresh.py --lookup APP-06
python3 docs/db/refresh.py --lookup current-now
python3 docs/db/refresh.py --lookup docs/spec/app.md
python3 docs/db/refresh.py --lookup WP-002
python3 docs/db/refresh.py --lookup blk-f168b7500104
python3 docs/db/refresh.py --map 'src-tauri/src/lib.rs::desktop_update_status' --direction both --depth 1
python3 docs/db/refresh.py --map 'src-tauri/src/updates/install.rs::Release.verify' --direction callers
python3 docs/db/refresh.py --html build/acrux-function-map.html
```

- 기능 ID를 조회하면 명세 위치, 플랫폼별 관련 파일, 인수 조건, 작업과 검증 기록이 나온다. 문서 ID나 경로를 사용하면 근거 파일과 들어오고 나가는 참조를 볼 수 있다.
- 함수는 `경로::함수` 또는 `경로::클래스.메서드`로 찾는다. `calls`는 호출 대상, `callers`는 호출자, `both`는 양쪽이다. 화살표에 표시한 숫자는 호출자 파일의 줄 번호다. 각 함수의 정의는 아래 링크를 연다.
- HTML은 색인을 내장한다. 파일을 브라우저에서 직접 열어 검색하고 함수 이름을 눌러 앞뒤로 이동할 수 있다. [웹용 뷰어](../_meta/function-map.html)는 같은 폴더의 [호출 색인](../_meta/function-map.json)을 읽는다.

### 분석 범위

Rust, TypeScript, JavaScript, Python, Java, Kotlin, Objective-C의 앱·테스트·배포 도구를 분석한다. [분석 대상 경로](callgraph.py)는 코드에 명시한다. Git이 무시하는 파일, 빌드 출력과 자동 생성 파일은 제외한다. Tauri의 문자열 명령과 Rust의 일부 재공개 함수도 연결한다. 같은 파일의 중복 정의는 줄 번호를 붙여 구별하고, 이름만으로 대상을 정할 수 없는 호출은 연결하지 않는다.

Kotlin 파서가 `open()`과 한 줄 클래스 구문을 잘못 해석하면 줄 번호를 유지한 입력으로 다시 분석한다. 이 경우 파일에 `normalized`가 표시된다. `syntax_errors` 표시가 남은 파일은 원문에서 누락된 함수가 있는지 확인한다.

## 처음 갱신할 때

Python 3.12로 가상 환경을 만든다. Windows에서는 `python3` 대신 `py -3.12`, 활성화에는 `build/docsdb/Scripts/Activate.ps1`을 사용할 수 있다.

```sh
python3 -m venv build/docsdb
. build/docsdb/bin/activate
python3 -m pip install -r docs/db/requirements.txt
```

## 변경을 남길 때

1. [현재 상태](../current/now.md)와 [기능별 소스 위치](../mocs/domains.md)에서 영향 범위를 찾는다. 동작이 바뀌면 해당 명세와 [합격 조건](../spec/acceptance.md)을 같이 확인한다.
2. 이후에도 이유를 알아야 하는 결정은 [결정 예시](../decisions/updates.md)처럼 배경과 적용 범위를 적는다. 확인 결과는 [빌드별 기록](../verification/alpha-104.md)과 같은 표로 남긴다. 재현에 쓴 빌드, 환경, 실제 결과, 남은 확인을 구분한다. 외부 채팅 원문, 계정 정보와 비밀값은 기록에서 제외한다.
3. [작업 목록](../tasks/README.md)에 후속 작업과 완료 조건을 적고, 기준 빌드가 바뀌면 현재 상태에서 새 기록으로 연결한다. 문서 머리말과 고정 문단은 [형식 문서](../_meta/schema.md)를 따른다.
4. 아래 명령으로 갱신하고 변경된 Markdown, 코드와 JSON을 함께 검토한다.

```sh
python3 docs/db/refresh.py
python3 docs/db/refresh.py --check
python3 -m unittest discover -s docs/db
```

`--check`는 파일을 쓰지 않고 누락되거나 오래된 색인을 출력한다. 코드의 줄이 바뀌면 호출 맵을 갱신한 뒤 같은 함수 키로 다시 조회한다. 정적 분석이 놓칠 수 있는 동적 호출, 매크로 내부, 런타임 등록은 소스에서 확인한다. 호출 횟수와 실행 시간은 실측 기록을 참조한다.

[DocsDB 검사](../../.github/workflows/docsdb.yml)는 `dev` 푸시와 대상 브랜치가 `dev`인 풀 리퀘스트에서 테스트와 읽기 전용 검사를 실행한다. 문서나 색인만 바뀐 커밋은 앱 배포 대상에 포함되지 않는다.
