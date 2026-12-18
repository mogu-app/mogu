#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod access;
mod connection;
mod credentials;
mod theme;

use gpui_kit::component::{Icon, IconName, Theme, locale, set_locale, tooltip::Tooltip};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use mogu_calendar::{Date, Datelike, KoreanHoliday, korean_holidays};
use mogu_core::{Calendar, Navigation};
use mogu_platform::today;
use theme::{Accent, BUTTON, DAY, GAP, INSET, Mode, Palette, Type};

gpui_kit::actions!(mogu, [Quit]);

struct MonthView {
    calendar: Calendar,
    board: mogu_core::Board,
    access: access::Access,
    close_after_frame: bool,
    mode: Mode,
    accent: Accent,
    navigation_focus: [FocusHandle; 3],
    day_focus: [FocusHandle; 42],
}

fn is_english(language: &str) -> bool {
    language.split(['-', '_']).next() == Some("en")
}

fn month_heading(date: Date, language: &str) -> (String, String) {
    let title = date.format("%Y. %m").to_string();
    let label = if is_english(language) {
        date.format("%B %Y").to_string()
    } else {
        format!("{}년 {}월", date.year(), date.month())
    };
    (title, label)
}

fn holiday_label(date: Date, language: &str) -> Option<SharedString> {
    use KoreanHoliday::*;
    korean_holidays(date)
        .map(|holiday| {
            let (ko, en) = match holiday {
                NewYear => ("신정", "New Year's Day"),
                Seollal => ("설날", "Seollal"),
                SeollalBreak => ("설날 연휴", "Seollal Holiday"),
                IndependenceMovement => ("삼일절", "Independence Movement Day"),
                Labor => ("노동절", "Labor Day"),
                Children => ("어린이날", "Children's Day"),
                Buddha => ("부처님오신날", "Buddha's Birthday"),
                Memorial => ("현충일", "Memorial Day"),
                Constitution => ("제헌절", "Constitution Day"),
                Liberation => ("광복절", "Liberation Day"),
                Chuseok => ("추석", "Chuseok"),
                ChuseokBreak => ("추석 연휴", "Chuseok Holiday"),
                NationalFoundation => ("개천절", "National Foundation Day"),
                Hangul => ("한글날", "Hangul Day"),
                Christmas => ("성탄절", "Christmas"),
                Substitute => ("대체공휴일", "Substitute Holiday"),
                Temporary => ("임시공휴일", "Temporary Holiday"),
                PresidentialElection => ("대통령선거일", "Presidential Election"),
                AssemblyElection => ("국회의원선거일", "National Assembly Election"),
                LocalElection => ("지방선거일", "Local Elections"),
            };
            SharedString::from(if is_english(language) { en } else { ko })
        })
        .reduce(|a, b| format!("{a} · {b}").into())
}

// Reserve the outline and its gap even when focus is hidden. The inner
// control keeps its own border, including when today is selected.
fn control<I: Into<ElementId>, N: Into<SharedString>>(
    id: I,
    name: N,
    focus: &FocusHandle,
    colors: Palette,
) -> impl StatefulInteractiveElement + Styled + ParentElement + IntoElement + use<I, N> {
    div()
        .id(id)
        .role(Role::Button)
        .test_support()
        .aria_label(name)
        .track_focus(focus)
        .cursor_pointer()
        .border_2()
        .border_color(transparent_black())
        .p(px(INSET))
        .focus_visible(|s| s.border_color(colors.focus))
        .active(|s| s.bg(colors.divider))
}

fn button_face(label: &'static str, icon: Option<IconName>, colors: Palette) -> Div {
    let face = Type::Button
        .apply(div())
        .flex()
        .items_center()
        .justify_center()
        .h(px(BUTTON))
        .min_w(px(BUTTON))
        .rounded(px(GAP))
        .border_1();
    match icon {
        Some(icon) => face
            .border_color(colors.divider)
            .child(Icon::new(icon).size(px(16.))),
        None => face
            .bg(colors.accent.fill)
            .border_color(colors.accent.stroke)
            .text_color(colors.accent.foreground)
            .px(px(12.))
            .child(label),
    }
}

impl MonthView {
    fn new(date: Date, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |view, window, cx| {
            if matches!(view.mode, Mode::System) {
                Theme::sync_system_appearance(Some(window), cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            calendar: Calendar::new(date).expect("system date must fit a calendar grid"),
            board: mogu_core::Board::default(),
            access: access::Access::new(window, cx),
            close_after_frame: std::env::args_os()
                .nth(1)
                .is_some_and(|arg| arg == "--smoke-test"),
            mode: Mode::default(),
            accent: Accent::default(),
            navigation_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            day_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        }
    }

    fn navigation(
        &self,
        action: Navigation,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (index, id, label, icon) = match action {
            Navigation::Previous => (0, "previous", "이전 달", Some(IconName::ChevronLeft)),
            Navigation::Today => (1, "today", "오늘", None),
            Navigation::Next => (2, "next", "다음 달", Some(IconName::ChevronRight)),
        };
        control(id, label, &self.navigation_focus[index], colors)
            .hover(|s| s.bg(colors.subtle))
            .rounded(px(12.))
            .flex_none()
            .on_click(cx.listener(move |view, _, _, cx| {
                view.calendar.navigate(action, today());
                cx.notify();
            }))
            .child(button_face(label, icon, colors))
    }

    fn cell(
        &self,
        index: usize,
        date: Date,
        local_date: Date,
        language: &str,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = self.calendar.month.contains(date);
        let selected = self.calendar.selected == Some(date);
        let is_today = date == local_date;
        let holiday = holiday_label(date, language);
        let red = date.weekday().num_days_from_sunday() == 0 || holiday.is_some();
        let ink = match (current, red) {
            (true, false) => colors.text,
            (true, true) => colors.holiday,
            (false, false) => colors.adjacent_text,
            (false, true) => colors.adjacent_holiday,
        };
        let mut name = date.to_string();
        if is_today {
            name.insert_str(
                0,
                if is_english(language) {
                    "Today "
                } else {
                    "오늘 "
                },
            );
        }
        if let Some(label) = &holiday {
            name.push_str(", ");
            name.push_str(label);
        }
        let number = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(DAY))
            .flex_none()
            .when(!current && !is_today, |s| s.font_weight(FontWeight::NORMAL))
            .when(is_today, |s| {
                s.rounded_full()
                    .bg(colors.accent.fill)
                    .text_color(colors.accent.foreground)
                    .border_1()
                    .border_color(colors.accent.stroke)
            })
            .child(date.day().to_string());
        let face = Type::Date
            .apply(div())
            .size_full()
            .p(px(theme::DAY_PADDING))
            .border_2()
            .border_color(if selected {
                colors.accent.stroke
            } else {
                transparent_black().into()
            })
            .text_color(ink)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(4.))
                    .child(number)
                    .when_some(holiday, |row, label| {
                        row.child(
                            Type::Caption
                                .apply(div())
                                .id(("holiday", index))
                                .min_w_0()
                                .truncate()
                                .child(label.clone())
                                .tooltip(move |window, cx| {
                                    Tooltip::new(label.clone()).build(window, cx)
                                }),
                        )
                    }),
            );
        control(
            date.num_days_from_ce(),
            name,
            &self.day_focus[index],
            colors,
        )
        .aria_selected(selected)
        .when(!current, |s| s.bg(colors.adjacent))
        .hover(|s| {
            s.bg(if current {
                colors.subtle
            } else {
                colors.surface
            })
        })
        .flex_1()
        .h_full()
        .min_w_0()
        .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            let delta = match event.keystroke.key.as_str() {
                "left" => -1,
                "right" => 1,
                "up" => -7,
                "down" => 7,
                _ => return,
            };
            if let Some(next) = index.checked_add_signed(delta)
                && next < view.calendar.month.visible_dates().count()
            {
                window.focus(&view.day_focus[next], cx);
                cx.stop_propagation();
            }
        }))
        .on_click(cx.listener(move |view, _, _, cx| {
            view.calendar.selected = Some(date);
            cx.notify();
        }))
        .child(face)
    }
}

impl Render for MonthView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.close_after_frame) {
            window.on_next_frame(|window, cx| {
                // Frame callbacks run before GPUI draws and presents. Force
                // that work and close on a later turn of the UI event loop.
                window.refresh();
                window
                    .spawn(cx, async |cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(100))
                            .await;
                        #[cfg(debug_assertions)]
                        if std::env::args_os()
                            .nth(2)
                            .is_some_and(|a| a == "--probe-credentials")
                            && credentials::probe(cx).await
                        {
                            let _ = std::fs::File::create_new("mogu-vault-ready");
                        }
                        let _ = cx.update(|window, _| {
                            // The harness supplies a new directory. Never overwrite.
                            let _ = std::fs::File::create_new("mogu-window-ready");
                            window.remove_window();
                        });
                    })
                    .detach();
            });
        }
        let colors = self.mode.resolve(window.appearance(), self.accent);
        if !self.access.connected() {
            return self.access_screen(colors, cx);
        }
        let language = locale();
        let (title, label) = month_heading(self.calendar.month.first(), &language);
        let dates: Vec<_> = self.calendar.month.visible_dates().collect();
        let local_date = today();
        let toolbar = div()
            .flex()
            .items_center()
            .px(px(24.))
            .py(px(12.))
            .child(
                svg()
                    .data(include_bytes!("../../../logo/svg/mogu-symbol-black.svg"))
                    .text_color(colors.logo)
                    .size(px(28.)),
            )
            .child(
                Type::Month
                    .apply(div())
                    .id("month-heading")
                    .role(Role::Heading)
                    .test_support()
                    .aria_label(label)
                    .flex_none()
                    .whitespace_nowrap()
                    .min_w(px(116.))
                    .ml(px(16.))
                    .mr(px(GAP))
                    .child(title),
            )
            .children(
                [Navigation::Previous, Navigation::Today, Navigation::Next]
                    .map(|action| self.navigation(action, colors, cx)),
            )
            .child(div().flex_1())
            .child(self.account_control(colors, cx));

        let weekdays = Type::Caption
            .apply(div())
            .flex()
            .py(px(GAP))
            .bg(colors.subtle)
            .text_color(colors.muted)
            .children(
                ["일", "월", "화", "수", "목", "금", "토"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        div()
                            .flex_1()
                            .text_center()
                            .when(i == 0, |s| s.text_color(colors.holiday))
                            .child(name)
                    }),
            );

        Type::Body
            .apply(div().font(theme::system_font()))
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.surface)
            .text_color(colors.text)
            .child(toolbar)
            .child(weekdays)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(1.))
                    .pt(px(1.))
                    .bg(colors.divider)
                    .children(dates.chunks(7).enumerate().map(|(row, week)| {
                        div()
                            .flex()
                            .flex_1()
                            .gap(px(1.))
                            .children(week.iter().enumerate().map(|(col, &day)| {
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .bg(colors.surface)
                                    .child(self.cell(
                                        row * 7 + col,
                                        day,
                                        local_date,
                                        &language,
                                        colors,
                                        cx,
                                    ))
                            }))
                    })),
            )
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            gpui_kit::init(cx);
            // Match the current UI until the language preference is loaded.
            set_locale("ko");
            Theme::sync_system_appearance(None, cx);
            cx.on_action(|_: &Quit, cx| cx.quit());
            #[cfg(target_os = "macos")]
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-w", Quit, None),
            ]);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Mogu".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1050.), px(730.)),
                    cx,
                ))),
                window_min_size: Some(size(px(640.), px(440.))),
                ..Default::default()
            };
            match gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| {
                    let mut view = MonthView::new(today(), window, cx);
                    if !view.close_after_frame {
                        view.authenticate(true, window, cx);
                    }
                    view
                })
            }) {
                Ok(_) => cx.activate(true),
                Err(error) => {
                    eprintln!("Could not open Mogu: {error}");
                    cx.quit();
                }
            }
        });
}

#[cfg(test)]
mod tests;
