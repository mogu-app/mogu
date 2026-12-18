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

#[cfg(test)]
mod scenarios;
mod settings;

pub(super) fn tr(ko: &'static str, en: &'static str) -> &'static str {
    if is_english(&locale()) { en } else { ko }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Form,
    Checking,
    Connected,
    Settings,
    Confirm,
    Deleting,
    DeleteFailed,
}

pub(super) struct Access {
    #[cfg(test)]
    fixture: scenarios::Fixture,
    settings: settings::Settings,
    key: Entity<InputState>,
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
    fn marker(&self) -> std::io::Result<DisconnectMarker> {
        #[cfg(not(test))]
        return DisconnectMarker::local();
        #[cfg(test)]
        Ok(self.fixture.marker())
    }

    pub fn new(window: &mut Window, cx: &mut Context<MonthView>) -> Self {
        let key = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(tr("개인 API 키", "Personal API Key"))
        });
        cx.subscribe_in(&key, window, |view, _, event, window, cx| {
            if view.access.step != Step::Form {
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
        Self {
            #[cfg(test)]
            fixture: scenarios::Fixture::default(),
            settings: settings::Settings::new(window, cx),
            key,
            step: Step::Form,
            error: None,
            retry_saved: false,
            saved_key: false,
            from_form: false,
            submit: cx.focus_handle().tab_stop(true),
            secondary: cx.focus_handle().tab_stop(true),
            change_language: cx.focus_handle().tab_stop(true),
            client: None,
        }
    }

    pub fn connected(&self) -> bool {
        self.step == Step::Connected
    }

    pub fn checking(&mut self) {
        self.step = Step::Checking;
    }

    pub fn form(&mut self) {
        self.step = Step::Form;
    }

    pub fn expire(&mut self, error: LoadError, window: &mut Window, cx: &mut Context<MonthView>) {
        self.client = None;
        self.step = Step::Form;
        self.retry_saved = false;
        self.clear(window, cx);
        self.key.update(cx, |entry, cx| entry.focus(window, cx));
        self.error = Some(Failure::Linear(error));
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
    match error {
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
    pub(super) fn authenticate(
        &mut self,
        stored: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.demo || self.access.step != Step::Form {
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
                        let saved = view.local.prefs.filters(&identity);
                        if view.local.prefs.select_account(&identity) {
                            view.persist(cx);
                        }
                        if view.board.attach(epoch, identity, saved) {
                            view.access.client = Some(client);
                            view.access.step = Step::Connected;
                            view.calendar.navigate(Navigation::Today, today());
                            window.focus(&view.navigation_focus[1], cx);
                            view.refresh(window, cx);
                        }
                    }
                    Ok(None) => view.access.saved_key = false,
                    Err(error @ Failure::Credentials(StorageError::Delete)) => {
                        view.access.step = Step::DeleteFailed;
                        view.access.error = Some(error);
                        window.focus(&view.access.submit, cx);
                    }
                    Err(error) => {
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
                if view.access.step == Step::Form {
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
        let epoch = self.board.begin_session();
        self.calendar.selected = None;
        self.grid_changed(window, cx);
        self.access.client = None;
        self.access.step = Step::Deleting;
        self.access.error = None;
        self.access.clear(window, cx);
        #[cfg(not(test))]
        let removal = remove_key(cx);
        #[cfg(test)]
        let removal = self.access.fixture.remove(cx);
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |view, cx| {
            let result = async {
                removal.await?;
                if !cleared.ok_or(StorageError::Delete)?.await.unwrap_or(false) || !marked {
                    return Err(StorageError::Delete);
                }
                executor
                    .spawn(async move { marker.and_then(|m| m.finish()) })
                    .await
                    .map_err(|_| StorageError::Delete)
            }
            .await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.board.epoch() != epoch {
                    return;
                }
                match result {
                    Ok(()) => {
                        view.access.step = Step::Form;
                        view.access.saved_key = false;
                        view.access.retry_saved = false;
                        view.access.from_form = false;
                        view.access
                            .key
                            .update(cx, |input, cx| input.focus(window, cx));
                    }
                    Err(error) => {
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

    pub(super) fn account_control(
        &self,
        compact: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = tr("환경설정", "Settings");
        let name = self
            .board
            .identity()
            .map(|i| format!("{} · {}", i.workspace.name, i.viewer.name))
            .unwrap_or_default();
        div()
            .flex()
            .items_center()
            .min_w_0()
            .ml(px(GAP))
            .gap(px(GAP))
            .when(!compact, |row| {
                row.child(
                    Type::Caption
                        .apply(div())
                        .min_w_0()
                        .truncate()
                        .text_color(colors.muted)
                        .child(name.clone()),
                )
            })
            .child(
                control("account", label, &self.access.secondary, colors)
                    .when(!name.is_empty(), |s| {
                        s.tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
                    })
                    .flex_none()
                    .rounded(px(GAP))
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.access.step = Step::Settings;
                        window.focus(&view.access.settings.close, cx);
                        cx.notify();
                    }))
                    .child(Type::Button.apply(div()).p(px(GAP)).child(label)),
            )
    }

    fn cancel_disconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.access.from_form {
            self.access.step = Step::Form;
            window.focus(&self.access.secondary, cx);
        } else {
            self.access.step = Step::Settings;
            window.focus(&self.access.settings.disconnect, cx);
        }
        cx.notify();
    }

    pub(super) fn access_screen(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let stage = self.access.step;
        if stage == Step::Settings {
            return self.settings_screen(colors, cx);
        }
        let leaving = matches!(stage, Step::Confirm | Step::Deleting | Step::DeleteFailed);
        let busy = matches!(stage, Step::Checking | Step::Deleting);
        let heading = if leaving {
            tr("Linear 연결을 해제할까요?", "Disconnect Linear?")
        } else {
            tr("Linear 연결", "Connect to Linear")
        };
        let copy = if leaving {
            tr(
                "이 기기에서 저장한 키와 불러온 이슈가 삭제됩니다. Linear 원본은 유지됩니다.",
                "Your key and loaded issues will be removed from this device. Linear stays unchanged.",
            )
        } else {
            tr(
                "개인 API 키로 내 이슈의 마감일을 확인하세요. 키는 기기의 보안 저장소에만 저장됩니다.",
                "See your issue deadlines with a personal API key. Your key stays in this device’s secure credential store.",
            )
        };
        let label = match stage {
            Step::Confirm => tr("연결 해제", "Disconnect"),
            Step::Deleting => tr("삭제 중…", "Removing…"),
            Step::Checking => tr("연결 확인 중…", "Connecting…"),
            _ if self.access.error.is_some() => tr("다시 시도", "Retry"),
            _ => tr("연결", "Connect"),
        };
        let cancel = tr("취소", "Cancel");
        let remove = tr("저장한 키 삭제", "Remove saved key");
        let lang = tr("English", "한국어");
        let buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(GAP))
            .when(!leaving && !busy, |bar| {
                bar.child(
                    control("language", lang, &self.access.change_language, colors)
                        .rounded(px(GAP))
                        .hover(|s| s.bg(colors.subtle))
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.local.prefs.language = tr("en", "ko").into();
                            view.apply_preferences(window, cx);
                            view.persist(cx);
                            cx.notify();
                        }))
                        .child(Type::Button.apply(div()).p(px(GAP)).child(lang)),
                )
            })
            .when(stage == Step::Form && self.access.saved_key, |bar| {
                bar.child(
                    control("remove-key", remove, &self.access.secondary, colors)
                        .rounded(px(GAP))
                        .hover(|s| s.bg(colors.subtle))
                        .on_click(cx.listener(|view, _, window, cx| {
                            view.access.from_form = true;
                            view.access.step = Step::Confirm;
                            window.focus(&view.access.secondary, cx);
                            cx.notify();
                        }))
                        .child(Type::Button.apply(div()).p(px(GAP)).child(remove)),
                )
            })
            .child(div().flex_1())
            .when(stage == Step::Confirm, |bar| {
                bar.child(
                    control("cancel", cancel, &self.access.secondary, colors)
                        .rounded(px(GAP))
                        .hover(|s| s.bg(colors.subtle))
                        .on_click(
                            cx.listener(|view, _, window, cx| view.cancel_disconnect(window, cx)),
                        )
                        .child(Type::Button.apply(div()).p(px(GAP)).child(cancel)),
                )
            })
            .when_else(
                busy,
                |bar| bar.child(Type::Button.apply(div()).p(px(GAP)).child(label)),
                |bar| {
                    bar.child(
                        control("continue", label, &self.access.submit, colors)
                            .rounded(px(12.))
                            .hover(|s| s.bg(colors.subtle))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                if leaving {
                                    view.disconnect(window, cx);
                                } else {
                                    view.authenticate(view.access.retry_saved, window, cx);
                                }
                            }))
                            .child(button_face(label, None, colors)),
                    )
                },
            );
        Type::Body
            .apply(div().font(theme::system_font()))
            .size_full()
            .flex()
            .bg(colors.surface)
            .text_color(colors.text)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if view.access.step == Step::Confirm && event.keystroke.key == "escape" {
                    view.cancel_disconnect(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .id("access-scroll")
                    .overflow_y_scroll()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .p(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .my_auto()
                            .flex_col()
                            .w_full()
                            .max_w(px(384.))
                            .gap(px(16.))
                            .child(
                                svg()
                                    .data(include_bytes!("../../../logo/svg/mogu-symbol-black.svg"))
                                    .text_color(colors.logo)
                                    .size(px(44.)),
                            )
                            .child(Type::Month.apply(div()).child(heading))
                            .child(div().text_color(colors.muted).child(copy))
                            .when(!leaving, |s| {
                                s.child(
                                    Input::new(&self.access.key)
                                        .content_type(InputContentType::Password)
                                        .h(px(40.))
                                        .disabled(busy),
                                )
                            })
                            .when(self.local.warning, |s| {
                                s.child(div().text_color(colors.warning).child(tr(
                                    "기기 설정을 읽거나 저장하지 못했습니다.",
                                    "Couldn’t read or save settings.",
                                )))
                            })
                            .when_some(
                                self.access.error.filter(|_| stage != Step::Confirm),
                                |s, error| {
                                    s.child(
                                        div().text_color(colors.error).child(explanation(error)),
                                    )
                                },
                            )
                            .child(buttons),
                    ),
            )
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
