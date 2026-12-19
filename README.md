<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/svg/mogu-logo-horizontal-white.svg">
    <img src="logo/svg/mogu-logo-horizontal-black.svg" alt="Mogu" width="200">
  </picture>
</h1>

<p align="center">
  <strong>A native calendar for Linear.</strong><br>
  Mogu(모구)는 여러 프로젝트의 Linear 이슈를 마감일 기준으로 한눈에 볼 수 있는 macOS·Windows용 캘린더입니다.
</p>

<p align="center">
  <a href="https://mogu-one.vercel.app/">웹 데모</a>
  · <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.2/Mogu-0.0.2-macos-arm64.dmg">macOS 다운로드 (Apple Silicon)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.2/Mogu-0.0.2-windows-x64.msi">Windows 다운로드 (x64)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/tag/v0.0.2">v0.0.2 알파 릴리즈 노트</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/month-dark.png">
  <img src="docs/images/month-light.png" alt="Mogu 월간 달력 예시. 12월 24일에 마감되는 이슈 네 건 중 두 건과 나머지 두 건을 여는 더 보기 버튼이 보입니다." width="100%">
</picture>

## 설치하기

| 운영체제 | 설치 방법 |
| --- | --- |
| macOS · Apple Silicon | DMG를 열고 **Mogu**를 **응용 프로그램** 폴더로 옮깁니다. |
| Windows · x64 | MSI를 실행해 설치한 뒤 시작 메뉴에서 **Mogu**를 엽니다. |

> [!NOTE]
> 테스트용 알파 버전입니다. macOS 앱은 Apple 공증을 받지 않았고 Windows 설치 파일에는 배포자 서명이 없어 실행 시 보안 경고가 나타날 수 있습니다.

## Linear 연결하기

| 원하는 작업 | 연결 방법 |
| --- | --- |
| 마감일 조회 | **개인 키로 조회**를 선택하고 Linear에서 발급한 읽기 전용 키를 입력합니다. 기존 키를 계속 쓸 수 있습니다. |
| 조회와 편집 | **Client ID 설정**에 등록된 Linear OAuth 앱의 공개 ID를 입력하고 브라우저에서 조회를 승인합니다. 편집은 추가 승인이 필요합니다. |

이 알파에는 공용 OAuth 앱 ID가 없습니다. [Linear 연결 및 권한 안내](docs/LINEAR.md)에서 앱 등록 방법과 요청 권한을 확인하세요. 인증 정보는 macOS 키체인 또는 Windows 자격 증명 관리자에 저장됩니다.

**개발 빌드**에서는 처음 연결하거나 워크스페이스를 추가할 때 **Linear 연결하기**로 조회와 편집을 한 번에 승인합니다. 기존 조회 전용 연결의 권한은 그대로 유지됩니다. 개인 키는 **고급 설정 → 개인 키로 조회**에서 입력하세요.

## 달력 사용하기

- **월 이동**은 이전·다음 버튼이나 마우스 휠, 트랙패드로 할 수 있습니다.
- 처음에는 **내 이슈**가 보입니다. **전체 이슈**로 담당자 제한을 풀거나 **필터**에서 팀·담당자·프로젝트를 조합하세요.
- 이슈 앞의 점은 팀에서 설정한 상태 색입니다. 날짜나 **더 보기**를 누르면 하루 목록이 열립니다.
- **새 이슈**는 날짜 칸의 **+**를 눌러 팀과 제목을 입력하고 **Linear에 만들기**로 저장하세요. **세부 정보**에서 설명과 프로젝트도 추가할 수 있습니다.
- 이슈 상세에서 **현재 상태**를 눌러 팀의 다른 상태로 바꿀 수 있습니다. 그 밖의 수정은 **Linear에서 열기**를 이용하세요.
- **환경설정**에서 한국어와 영어, 테마와 강조색을 바꾸거나 계정 연결을 해제할 수 있습니다.

완료·취소 여부와 관계없이 마감일이 있는 이슈를 표시합니다. 보관된 이슈는 제외합니다.

<details>
<summary>개발자용 데모 실행</summary>

저장소 루트에서 다음 명령을 실행하면 Linear 연결 없이 가상 이슈로 달력을 둘러볼 수 있습니다.

```sh
cargo run --locked --bin mogu -- --demo
```

[개발 환경과 기술 설계](docs/architecture/README.md) · [개발 절차](docs/WORKFLOW.md) · [설치본 빌드](packaging/README.md)

</details>
