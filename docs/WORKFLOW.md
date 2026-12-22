# 개발과 출시

**`main`의 새 커밋 하나마다 릴리즈 하나를 게시한다.** 일상 작업과 검토는 로컬에서 진행하고 `develop`에 모은다. 기능별 PR은 열지 않는다.

| 구분 | 작업 경로 | 결과 |
| --- | --- | --- |
| 일상 개발 | 로컬 작업 → `develop` | 요청 시 개발 브랜치만 게시하고 CI 실행 |
| 정규 출시 | `develop` → `main` | 릴리즈 PR 한 건을 스쿼시 병합하고 자동 게시 |
| 긴급 수정 | `main` → `hotfix/vX.Y.Z` → `main` | 수정만 담은 릴리즈 PR을 스쿼시 병합하고 자동 게시 |

문서와 사이트 변경도 `develop`에서 다음 출시에 포함한다. 출시 전용 복사 브랜치는 만들지 않는다. 정규 PR이 열린 동안 `develop`에 푸시하면 그 내용도 PR에 들어가므로 다음 버전 작업은 로컬에 둔다.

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

## 릴리즈 준비

정규 출시는 `develop`을 그대로 사용한다. 병합 전에 저장소 Settings → General → Pull Requests에서 [Automatically delete head branches](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-the-automatic-deletion-of-branches)를 끈다. 이 설정이 켜져 있거나 확인되지 않으면 도구가 정규 병합을 막는다.

긴급 수정만 아래 명령으로 최신 `origin/main`에서 분리한다. 생성된 워크트리에서 수정하고 검증한다. `develop`의 미출시 작업은 가져오지 않는다. 정규 PR이 진행 중이면 별도 버전의 긴급 수정을 먼저 병합하고 이후 정규 PR을 다시 검토한다.

```sh
python3 tools/agent.py start --hotfix v0.0.3
```

두 경로 모두 루트 `Cargo.toml`의 버전을 `main`과 기존 숫자 태그보다 높이고 `Cargo.lock`까지 갱신해 검토한다. 설치 파일과 링크, 공개 안내 문구도 같은 릴리즈에 맞춘다. 정규 출시는 검증한 `develop`을 게시한다. 핫픽스는 `pr create`가 해당 브랜치를 게시한다.

## 릴리즈 PR과 게시

출시 승인을 받은 후 해당 브랜치에서 실행한다. 예시의 번호, 버전, SHA는 실제 값으로 바꾼다. PR 본문에는 변경 사항과 검증 결과, 남은 위험을 적는다. 관련 공개 이슈가 있으면 연결한다.

```sh
python3 tools/agent.py pr create v0.0.3 --body-file .scratch/release.md
python3 tools/agent.py pr status 123
python3 tools/agent.py pr merge 123 --reviewed <검토한-전체-SHA>
```

1. PR 제목은 `Mogu vX.Y.Z`다. [Release policy](../.github/workflows/release-pr.yml)가 출처, 최신 `main` 포함 여부, 버전 증가, 핫픽스 이력과 업데이트 검증용 공개키 형식을 검사한다. PR에서는 서명용 개인키를 읽지 않는다. 구현자 외 검토자가 최신 커밋을 확인한다.
2. `pr merge`는 리뷰 요청, 두 OS의 Rust CI와 릴리즈 검사, 원격 브랜치 SHA, 앱 버전, 태그와 초안 중복을 확인한다. 스쿼시 병합하면 [Release alpha](../.github/workflows/main-release.yml)가 즉시 시작된다. 직접 푸시나 여러 커밋의 일괄 반영은 금지한다.
3. 병합 후에는 PR의 Rust CI를 반복하지 않는다. 병합된 `main` 커밋으로 macOS와 Windows 설치본을 빌드하고, 두 OS에서 설치 검사를 통과하면 서명 후 GitHub 사전 릴리즈를 게시한다. 태그 대상과 DMG·MSI, 각 설치본의 체크섬과 업데이트 서명까지 여섯 파일을 확인한다. 실패 시 [복구 절차](../packaging/README.md)를 따른다.
4. 매번 `main` 워크트리에서 `git pull --ff-only origin main`을 실행하고 `develop`에서 `git merge --no-edit origin/main`으로 병합한 뒤 다시 검사한다. 핫픽스가 다음 버전에 포함되는지 확인하고 버전 충돌을 해결한다. 다음 개발 브랜치 게시와 출시는 최신 `main` 반영 후에만 가능하다.

## 워크트리 정리

통합과 검증이 끝나면 해당 작업자의 종료와 미반영 변경을 확인한다. 임시 검증 기록은 메인의 무시된 `.scratch/`에 옮기고 재생성할 수 있는 빌드 결과만 정리한다. Orca가 관리하는 워크트리는 Orca에서 정리한다.

- 푸시 전에도 `develop`에서 `python3 tools/agent.py finish --local month-scroll`을 실행한다. 로컬 `develop`에 포함된 작업의 폴더만 제거하며 네트워크에 접속하지 않는다.
- 원격 `develop`에 포함된 뒤 `python3 tools/agent.py finish month-scroll`로 로컬 작업 브랜치까지 정리할 수 있다. 두 방식 모두 미추적·무시 파일, 숨겨진 편집, 잠금, 중복 체크아웃이 있으면 중단한다.
- 핫픽스는 릴리즈와 개발 브랜치 반영을 확인한 뒤 해당 워크트리의 보관할 파일을 옮기고 `git worktree remove <경로>`로 정리한다. 강제 삭제하지 않는다.

기존 훅이 없다면 `git config --local core.hooksPath .githooks`로 선택적 보호를 활성화할 수 있다. 이 설정은 같은 저장소의 모든 워크트리에 적용된다. 훅은 `main` 직접 푸시와 작업 브랜치 게시, `develop` 삭제를 막는다. `python3 -B -m unittest discover -s tools -v`로 임시 저장소와 GitHub 대역을 사용하는 테스트를 실행한다.
