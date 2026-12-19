# 개발과 출시

일상 작업은 `develop`에 모은다. 작업 브랜치와 검토 기록은 로컬에 두고, 출시할 때만 `main`을 대상으로 PR을 한 건 연다. 기존 PR과 태그는 유지한다.

## 로컬 작업

저장소 루트에서 Python 3.9 이상과 Git을 사용한다. Windows에서는 `python3` 대신 `py -3`을 쓸 수 있다. 예시의 작업명과 버전은 실제 값으로 바꾼다.

```sh
python3 tools/agent.py context
git status --short --branch
python3 tools/agent.py start month-scroll
```

일반 작업은 `develop`에서 바로 진행한다. 병렬 작업은 위 명령으로 로컬 `develop`의 커밋에서 `task/month-scroll`과 별도 워크트리를 만든다. 기준 브랜치가 로컬에 없으면 `origin/develop`을 가져온다. 이미 작업 중인 디렉터리와 미커밋 파일은 건드리지 않는다. 기존 번호 작업은 `start 17`처럼 지정할 수 있다. 공개 이슈가 없어도 된다.

각 워크트리에서 명세의 검증을 실행하고 경로별로 스테이징한 후 `git diff --cached`를 검토한다. 구현자 외 검토자가 확인한 커밋을 `develop`에서 통합한다.

```sh
git merge --ff-only task/month-scroll
python3 tools/agent.py check
cargo build --workspace --locked
```

병렬 변경으로 빨리 감기 병합이 불가능하면 서로의 변경을 검토하고 일반 병합으로 통합한 뒤 다시 검사한다. `check`는 비공개 경로, Git 변경, 워크플로 테스트와 Rust 검사를 실행한다. GitHub 쓰기나 이슈 조회가 없다.

## 개발 브랜치 게시

사용자가 푸시를 요청한 경우에만 인증된 GitHub CLI(`gh`)와 동일한 GitHub 읽기·쓰기 주소의 `origin`을 사용한다.

```sh
python3 tools/agent.py publish
```

깨끗한 `develop`에서 최신 `origin/main`이 포함되어 있는지 확인하고 검사한 SHA만 `develop`으로 일반 푸시한다. 기능 PR은 만들지 않는다. GitHub Actions가 macOS와 Windows에서 검사한다. 공개 이슈가 필요한 경우에만 `issue list`, `issue create`를 사용한다. 비밀값, 대화, 로컬 기획 자료, 실제 이슈 내용은 공개하지 않는다.

## 출시 PR

출시 승인을 받고 게시한 `develop`에서 실행한다. `mogu-desktop`의 버전과 일치하고 기존 태그와 겹치지 않는 버전을 지정한다. 릴리즈 설명에는 변경 사항과 검증 결과, 남은 위험을 적는다. 관련 공개 이슈가 있으면 본문에서 연결한다.

```sh
python3 tools/agent.py pr create v0.1.0 --body-file .scratch/release.md
python3 tools/agent.py pr status 123
python3 tools/agent.py pr merge 123 --reviewed <검토한-전체-SHA>
```

`pr create`는 `origin/develop`과 같은 커밋만 `release/v0.1.0`으로 보내고 `main` 대상 PR을 연다. 같은 버전의 PR이 열려 있으면 그 브랜치만 갱신한다. 수정이 필요하면 `develop`에서 검증하고 게시한 뒤 같은 명령을 실행한다. 다른 버전의 출시 PR이 열려 있으면 먼저 정리한다.

구현자 외 검토자가 최신 커밋을 확인하고 리뷰 요청과 변경 요청을 해결한다. `pr merge`는 해당 SHA가 게시된 개발 이력에 포함되어 있고 양쪽 OS의 Rust CI와 전체 검사가 통과해야 스쿼시 병합한다. 병합 후 자동 삭제는 임시 출시 브랜치에만 적용된다. 태그와 설치본 게시는 별도 단계다.

병합 후 `main` 워크트리를 `git pull --ff-only origin main`으로 갱신한다. `develop`에서 `git merge --no-edit origin/main`으로 출시 커밋을 반영하고 내용과 검사를 확인한다. 이렇게 하면 기존 개발 이력을 유지하면서 다음 출시 차이를 구분할 수 있다.

## 정리와 보호

`python3 tools/agent.py finish month-scroll`은 작업 커밋이 원격 `develop`에 포함된 경우에만 로컬 작업 브랜치와 워크트리를 정리한다. 미추적·무시 파일이나 숨겨진 편집, 잠금, 중복 체크아웃이 있으면 보존한다. Orca 관리 워크트리는 먼저 담당 에이전트 종료와 로컬 자료 보존을 확인한다.

기존 훅이 없다면 `git config --local core.hooksPath .githooks`로 선택적 보호를 활성화할 수 있다. 이 설정은 같은 저장소의 모든 워크트리에 적용된다. 훅은 `main` 직접 푸시와 로컬 작업 브랜치 게시를 막는다. `python3 -B -m unittest discover -s tools -v`는 임시 저장소와 GitHub 대역으로 절차를 검사한다.
