use super::*;
use gpui_kit::component::ThemeMode;

const MODES: [(Mode, &str, &str, &str); 3] = [
    (Mode::System, "system", "시스템", "System"),
    (Mode::Light, "light", "라이트", "Light"),
    (Mode::Dark, "dark", "다크", "Dark"),
];
const ACCENTS: [(Accent, &str, &str, &str); 6] = [
    (
        Accent::ButterYellow,
        "butter-yellow",
        "버터 옐로우",
        "Butter Yellow",
    ),
    (
        Accent::TangerineOrange,
        "tangerine-orange",
        "탠저린 오렌지",
        "Tangerine Orange",
    ),
    (Accent::CoralPink, "coral-pink", "코랄 핑크", "Coral Pink"),
    (Accent::Lime, "lime", "라임", "Lime"),
    (Accent::Lavender, "lavender", "라벤더", "Lavender"),
    (Accent::Monochrome, "monochrome", "모노크롬", "Monochrome"),
];

pub(super) struct Settings {
    pub(super) close: FocusHandle,
    modes: [FocusHandle; 3],
    accents: [FocusHandle; 6],
    languages: [FocusHandle; 2],
    edit: FocusHandle,
    pub(super) disconnect: FocusHandle,
    scroll: ScrollHandle,
}

impl Settings {
    pub(super) fn new(window: &mut Window, cx: &mut Context<MonthView>) -> Self {
        Mode::System
            .resolve(window.appearance(), Accent::default())
            .accent
            .apply(cx);
        let scroll = ScrollHandle::new();
        let close = cx.focus_handle().tab_stop(true);
        let mut focus = |section| {
            let handle = cx.focus_handle().tab_stop(true);
            let scroll = scroll.clone();
            cx.on_focus(&handle, window, move |_, _, cx| {
                if section == 3 {
                    scroll.scroll_to_bottom();
                } else {
                    scroll.scroll_to_item(section);
                }
                cx.notify();
            })
            .detach();
            handle
        };
        Self {
            close,
            modes: std::array::from_fn(|_| focus(0)),
            accents: std::array::from_fn(|_| focus(1)),
            languages: std::array::from_fn(|_| focus(2)),
            edit: focus(3),
            disconnect: focus(3),
            scroll,
        }
    }
}

impl MonthView {
    pub(crate) fn apply_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prefs = &self.local.prefs;
        self.mode = MODES
            .iter()
            .find(|item| item.1 == prefs.mode)
            .map(|item| item.0)
            .unwrap_or_default();
        self.accent = ACCENTS
            .iter()
            .find(|item| item.1 == prefs.accent)
            .map(|item| item.0)
            .unwrap_or_default();
        let language = if prefs.language == "en" { "en" } else { "ko" };
        if &*locale() != language {
            set_locale(language);
            #[cfg(target_os = "macos")]
            crate::mac_menu::set_menus(cx);
        }
        self.access.key.update(cx, |input, cx| {
            input.set_placeholder(tr("개인 API 키", "Personal API Key"), window, cx);
        });
        self.update_theme(window.appearance(), window, cx);
    }

    pub(crate) fn appearance_changed(
        &self,
        system: WindowAppearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode == Mode::System {
            self.update_theme(system, window, cx);
            cx.notify();
        }
    }

    fn update_theme(&self, system: WindowAppearance, window: &mut Window, cx: &mut Context<Self>) {
        let mode = match self.mode {
            Mode::System => ThemeMode::from(system),
            Mode::Light => ThemeMode::Light,
            Mode::Dark => ThemeMode::Dark,
        };
        if Theme::global(cx).mode != mode {
            Theme::change(mode, Some(window), cx);
        }
        // Changing Kit's theme resets its palette, so apply our preset last.
        self.mode.resolve(system, self.accent).accent.apply(cx);
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.access
            .settings
            .scroll
            .set_offset(point(px(0.), px(0.)));
        self.access.step = Step::Connected;
        window.focus(&self.access.secondary, cx);
        cx.notify();
    }

    pub(super) fn settings_screen(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let settings = &self.access.settings;
        let appearance = if Theme::global(cx).is_dark() {
            WindowAppearance::Dark
        } else {
            WindowAppearance::Light
        };
        let close = tr("닫기", "Close");
        let disconnect = tr("연결 해제", "Disconnect");
        let disconnect = if self.demo {
            tr("데모 종료", "End demo")
        } else {
            disconnect
        };
        let section = |label| {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(6.))
                .py(px(GAP))
                .child(Type::Button.apply(div()).child(label))
        };
        let row = || div().flex().flex_wrap().gap(px(4.));
        let choice = |id: &'static str,
                      label: &'static str,
                      focus: &FocusHandle,
                      selected: bool,
                      accent: Option<Accent>| {
            control(id, label, focus, colors)
                .aria_selected(selected)
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .rounded(px(12.))
                .hover(|s| s.bg(colors.subtle))
                .when(accent.is_some(), |s| s.w(px(212.)))
                .on_click(cx.listener(move |view, _, window, cx| {
                    let prefs = &mut view.local.prefs;
                    if accent.is_some() {
                        prefs.accent = id.into();
                    } else if matches!(id, "ko" | "en") {
                        prefs.language = id.into();
                    } else {
                        prefs.mode = id.into();
                    }
                    view.apply_preferences(window, cx);
                    view.persist(cx);
                    cx.notify();
                }))
                .child(
                    Type::Button
                        .apply(div())
                        .flex()
                        .items_center()
                        .gap(px(GAP))
                        .px(px(10.))
                        .min_h(px(BUTTON))
                        .rounded(px(GAP))
                        .border_1()
                        .border_color(colors.divider)
                        .when(selected, |s| {
                            s.border_color(colors.accent.stroke).bg(colors.subtle)
                        })
                        .when_some(accent, |s, accent| {
                            let swatch = self.mode.resolve(appearance, accent).accent;
                            s.child(
                                div()
                                    .size(px(16.))
                                    .flex_none()
                                    .rounded_full()
                                    .border_1()
                                    .bg(swatch.fill)
                                    .border_color(swatch.stroke),
                            )
                        })
                        .child(label)
                        .child(div().size(px(16.)).when(selected, |s| {
                            s.child(
                                Icon::new(IconName::Check)
                                    .size(px(16.))
                                    .text_color(colors.accent.stroke),
                            )
                        })),
                )
        };
        let modes = row().children(
            MODES
                .into_iter()
                .enumerate()
                .map(|(i, (mode, id, ko, en))| {
                    choice(id, tr(ko, en), &settings.modes[i], mode == self.mode, None)
                }),
        );
        let accents = row().children(ACCENTS.into_iter().enumerate().map(
            |(i, (accent, id, ko, en))| {
                choice(
                    id,
                    tr(ko, en),
                    &settings.accents[i],
                    accent == self.accent,
                    Some(accent),
                )
            },
        ));
        let languages = row().children(
            [("ko", "한국어"), ("en", "English")]
                .into_iter()
                .enumerate()
                .map(|(i, (id, label))| {
                    choice(
                        id,
                        label,
                        &settings.languages[i],
                        self.local.prefs.language == id,
                        None,
                    )
                }),
        );
        let leave = control("disconnect", disconnect, &settings.disconnect, colors)
            .rounded(px(GAP))
            .hover(|s| s.bg(colors.subtle))
            .on_click(cx.listener(|view, _, window, cx| {
                if view.demo {
                    cx.quit();
                    return;
                }
                view.access.from_form = false;
                view.access.step = Step::Confirm;
                window.focus(&view.access.secondary, cx);
                cx.notify();
            }))
            .child(
                Type::Button
                    .apply(div())
                    .p(px(GAP))
                    .text_color(colors.error)
                    .child(disconnect),
            );
        let content = div()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&settings.scroll)
            .child(
                section(tr("모양", "Appearance"))
                    .child(div().text_color(colors.muted).child(tr("테마", "Theme")))
                    .child(modes),
            )
            .child(section(tr("강조색", "Accent color")).child(accents))
            .child(section(tr("언어", "Language")).child(languages))
            .child(
                section(tr("연결", "Connection"))
                    .when_some(self.board.identity(), |s, identity| {
                        s.child(
                            div()
                                .text_color(colors.muted)
                                .child(tr("워크스페이스", "Workspace")),
                        )
                        .child(identity.workspace.name.clone())
                        .child(identity.viewer.name.clone())
                    })
                    .child(
                        row()
                            .when(
                                self.access.client.as_ref().is_some_and(|c| !c.can_edit()),
                                |row| {
                                    let label = tr("편집 권한 요청", "Enable editing");
                                    row.child(
                                        control("enable-edit", label, &settings.edit, colors)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.request_edit_access(window, cx)
                                            }))
                                            .child(
                                                Type::Button.apply(div()).p(px(GAP)).child(label),
                                            ),
                                    )
                                },
                            )
                            .child(leave),
                    ),
            );
        let warning = tr(
            "기기 설정을 읽거나 저장하지 못했습니다.",
            "Couldn’t read or save settings.",
        );
        Type::Body
            .apply(div().font(theme::system_font()))
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .bg(colors.surface)
            .text_color(colors.text)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    view.close_settings(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(496.))
                    .h_full()
                    .px(px(20.))
                    .py(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_between()
                            .child(Type::Month.apply(div()).child(tr("환경설정", "Settings")))
                            .child(
                                control("settings-close", close, &settings.close, colors)
                                    .rounded(px(12.))
                                    .hover(|s| s.bg(colors.subtle))
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.close_settings(window, cx)
                                    }))
                                    .child(button_face(close, None, colors)),
                            ),
                    )
                    .when(self.local.warning, |s| {
                        s.child(
                            div()
                                .id("settings-warning")
                                .test_support()
                                .aria_label(warning)
                                .text_color(colors.warning)
                                .child(warning),
                        )
                    })
                    .child(content),
            )
    }
}

#[cfg(test)]
mod tests;
