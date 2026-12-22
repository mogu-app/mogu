# Mogu와 Linear 연결하기

[Mogu v0.0.5 공식 설치본](https://github.com/mogu-app/mogu/releases/tag/v0.0.5)에는 Linear 연결에 필요한 공개 Client ID가 포함되어 있습니다. Mogu 데스크톱 앱에서 연결하세요. 웹 데모는 가상 데이터를 사용합니다.

## 브라우저로 연결

1. 첫 화면에서 **권한 안내**를 펼치면 Linear에서 허용하는 작업과 Mogu가 사용하는 기능을 확인할 수 있습니다.
2. **Linear 연결하기**를 누르고 브라우저에서 계정과 워크스페이스를 확인하세요.
3. 조회와 편집을 한 번에 승인하세요. 승인 중에는 Mogu를 열어 두세요. 취소하거나 거절하면 조회 권한만 따로 요청하지 않습니다.

처음 연결할 때와 워크스페이스를 추가할 때 모두 `read,issues:create`를 요청합니다.

| 권한 | Mogu에서 사용하는 기능 |
| --- | --- |
| `read` | 계정과 워크스페이스 확인, 마감 이슈와 미지정 이슈 조회, 팀별 선택 항목 조회 |
| `issues:create` | 새 이슈 생성, 상태 변경, 마감일 지정·이동 및 실행 취소 |

[Linear의 편집 권한](https://linear.app/developers/oauth-2-0-authentication)은 일반 이슈 수정, 첨부 생성, 파일·이미지 업로드, 구독과 구독 해제도 허용합니다. Mogu는 위 표의 작업에만 편집 권한을 사용합니다. 권한을 승인하는 것만으로 이슈가 바뀌지 않습니다.

### 워크스페이스 추가와 전환

상단의 **워크스페이스 이름 → 워크스페이스 추가 → Linear 연결하기**를 누르고 브라우저에서 다른 워크스페이스를 선택해 승인하세요. 취소하거나 거절하면 기존 달력이 유지됩니다. 연결 후에는 같은 메뉴에서 이름을 눌러 전환합니다. 필터와 권한은 연결마다 유지되며 환경설정에서 현재 연결만 해제할 수 있습니다.

승인이 끝나기 전에 앱을 닫았다면 메뉴에서 **연결 다시 확인**을 선택하세요. 복구할 수 없다면 **이 기기에서 미완료 연결 지우기**로 정리할 수 있습니다. 기존 워크스페이스의 권한이 만료되면 해당 이름을 선택한 뒤 **연결 관리**에서 재시도하거나 해당 연결만 해제하고 다시 추가하세요.

### 이미 조회 전용으로 연결한 경우

기존 연결의 권한은 자동으로 바뀌지 않습니다. 편집하려면 **환경설정 → 편집 권한 요청**을 누르고 같은 계정과 워크스페이스에서 브라우저 승인을 마치세요. 날짜 칸의 `+`, 미지정 목록의 **편집 권한 요청**, 상세의 **상태** 옆에 표시된 이름을 눌러서도 승인을 시작할 수 있습니다. 거절하면 기존 조회는 유지됩니다. 승인 후 달력에서 원하는 작업을 다시 실행하세요.

## 개인 키로 조회

1. Linear의 **Settings → Account → Security & Access**에서 [개인 API 키](https://linear.app/docs/api-and-webhooks)를 만드세요. **Read**와 필요한 팀만 선택하세요. 워크스페이스 정책에 따라 키 생성을 사용할 수 없을 수도 있습니다.
2. 첫 연결 화면에서 **고급 설정 → 개인 키로 조회**를 선택하세요.
3. 키를 입력한 뒤 **연결**을 누르세요. 처음에는 이번 달 내 이슈가 보입니다. Mogu는 키에 더 넓은 권한이 있어도 개인 키로 쓰기 요청을 보내지 않습니다.

## 마감일 지정하기

날짜를 열면 **마감일 미지정** 목록에 보관되지 않은 이슈가 표시됩니다. 달력과 같은 필터가 적용됩니다. 팀·담당자·프로젝트 필터와 별도로 제목, 이슈 번호, 프로젝트 이름을 검색할 수 있습니다.

- 날짜 칸으로 이슈를 끌어 놓으면 해당 날짜가 Linear에 저장됩니다. 놓기 전에 Esc를 누르거나 달력 밖에 놓으면 취소됩니다.
- 선택한 날짜에 바로 지정하려면 행 오른쪽의 `+`에 마우스를 올리고 표시되는 날짜를 눌러 주세요. 키보드로는 Tab과 방향키로 이동하고 Enter로 지정합니다.
- 두 목록 사이의 선을 끌거나 방향키로 높이를 조절하세요. 두 번 클릭하거나 Enter를 누르면 처음 높이로 돌아갑니다.
- 미지정 이슈에 날짜를 지정한 직후 **실행 취소**를 누르면 다시 미지정 목록에 나타납니다. 다른 사람이 이미 마감일을 변경했다면 덮어쓰지 않습니다.

### 마감일 옮기기

달력 카드나 오른쪽 날짜 목록의 이슈를 다른 날짜 칸으로 끌어 놓으세요. 클릭하면 상세가 열립니다. 이동하면 Linear에 공유된 마감일이 바뀌며, **실행 취소**를 누르면 이동 전 날짜로 돌아갑니다. 같은 날이나 달력 밖에 놓으면 저장하지 않습니다. 드래그 중 Esc를 눌러도 취소할 수 있습니다.

## 별도 OAuth 앱을 사용하는 경우

기기에 저장한 Client ID가 있으면 설치본의 기본값보다 먼저 사용합니다. **Client ID 설정**이 보이면 워크스페이스 관리자에게 Mogu용 OAuth 앱의 공개 **Client ID**를 받아 입력하세요. 앱 비밀값이나 개인 키는 Client ID 입력란에 넣지 마세요.

v0.0.5는 영문자와 숫자로 구성된 1~24자의 ID 또는 32자리 16진수 ID를 지원합니다. `secret`이 포함된 값은 대소문자와 관계없이 거부합니다. ID 전체를 입력하세요. 이전 v0.0.2 설치본은 기본 ID가 없고 최대 24자만 지원하며, 조회를 먼저 승인한 뒤 편집이 필요할 때 추가로 승인합니다.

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
- **환경설정 → 연결 해제**는 현재 연결의 인증 정보와 필터만 이 기기에서 제거합니다. 다른 워크스페이스는 계속 사용할 수 있습니다. 삭제에 실패하면 다시 시도하세요. 연결 해제만으로 Linear의 개인 키가 폐기되지는 않습니다. 더 이상 사용하지 않는 키는 Linear에서도 삭제하세요.
- 원격 승인 폐기는 네트워크 상태에 따라 실패할 수 있습니다. 필요하면 Linear에서 연결된 앱과 권한을 직접 확인하고 해제하세요.
- 쓰기 도중 연결이 끊기면 먼저 새로고침하거나 원본을 확인하세요. 결과를 확인할 수 없는 요청은 자동으로 다시 보내지 않습니다. 실행 취소 직전 서버 상태를 확인하지만 확인과 저장 사이에 다른 사람이 변경할 수 있습니다.

## English

The official **Mogu v0.0.5** installers include a public OAuth Client ID. Select **Connect Linear** to approve viewing and editing together (`read,issues:create`). This applies to both your first connection and **Add workspace**. Expand **Permissions** to review the scope. If you cancel or decline, Mogu won’t retry with read access alone. For a read-only connection, select **Advanced → Personal key** on the first screen. Mogu never writes with a personal key.

Existing read-only connections keep their permissions. To edit, select **Settings → Enable editing** and approve access in your browser for the same account and workspace. If you decline, you can still view your calendar. After approval, repeat the action in the calendar.

Linear's `issues:create` scope also permits general issue updates, attachments, uploads and subscription changes. Mogu uses write access only to create issues, change status, set or move due dates, and undo the last due date change. Drag an issue from the calendar or day list to a new date. To schedule an issue without a due date, drag it onto the calendar or select a day and press the date button marked `+` next to the issue. If a save is unconfirmed, refresh before trying again. Disconnect in Settings and check Linear if you also need to revoke the grant or delete the personal key.

If you see **Set up Client ID**, enter your workspace's full public OAuth app ID. A saved ID takes precedence over the default. Version 0.0.5 supports 32-digit hexadecimal IDs as well as alphanumeric IDs up to 24 characters long. IDs containing `secret` in any letter case are rejected. Register the exact loopback redirect URI above for an authorization code flow with PKCE. Keep secrets out of the ID field.
