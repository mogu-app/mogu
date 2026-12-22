# Mogu 기술 설계

v0.0.6 기준 · [화면 계약](../specs/SCREENS.md) · [시각 규격](../../DESIGN.md) · [검증 예제](contracts.rs)

데스크톱 앱이 Linear에서 달력에 보이는 주를 조회하고 월간 그리드를 직접 그린다. 마감일이 없는 이슈는 날짜 패널에서 별도로 읽는다. 필터는 두 목록의 결과에 기기에서 적용한다. 이슈 생성·상태 변경·마감일 지정 및 이동과 직전 마감일 변경 취소는 편집 권한이 있는 연결에서 사용자가 직접 실행한다.

## 앱 업데이트

공식 설치본을 실행하면 `mogu-desktop`의 [업데이트 모듈](../../crates/mogu-desktop/src/updates.rs)이 공개 GitHub 릴리즈를 확인한다. [파일 선택](../../crates/mogu-desktop/src/updates/source.rs)은 운영체제, CPU와 버전을 기준으로 한다. 다운로드와 서명 검증, 설치는 `gpui-updater-pre`가 담당한다. 이 과정에서 Linear 인증 정보나 이슈를 전송하지 않는다. [앱 업데이트 명세](../specs/AUTO_UPDATE.md)에 운영체제별 적용 시점과 재시작 조건을 정리했다.

## 개발 빌드 실행

저장소 루트에서 Rust 2024를 지원하는 stable 툴체인과 rustfmt, Clippy를 사용한다. macOS에서는 Xcode Command Line Tools가 필요하다. Windows의 초기 대상은 MSVC다.

```sh
cargo build --workspace --locked
cargo run --locked --bin mogu
python3 tools/agent.py check
```

Windows에서는 마지막 명령에 `py -3`을 사용할 수 있다. macOS에서 rustup만 경로에 잡힌 경우 현재 셸에서 `export PATH="$(dirname "$(rustup which cargo)"):$PATH"`를 먼저 실행한다. 공통 검사는 Cargo가 없으면 rustup에서 설치 경로를 찾는다.

빌드 후 `python3 tools/smoke.py`로 실제 창을 검사한다. 설치본이나 사용자 지정 빌드 경로는 실행 파일을 인자로 지정한다. 매번 빈 임시 디렉터리에서 `--smoke-test`로 실행한다. 첫 프레임을 확인한 뒤 가상 데이터로 한국어·영어와 라이트·다크의 네 조합에서 월간 달력, 초과 목록, 상세, 통신 오류, 연도 경계와 빈 달을 그린다. 창이 가려져도 다음 장면을 검사할 수 있게 GPUI의 배치와 그리기를 직접 호출한다. 첫 프레임 및 전체 검사 완료 파일 누락, 비정상 종료 또는 45초 초과 시 실패한다. 두 번 연속 통과해야 한다.

검사 모드와 개발 빌드의 `--demo`는 실제 계정을 로드하지 않으며 키 입력 제출, 설정 저장과 외부 링크 실행을 막는다. 자격 증명 검사는 개발 빌드의 별도 옵션으로 임시 항목만 사용한다. 스크립트의 시간은 전체 과정에 걸린 시간이다. `cargo test -p mogu-desktop --locked acceptance::dense_and_empty_months -- --nocapture`는 GPUI 테스트 창에서 초기 렌더링과 1,240건이 있는 달에서 빈 달로 이동하는 시간을 따로 출력한다. 배율과 한글 조합은 GPUI의 배율 이벤트와 입력 인터페이스로 검증한다. OS 입력기와 화면 읽기 프로그램을 사용한 직접 검사는 별도다.

일반 실행에서는 `preferences.lock`을 종료까지 유지해 여러 프로세스가 같은 설정 파일을 덮어쓰지 않도록 한다. [워크스페이스 전환](../specs/WORKSPACES.md)은 기기 설정에 저장한 번호로 각 OS의 OAuth 항목을 열고 사용자와 워크스페이스 ID를 검증한다. 기존 경로는 0번으로 유지한다. 새 연결은 승인 직전에 번호를 기록해 앱이 종료되어도 다시 확인할 수 있다.

활성 연결에서 연결 해제가 중단된 기록이 있으면 인증 정보를 읽기 전에 해제 재시도를 안내한다. 저장된 연결이 없으면 [첫 연결](../LINEAR.md)에서 브라우저 OAuth로 조회와 편집을 함께 요청한다. 개인 키는 고급 설정에서만 입력하며 조회에 쓴다. 인증 정보는 OS 보안 저장소에 저장하고 실패 시 재시도를 안내한다.

연결 해제를 확정하면 앱의 설정 폴더에 0번은 `disconnect.pending`, 추가 연결은 `disconnect-{번호}.pending` 파일을 만든다. 이전 조회 세대를 무효화하고 OS 항목이 사라졌는지 다시 확인한다. 키 삭제와 필터 저장을 모두 확인하면 표시 파일을 지운다. 앱 종료 시 OS 작업을 기다릴 수 있는 시간이 짧으므로 다음 실행에서 이 파일을 확인한다. 저장소에 표시를 만들지 못하면 키 삭제를 시도하고 연결 해제 실패를 알린다. 로컬 디스크와 키 저장소가 동시에 실패하면 다음 실행의 자동 연결 차단을 보장할 수 없다.

디버그 빌드에서 `cargo run --locked --bin mogu -- --demo`를 실행하면 네트워크, 저장된 키와 실제 설정 파일을 사용하지 않고 가상 워크스페이스의 2026년 12월을 연다. 내 이슈와 전체 이슈를 전환하고 월을 오가며 집계와 앞뒤 달을 확인할 수 있다. 배포 빌드에서는 `--demo`를 거부한다. 설치본의 자동 달력 검사에는 가상 데이터만 사용한다.

`--smoke-test`는 계정 조회와 네트워크 요청을 건너뛴다. CI에서는 디버그 빌드에 한해 `python tools/smoke.py --probe-credentials`로 별도 임시 항목의 생성·읽기·삭제를 시험한다. 실사용 항목을 조회하지 않는다. HTTP 본문과 인증 정보가 노출될 수 있으므로 전송 계층의 원시 바이트 추적 로그를 활성화하지 않는다.

## 지속적 통합

[Rust CI](../../.github/workflows/ci.yml)는 `develop` 푸시, `main` 대상 PR과 수동 실행 시 macOS와 Windows에서 각각 동작한다. `main` 푸시에서는 [Release alpha](../../.github/workflows/main-release.yml)가 같은 검사를 호출하고 성공한 커밋의 설치본을 검증해 게시한다. 한쪽 검사가 실패해도 다른 쪽은 계속 실행한다. Rust stable과 잠금 파일을 사용하며 Linear 자격 증명은 필요 없다.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
```

GPUI 테스트는 테스트 창에서 실행한다. 실제 OS 창의 글꼴 대체와 배율, 키보드 및 스크린 리더 동작은 별도로 확인한다.

## 코드 경계

[Cargo 워크스페이스](../../Cargo.toml)는 여섯 크레이트와 실행 파일 하나(`mogu`)로 구성한다. Linear 클라이언트는 기기에서 직접 본인과 워크스페이스를 확인하며 GPUI의 백그라운드 실행기에서 호출한다.

| 단위 | 소유하는 타입과 동작 | 의존 방향 |
| --- | --- | --- |
| mogu-calendar | 달력 날짜, 월, 시작·끝 포함 범위, 칸별 수용량, 패널 배치 | chrono와 표준 라이브러리만. 이슈와 UI를 모른다. |
| mogu-core | 사용자·이슈·필터, 월간 조회 상태와 정렬 | calendar, serde |
| mogu-oauth | 브라우저 승인, PKCE, 토큰 갱신·폐기와 보안 저장소 인터페이스 | HTTP·JSON 어댑터 |
| mogu-linear | 월간·미지정 조회, 편집 권한 검증과 이슈 변경, 응답 검증과 페이지 순회 | calendar, core, oauth, HTTP·JSON 어댑터 |
| mogu-platform | 자격 증명, 설정 파일, 현지 날짜, 브라우저·링크 열기 | core, oauth, OS별 어댑터 |
| mogu-desktop | 실행 진입점, GPUI 상태, 선택 복원과 포커스, 패널과 7열 렌더링 | 위 다섯 단위, GPUI Kit |

GPUI Kit 하나를 UI 진입점으로 쓴다. [Kit 0.12.0 기능 목록](https://github.com/longbridge/gpui-kit/blob/7fa360ad951364126c9d76b4842e2765b054c19f/crates/kit/Cargo.toml#L18-L34)과 [워크스페이스 의존성](https://github.com/longbridge/gpui-kit/blob/7fa360ad951364126c9d76b4842e2765b054c19f/Cargo.toml#L49-L72)을 기준으로 gpui-pre, component, assets를 선택했다. 별도 버전의 gpui를 직접 넣으면 UI 타입이 중복될 수 있다. 버튼·입력·오버레이에는 Kit을 사용하고 7열 달력은 자체 구현한다. 첫 빌드의 후보 버전은 아래 검증 예제에 남겼다.

## 공용 데이터와 상태 전이

[달력 코드](../../crates/mogu-calendar/src/lib.rs)의 `Month::range`, `day_rows`, `panel_max_width`를 조회와 배치에 쓴다. [공유 모델](../../crates/mogu-core/src/model.rs)은 다음 원칙을 따른다.

- `Named`는 ID와 표시 이름을 함께 둔다. `Identity`는 워크스페이스와 본인을 가리킨다. 계정 변경과 연결 해제 시 세대를 갱신한다.
- `Issue<D>`는 월간 목록에 `Issue<Date>`, 명시적으로 마감일이 없는 목록에 `UndatedIssue`(`Issue<()>`)를 쓴다. 마감일 필드의 누락·형식 오류와 `null`을 구분한다.
- `RequestKey`는 연결 세대, 조회 순번, 양끝을 포함한 날짜 범위를 결합한다. 현재 키와 일치하는 결과만 반영한다. `LoadError`는 인증 오류, 권한 부족, 통신 오류, 사용량 제한, 응답 형식 오류를 구분한다.
- 전송 계층은 비밀 키와 응답을 진단 메시지에 포함하지 않는다. UI와 조회 상태는 키를 저장하지 않는다. 영구 저장소와 화면 상태를 분리한다.

| 계약 | 필드와 불변 조건 |
| --- | --- |
| DateRange | first, last는 시간대 없는 달력 날짜. 표시 월 1일 직전 또는 당일 일요일부터 말일 직후 또는 당일 토요일까지 28·35·42일이다. |
| 연결 | `Identity`의 워크스페이스·사용자 ID 쌍으로 필터를 찾는다. `Board`는 새 연결마다 epoch를 바꾼다. |
| Issue | 고유 ID, 식별자, 제목, 마감일, 상태 이름·ID·색, 팀, 선택적 담당자·프로젝트, 원본 URL을 담는다. |
| Filters | 세 항목의 ID 집합. 빈 집합은 제한 없음, 미지정은 명시적인 별도 값이다. 같은 항목은 OR, 항목 간 AND다. |
| RequestKey | epoch, range, generation. 월 이동·재시도·새로고침 시 세대를 바꾼다. 같은 월로 되돌아와도 이전 세대는 폐기한다. |
| 월간 결과 | `Board`가 요청 키와 마지막 성공 시각을 관리한다. `Snapshot`은 전체 페이지 검증 후 이슈와 날짜·ID별 인덱스를 교체한다. |
| 미지정 결과 | `Schedule`은 월간 범위와 독립적으로 목록을 관리한다. 연결 세대와 클라이언트가 달라지면 이전 상태를 버린다. 미지정 조회의 통신 오류는 목록을 비우고 재시도를 제공한다. |
| 선택 | 날짜, 선택한 이슈 ID, 진입 버튼과 목록 위치를 관리한다. 새 결과에서 ID가 사라지면 상세를 닫고, 이동했으면 새 날짜를 표시한다. |

1. **연결** — 워크스페이스와 본인 ID를 확인하고 해당 계정의 마지막 필터를 복원한다. 기록이 없으면 본인만 선택한다. 설정 파일을 읽지 못하면 재시도 전까지 연결과 저장을 막는다.
2. **조회** — 상태를 최초 조회 또는 수동 갱신으로 바꾸고 작업을 백그라운드에 보낸다. 네트워크, JSON 해석, 중복 제거, 설정 파일 및 자격 증명 접근은 렌더 경로에서 기다리지 않는다. 비동기 HTTP 실행기가 필요한 경우 전용 실행기에서 수행하고 완료 메시지만 UI로 전달한다.
3. **수신** — 요청 키가 다르면 성공·실패·진행 메시지를 모두 무시한다. 취소는 비용 절감용이고 세대 검사는 필수다. 현재 요청은 페이지를 임시 맵에 모으고 마지막 페이지에서만 게시한다. UI가 닫혔으면 결과를 버린다.
4. **표시** — 최신 필터로 선별한 뒤 날짜별로 묶고 식별자의 접두어·숫자·원문·고유 ID 순으로 정렬한다. 완료·취소도 포함한다. 인접 달은 흐리게 그리고 월 집계는 해당 월만 센다. 필터 후보는 월간과 불러온 미지정 결과에서 모으고 기존 선택을 유지한다.
5. **재배치** — [날짜 패널](../specs/ISSUE_DETAIL.md)은 오른쪽에 나란히 둔다. 가용 폭에 맞춰 패널 폭을 제한하고 달력에 7열을 남긴다. 칸이 좁아지면 상태 점과 건수로 요약한다. 배치 변경만으로 재조회하지 않는다. 진입 버튼이 없어지면 같은 날짜로 포커스를 복구한다.

## Linear 조회와 편집

- [Linear 클라이언트](../../crates/mogu-linear/src/client.rs)는 정해진 GraphQL 작업만 제공한다. 개인 키와 기존 조회 전용 OAuth 연결에는 쓰기를 허용하지 않는다. OAuth는 실제로 승인된 권한과 현재 계정을 검증한다.
- 월간 조회는 `dueDate`의 `gte`와 `lte`에 양끝 날짜를 넣고 미지정 조회는 `dueDate`가 `null`인 결과만 받는다. 두 경로 모두 보관된 이슈를 제외하고 날짜를 UTC 시각으로 바꾸지 않는다. 같은 ID는 마지막 레코드를 기준으로 처리한다.
- [페이지 처리](https://linear.app/developers/pagination)는 first와 after로 직렬 요청한다. hasNextPage가 참인데 endCursor가 없거나 반복되면 중단한다. 중복 ID는 한 번만 표시한다. 페이지 사이에 변경이 발생하면 조회 전체의 시점 일관성은 보장할 수 없어 수동 갱신으로 다시 읽는다.
- 월간 조회의 월 이동과 새로고침은 각기 다른 요청 번호를 사용한다. 계정 또는 요청 번호가 달라지면 성공과 오류를 모두 폐기한다. 같은 범위의 일시 오류에는 마지막 성공 결과와 시각을 표시하고, 인증·권한 오류에는 해당 세션을 비운다. 기기 설정 쓰기는 이전 저장이 끝나야 시작한다. 저장 키를 검증하지 못한 경우에도 연결 화면에서 삭제를 요청하거나 취소할 수 있다.
- HTTP 200이어도 GraphQL errors가 있거나 필수 필드가 빠지면 성공으로 처리하지 않는다. 인증 무효, 권한 부족, [호출 제한](https://linear.app/developers/rate-limiting), 통신 실패와 형식 오류를 구분한다.
- [편집 경로](../../crates/mogu-linear/src/client/edit.rs)에서 [미지정 이슈 배치](../specs/SCHEDULING.md)는 서버의 기존 값이 `null`일 때만 지정한다. 기존 마감일을 옮길 때는 서버의 날짜가 출발일과 일치해야 한다. 직전 변경을 취소할 때도 서버 날짜를 대조하고, 이동은 원래 날짜로, 최초 지정은 `null`로 되돌린다. 확인과 쓰기 사이에는 동시 변경이 가능하다. 결과가 불명확한 쓰기는 자동 재전송하지 않는다.

상태 분류(`state.type`), 복귀 시 재조회와 상세에서의 마감일 해제는 후속 제안이다. [베타 진입 기준](../specs/BETA_READY.md)은 후속 검증 계획이다.

## OS와 정책 경계

| 입력 또는 상황 | v0.0.6 동작 |
| --- | --- |
| 키와 설정 | 인증 정보는 macOS Keychain과 Windows Credential Manager에 보관한다. [기기 설정](../../crates/mogu-platform/src/preferences.rs)에는 버전·언어·모양, 선택적 공개 Client ID, 연결 번호와 계정 ID 쌍, 활성·승인 대기 번호, 계정별 필터를 둔다. 오류 보고에는 실제 이슈·키·인증 헤더·응답 본문을 남기지 않는다. |
| 원본 열기 | 선택한 이슈의 HTTPS 원본 URL을 검증하고 OS에 전달한다. 실패 시 선택을 유지한다. |
| 테마와 오늘 | 시스템 테마를 선택한 경우에만 OS 변경을 반영한다. 달력을 그릴 때 기기의 현지 날짜로 오늘을 표시하고 기존 마감일은 이동시키지 않는다. |
| 연결 해제 | 먼저 세대를 무효화하고 기존 목록·상세·임시 결과를 비운다. 현재 계정의 키와 필터 기록을 삭제하고 언어·모양은 유지한다. 정리가 실패하면 재시도를 안내한다. |
| 일시 장애 | 같은 연결·범위의 월간 조회 결과를 남기고 실패 안내와 재시도를 제공한다. 인증 무효 시 숨기고 재연결을 안내한다. 재실행 시 오프라인 복원은 범위 밖이다. |

## 검증과 구현 순서

[contracts.rs](contracts.rs)는 날짜, 패널 폭, 한 범위의 페이지 게시 조건을 검증하는 독립 예제다. 저장소 루트에서 아래 Python 코드를 실행한다. 임시 폴더에 독립 워크스페이스를 만들어 저장소의 Cargo 설정과 잠금 파일을 유지한다.

```python
from pathlib import Path
from shutil import copyfile
from subprocess import run
from tempfile import TemporaryDirectory

with TemporaryDirectory() as folder:
    root = Path(folder)
    manifest = root / 'Cargo.toml'
    manifest.write_text('''[workspace]
[package]
name = "mogu-contracts"
version = "0.0.0"
edition = "2024"
[dependencies]
chrono = { version = "=0.4.45", default-features = false, features = ["std"] }
''', encoding='utf-8')
    (root / 'src').mkdir()
    copyfile('docs/architecture/contracts.rs', root / 'src/lib.rs')
    run(['cargo', 'test', '--lib', '--manifest-path', manifest], check=True)
```

GPUI 최소 예제는 별도 임시 바이너리의 Cargo.toml과 src/main.rs에 아래 내용을 사용한다. Rust 2024로 cargo check와 cargo build를 수행한다.

```toml
[package]
name = "mogu-design-check"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
gpui-kit = { version = "=0.12.0", default-features = false, features = ["gpui-pre", "component", "assets"] }
chrono = { version = "=0.4.45", default-features = false, features = ["std"] }

[profile.dev]
debug = 0
```

```rust
use gpui_kit::{component::button::*, *};

struct Month;

impl Render for Month {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .child(Button::new("mine").primary().label("내 이슈"))
            .child(div().child("12월 • APP-10"))
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Month))
            .expect("window");
    });
}
```

### 초기 구현 기록 · v0.0.1 준비

**2026-12-18 결과** · macOS arm64, Rust/Cargo 1.100.1, 로컬 캐시 사용. GPUI Kit 0.12.0과 gpui-pre 0.3.15로 최소 예제 검사와 빌드에 성공했다. 첫 빌드에서 rust-objcopy가 LLVM을 찾지 못해 해당 프로세스의 라이브러리 검색 경로에 Rust sysroot/lib를 추가하고 경고 없이 재검증했다. 테스트 6개가 통과했다. 2000~2399년 4,800개월, 연도 경계, 칸 높이, 패널 폭, 지연 응답과 페이지 실패·커서 반복을 다룬다.

| 다음 검증 | 통과 조건 |
| --- | --- |
| 1. 양 OS 최소 창 | macOS와 Windows에서 실제 창 실행, 한글 조합·포커스·배율 전환, 닫기와 재실행을 확인한다. |
| 2. 가상 데이터 월간 화면 | 4~6주, 폭 경계 전후, 한영 긴 식별자, 초과 목록과 복귀를 비교한다. 빈 달·밀집 달의 첫 표시 및 월 이동 시간을 양 OS에서 같은 데이터로 기록한다. |
| 3. 어댑터 | 가상 응답으로 페이지 실패·재시도, 인증 만료, 연결 교체, 키 저장·삭제 실패를 자동화한다. 실제 API는 별도 연동 검증을 거친다. |
| 4. 통합 | GitHub Actions에서 두 OS의 포맷 검사, Clippy, 테스트와 빌드 결과를 확인한다. |

**워크스페이스 초기화 검증** · macOS arm64에서 잠금 파일 기반 빌드, 포맷 검사, Clippy와 워크스페이스 테스트 5개를 통과했다. 개발용 앱 창에서 로고, 한국어 달력, 인접 날짜, 오늘 표시와 마지막 창 종료를 확인했다. GPUI Kit 테스트 창에서 날짜 선택·월 이동·오늘 복귀를 확인했다. Windows 빌드와 실행, 실서버 연결, OS 자격 증명 검증은 남아 있다.
