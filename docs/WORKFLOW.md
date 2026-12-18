# 이슈에서 배포까지

GitHub의 이슈와 마일스톤으로 작업 범위를 정한다. 저장소 루트에서 Python 3.9 이상, Git과 인증한 GitHub CLI(`gh`)를 사용한다. Windows에서는 `python3` 대신 `py -3`도 가능하다. GitHub 작업의 대상은 `origin`의 github.com 저장소다. 읽기와 쓰기 주소가 같아야 한다.

## 작업 시작

```sh
python3 tools/agent.py context
git status --short --branch
python3 tools/agent.py issue list --milestone "01 · 네이티브 앱 기반"
python3 tools/agent.py issue create --title "기능 이름" --milestone "01 · 네이티브 앱 기반" --body-file issue.md
python3 tools/agent.py start 17
```

이슈가 있으면 생성을 건너뛴다. 목록은 기본적으로 열린 이슈 100건까지 표시한다. `--state all`로 닫힌 이슈도 조회한다. 본문은 게시용으로 작성한 UTF-8 파일 또는 표준 입력(`--body-file -`)으로 제공한다. 개인 기획 문서, 대화, 키, 실제 데이터와 로그는 제외한다.

`start`는 열린 이슈를 확인하고 원격 main에서 `issue/17` 브랜치를 만든다. 현재 체크아웃의 미커밋 파일과 로컬 전용 커밋을 그대로 보존한다. 기본 위치는 기본 워크트리 옆의 `<저장소명>-issue-17`이다. `--path`로 위치를 지정할 수 있다. 기존 작업을 재개할 때는 그 워크트리를 사용한다. Orca가 워크트리를 관리한다면 `origin/main`을 기준으로 이름을 `issue-17` 또는 `issue-17-tools`로 만들어도 된다. 사용자 접두어도 허용한다.

## 테스트와 게시

작업 워크트리에서 변경을 경로별로 스테이징하고 `git diff --cached`를 검토한 뒤 커밋한다. 새 PR을 만들 때 게시용 설명에 변경 이유, 검증 결과와 남은 위험을 적는다. 다음 예시에서 번호와 경로는 실제 값으로 바꾼다.

```sh
python3 tools/agent.py check
python3 tools/agent.py pr create --body-file .scratch/pr.md
python3 tools/agent.py pr status
```

- `check`는 비공개 경로, Git 변경, 워크플로 테스트와 Rust 검사를 실행한다. 작업 브랜치에서는 연결할 이슈도 확인한다. 네트워크 없이 검사하려면 `check --offline`을 쓴다. 이 옵션은 GitHub 조회만 생략한다. Rust 의존성은 별도로 준비한다.
- `pr create`는 열린 이슈, 깨끗한 작업 트리와 커밋 차이를 확인하고 검사를 수행한다. 검사한 커밋만 해당 브랜치로 푸시한다. PR 제목은 기본적으로 이슈 제목이며 `--title`로 지정할 수 있다. 본문 끝에 `Closes #17`을 추가한다. 한 PR에서 완료할 보조 이슈는 본문에 별도로 연결한다.
- PR 생성만 실패했다면 상태를 확인하고 같은 명령을 다시 실행한다. 기존 PR이 있으면 이슈 연결을 검사하고 브랜치만 갱신한다. 수정한 커밋을 보낼 때는 `pr create`만 실행해도 된다.
- `pr status 18`은 다른 워크트리에서도 PR 번호로 조회한다. 변경 파일을 검토하고 결함을 수정하여 새 커밋을 보낸 뒤 마지막 커밋을 다시 확인한다.

## 병합 및 정리

```sh
python3 tools/agent.py pr merge 18 --reviewed <검토한-전체-SHA>
```

PR 번호와 실제 검토한 HEAD를 전달한다. 이 명령은 현재 저장소의 main 대상 PR, 열린 이슈 연결, 리뷰 요청과 변경 요청 해소, 충돌 없음, 두 OS의 Rust CI를 포함한 전체 검사 성공을 확인한다. 필수 승인 설정이 없는 저장소에서는 담당자가 별도 코드 리뷰 결과를 확인해야 한다.

검토한 HEAD가 여전히 최신일 때만 GitHub에 스쿼시 병합을 요청한다. PR 제목은 main에 남을 한 커밋의 변경 내용을 요약한다. 병합 후 원격 작업 브랜치는 GitHub 저장소의 자동 삭제 설정으로 정리한다. 기존 이력과 버전별 릴리즈 태그는 유지한다.

1. PR 병합과 이슈 종료를 확인한 뒤 기본 워크트리에 로컬 작업이 없을 때 `git pull --ff-only origin main`으로 갱신한다.
2. 작업 워크트리의 미커밋 변경, 미추적 파일과 Git이 무시하는 파일을 확인한다. 필요한 자료는 따로 보존한다. Orca 관리 워크트리는 에이전트 종료를 확인하고 Orca에서 워크트리를 먼저 정리한다.
3. 기본 워크트리에서 `python3 tools/agent.py finish 18`로 일반 Git 워크트리와 남은 로컬 브랜치를 정리한다. 도구는 PR의 병합 결과가 최신 `origin/main`에 포함됐는지, 로컬 브랜치 끝이 병합 당시 PR의 HEAD와 같은지 각각 확인한다. 이 방식은 이전 일반 병합과 스쿼시 병합을 모두 지원한다. 후속 커밋, 미반영 파일, 잠금 또는 중복 체크아웃이 있으면 정리를 중단한다.

브랜치 이름은 대소문자까지 일치해야 한다. `git status`가 변경을 표시하지 않아도 `assume-unchanged` 또는 `skip-worktree`가 설정된 파일이 있으면 워크트리를 보존한다. 작업 워크트리에서 `git ls-files -v`를 실행해 첫 글자가 소문자이거나 `S`인 항목을 확인한다.

## main 직접 푸시 방지

저장소에서 훅 설정을 조회한 뒤 기존 훅이 없는 경우에만 선택적으로 활성화한다. 설정은 같은 저장소의 다른 워크트리에도 적용되므로 각 브랜치에 훅 파일이 있어야 한다.

```sh
git config --get core.hooksPath
git config --local core.hooksPath .githooks
```

로컬 훅은 원격 main에 대한 생성, 갱신과 삭제를 거부한다. 직접 설정한 값을 해제할 때는 `git config --local --unset core.hooksPath`를 쓴다. 모든 클론에서 보호하려면 GitHub에서 지원하는 경우 main Ruleset에 PR과 두 OS 검사를 요구한다. 도구는 저장소 설정과 요금제를 변경하지 않는다.

## 개발 도구 자체 검사

`python3 -B -m unittest discover -s tools -v`는 임시 로컬 저장소와 GitHub 대역으로 브랜치 생성, 기존 파일 보존, 게시와 병합·정리 조건을 검사한다. CI는 macOS와 Windows에서 같은 테스트를 실행한다.
