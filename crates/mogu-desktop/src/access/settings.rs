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
    picker: picker::Picker,
    languages: [FocusHandle; 2],
    edit: FocusHandle,
    pub(super) disconnect: FocusHandle,
    update: FocusHandle,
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
        let picker = picker::Picker::new(window, cx);
        let mut focus = |section| {
            let handle = cx.focus_handle().tab_stop(true);
            let scroll = scroll.clone();
            cx.on_focus(&handle, window, move |_, _, cx| {
                if section >= 4 {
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
            picker,
            modes: std::array::from_fn(|_| focus(0)),
            accents: std::array::from_fn(|_| focus(1)),
            languages: std::array::from_fn(|_| focus(3)),
            edit: focus(4),
            disconnect: focus(4),
            update: focus(5),
            scroll,
        }
    }

    // Editing consent and expired connections can bypass close_settings.
    pub(super) fn reset_for_open(&mut self) {
        self.reset_picker();
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    fn reset_picker(&mut self) {
        self.picker.draft = None;
    }
}

fn choice_face(
    label: &'static str,
    selected: bool,
    swatch: Option<theme::Highlight>,
    colors: Palette,
) -> Div {
    let base = Type::Body
        .apply(div())
        .flex()
        .items_center()
        .gap(px(GAP))
        .h(px(BUTTON))
        .rounded(px(GAP))
        .whitespace_nowrap()
        .when(selected, |s| s.font_weight(FontWeight::SEMIBOLD));
    let check = Icon::new(IconName::Check).size(px(14.));
    match swatch {
        Some(color) => base
            .px(px(GAP))
            .when(selected, |s| s.bg(colors.subtle))
            .child(
                div()
                    .size(px(20.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .bg(color.fill)
                    .border_color(color.stroke)
                    .when(selected, |s| s.child(check.text_color(color.foreground))),
            ),
        None => base
            .justify_center()
            .when(!selected, |s| s.text_color(colors.muted))
            .when(selected, |s| {
                s.bg(colors.surface)
                    .border_1()
                    .border_color(colors.divider)
                    .child(check)
            }),
    }
    .child(label)
}

impl Access {
    pub(crate) fn allows_restart(&self) -> bool {
        let idle = match self.step {
            Step::Connected => true,
            Step::Settings => self.settings.picker.draft.is_none(),
            Step::Form => !self.browser.advanced && !self.browser.personal,
            _ => false,
        };
        idle && !self.workspaces.changing()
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
            .or_else(|| mogu_platform::parse_accent_hex(&prefs.accent).map(Accent::Custom))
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
        self.access.settings.reset_picker();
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
        let heading = |id: &'static str, label: &'static str| {
            Type::Button
                .apply(div())
                .id(id)
                .role(Role::Heading)
                .aria_label(label)
                .child(label)
        };
        let section = |id, label| {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .py(px(12.))
                .child(heading(id, label))
        };
        let preview = settings.picker.preview(colors, appearance);
        let segments = |count| {
            div()
                .grid()
                .grid_cols(count)
                .rounded(px(12.))
                .bg(colors.subtle)
        };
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
                .min_w_0()
                .when(!selected, |s| s.hover(|s| s.bg(colors.divider)))
                .on_click(cx.listener(move |view, _, window, cx| {
                    let prefs = &mut view.local.prefs;
                    if accent.is_some() {
                        view.access.settings.reset_picker();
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
                .child(choice_face(
                    label,
                    selected,
                    accent.map(|a| self.mode.resolve(appearance, a).accent),
                    colors,
                ))
        };
        let modes = segments(3).children(MODES.into_iter().enumerate().map(
            |(i, (mode, id, ko, en))| {
                choice(id, tr(ko, en), &settings.modes[i], mode == self.mode, None)
            },
        ));
        let accents = div()
            .grid()
            .grid_cols(3)
            .children(
                ACCENTS
                    .into_iter()
                    .enumerate()
                    .map(|(i, (accent, id, ko, en))| {
                        choice(
                            id,
                            tr(ko, en),
                            &settings.accents[i],
                            settings.picker.draft.is_none() && accent == self.accent,
                            Some(accent),
                        )
                    }),
            );
        let languages = segments(2).children(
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
        let content = div()
            .id("settings-scroll")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&settings.scroll)
            .child(section("settings-theme", tr("테마", "Theme")).child(modes))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .py(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading("settings-accent", tr("강조색", "Accent color")))
                            .child(self.custom_toggle(preview, cx)),
                    )
                    .child(accents),
            )
            // Keep an empty slot when collapsed so keyboard scrolling always
            // targets the same section index.
            .child(div().when_some(settings.picker.draft, |row, draft| {
                row.child(self.custom_editor(draft, preview, cx))
            }))
            .child(section("settings-language", tr("언어", "Language")).child(languages))
            .child(
                section(
                    "settings-connection",
                    tr("Linear 연결", "Linear connection"),
                )
                .mt(px(GAP))
                .border_t_1()
                .border_color(colors.divider)
                .child(self.settings_connection(colors, cx)),
            )
            .when(self.updates.enabled(), |body| {
                body.child(
                    div()
                        .flex_none()
                        .mt(px(GAP))
                        .py(px(12.))
                        .border_t_1()
                        .border_color(colors.divider)
                        .child(self.update_row(&settings.update, colors, cx)),
                )
            });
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
            .capture_key_down(|event, window, cx| {
                if cx.has_active_drag() && event.keystroke.key == "escape" {
                    cx.stop_active_drag(window);
                }
            })
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    if view.access.step == Step::Confirm {
                        view.cancel_disconnect(window, cx);
                    } else if view.access.settings.picker.draft.is_some() {
                        view.dismiss_picker(window, cx);
                    } else {
                        view.close_settings(window, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .max_w(px(600.))
                    .h_full()
                    .p(px(20.))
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
                                    .child(button_face(close, Some(IconName::Close), colors)),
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

mod connection;
mod picker;

#[cfg(test)]
mod tests;
