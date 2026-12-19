# Mogu 첫 버전 기술 설계

2026-12-18 · 설계 초안 · [화면 계약](../specs/SCREENS.md) · [시각 규격](../../DESIGN.md) · [실행 가능한 검증 예제](contracts.rs)

하나의 데스크톱 프로세스가 Linear에서 마감일을 읽고, 선택한 월의 그리드를 직접 그린다. 월 이동과 필터 변경의 비용을 분리한다. 보이는 주 전체를 먼저 조회하고, 같은 범위에서 담당자·팀·프로젝트를 바꿀 때는 메모리의 완전한 결과를 다시 걸러낸다. 큰 워크스페이스에서 초기 조회 비용이 커질 수 있어 페이지 수와 첫 표시 시간을 측정한 뒤 이 선택을 재검토한다.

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

활성 연결에서 연결 해제가 중단된 기록이 있는지 먼저 확인한다. 중단된 경우 키를 읽지 않고 연결 해제 재시도를 안내한다. 저장한 키가 없으면 입력을 가리는 연결 화면을 표시한다. 개인 키는 인증에 성공한 뒤 macOS Keychain 또는 Windows Credential Manager의 Mogu 전용 항목 하나에 저장한다. 저장에 실패하면 오류를 표시하고 재시도를 기다린다.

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

[Cargo 워크스페이스](../../Cargo.toml)는 다섯 크레이트와 실행 파일 하나(`mogu`)로 구성한다. 달력 계산과 상태는 calendar와 core가 맡는다. Linear 클라이언트는 기기에서 직접 본인과 워크스페이스를 확인하며 GPUI의 백그라운드 실행기에서 호출한다.

| 단위 | 소유하는 타입과 동작 | 의존 방향 |
| --- | --- | --- |
| mogu-calendar | 달력 날짜, 월, 시작·끝 포함 범위, 칸별 수용량, 패널 배치 | chrono와 표준 라이브러리만. 이슈와 UI를 모른다. |
| mogu-core | 사용자·이슈·필터, 조회 상태 전이, 정렬과 선택 복원, 입출력 인터페이스 | calendar |
| mogu-linear | 조회 전용 GraphQL 문서, 응답 검증, 페이지 순회, 오류 변환 | core, HTTP·JSON 어댑터 |
| mogu-platform | 자격 증명, 설정 파일, 현지 날짜, OS 모양, 링크 열기 | core, OS별 어댑터 |
| mogu-desktop | 실행 진입점과 의존성 조립, GPUI 상태, 포커스, 글자 폭 측정, 그리드 렌더링 | 위 네 단위, GPUI Kit |

GPUI Kit 하나를 UI 진입점으로 쓴다. [Kit 0.12.0 기능 목록](https://github.com/longbridge/gpui-kit/blob/7fa360ad951364126c9d76b4842e2765b054c19f/crates/kit/Cargo.toml#L18-L34)과 [워크스페이스 의존성](https://github.com/longbridge/gpui-kit/blob/7fa360ad951364126c9d76b4842e2765b054c19f/Cargo.toml#L49-L72)을 기준으로 gpui-pre, component, assets를 선택했다. 별도 버전의 gpui를 직접 넣으면 UI 타입이 중복될 수 있다. 버튼·입력·오버레이에는 Kit을 사용하고 7열 달력은 자체 구현한다. 첫 빌드의 후보 버전은 아래 검증 예제에 남겼다.

## 공용 데이터와 상태 전이

첫 알파는 [달력 코드](../../crates/mogu-calendar/src/lib.rs)의 `Month::range`, `day_rows`, `panel_max_width`를 조회와 배치에 공통으로 쓴다. [공유 모델](../../crates/mogu-core/src/model.rs)은 다음 원칙을 따른다.

- `Named`는 ID와 표시 이름을 함께 둔다. `Identity`는 워크스페이스와 본인을 가리킨다. 계정 변경과 연결 해제 시 세대를 갱신한다.
- `Issue`는 마감일이 있는 이슈만 담는다. 담당자와 프로젝트는 선택값이다. `Filters`는 팀·담당자·프로젝트의 ID 집합만 직렬화한다.
- `RequestKey`는 연결 세대, 조회 순번, 양끝을 포함한 날짜 범위를 결합한다. 현재 키와 일치하는 결과만 반영한다. `LoadError`는 인증 오류, 권한 부족, 통신 오류, 사용량 제한, 응답 형식 오류를 구분한다.
- 전송 계층은 비밀 키와 응답을 진단 메시지에 포함하지 않는다. UI와 조회 상태는 키를 저장하지 않는다. 영구 저장소와 화면 상태를 분리한다.

| 계약 | 필드와 불변 조건 |
| --- | --- |
| DateRange | first, last는 시간대 없는 달력 날짜. 표시 월 1일 직전 또는 당일 일요일부터 말일 직후 또는 당일 토요일까지 28·35·42일이다. |
| Session | workspace_id, viewer_id, epoch. 재연결마다 epoch를 새로 발급한다. 키는 세션 표시 모델에 넣지 않는다. |
| Issue | 고유 id, identifier, title, due_date, state, team_id, 선택적 assignee_id·project_id, url. 표시 이름은 별도 속성이다. |
| Filters | 세 항목의 ID 집합. 빈 집합은 제한 없음, 미지정은 명시적인 별도 값이다. 같은 항목은 OR, 항목 간 AND다. |
| RequestKey | epoch, range, generation. 월 이동·재시도·새로고침 시 세대를 바꾼다. 같은 월로 되돌아와도 이전 세대는 폐기한다. |
| Snapshot | 요청 키, ID별 이슈, 마지막 성공 시각. 모든 페이지 검증 후 한 번에 교체한다. 다른 연결이나 범위의 결과로 대체하지 않는다. |
| Selection | 날짜, 선택한 이슈 ID, 진입 버튼과 목록 위치. 새 결과에서 ID가 사라지면 상세를 닫고, 이동했으면 새 날짜를 표시한다. |

1. **연결** — 자격 증명 어댑터에서 키를 가져오거나 가려진 입력을 받는다. 워크스페이스와 본인 ID를 확보한 뒤 같은 계정의 마지막 필터를 복원한다. 저장 기록이 없으면 본인 ID만 선택한다. 본인 확인 전에는 전체 이슈를 잠깐이라도 표시하지 않는다.
2. **조회** — 상태를 최초 조회 또는 수동 갱신으로 바꾸고 작업을 백그라운드에 보낸다. 네트워크, JSON 해석, 중복 제거, 설정 파일 및 자격 증명 접근은 렌더 경로에서 기다리지 않는다. 비동기 HTTP 실행기가 필요한 경우 전용 실행기에서 수행하고 완료 메시지만 UI로 전달한다.
3. **수신** — 요청 키가 다르면 성공·실패·진행 메시지를 모두 무시한다. 취소는 비용 절감용이고 세대 검사는 필수다. 현재 요청은 페이지를 임시 맵에 모으고 마지막 페이지에서만 게시한다. UI가 닫혔으면 결과를 버린다.
4. **표시** — 최신 필터로 선별한 뒤 날짜별로 묶고 식별자의 팀 접두어·번호·고유 ID 순으로 안정적으로 정렬한다. 완료·취소도 포함한다. 인접 달은 흐리게 그리고 월 집계는 해당 월만 센다. 필터 메뉴의 후보는 필터 적용 전 범위에서 구해 이미 선택한 항목을 잃지 않는다. 필터, 테마, 크기 조정은 네트워크 요청을 만들지 않는다.
5. **재배치** — GPUI에서 측정한 최소 칸 폭과 실제 높이를 calendar로 전달한다. [배치식](../../DESIGN.md#레이아웃-계산)으로 패널 위치와 숨긴 수를 계산한다. 초과 목록에는 전체 항목을 제공한다. 창 크기 변경으로 버튼이 없어지면 같은 날짜로 포커스를 복구한다.

## Linear 읽기 경로

- [GraphQL 시작 안내](https://linear.app/developers/graphql)에 따라 개인 키는 전송 계층에서만 사용한다. 공개 인터페이스는 본인 확인과 범위 조회로 한정한다. 앱에서 mutation과 임의 쿼리 실행 경로는 제공하지 않는다.
- [필터](https://linear.app/developers/filtering)는 dueDate의 gte와 lte에 표시 범위 양끝의 날짜 문자열을 넣는다. 날짜를 UTC 시각으로 바꾸지 않는다. 마감일이 없거나 보관된 이슈를 제외하고 완료·취소 상태를 포함한다. 같은 ID를 여러 번 받으면 마지막 값으로 갱신하고 마지막 마감일이 비어 있으면 제거한다.
- [페이지 처리](https://linear.app/developers/pagination)는 first와 after로 직렬 요청한다. hasNextPage가 참인데 endCursor가 없거나 반복되면 중단한다. 중복 ID는 한 번만 표시한다. 페이지 사이에 변경이 발생하면 조회 전체의 시점 일관성은 보장할 수 없어 수동 갱신으로 다시 읽는다.
- 월 이동과 새로고침은 각기 다른 요청 번호를 사용한다. 계정 또는 요청 번호가 달라지면 성공과 오류를 모두 폐기한다. 같은 범위의 일시 오류에는 마지막 성공 결과와 시각을 표시하고, 인증·권한 오류에는 해당 세션을 비운다. 기기 설정 쓰기는 이전 저장이 끝나야 시작한다. 저장 키를 검증하지 못한 경우에도 연결 화면에서 삭제를 요청하거나 취소할 수 있다.
- HTTP 200이어도 GraphQL errors가 있거나 필수 필드가 빠지면 완전한 성공으로 게시하지 않는다. [호출 제한](https://linear.app/developers/rate-limiting)은 재시도 가능 시각이 있으면 안내하고 반복 호출하지 않는다. 인증 무효, 권한 부족, 통신 실패, 형식 오류를 분리한다. 마지막 성공 시각은 실패 시 그대로 둔다.

## OS와 정책 경계

| 입력 또는 상황 | 설계안 |
| --- | --- |
| 키와 설정 | macOS Keychain과 Windows Credential Manager를 어댑터로 감싼다. 실패 시 표시하고 평문으로 저장하지 않는다. 설정은 버전, 언어, 모양, 계정별 필터 ID만 별도 보관한다. 오류 보고에는 실제 이슈·키·인증 헤더·응답 본문을 남기지 않는다. |
| 원본 열기 | 선택한 이슈의 HTTPS 원본 URL을 검증하고 OS에 전달한다. 실패 시 선택을 유지한다. |
| 테마와 오늘 | 시스템 테마를 선택한 경우에만 OS 변경을 반영한다. 자정·절전 복귀·시간대 변경 시 현지 오늘을 다시 계산하고 기존 마감일은 이동시키지 않는다. |
| 연결 해제 | 먼저 세대를 무효화하고 기존 목록·상세·임시 결과를 비운다. 현재 계정의 키와 필터 기록을 삭제하고 언어·모양은 유지한다. 정리가 실패하면 재시도를 안내한다. |
| 일시 장애 | 동일 세션·동일 범위의 완료 결과만 남기고 실패 표시와 재시도를 제공하는 안이다. 인증 무효 시 즉시 숨기고 재연결을 안내한다. 재실행 시 오프라인 복원은 범위 밖이다. |

## 검증과 구현 순서

[contracts.rs](contracts.rs)는 앱 구현과 독립된 설계 검증용 Rust 테스트다. 날짜, 배치, 단일 범위 페이지 게시 조건을 검증한다. 실제 네트워크나 OS 접근은 없다. 아래 명령은 저장소 루트에서 새 임시 경로를 사용한다. Windows에서는 동일한 파일 배치와 Cargo 명령을 사용한다.

```sh
cargo new --lib --edition 2024 --vcs none .scratch/mogu-contracts
cp docs/architecture/contracts.rs .scratch/mogu-contracts/src/lib.rs
cargo add --manifest-path .scratch/mogu-contracts/Cargo.toml chrono@=0.4.45 --no-default-features --features std
cargo test --lib --manifest-path .scratch/mogu-contracts/Cargo.toml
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

**2026-12-18 결과** · macOS arm64, Rust/Cargo 1.100.1, 로컬 캐시 사용. GPUI Kit 0.12.0과 gpui-pre 0.3.15로 최소 예제 검사와 빌드에 성공했다. 첫 빌드에서 rust-objcopy가 LLVM을 찾지 못해 해당 프로세스의 라이브러리 검색 경로에 Rust sysroot/lib를 추가하고 경고 없이 재검증했다. 테스트 6개가 통과했다. 2000~2399년 4,800개월, 연도 경계, 칸 높이, 패널 폭, 지연 응답과 페이지 실패·커서 반복을 다룬다.

| 다음 검증 | 통과 조건 |
| --- | --- |
| 1. 양 OS 최소 창 | macOS와 Windows에서 실제 창 실행, 한글 조합·포커스·배율 전환, 닫기와 재실행을 확인한다. |
| 2. 가상 데이터 월간 화면 | 4~6주, 폭 경계 전후, 한영 긴 식별자, 초과 목록과 복귀를 비교한다. 빈 달·밀집 달의 첫 표시 및 월 이동 시간을 양 OS에서 같은 데이터로 기록한다. |
| 3. 어댑터 | 가상 응답으로 페이지 실패·재시도, 인증 만료, 연결 교체, 키 저장·삭제 실패를 자동화한다. 실제 API는 별도 연동 검증을 거친다. |
| 4. 통합 | GitHub Actions에서 두 OS의 포맷 검사, Clippy, 테스트와 빌드 결과를 확인한다. |

**워크스페이스 초기화 검증** · macOS arm64에서 잠금 파일 기반 빌드, 포맷 검사, Clippy와 워크스페이스 테스트 5개를 통과했다. 개발용 앱 창에서 로고, 한국어 달력, 인접 날짜, 오늘 표시와 마지막 창 종료를 확인했다. GPUI Kit 테스트 창에서 날짜 선택·월 이동·오늘 복귀를 확인했다. Windows 빌드와 실행, 실서버 연결, OS 자격 증명 검증은 남아 있다.
