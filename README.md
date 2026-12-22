<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/svg/mogu-logo-horizontal-white.svg">
    <img src="logo/svg/mogu-logo-horizontal-black.svg" alt="Mogu" width="200">
  </picture>
</h1>

<p align="center"><em>Monthly Grid for U</em></p>

<p align="center">
  See Linear due dates across projects in one native calendar for macOS and Windows.
</p>

<p align="center"><a href="README.ko.md">한국어</a> | <strong>English</strong></p>

<p align="center">
  <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.6/Mogu-0.0.6-macos-arm64.dmg">Download for macOS (Apple Silicon)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/download/v0.0.6/Mogu-0.0.6-windows-x64.msi">Download for Windows (x64)</a>
  · <a href="https://github.com/mogu-app/mogu/releases/tag/v0.0.6">v0.0.6 release notes</a>
</p>

> **v0.0.6 alpha** · The macOS app is not notarized and the Windows installer has no publisher signature. If your work device blocks installation, contact your administrator.

<a href="https://mogu-one.vercel.app/?lang=en#demo">
  <picture>
    <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/images/month-dark-en.png">
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/month-light-en.png">
    <img src="docs/images/schedule.gif" alt="Mogu monthly calendar. Open the web demo to drag the Invite email issue from No due date to December 16." width="100%">
  </picture>
</a>

<p align="center">
  <strong><a href="https://mogu-one.vercel.app/?lang=en#demo">Try the web demo</a></strong>
  · <a href="docs/images/month-light-en.png">Light mode</a>
  · <a href="docs/images/month-dark-en.png">Dark mode</a>
</p>

## Install Mogu

- **macOS (Apple Silicon)** [(Download)](https://github.com/mogu-app/mogu/releases/download/v0.0.6/Mogu-0.0.6-macos-arm64.dmg) — Open the DMG and drag Mogu to **Applications**.
- **Windows (x64)** [(Download)](https://github.com/mogu-app/mogu/releases/download/v0.0.6/Mogu-0.0.6-windows-x64.msi) — Run the MSI and open Mogu from the **Start** menu.

## Connect Linear

1. Open Mogu and select **Connect Linear**.
2. Keep Mogu open. In your browser, confirm the account and workspace, then grant read and edit access.
3. The calendar opens to **My issues**. Choose **All issues** to see your teammates’ issues too.

## Explore the calendar

- **Change months** with your mouse wheel, trackpad or the arrows next to the month.
- **See a day’s issues** by selecting a date. Drag the left edge of the side panel to resize it. Use the top-right button to close the panel. Reopen it to see today’s issues.
- **Filter** by team, assignee and project. Mogu remembers your filters for each account and workspace.

The calendar includes completed and canceled issues with due dates. Archived issues stay hidden.

## Manage issues

- **Set a due date.** Drag an issue from **No due date** onto a day, or use the `+` next to the issue to assign it to the selected date.
- **Reschedule.** Drag an issue from the calendar or the side panel onto another day.
- **Create an issue.** Select `+` on a date or in the panel, choose a team and enter a title. Use **Details** to add a description or project, then select **Create in Linear**.
- **Change status.** The dot on each card uses your team’s status color. Open a card and select the name next to **Status** to change it.

**Due date and status changes also appear in Linear.** To reverse the last due date assignment or move, select **Undo**.

## Settings and workspaces

- **Appearance** — Select the Mogu logo in the upper left to change the language or theme. Pick an accent color or enter a hex code.
- **Workspaces** — Select the workspace name above the calendar to switch workspaces or add another one.
- **Access** — For an existing read-only connection, choose **Settings → Enable editing** to request edit access. For read-only access with a personal API key, choose **Advanced → Personal key** on the connection screen.

Mogu stores credentials in macOS Keychain or Windows Credential Manager. See [Linear permissions and how to disconnect](docs/LINEAR.md#english).

## Updates

If you use v0.0.4 or earlier, install the latest version manually once. To enable updates, run Mogu from **Applications** on macOS or from the default MSI installation folder on Windows.

Starting with v0.0.5, Mogu checks for updates on launch and downloads them automatically. Select **Restart to update** when the download is ready.

To check manually, select the Mogu logo in the upper left and choose **Settings → Check for updates**.

<details>
<summary>Run the developer demo</summary>

From the repository root, run the following command to explore sample issues without connecting to Linear.

```sh
cargo run --locked --bin mogu -- --demo
```

[Setup and architecture](docs/architecture/README.md) · [Development workflow](docs/WORKFLOW.md) · [Build installers](packaging/README.md) (Korean)

</details>
