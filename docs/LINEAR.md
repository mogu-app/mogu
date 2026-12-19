# Mogu와 Linear 연결하기

**브라우저 연결**에서 조회만 할지 편집도 할지 선택하세요. 개인 키는 조회 전용입니다. 데스크톱 앱에서만 연결합니다. 웹 데모는 가상 데이터를 사용합니다.

## 워크스페이스 전환 (개발 빌드)

상단의 **워크스페이스 이름 → 워크스페이스 추가**를 누르고 브라우저에서 다른 워크스페이스를 선택해 승인하세요. 처음에는 **조회만**이 선택됩니다. 연결 후에는 같은 메뉴에서 이름을 눌러 전환합니다. 필터와 권한은 연결마다 유지되며 환경설정에서 현재 연결만 해제할 수 있습니다.

승인이 끝나기 전에 앱을 닫았다면 메뉴에서 **연결 다시 확인**을 선택하세요. 복구할 수 없다면 **이 기기에서 미완료 연결 지우기**로 정리할 수 있습니다. 기존 워크스페이스의 권한이 만료되면 해당 이름을 선택한 뒤 **연결 관리**에서 재시도하거나 해당 연결만 해제하고 다시 추가하세요.

## 개인 키로 조회

1. Linear의 **Settings → Account → Security & Access**에서 [개인 API 키](https://linear.app/docs/api-and-webhooks)를 만드세요. **Read**와 필요한 팀만 선택하세요. 워크스페이스 정책에 따라 키 생성을 사용할 수 없을 수도 있습니다.
2. Mogu에서 **개인 키로 조회**를 선택하고 키를 입력한 뒤 **연결**을 누르세요. 처음에는 이번 달 내 이슈가 보입니다.
3. 기존 개인 키를 사용 중이면 그대로 조회할 수 있습니다. Mogu는 키에 더 넓은 권한이 있어도 이 방식으로 쓰기 요청을 보내지 않습니다.

## 브라우저로 연결

**Linear 연결하기**가 보이면 2단계부터 시작하세요. **Client ID 설정**이 보이면 워크스페이스 관리자에게 Mogu용 OAuth 앱의 공개 **Client ID**만 받으세요. 앱 비밀값이나 개인 키는 Client ID 입력란에 넣지 마세요.

> 공개된 **v0.0.2 알파 설치본**에는 기본 ID가 없고 영문자와 숫자로 구성된 최대 24자의 ID만 지원합니다. 32자리 16진수 ID는 [#77](https://github.com/mogu-app/mogu/issues/77) 수정이 포함된 빌드에서 전체를 입력하세요. ID를 잘라서 입력하면 연결할 수 없습니다. v0.0.2에서는 조회를 먼저 승인한 뒤 편집이 필요할 때 추가로 승인합니다. 아래 권한 선택은 개발 빌드에 적용됩니다.

1. **Client ID 설정** 또는 **고급 설정**을 열고 공개 Client ID를 입력합니다.
2. 기본값인 **조회만**을 유지하거나 **조회 및 편집**을 선택하세요. 편집을 선택하면 Linear에서 허용하는 범위를 확인할 수 있습니다.
3. **Linear 연결하기**를 누르고 브라우저에서 계정과 워크스페이스, 선택한 권한을 한 번에 승인합니다. 승인 중에는 Mogu를 열어 두세요.
4. 조회로 시작했다면 날짜 칸의 **+**, 미지정 목록의 **편집 권한 요청**, 상세의 **현재 상태** 또는 **환경설정 → 편집 권한 요청**에서 편집을 추가로 승인할 수 있습니다. 개인 키 사용자는 같은 계정과 워크스페이스로 브라우저에서 승인하세요. 거절해도 기존 조회는 유지됩니다. 승인 후 달력에서 원하는 작업을 다시 실행하세요. 승인 자체로 이슈가 바뀌지 않습니다.

| 단계 | 요청 권한 | Mogu에서 사용하는 기능 |
| --- | --- | --- |
| 조회만 (기본) | `read` | 계정과 워크스페이스 확인, 달력의 마감 이슈와 패널의 미지정 이슈 조회, 기기에서 필터링 |
| 조회 및 편집 | `read,issues:create` | 팀별 선택 항목 조회, 새 이슈 생성, 상태 변경, 마감일 지정 및 실행 취소 |

[Linear의 편집 권한](https://linear.app/developers/oauth-2-0-authentication)은 일반 이슈 수정, 첨부 생성, 파일·이미지 업로드, 구독과 구독 해제도 허용합니다. Mogu의 쓰기 동작은 이슈 생성, 상태 변경, 마감일 지정과 그 취소로 한정됩니다. 이 권한 범위가 맞지 않으면 편집 승인을 건너뛰세요.

### 개발 빌드에서 마감일 지정하기

날짜를 열면 **마감일 미지정** 목록에 보관되지 않은 이슈가 표시됩니다. 달력과 같은 필터가 적용됩니다. 팀·담당자·프로젝트 필터와 별도로 제목, 이슈 번호, 프로젝트 이름을 검색할 수 있습니다.

- 날짜 칸으로 이슈를 끌어 놓으면 해당 날짜가 Linear에 저장됩니다. 놓기 전에 Esc를 누르거나 달력 밖에 놓으면 취소됩니다.
- 선택한 날짜에 바로 지정하려면 행 오른쪽의 **+**에 마우스를 올려 날짜를 확인하고 누르세요. 키보드로는 Tab과 방향키로 이동하고 Enter로 지정합니다.
- 두 목록 사이의 선을 끌거나 방향키로 높이를 조절하세요. 두 번 클릭하거나 Enter를 누르면 처음 높이로 돌아갑니다.
- **실행 취소**는 마지막으로 지정한 한 건을 미지정으로 돌립니다. 다른 사람이 이미 마감일을 변경했다면 덮어쓰지 않습니다. 이미 날짜가 있는 이슈를 옮기려면 Linear에서 수정하세요.

### 관리자가 앱을 처음 등록할 때

1. 앱을 소유할 워크스페이스에서 [Linear OAuth 앱 등록 화면](https://linear.app/settings/api/applications/new)을 엽니다. 조직의 앱 관리 권한이 필요합니다.
2. 이름은 Mogu, 홈페이지는 [Mogu 저장소](https://github.com/mogu-app/mogu)로 지정합니다. 개발자 정보에는 실제 관리 주체를 기입하세요. 테스트할 때는 공개 범위를 해당 워크스페이스로 제한하세요.
3. 승인 코드 방식과 아래 리디렉션 주소를 등록합니다. 주소 끝에 슬래시를 추가하지 마세요.

   ```text
   http://127.0.0.1:47821/oauth/callback
   ```

4. 저장 후 공개 Client ID만 앱 사용자에게 전달합니다. Mogu는 PKCE S256을 사용하며 클라이언트 비밀값을 요구하지 않습니다. 공유 전에 테스트용 계정에서 승인·취소와 재실행을 확인하세요.

## 연결 해제와 오류 복구

- 키와 토큰은 macOS 키체인 또는 Windows 자격 증명 관리자에 보관합니다. 공개 Client ID와 필터는 기기 설정에 저장합니다.
- **환경설정 → 연결 해제**는 기기에 저장된 인증 정보와 해당 계정의 필터를 제거합니다. 삭제에 실패하면 다시 시도하세요. 연결 해제만으로 Linear의 개인 키가 폐기되지는 않습니다. 더 이상 사용하지 않는 키는 Linear에서도 삭제하세요.
- 원격 승인 폐기는 네트워크 상태에 따라 실패할 수 있습니다. 필요하면 Linear에서 연결된 앱과 권한을 직접 확인하고 해제하세요.
- 쓰기 도중 연결이 끊기면 먼저 새로고침하거나 원본을 확인하세요. 결과를 확인할 수 없는 요청은 자동으로 다시 보내지 않습니다. 실행 취소 직전 서버 상태를 확인하지만 확인과 저장 사이에 다른 사람이 변경할 수 있습니다.

## English

Select **Personal key** to view deadlines with a read-only Linear key. To edit, choose **Connect Linear**. If you see **Set up Client ID**, enter your workspace's public OAuth app ID first. The published v0.0.2 alpha ships without a shared ID and accepts up to 24 alphanumeric characters. For a 32-digit hexadecimal ID, use a build containing the #77 fix. Never shorten an ID. Register the exact loopback redirect URI above for an authorization code flow with PKCE. Keep secrets out of the ID field.

The v0.0.2 release asks for read access first. In development builds, select **View only** (default) or **View and edit** and approve the selected permissions once in your browser. If you start with viewing only, you can enable editing later. Linear's `issues:create` scope also permits general issue updates, attachments, uploads and subscription changes. In development builds Mogu creates issues, changes status, and assigns or undoes due dates. Open a day to search issues without a due date, then drag an issue onto the calendar or use its date button. After granting access, repeat the action in the calendar. If a save is unconfirmed, refresh before trying again. Disconnect in Settings and check Linear if you also need to revoke the grant or delete the personal key.
