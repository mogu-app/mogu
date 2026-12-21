use super::connection::{Failure, connect};
use super::credentials::{StorageError, parse_key};
#[cfg(not(test))]
use super::credentials::{SystemVault, remove_key};
use super::*;
use gpui_kit::component::input::{Input, InputContentType, InputEvent, InputState};
use mogu_core::LoadError;
use mogu_linear::LinearClient;
use mogu_platform::DisconnectMarker;
use std::sync::Arc;

mod oauth;
#[cfg(test)]
mod scenarios;
mod screen;
mod settings;

pub(super) fn tr(ko: &'static str, en: &'static str) -> &'static str {
    if is_english(&locale()) { en } else { ko }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Form,
    Checking,
    Consent,
    Waiting,
    PreferencesFailed,
    RestoreFailed,
    Connected,
    Settings,
    Confirm,
    Deleting,
    DeleteFailed,
}

pub(super) struct Access {
    #[cfg(test)]
    pub(crate) fixture: scenarios::Fixture,
    settings: settings::Settings,
    key: Entity<InputState>,
    id: Entity<InputState>,
    browser: oauth::Browser,
    workspaces: oauth::Workspaces,
    scroll: ScrollHandle,
    scope_info: FocusHandle,
    advanced: FocusHandle,
    personal: FocusHandle,
    remove: FocusHandle,
    step: Step,
    error: Option<Failure>,
    retry_saved: bool,
    saved_key: bool,
    from_form: bool,
    submit: FocusHandle,
    secondary: FocusHandle,
    change_language: FocusHandle,
    pub client: Option<Arc<LinearClient>>,
}

impl Access {
    fn in_settings(&self) -> bool {
        self.step == Step::Settings || (self.step == Step::Confirm && !self.from_form)
    }

    fn marker(&self) -> std::io::Result<DisconnectMarker> {
        self.marker_for(self.workspaces.slot)
    }

    fn marker_for(&self, slot: u64) -> std::io::Result<DisconnectMarker> {
        #[cfg(not(test))]
        return DisconnectMarker::for_slot(slot);
        #[cfg(test)]
        Ok(self.fixture.marker_for(slot))
    }

    pub fn new(window: &mut Window, cx: &mut Context<MonthView>) -> Self {
        let key = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(tr("개인 API 키", "Personal API Key"))
        });
        cx.subscribe_in(&key, window, |view, _, event, window, cx| {
            if view.access.step != Step::Form || !view.access.browser.personal {
                return;
            }
            match event {
                InputEvent::PressEnter { .. } => {
                    view.authenticate(view.access.retry_saved, window, cx)
                }
                InputEvent::Change => {
                    view.access.retry_saved = false;
                    view.access.error = None;
                    cx.notify();
                }
                _ => {}
            }
        })
        .detach();
        // Validate the whole value on submission. Rejecting a keystroke here can
        // leave an earlier, valid ID in the field and authorize the wrong app.
        let id = cx.new(|cx| InputState::new(window, cx).placeholder("Client ID"));
        cx.subscribe_in(&id, window, |view, _, event, window, cx| {
            if view.access.browser.advanced && matches!(event, InputEvent::PressEnter { .. }) {
                view.start_browser(window, cx);
            }
        })
        .detach();
        let scroll = ScrollHandle::new();
        let mut link_focus = || {
            let handle = cx.focus_handle().tab_stop(true);
            let scroll = scroll.clone();
            cx.on_focus(&handle, window, move |view, _, cx| {
                if !view.access.connected() {
                    scroll.scroll_to_bottom();
                    cx.notify();
                }
            })
            .detach();
            handle
        };
        let advanced = link_focus();
        let personal = link_focus();
        let remove = link_focus();
        let change_language = link_focus();
        let secondary = link_focus();
        let scope_info = cx.focus_handle().tab_stop(true);
        let scroll_top = scroll.clone();
        cx.on_focus(&scope_info, window, move |_, _, cx| {
            scroll_top.set_offset(point(px(0.), px(0.)));
            cx.notify();
        })
        .detach();
        let submit = cx.focus_handle().tab_stop(true);
        for focus in [submit.clone(), id.focus_handle(cx)] {
            cx.on_focus(&focus, window, |view, _, cx| {
                if matches!(view.access.step, Step::Form | Step::Consent)
                    && view.access.browser.scope_details
                {
                    view.access.scroll.scroll_to_bottom();
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            scroll,
            scope_info,
            id,
            browser: oauth::Browser::default(),
            workspaces: oauth::Workspaces::new(cx),
            advanced,
            personal,
            remove,
            #[cfg(test)]
            fixture: scenarios::Fixture::default(),
            settings: settings::Settings::new(window, cx),
            key,
            step: Step::Form,
            error: None,
            retry_saved: false,
            saved_key: false,
            from_form: false,
            submit,
            secondary,
            change_language,
            client: None,
        }
    }

    pub fn connected(&self) -> bool {
        self.step == Step::Connected
    }

    pub fn remote_warning(&self) -> bool {
        self.browser.remote_warning
    }

    pub fn changing_grant(&self) -> bool {
        self.client.is_some() && matches!(self.step, Step::Waiting | Step::Checking)
    }

    pub fn checking(&mut self) {
        self.step = Step::Checking;
    }

    pub fn preferences_failed(&mut self, window: &mut Window, cx: &mut Context<MonthView>) {
        self.step = Step::PreferencesFailed;
        window.focus(&self.submit, cx);
        cx.notify();
    }

    pub fn form(&mut self) {
        self.step = Step::Form;
    }

    pub fn expire(&mut self, error: LoadError, window: &mut Window, cx: &mut Context<MonthView>) {
        self.workspaces.dismiss();
        self.browser.remote_warning = false;
        self.cancel_browser();
        if let Some(client) = self.client.take() {
            client.disconnect();
        }
        self.browser.advanced = false;
        self.browser.personal = !self.browser_session();
        self.step = Step::Form;
        self.retry_saved = false;
        self.clear(window, cx);
        if self.browser_session() {
            window.focus(&self.submit, cx);
            self.error = Some(Failure::OAuth(mogu_oauth::Error::Reauthorize));
        } else {
            self.key.update(cx, |entry, cx| entry.focus(window, cx));
            self.error = Some(Failure::Linear(error));
        }
    }

    pub fn show_test_calendar(&mut self) {
        self.step = Step::Connected;
    }

    fn clear(&self, window: &mut Window, cx: &mut Context<MonthView>) {
        self.key.update(cx, |input, cx| {
            input.set_disabled(false, cx);
            input.set_value("", window, cx);
        });
    }
}

pub(super) fn explanation(error: Failure) -> String {
    use LoadError::*;
    use mogu_oauth::Error;
    match error {
        Failure::OAuth(e) => match e {
            Error::ClientId => tr(
                "공개 Client ID만 입력하세요. 키나 비밀값은 사용할 수 없습니다.",
                "Enter only the public Client ID. Never enter keys or secrets.",
            ),
            Error::Denied => tr(
                "승인을 거절했습니다. 필요할 때 다시 요청하세요.",
                "Permission denied. You can try again later.",
            ),
            Error::Cancelled => tr("연결 요청을 취소했습니다.", "Authorization canceled."),
            Error::Timeout => tr(
                "승인 시간이 지났습니다. 다시 시도하세요.",
                "Authorization timed out. Try again.",
            ),
            Error::AlreadyConnected => tr(
                "다른 창에서 저장한 연결이 있습니다. 앱을 다시 열어 연결을 확인하세요.",
                "Another window saved a connection. Reopen Mogu to check it.",
            ),
            Error::AccountMismatch => tr(
                "같은 사용자와 워크스페이스로 승인하세요.",
                "Approve with the same user and workspace.",
            ),
            Error::Reauthorize => tr(
                "연결이 만료되었습니다. 연결 해제 후 다시 승인하세요.",
                "Access expired. Disconnect and authorize again.",
            ),
            Error::Storage => tr(
                "저장소와 Client ID를 확인하고 다른 Mogu 창을 닫은 후 다시 시도하세요.",
                "Check storage and the Client ID. Close other Mogu windows and retry.",
            ),
            Error::Loopback => tr(
                "기기에서 승인을 받을 수 없습니다. 47821 포트를 확인하세요.",
                "Cannot receive approval. Check local port 47821.",
            ),
            Error::RateLimited => tr("잠시 후 다시 시도하세요.", "Rate limited. Try again later."),
            _ => tr(
                "승인에 실패했습니다. 브라우저와 네트워크를 확인하고 다시 시도하세요.",
                "Authorization failed. Check the browser and network, then retry.",
            ),
        },
        Failure::Credentials(StorageError::Read) => tr(
            "키를 읽을 수 없습니다. 기기의 자격 증명 저장소를 확인해 주세요.",
            "Couldn’t read your key. Check your system credential store.",
        ),
        Failure::Credentials(StorageError::Save) => tr(
            "키를 저장하지 못했습니다. 기기의 자격 증명 저장소를 확인하고 다시 시도해 주세요.",
            "Couldn’t save your key. Check your system credential store and try again.",
        ),
        Failure::Credentials(StorageError::Delete) => tr(
            "연결 해제가 완료되지 않았습니다. 다시 시도해 주세요.",
            "Disconnect didn’t finish. Try disconnecting again.",
        ),
        Failure::Linear(Unauthorized) => tr(
            "키가 유효하지 않습니다. 개인 API 키를 다시 입력해 주세요.",
            "Invalid key. Enter your Personal API Key again.",
        ),
        Failure::Linear(Forbidden) => tr(
            "읽기 권한이 없습니다. Linear에서 키 권한을 확인해 주세요.",
            "Check that your key has read access in Linear.",
        ),
        Failure::Linear(Network) => tr(
            "Linear에 연결할 수 없습니다. 네트워크를 확인하고 다시 시도해 주세요.",
            "Can’t reach Linear. Check your connection and try again.",
        ),
        Failure::Linear(InvalidResponse) => tr(
            "Linear 응답을 확인하지 못했습니다. 다시 시도해 주세요.",
            "Couldn’t verify the response from Linear. Try again.",
        ),
        Failure::Linear(RateLimited {
            retry_after_seconds: Some(s),
        }) => {
            return if is_english(&locale()) {
                format!("Rate limit reached. Try again in {s} seconds.")
            } else {
                format!("요청 한도에 도달했습니다. {s}초 후 다시 시도해 주세요.")
            };
        }
        Failure::Linear(RateLimited { .. }) => tr(
            "요청 한도에 도달했습니다. 잠시 후 다시 시도해 주세요.",
            "Rate limit reached. Try again later.",
        ),
    }
    .into()
}

impl MonthView {
    pub(super) fn request_edit_access(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.demo
            || !matches!(self.access.step, Step::Connected | Step::Settings)
            || !self.access.client.as_ref().is_some_and(|c| !c.can_edit())
            || self.board.identity().is_none()
        {
            return;
        }
        self.access.error = None;
        self.access.step = Step::Consent;
        self.access.browser.scope_details = false;
        self.access.browser.advanced = false;
        window.focus(&self.access.secondary, cx);
        cx.notify();
    }

    pub(super) fn authenticate(
        &mut self,
        stored: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.demo
            || self.access.step != Step::Form
            || self.access.browser_session()
            || self.access.workspaces.slot != 0
            || self.access.browser.blocked
        {
            return;
        }
        let entered = if stored {
            None
        } else if let Some(key) = parse_key(&self.access.key.read(cx).value()) {
            Some(key)
        } else {
            self.access.error = Some(Failure::Linear(LoadError::Unauthorized));
            self.access
                .key
                .update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
            return;
        };
        self.access.error = None;
        self.access.retry_saved = false;
        self.access.step = Step::Checking;
        let epoch = self.board.begin_session();
        let expected = self.local.prefs.workspace_slots.get(&0).cloned();
        let marker = self.access.marker();
        let executor = cx.background_executor().clone();
        #[cfg(test)]
        let fixture = self.access.fixture.clone();
        cx.spawn_in(window, async move |view, cx| {
            #[cfg(not(test))]
            let vault = SystemVault::new(cx);
            #[cfg(test)]
            let vault = fixture.clone();
            let result = async {
                if stored {
                    let pending = executor
                        .spawn(async move { marker.and_then(|m| m.pending()) })
                        .await
                        .map_err(|_| StorageError::Read)?;
                    if pending {
                        return Err(Failure::Credentials(StorageError::Delete));
                    }
                }
                connect(&vault, entered, async move |key| {
                    executor
                        .spawn(async move {
                            #[cfg(not(test))]
                            let client = Arc::new(LinearClient::new(key));
                            #[cfg(test)]
                            let client = Arc::new(fixture.client(key));
                            let identity = client.identity()?;
                            if expected.is_some_and(|(workspace, user)| {
                                workspace != identity.workspace.id || user != identity.viewer.id
                            }) {
                                return Err(LoadError::Unauthorized);
                            }
                            Ok((client, identity))
                        })
                        .await
                })
                .await
            }
            .await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.board.epoch() != epoch {
                    return;
                }
                view.access.step = Step::Form;
                match result {
                    Ok(Some((client, identity))) => {
                        view.access.saved_key = true;
                        view.access.clear(window, cx);
                        view.attach_client(client, identity, false, window, cx);
                    }
                    Ok(None) => view.access.saved_key = false,
                    Err(error @ Failure::Credentials(StorageError::Delete)) => {
                        view.access.step = Step::DeleteFailed;
                        view.access.error = Some(error);
                        window.focus(&view.access.submit, cx);
                    }
                    Err(error) => {
                        view.access.browser.personal = true;
                        view.access.saved_key |= stored;
                        if matches!(
                            error,
                            Failure::Linear(LoadError::Unauthorized | LoadError::Forbidden)
                        ) {
                            view.access.clear(window, cx);
                        } else {
                            view.access.retry_saved = stored;
                        }
                        view.access.error = Some(error);
                    }
                }
                if view.access.step == Step::Form && !view.access.browser.personal {
                    window.focus(&view.access.submit, cx);
                } else if view.access.step == Step::Form {
                    view.access.key.update(cx, |input, cx| {
                        input.set_disabled(false, cx);
                        input.focus(window, cx);
                    });
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn attach_client(
        &mut self,
        client: Arc<LinearClient>,
        identity: mogu_core::Identity,
        preserve_month: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = self.access.client.replace(client) {
            old.disconnect();
        }
        if !preserve_month {
            self.calendar.navigate(Navigation::Today, today());
        }
        self.request_lifetime = None;
        let epoch = self.board.begin_session();
        let saved = self.local.prefs.filters(&identity);
        let changed = self.remember_workspace(&identity);
        if self.local.prefs.select_account(&identity) || changed {
            self.persist(cx);
        }
        self.board.attach(epoch, identity, saved);
        self.grid_changed(window, cx);
        self.access.step = Step::Connected;
        window.focus(&self.navigation_focus[1], cx);
        self.refresh(window, cx);
    }

    fn disconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.access.step, Step::Confirm | Step::DeleteFailed) {
            return;
        }
        if self.demo {
            cx.quit();
            return;
        }
        // Publish the empty marker before returning to the event loop. GPUI
        // may stop waiting for outstanding OS operations during shutdown.
        let marker = self.access.marker();
        let marked = marker.as_ref().is_ok_and(|m| m.begin().is_ok());
        let cleared = self.clear_account();
        let mut remaining = self.local.prefs.clone();
        remaining
            .workspace_slots
            .remove(&self.access.workspaces.slot);
        remaining.active_slot = remaining
            .workspace_slots
            .keys()
            .next()
            .copied()
            .unwrap_or_default();
        let epoch = self.board.begin_session();
        self.calendar.selected = None;
        self.grid_changed(window, cx);
        if let Some(client) = self.access.client.take() {
            client.disconnect();
        }
        let previous_warning =
            self.access.step == Step::DeleteFailed && self.access.browser.remote_warning;
        let browser = self.access.remove_browser(self.client_id(), cx);
        self.access.step = Step::Deleting;
        self.access.error = None;
        self.access.clear(window, cx);
        let removal = if self.access.workspaces.slot == 0 {
            #[cfg(not(test))]
            let task = remove_key(cx);
            #[cfg(test)]
            let task = self.access.fixture.remove(cx);
            task
        } else {
            Task::ready(Ok(()))
        };
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |view, cx| {
            let remote = browser.await;
            // Local deletion can fail after the remote token was discarded.
            // A retry cannot revoke that token or clear its warning.
            let warn = previous_warning || matches!(remote, Ok(false));
            let result = async {
                remote.map_err(|_| StorageError::Delete)?;
                removal.await?;
                if !cleared.ok_or(StorageError::Delete)?.await.unwrap_or(false) || !marked {
                    return Err(StorageError::Delete);
                }
                // Keep the marker and the original registry available for retry
                // until both the OS and the updated registry are durable.
                let saved = view
                    .update(cx, |v, _| v.enqueue_snapshot(remaining.clone()))
                    .ok()
                    .flatten()
                    .ok_or(StorageError::Delete)?;
                if !saved.await.unwrap_or(false) {
                    return Err(StorageError::Delete);
                }
                executor
                    .spawn(async move { marker.and_then(|m| m.finish()) })
                    .await
                    .map_err(|_| StorageError::Delete)?;
                Ok::<_, StorageError>(())
            }
            .await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.board.epoch() != epoch {
                    return;
                }
                match result {
                    Ok(()) => {
                        view.access.browser = oauth::Browser::default();
                        view.access.browser.remote_warning = warn;
                        view.access.step = Step::Form;
                        view.access.saved_key = false;
                        view.access.retry_saved = false;
                        view.access.from_form = false;
                        view.local.prefs = remaining;
                        view.access
                            .workspaces
                            .forget_active(view.local.prefs.active_slot);
                        if !view.local.prefs.workspace_slots.is_empty() {
                            view.restore_connection(window, cx);
                        } else {
                            window.focus(&view.access.submit, cx);
                        }
                    }
                    Err(error) => {
                        view.access.browser.remote_warning = warn;
                        view.access.error = Some(error.into());
                        view.access.step = Step::DeleteFailed;
                        window.focus(&view.access.submit, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.access.workspaces.showing() {
            return;
        }
        // The native menu can leave the state picker open with a pending response.
        self.dismiss_state_menu();
        self.access.settings.reset_for_open();
        self.access.step = Step::Settings;
        window.focus(&self.access.settings.close, cx);
        cx.notify();
    }

    pub(super) fn account_control(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let label = tr("환경설정", "Settings");
        let name = self
            .board
            .identity()
            .map(|i| format!("{} · {}", i.workspace.name, i.viewer.name))
            .unwrap_or_default();
        let hint = if name.is_empty() {
            label.to_owned()
        } else {
            format!("{label} · {name}")
        };
        div().flex_none().child(
            control("account", hint.clone(), &self.access.secondary, colors)
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
                .flex_none()
                .rounded(px(GAP))
                .hover(|s| s.bg(colors.subtle))
                .on_click(cx.listener(|view, _, window, cx| view.open_settings(window, cx)))
                .child(
                    div()
                        .size(px(BUTTON))
                        .flex()
                        .items_center()
                        .justify_center()
                        .group("settings-symbol")
                        .child(
                            svg()
                                .data(include_bytes!("../../../logo/svg/mogu-symbol-black.svg"))
                                .text_color(colors.logo)
                                .size(px(24.))
                                .group_hover("settings-symbol", |s| s.opacity(0.)),
                        )
                        .child(
                            div()
                                .absolute()
                                .opacity(0.)
                                .group_hover("settings-symbol", |s| s.opacity(1.))
                                .child(Icon::new(assets::IconName::Settings).size(px(18.))),
                        ),
                ),
        )
    }

    fn cancel_disconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.access.from_form {
            self.access.step = Step::Form;
            window.focus(&self.access.remove, cx);
        } else {
            self.access.step = Step::Settings;
            window.focus(&self.access.settings.disconnect, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod composition;

#[cfg(test)]
mod tests {
    use super::{Failure, LoadError, MonthView, today};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext, TestAppContext, WindowOptions};

    #[gpui_kit::test]
    fn missing_key_stays_in_the_masked_form(cx: &mut TestAppContext) {
        let (handle, view) = cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| MonthView::new(today(), window, cx))
            })
            .unwrap()
        });
        for scale in [1.25, 1.5, 2.] {
            cx.simulate_window_scale_factor_change(handle, scale);
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(window.scale_factor(), scale);
                if window.try_find("advanced").is_some() {
                    window.click("advanced", cx);
                    window.click("personal", cx);
                }
                assert!(view.read(cx).access.key.read(cx).presentation().is_masked());
                window.click("continue", cx);
                let view = view.read(cx);
                assert!(view.board.identity().is_none() && view.access.client.is_none());
                assert_eq!(
                    view.access.error,
                    Some(Failure::Linear(LoadError::Unauthorized))
                );
            })
            .unwrap();
        }
    }
}
