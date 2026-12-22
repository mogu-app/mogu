//! One updater for the lifetime of the window, independent of Linear sessions.
use super::*;
use gpui_updater::{ErrorKind, UpdateStatus, Updater};
use std::rc::Rc;

mod source;
#[cfg(test)]
mod tests;

pub(super) struct Updates {
    service: Option<Entity<Updater>>,
    shortcut: FocusHandle,
    auto_download: bool,
    restart: Restart,
    holds: Rc<()>,
}

#[derive(PartialEq, Eq)]
enum Restart {
    Idle,
    Requested,
    Failed,
}

// The single macOS window must stay alive through the two renames used
// to swap the app bundle. Recheck for new work before honouring a deferred close.
#[cfg(target_os = "macos")]
#[derive(Default)]
struct InstallGuard {
    installing: bool,
    close_requested: bool,
}

#[cfg(target_os = "macos")]
impl Global for InstallGuard {}

#[cfg(target_os = "macos")]
impl InstallGuard {
    fn should_quit(&mut self, installing: bool, idle: bool) -> bool {
        self.installing = installing;
        !installing && std::mem::take(&mut self.close_requested) && idle
    }
}

#[cfg(target_os = "macos")]
pub(super) fn defer_close(cx: &mut App) -> bool {
    if cx
        .try_global::<InstallGuard>()
        .is_some_and(|guard| guard.installing)
    {
        cx.global_mut::<InstallGuard>().close_requested = true;
        true
    } else {
        false
    }
}

impl Updates {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            service: None,
            shortcut: cx.focus_handle().tab_stop(true),
            auto_download: false,
            restart: Restart::Idle,
            holds: Rc::new(()),
        }
    }

    pub(super) fn enabled(&self) -> bool {
        self.service.is_some()
    }

    // A write may outlive its panel and even the active workspace.
    #[must_use]
    pub(super) fn defer_restart(&self) -> Rc<()> {
        self.holds.clone()
    }

    fn status<'a>(&self, cx: &'a App) -> Option<&'a UpdateStatus> {
        self.service.as_ref().map(|u| u.read(cx).status())
    }
}

fn installed(exe: &std::path::Path) -> bool {
    // Never turn a bare cargo executable into a bundle, or apply an MSI to a
    // portable copy. The published Windows installer has a fixed destination.
    #[cfg(target_os = "macos")]
    {
        let bundle = "Applications/Mogu.app/Contents/MacOS/mogu";
        exe == std::path::Path::new("/").join(bundle)
            || std::env::home_dir().is_some_and(|home| exe == home.join(bundle))
    }
    #[cfg(windows)]
    {
        std::env::var_os("ProgramFiles").is_some_and(|dir| {
            let expected = std::path::PathBuf::from(dir).join("Mogu").join("mogu.exe");
            exe.as_os_str().eq_ignore_ascii_case(expected.as_os_str())
        })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = exe;
        false
    }
}

impl MonthView {
    pub(super) fn start_updates(&mut self, _window: &Window, cx: &mut Context<Self>) {
        if cfg!(any(test, debug_assertions))
            || !std::env::current_exe().is_ok_and(|p| installed(&p))
        {
            return;
        }
        if let Some((source, config)) = source::configured() {
            #[cfg(target_os = "macos")]
            _window.on_window_should_close(cx, |_, cx| !defer_close(cx));
            let service = cx.new(|cx| Updater::new(source, config, cx));
            self.observe_updates(service, cx);
        }
    }

    fn observe_updates(&mut self, service: Entity<Updater>, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        cx.set_global(InstallGuard::default());
        cx.observe(&service, |view, service, cx| {
            #[cfg(target_os = "macos")]
            {
                let installing = matches!(service.read(cx).status(), UpdateStatus::Installing);
                let idle = view.restart_allowed(cx);
                if cx
                    .global_mut::<InstallGuard>()
                    .should_quit(installing, idle)
                {
                    cx.defer(|cx| cx.quit());
                    return;
                }
            }
            // A cancelled transfer returns to Available, too. Consume the
            // automatic request once so a cancellation cannot restart it.
            match service.read(cx).status() {
                UpdateStatus::Available(_) if std::mem::take(&mut view.updates.auto_download) => {
                    service.update(cx, |u, cx| u.download_and_install(cx));
                }
                UpdateStatus::UpToDate | UpdateStatus::Errored(_) => {
                    view.updates.auto_download = false;
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        self.updates.service = Some(service);
        self.update_action(Action::Check, cx);
    }

    pub(super) fn restart_allowed(&self, cx: &App) -> bool {
        self.updates.restart == Restart::Idle
            && Rc::strong_count(&self.updates.holds) == 1
            && !self.compose.has_draft()
            && self.access.allows_restart()
            && !cx.has_active_drag()
    }

    fn update_action(&mut self, expected: Action, cx: &mut Context<Self>) {
        let Some(service) = self.updates.service.clone() else {
            return;
        };
        // Validate again at dispatch: a queued click must never turn into
        // a restart or trigger an install from an earlier, failed check.
        if self.updates.restart != Restart::Idle
            || action(service.read(cx).status()) != Some(expected)
        {
            return;
        }
        match expected {
            Action::Check => {
                self.updates.auto_download = true;
                service.update(cx, |u, cx| u.check(cx));
            }
            Action::Download => service.update(cx, |u, cx| u.download_and_install(cx)),
            Action::Cancel => service.update(cx, |u, cx| u.cancel(cx)),
            Action::Restart => {
                if !self.restart_allowed(cx) {
                    return;
                }
                self.updates.restart = Restart::Requested;
                service.update(cx, |u, cx| u.restart(cx));
                // GPUI consumes its restart path even when the OS launcher
                // cannot start. Never retry a restart with that path missing.
                let timeout = cx
                    .background_executor()
                    .timer(std::time::Duration::from_secs(5));
                cx.spawn(async move |view, cx| {
                    timeout.await;
                    let _ = view.update(cx, |view, cx| {
                        view.updates.restart = Restart::Failed;
                        cx.notify();
                    });
                })
                .detach();
                cx.notify();
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Check,
    Download,
    Cancel,
    Restart,
}

fn action(status: &UpdateStatus) -> Option<Action> {
    match status {
        UpdateStatus::Idle | UpdateStatus::UpToDate | UpdateStatus::Errored(_) => {
            Some(Action::Check)
        }
        UpdateStatus::Available(_) => Some(Action::Download),
        UpdateStatus::Downloading { .. } => Some(Action::Cancel),
        UpdateStatus::Staged(_) => Some(Action::Restart),
        _ => None,
    }
}

fn message(status: &UpdateStatus) -> String {
    match status {
        UpdateStatus::Idle => tr("업데이트", "Updates").into(),
        UpdateStatus::Checking => tr("확인 중…", "Checking…").into(),
        UpdateStatus::UpToDate => tr("최신 버전입니다", "You're up to date").into(),
        UpdateStatus::Available(v) => format!("v{v} {}", tr("사용 가능", "available")),
        UpdateStatus::Downloading { downloaded, total } => {
            let label = tr("다운로드 중", "Downloading");
            match total {
                Some(n) if *n > 0 => {
                    let percent = downloaded.min(n).saturating_mul(100) / n;
                    format!("{label} {percent}%")
                }
                _ => format!("{label}…"),
            }
        }
        UpdateStatus::Staged(v) => format!("v{v} {}", tr("준비 완료", "ready")),
        UpdateStatus::Errored(error) => match error.kind() {
            ErrorKind::Verification | ErrorKind::Metadata => {
                tr("업데이트를 검증하지 못했어요", "Couldn’t verify the update")
            }
            ErrorKind::Permission => tr(
                "설치 권한을 확인해 주세요",
                "Check installation permissions",
            ),
            ErrorKind::Location => tr("앱 설치 위치를 확인해 주세요", "Check the app’s location"),
            ErrorKind::Network => tr(
                "네트워크 연결을 확인해 주세요",
                "Check your network connection",
            ),
            _ => tr(
                "업데이트를 완료하지 못했어요",
                "Couldn’t complete the update",
            ),
        }
        .into(),
        _ => tr("업데이트 준비 중…", "Preparing update…").into(),
    }
}

impl MonthView {
    fn restart_hint(&self) -> &'static str {
        match self.updates.restart {
            Restart::Requested => tr("재시작 중…", "Restarting…"),
            Restart::Failed => tr("Mogu를 종료하고 다시 열어 주세요", "Quit and reopen Mogu"),
            Restart::Idle => tr(
                "작업을 마친 후 재시작하세요",
                "Finish your work before restarting",
            ),
        }
    }

    // No extra toolbar control until a verified update is ready.
    pub(super) fn update_shortcut(&self, colors: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let UpdateStatus::Staged(v) = self.updates.status(cx)? else {
            return None;
        };
        let label = format!("{} · v{v}", tr("업데이트 및 재시작", "Restart to update"));
        let enabled = self.restart_allowed(cx);
        let hint = if enabled {
            label
        } else {
            self.restart_hint().into()
        };
        if self.updates.restart == Restart::Failed {
            return Some(
                div().child(
                    Type::Caption
                        .apply(div())
                        .text_color(colors.error)
                        .id("update-restart-failed")
                        .test_support()
                        .aria_label(hint.clone())
                        .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                        .child(tr("재시작 실패", "Restart failed")),
                ),
            );
        }
        Some(
            div().flex_none().child(
                control(
                    "update-restart",
                    hint.clone(),
                    &self.updates.shortcut,
                    colors,
                )
                .rounded(px(12.))
                .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                .when(enabled, |s| {
                    s.on_click(
                        cx.listener(|view, _, _, cx| view.update_action(Action::Restart, cx)),
                    )
                })
                .when(!enabled, |s| s.cursor_default().opacity(0.6))
                .child(button_face(
                    tr("업데이트 및 재시작", "Restart to update"),
                    None,
                    colors,
                )),
            ),
        )
    }

    pub(super) fn update_row(
        &self,
        focus: &FocusHandle,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(status) = self.updates.status(cx) else {
            return div();
        };
        let blocked = matches!(status, UpdateStatus::Staged(_)) && !self.restart_allowed(cx);
        let detail = if blocked {
            self.restart_hint().into()
        } else {
            message(status)
        };
        div()
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        Type::Button
                            .apply(div())
                            .child(concat!("Mogu ", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        Type::Caption
                            .apply(div())
                            .id("update-status")
                            .test_support()
                            .aria_label(detail.clone())
                            .text_color(if matches!(status, UpdateStatus::Errored(_)) {
                                colors.error
                            } else {
                                colors.muted
                            })
                            .child(detail),
                    ),
            )
            .when_some(
                action(status).filter(|_| self.updates.restart == Restart::Idle),
                |row, requested| {
                    let label = match requested {
                        Action::Restart => tr("업데이트 및 재시작", "Restart to update"),
                        Action::Check if matches!(status, UpdateStatus::Errored(_)) => {
                            tr("다시 시도", "Retry")
                        }
                        Action::Check => tr("업데이트 확인", "Check for updates"),
                        Action::Download => tr("다운로드", "Download"),
                        Action::Cancel => tr("취소", "Cancel"),
                    };
                    row.child(
                        control("update-action", label, focus, colors)
                            .flex_none()
                            .rounded(px(12.))
                            .when(!blocked, |s| {
                                s.hover(|s| s.bg(colors.subtle)).on_click(cx.listener(
                                    move |view, _, _, cx| view.update_action(requested, cx),
                                ))
                            })
                            .when(blocked, |s| s.cursor_default().opacity(0.6))
                            .child(
                                Type::Button
                                    .apply(div())
                                    .py(px(8.))
                                    .px(px(10.))
                                    .rounded(px(GAP))
                                    .when(requested == Action::Restart, |b| {
                                        b.bg(colors.accent.fill)
                                            .text_color(colors.accent.foreground)
                                    })
                                    .child(label),
                            ),
                    )
                },
            )
    }
}
