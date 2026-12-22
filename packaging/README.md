# 설치본 빌드와 확인

## Linear OAuth 기본값

**Settings → Secrets and variables → Actions → Variables**에서 저장소 변수 `MOGU_LINEAR_CLIENT_ID`에 등록한 Linear OAuth 앱의 공개 Client ID를 넣는다. Mogu v0.0.3부터 **Package alpha**는 macOS와 Windows의 릴리즈 컴파일 단계에 이 값을 전달한다. 값이 비어 있으면 사용자가 앱에서 직접 설정할 수 있다. 잘못된 형식이면 빌드를 중단한다. 지원하는 값은 영문·숫자 1~24자(대소문자 구분 없이 `secret` 포함 시 제외) 또는 32자리 16진수다. 변경 시 새 설치본부터 적용되며 기기에 이미 저장한 ID가 우선한다.

[저장소 변수](https://docs.github.com/en/actions/concepts/workflows-and-actions/variables)는 기본적으로 로그에서 마스킹되지 않는다. 빌드 로그 노출을 줄이기 위해 [재사용 워크플로의 secrets 입력](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#jobsjob_idsecretssecret_id)으로 전달한다. 공개 Client ID용 저장소 시크릿은 필요 없다. 값은 배포 파일에서 확인할 수 있고 로그 마스킹도 완전히 보장되지 않는다. 형식만으로 비밀값을 구분할 수 없으므로 Client Secret, 개인 키, 토큰은 절대 입력하지 않는다.

## 자동 게시와 복구

[Release alpha](../.github/workflows/main-release.yml)는 `main`에 릴리즈 PR을 스쿼시 병합할 때마다 푸시된 커밋을 대상으로 실행된다. 정규 출시와 핫픽스에 같은 절차를 적용한다. 버전은 병합 전에 올린다. [개발과 출시](../docs/WORKFLOW.md)에서 브랜치와 PR 규칙을 확인한다.

1. 두 OS의 Rust CI가 성공하면 **Package alpha**에서 공개키를 확인하고 같은 키를 두 OS의 컴파일과 게시 단계에 전달한다. 새 러너에서 설치와 실행을 검증한다.
2. 게시 작업에서만 저장소 쓰기 권한을 사용한다. 검증된 DMG·MSI와 각각의 SHA-256 파일을 받고 이름, 파일 수와 체크섬을 다시 대조한다. 서명 단계만 개인 키를 받아 두 설치본에 `.minisig`를 추가한다.
3. 게시 단계는 공개키로 서명과 신뢰된 주석 `version:X.Y.Z`를 검증한다. 파일 손상·키 불일치·서명 누락은 태그 생성 전에 중단한다. 기존 릴리즈와 초안을 확인하고 푸시된 SHA에 새 버전 태그를 만든 뒤 GitHub 사전 릴리즈로 게시한다.
4. 게시 후 [GitHub 릴리즈 API](https://docs.github.com/en/rest/releases/releases#get-a-release-by-tag-name)에서 여섯 파일의 이름, 업로드 상태와 SHA-256을 다시 대조한다. 앱이 설치본의 SHA-256을 확인할 때 쓰는 값은 API의 `digest`다. 완료 후 태그가 가리키는 커밋을 확인한다. 각 설치본의 서명에 포함된 버전이 태그와 일치하는지 확인한다. 게시가 실패하면 먼저 실행 로그, 해당 태그와 초안 유무를 확인한다. 태그와 초안이 모두 없으면 원래 **Release alpha** 실행을 다시 시도한다. 태그가 생겼거나 초안이 남았다면 자동 재시도는 중단된다. 같은 SHA의 검증된 산출물을 확인한 뒤 해당 버전의 게시를 수동으로 마무리한다. 다른 커밋의 태그나 기존 릴리즈는 변경하지 않는다.

## 수동 설치 검사

1. `tools/smoke.py`와 앱의 `--smoke-test` 지원(#23)을 통합하고 main의 Rust CI 결과를 확인한다. 루트 Cargo.toml의 `workspace.package.version`은 데스크톱이 상속한다. MSI가 구분할 수 있도록 게시할 때마다 세 숫자 중 하나를 올린다(최대 255.255.65535).
2. GitHub Actions → **Package alpha** → **Run workflow**에서 main을 고르고 해당 커밋의 소문자 40자리 SHA를 입력한다. [수동 실행 이벤트](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)의 ref와 SHA가 일치해야 빌드를 시작한다. 빌드 중 main이 바뀌어도 checkout은 실행 시점의 커밋을 사용한다.
3. 두 빌드와 두 새 러너의 설치 검사가 모두 통과한 실행에서만 `verified-<sha>`를 받는다(3일). `transfer-*`는 빌드에서 검증 러너로 보내는 임시 파일이다(1일). 중간 파일 만료 시 전체를 다시 실행한다. 컴파일 캐시, 계정, 설정, 로그와 서명 키는 전달하지 않는다.
4. 압축을 풀고 macOS에서 `shasum -a 256 -c *.sha256`으로 두 파일을 대조한다. Windows에서는 `Get-FileHash -Algorithm SHA256 *.msi,*.dmg` 결과를 각 파일의 `.sha256`과 대조한다. 수동으로 실행한 **Package alpha**는 업데이트 서명, 태그와 릴리즈를 만들지 않는다. 수동 빌드에서만 공개키를 생략할 수 있고 이 경우 자동 업데이트가 비활성화된다.

## 로컬 검사

저장소 루트에서 Python 3.9 이상과 stable Rust를 사용한다. macOS에서는 아래 순서로 디버그 패키지를 확인한다. 릴리즈는 `cargo build --release --locked -p mogu-desktop` 후 패키징 명령에서 `--debug`를 뺀다. 같은 이름의 DMG가 있으면 별도로 보관한 뒤 실행한다.

```sh
python3 tools/agent.py check
# minisign이 설치된 환경에서 임시 키로 서명과 변조 거부를 검사한다.
python3 -B -m unittest discover -s tools -p test_release.py -v
go run github.com/rhysd/actionlint/cmd/actionlint@v1.7.12 .github/workflows/*.yml
cargo build --locked -p mogu-desktop
export TMPDIR="$PWD/.scratch" PYTHONDONTWRITEBYTECODE=1
mkdir -p "$TMPDIR"
python3 packaging/package.py build --debug
python3 packaging/package.py verify --debug
```

- 결과는 `.scratch/debug` 또는 `.scratch/release`에 있다. 버전과 대상 디렉터리는 Cargo metadata로 읽는다. macOS arm64에서는 Xcode 도구, sips와 iconutil로 앱을 구성한다. DMG 체크섬을 확인하고 읽기 전용으로 마운트한 뒤 공백이 있는 임시 경로에 복사하고 분리한다. 실행 전 앱의 Info.plist, ICNS, 0755 권한, 아키텍처와 ad hoc 서명을 다시 검사한다.
- Windows x64에서는 MSVC, PowerShell 7과 WiX 3의 `WIX` 환경 변수가 필요하다. `cargo build --locked -p mogu-desktop` 다음에 `python packaging/package.py build --debug`를 실행한다. AMD64와 버전 정보, candle과 light의 주 버전을 확인한다. EXE의 아이콘 그룹 ID 1에서 해상도별 데이터를 읽어 원본 ICO와 바이트 단위로 대조하고 [LoadImageW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-loadimagew)로 16·32px 아이콘을 각각 불러온다.
- Windows CI는 디버그 MSI의 생성과 설치를 검사한다. 설치 검사는 [GitHub 호스팅 환경](https://docs.github.com/en/actions/reference/workflows-and-actions/variables)의 새 러너에서만 실행한다. Program Files의 대상 폴더와 동일 UpgradeCode의 기존 제품이 모두 없어야 한다. 설치된 EXE를 다시 검사하고 실행 검사 실패 시에도 제거를 시도한다. 설치와 제거 모두 종료 코드 0이 필요하다. 최종 릴리즈 MSI는 별도의 새 러너에서 다시 검증한다.
- [WiX 3 MajorUpgrade](https://docs.firegiant.com/wix3/xsd/wix/majorupgrade/)의 `afterInstallInitialize`로 기존 버전 제거를 설치 트랜잭션 안에 둔다. Windows Installer의 롤백이 활성화되어 있으면 설치 실패 시 기존 버전 제거도 되돌린다. 검사 러너는 설치 전 MSI를 읽기 전용으로 열어 `InstallExecuteSequence`에서 `InstallInitialize < RemoveExistingProducts < InstallFiles` 순서를 확인한다. 실제 이전 버전에서의 교체, 설치 중 실패 복구, 재실행은 별도 VM에서 확인한다.
- 두 OS에서 디버그 설치본과 릴리즈 설치본을 각각 검사한다. 설치된 파일로 `python tools/smoke.py <경로>`를 호출해 오프라인 창 표시와 정상 종료를 두 번 확인한다. macOS 앱의 파일 목록과 Applications 링크, Windows 설치 폴더의 파일 수와 시작 메뉴 바로 가기 생성·제거도 검사한다.
- 새 GitHub 호스팅 러너에서는 사용자 키나 저장된 설정이 없는 상태에서 설치된 앱을 옵션 없이 두 번 더 실행한다. 실행한 프로세스의 일반 창을 찾고 운영체제의 종료 요청을 보낸 뒤 정상 종료를 확인한다. macOS의 로컬 검사는 오프라인으로만 실행한다. 실제 계정의 최초 인증, Finder와 시작 메뉴에서의 아이콘 모양, 다운로드 후 OS 보안 경고는 별도 점검 대상이다.
- 설치본 확인 단계에는 7분, Windows 설치 및 제거에는 각각 120초 제한이 있다. 실패 시 Actions 로그에서 체크섬, 설치 리소스, 오프라인 검사, 일반 실행, 제거 중 어느 단계에서 중단됐는지 확인한다.
- 원본은 [밝은 앱 아이콘](../logo/png/mogu-app-icon-light-1024.png)이다. 변경 시 macOS에서 `python3 packaging/icon.py`로 Windows용 ICO를 다시 만들어 함께 검토한다. macOS의 앱 식별자는 `io.github.mogu-app.mogu`다. 기존 설치와의 연속성을 위해 WiX UpgradeCode와 식별자 변경에 유의한다.

## 제한과 유지보수

macOS 앱은 ad hoc 서명만 적용하며 Developer ID 서명과 공증은 없다. Windows EXE와 MSI에도 배포자 서명이 없다. 다운로드한 설치본은 Gatekeeper 또는 SmartScreen에서 차단되거나 경고가 표시될 수 있다. SHA-256은 파일 손상 검사에 쓰며 배포자의 신원을 보증하지 않는다.

[러너 사양](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)과 [macOS 15](https://github.com/actions/runner-images/blob/main/images/macos/macos-15-Readme.md), [Windows 2025](https://github.com/actions/runner-images/blob/main/images/windows/Windows2025-Readme.md)의 도구 목록을 확인한다. 빌드는 OS별 120분, 검증은 20분으로 제한하며 증분 빌드와 설치본 재압축을 끈다. 액션 갱신 시 [GitHub 보안 지침](https://docs.github.com/en/actions/reference/security/secure-use)에 따라 [checkout](https://github.com/actions/checkout/releases/latest), [upload-artifact](https://github.com/actions/upload-artifact/releases/latest), [download-artifact](https://github.com/actions/download-artifact/releases/latest)의 공식 태그와 커밋을 대조하고 전체 SHA와 버전 주석을 함께 수정한다.
