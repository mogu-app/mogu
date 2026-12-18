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
  <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.1/Mogu-0.0.1-macos-arm64.dmg">macOS 다운로드 (Apple Silicon)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.1/Mogu-0.0.1-windows-x64.msi">Windows 다운로드 (x64)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/tag/v0.0.1">v0.0.1 알파 릴리즈 노트</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/month-dark.png">
  <img src="docs/images/month-light.png" alt="Mogu 월간 달력 예시. 12월 24일에 마감되는 이슈 네 건 중 한 건과 나머지 세 건을 여는 더 보기 버튼이 보입니다." width="100%">
</picture>

## 설치하기

| 운영체제 | 설치 방법 |
| --- | --- |
| macOS · Apple Silicon | DMG를 열고 **Mogu**를 **응용 프로그램** 폴더로 옮깁니다. |
| Windows · x64 | MSI를 실행해 설치한 뒤 시작 메뉴에서 **Mogu**를 엽니다. |

> [!NOTE]
> 첫 알파 버전입니다. macOS 앱은 Apple 공증을 받지 않았고 Windows 설치 파일에는 배포자 서명이 없어 실행 시 보안 경고가 나타날 수 있습니다.

## Linear 연결하기

1. Linear에서 **Settings → Account → Security & Access**를 열고 [개인 API 키](https://linear.app/docs/api-and-webhooks)를 만듭니다. Mogu에는 **Read** 권한만 필요합니다.
2. Mogu에 키를 붙여넣고 **연결**을 누릅니다. 처음에는 이번 달에 마감되는 **내 이슈**가 보입니다.

키는 macOS 키체인 또는 Windows 자격 증명 관리자에 저장됩니다. **환경설정 → 연결 해제**를 선택하면 이 기기에서 키와 해당 계정의 필터를 삭제합니다.

## 달력 사용하기

- **전체 이슈**를 누르면 담당자 제한만 풀리고 팀과 프로젝트 필터는 유지됩니다. 모든 조건을 지우려면 **전체 초기화**를 누릅니다.
- 이슈가 있는 날짜를 누르면 그날의 전체 목록이 열립니다. 위 달력에서는 24일의 **+3개 더 보기**를 눌러도 네 건을 모두 볼 수 있습니다.
- Mogu는 **읽기 전용**입니다. 마감일을 바꾸려면 이슈를 선택하고 **Linear에서 열기**를 누릅니다. Linear에서 수정한 뒤 Mogu에서 **새로고침**을 누르면 변경 사항이 반영됩니다.
- **환경설정**에서 한국어와 영어 중 하나를 선택하고 테마와 강조색을 바꿀 수 있습니다.

완료·취소 여부와 관계없이 마감일이 있는 이슈를 표시합니다. 보관된 이슈는 제외합니다.

<details>
<summary>개발자용 데모 실행</summary>

저장소 루트에서 다음 명령을 실행하면 Linear 연결 없이 가상 이슈로 달력을 둘러볼 수 있습니다.

```sh
cargo run --locked --bin mogu -- --demo
```

[개발 환경과 기술 설계](docs/architecture/README.md) · [개발 절차](docs/WORKFLOW.md) · [설치본 빌드](packaging/README.md)

</details>
