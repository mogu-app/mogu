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
  · <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-macos-arm64.dmg">macOS 다운로드 (Apple Silicon)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-windows-x64.msi">Windows 다운로드 (x64)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/tag/v0.0.5">Mogu v0.0.5 릴리즈 노트</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/month-dark.png">
  <img src="docs/images/month-light.png" alt="Mogu 월간 달력 예시. 12월 24일에 마감되는 이슈 네 건 중 두 건과 나머지 두 건을 여는 더 보기 버튼이 보입니다." width="100%">
</picture>

## Mogu v0.0.5 설치하기

| 운영체제 | 설치 방법 | SHA-256 |
| --- | --- | --- |
| macOS · Apple Silicon | DMG를 열고 **Mogu**를 **응용 프로그램** 폴더로 옮깁니다. | [DMG 체크섬](https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-macos-arm64.dmg.sha256) |
| Windows · x64 | MSI를 실행해 설치한 뒤 시작 메뉴에서 **Mogu**를 엽니다. | [MSI 체크섬](https://github.com/mogu-app/mogu/releases/download/v0.0.5/Mogu-0.0.5-windows-x64.msi.sha256) |

> [!NOTE]
> Mogu v0.0.5는 알파 버전입니다. macOS 앱은 Apple 공증을 받지 않았고 Windows 설치 파일에는 배포자 서명이 없어 실행 시 보안 경고가 나타날 수 있습니다.

## 업데이트하기

v0.0.4 이하를 사용 중이라면 위 설치 파일로 한 번 업데이트하세요. v0.0.5부터는 앱을 열면 새 버전을 확인하고 자동으로 내려받습니다. 준비가 끝나면 **업데이트 및 재시작**을 누르세요. 직접 확인하려면 왼쪽 위 Mogu 로고를 눌러 **환경설정 → 업데이트 확인**을 선택하세요.

## Linear 연결하기

1. Mogu에서 **Linear 연결하기**를 누르세요. 공식 설치본에는 공개 Client ID가 포함되어 있습니다.
2. 브라우저에서 계정과 워크스페이스를 확인하고 조회와 편집을 한 번에 승인하세요. 승인하는 동안 Mogu를 열어 두세요.
3. 다른 워크스페이스를 추가하려면 달력 상단에서 **워크스페이스 이름 → 워크스페이스 추가**를 선택하세요. 같은 메뉴에서 워크스페이스를 전환할 수 있습니다.

기존 조회 전용 연결은 그대로 유지됩니다. 편집하려면 **환경설정 → 편집 권한 요청**을 선택하세요. 개인 키로 조회만 하려면 첫 화면에서 **고급 설정 → 개인 키로 조회**를 여세요.

인증 정보는 macOS 키체인 또는 Windows 자격 증명 관리자에 저장됩니다. [Linear 연결 및 권한 안내](docs/LINEAR.md)에서 요청 권한과 연결 해제 방법을 확인하세요.

## 달력 사용하기

- **월 이동**은 이전·다음 버튼이나 마우스 휠, 트랙패드로 할 수 있습니다.
- 처음에는 **내 이슈**가 보입니다. **전체 이슈**로 담당자 제한을 풀거나 **필터**에서 팀·담당자·프로젝트를 조합하세요. 필터는 워크스페이스와 사용자별로 기억합니다.
- 날짜를 누르면 오른쪽에 그날의 이슈와 **마감일 미지정** 목록이 열립니다. 오른쪽 위 패널 버튼으로 오늘의 목록을 바로 열 수 있습니다. 패널 왼쪽 경계를 끌어 너비를 바꿔도 일요일부터 토요일까지 모두 보입니다.
- 미지정 이슈를 날짜 칸에 끌어 놓으면 마감일이 Linear에 저장됩니다. 목록의 `+` 위에 마우스를 올리면 선택한 날짜가 표시됩니다. 이 버튼을 눌러도 마감일을 지정할 수 있습니다. **실행 취소**로 마지막 한 건을 미지정으로 돌릴 수 있습니다.
- **새 이슈**는 날짜 칸이나 날짜 패널의 `+` 버튼을 눌러 팀과 제목을 입력하고 **Linear에 만들기**로 저장하세요. **세부 정보**에서 설명과 프로젝트도 추가할 수 있습니다.
- 이슈 앞의 점은 팀에서 설정한 상태 색입니다. 상세의 **상태** 옆에서 현재 상태 이름을 누르면 다른 상태를 선택할 수 있습니다.
- 달력 카드나 오른쪽 날짜 목록의 이슈를 다른 날짜 칸으로 끌어 놓으면 Linear의 공유 마감일이 바뀝니다. **실행 취소**를 누르면 직전 마감일로 돌아갑니다.
- 왼쪽 위 Mogu 로고를 누르면 **환경설정**이 열립니다. 언어와 테마를 바꾸고, 색상 선택기나 HEX 코드로 강조색을 지정하고, Linear 연결을 관리할 수 있습니다.

달력에는 완료·취소 여부와 관계없이 마감일이 있는 이슈를 표시합니다. 보관된 이슈는 제외합니다.

<details>
<summary>개발자용 데모 실행</summary>

저장소 루트에서 다음 명령을 실행하면 Linear 연결 없이 가상 이슈로 달력을 둘러볼 수 있습니다.

```sh
cargo run --locked --bin mogu -- --demo
```

[개발 환경과 기술 설계](docs/architecture/README.md) · [개발 절차](docs/WORKFLOW.md) · [설치본 빌드](packaging/README.md)

</details>
