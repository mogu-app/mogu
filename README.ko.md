<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/svg/mogu-logo-horizontal-white.svg">
    <img src="logo/svg/mogu-logo-horizontal-black.svg" alt="Mogu" width="200">
  </picture>
</h1>

<p align="center"><em>Monthly Grid for U</em></p>

<p align="center">
  Mogu(모구)는 여러 프로젝트의 Linear 이슈를 마감일별로 모아 보는 macOS·Windows용 네이티브 캘린더입니다.
</p>

<p align="center"><strong>한국어</strong> | <a href="README.md">English</a></p>

<p align="center">
  <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-macos-arm64.dmg">macOS 다운로드 (Apple Silicon)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-windows-x64.msi">Windows 다운로드 (x64)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/tag/v0.0.5">v0.0.5 릴리즈 노트</a>
</p>

> **v0.0.5 알파** · macOS 공증과 Windows 배포자 서명이 없습니다. 회사 기기에서 설치가 차단되면 관리자에게 문의하세요.

<a href="https://mogu-one.vercel.app/?lang=ko#demo">
  <picture>
    <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/images/month-dark.png">
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/month-light.png">
    <img src="docs/images/schedule-ko.gif" alt="Mogu 월간 달력. 웹 데모를 열어 마감일 미지정 목록의 초대 메일 이슈를 12월 16일로 끌어 놓아 보세요." width="100%">
  </picture>
</a>

<p align="center">
  <strong><a href="https://mogu-one.vercel.app/?lang=ko#demo">웹 데모 체험</a></strong>
  · <a href="docs/images/month-light.png">라이트 모드 화면</a>
  · <a href="docs/images/month-dark.png">다크 모드 화면</a>
</p>

## 설치하기

- **macOS (Apple Silicon)** [(다운로드)](https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-macos-arm64.dmg) — DMG를 열고 Mogu를 **응용 프로그램** 폴더로 옮기세요.
- **Windows (x64)** [(다운로드)](https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-windows-x64.msi) — MSI를 실행해 설치한 뒤 시작 메뉴에서 Mogu를 여세요.

## Linear 연결하기

1. Mogu를 열고 **Linear 연결하기**를 누르세요.
2. 앱을 열어 둔 채 브라우저에서 계정과 워크스페이스를 확인하고 조회·편집 권한을 승인하세요.
3. 달력은 **내 이슈**로 열립니다. 팀원의 이슈도 보려면 **전체 이슈**를 선택하세요.

## 달력 둘러보기

- **월 이동** — 휠이나 트랙패드로 스크롤하세요. 상단의 이전·다음 버튼으로도 월을 바꿀 수 있습니다.
- **하루 일정** — 날짜를 누르면 오른쪽에 그날의 이슈가 보입니다. 패널의 왼쪽 경계를 끌어 너비를 조절하세요. 오른쪽 위 패널 버튼을 누르면 열린 패널이 닫히고, 다시 누르면 오늘 일정이 열립니다.
- **필터** — 팀·담당자·프로젝트를 조합해 필요한 이슈만 골라 보세요. 선택한 필터는 계정과 워크스페이스별로 저장됩니다.

달력에는 마감일이 있는 완료·취소 이슈도 표시됩니다. 보관된 이슈는 제외됩니다.

## 이슈 관리하기

- **마감일 지정** — 오른쪽 패널의 **마감일 미지정** 목록에서 이슈를 날짜 칸으로 끌어 놓으세요. 이슈 옆의 `+`를 누르면 선택한 날짜가 마감일이 됩니다.
- **마감일 변경** — 달력이나 오른쪽 날짜 목록에서 이슈를 다른 날짜로 끌어 놓으세요.
- **이슈 만들기** — 날짜 칸이나 패널에서 `+`를 누른 뒤 팀을 선택하고 제목을 입력하세요. 필요하면 **세부 정보**에서 설명과 프로젝트를 추가한 뒤 **Linear에 만들기**를 누르세요.
- **상태 변경** — 카드 앞의 점은 팀에서 지정한 상태 색상입니다. 카드를 열고 **상태** 옆의 이름을 눌러 변경하세요.

**마감일과 상태 변경은 Linear에도 반영됩니다.** 마감일을 잘못 지정하거나 옮겼다면 **실행 취소**를 눌러 마지막 변경을 되돌리세요.

## 환경설정과 워크스페이스

- **화면 설정** — 왼쪽 위 Mogu 로고를 눌러 언어와 테마를 바꾸세요. 강조색은 색상 선택기나 HEX 코드로 지정할 수 있습니다.
- **워크스페이스 전환** — 달력 상단에서 워크스페이스 이름을 눌러 다른 워크스페이스를 추가하거나 전환하세요.
- **연결 관리** — 기존 조회 전용 연결로 편집하려면 **환경설정 → 편집 권한 요청**을 선택하세요. 개인 API 키로 조회만 하려면 첫 화면에서 **고급 설정 → 개인 키로 조회**를 여세요.

인증 정보는 macOS 키체인 또는 Windows 자격 증명 관리자에 저장됩니다. [Linear 연결 및 권한 안내](docs/LINEAR.md)에서 요청 권한과 연결 해제 방법을 확인하세요.

## 업데이트하기

v0.0.4 이하에서는 v0.0.5를 한 번 직접 설치하세요. 업데이트 기능을 사용하려면 Mac에서는 **응용 프로그램** 폴더에서, Windows에서는 MSI로 설치한 기본 위치에서 Mogu를 실행하세요.

v0.0.5부터는 앱을 열 때 새 버전을 확인하고 자동으로 내려받습니다. 준비가 끝나면 **업데이트 및 재시작**을 누르세요.

직접 확인하려면 왼쪽 위 Mogu 로고를 눌러 **환경설정 → 업데이트 확인**을 선택하세요.

<details>
<summary>개발자용 데모 실행</summary>

저장소 루트에서 다음 명령을 실행하면 Linear 연결 없이 가상 이슈로 달력을 둘러볼 수 있습니다.

```sh
cargo run --locked --bin mogu -- --demo
```

[개발 환경과 기술 설계](docs/architecture/README.md) · [개발 절차](docs/WORKFLOW.md) · [설치본 빌드](packaging/README.md)

</details>
