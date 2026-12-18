#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gpui_kit::component::{ActiveTheme, Theme, button::Button};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use mogu_calendar::{Date, Datelike};
use mogu_core::{Calendar, Navigation};
use mogu_platform::today;

gpui_kit::actions!(mogu, [Quit]);

struct MonthView {
    calendar: Calendar,
}

impl MonthView {
    fn new() -> Self {
        Self {
            calendar: Calendar::new(today()).expect("system date must fit a calendar grid"),
        }
    }

    fn navigation(
        cx: &mut Context<Self>,
        id: &'static str,
        label: &'static str,
        action: Navigation,
    ) -> Button {
        Button::new(id)
            .label(label)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.calendar.navigate(action, today());
                cx.notify();
            }))
    }

    fn cell(
        &self,
        date: Date,
        local_date: Date,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = self.calendar.month.contains(date);
        let dark = cx.theme().is_dark();
        let stroke = rgb(if dark { 0xffd84d } else { 0x886700 });
        let text = if current {
            date.day().to_string()
        } else {
            format!("{}/{}", date.month(), date.day())
        };

        div()
            .id(date.num_days_from_ce())
            .role(Role::Button)
            .test_support()
            .aria_label(date.to_string())
            .flex_1()
            .h_full()
            .p(px(6.))
            .border_1()
            .border_color(cx.theme().border)
            .when(!current, |cell| {
                cell.bg(cx.theme().muted)
                    .text_color(cx.theme().muted_foreground)
            })
            .when(self.calendar.selected == Some(date), |cell| {
                cell.border_2().border_color(stroke).p(px(5.))
            })
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                view.calendar.selected = Some(date);
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(if current { 28. } else { 48. }))
                    .h(px(28.))
                    .rounded_full()
                    .when(date == local_date, |label| {
                        label
                            .bg(rgb(0xffd84d))
                            .text_color(rgb(0x161616))
                            .border_1()
                            .border_color(stroke)
                    })
                    .child(text),
            )
    }
}

impl Render for MonthView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first = self.calendar.month.first();
        let dates: Vec<_> = self.calendar.month.visible_dates().collect();
        let local_date = today();
        let toolbar = div()
            .flex()
            .items_center()
            .gap_2()
            .p_4()
            .child(
                svg()
                    .data(include_bytes!(
                        "../../../logo/svg/mogu-logo-horizontal-black.svg"
                    ))
                    .text_color(rgb(if cx.theme().is_dark() {
                        0xffffff
                    } else {
                        0x000000
                    }))
                    .w(px(90.))
                    .h(px(29.)),
            )
            .child(
                div()
                    .ml_4()
                    .mr_2()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .child(format!("{}년 {}월", first.year(), first.month())),
            )
            .child(Self::navigation(
                cx,
                "previous",
                "이전 달",
                Navigation::Previous,
            ))
            .child(Self::navigation(cx, "today", "오늘", Navigation::Today))
            .child(Self::navigation(cx, "next", "다음 달", Navigation::Next))
            .child(div().flex_1())
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Linear 미연결"),
            );

        let weekdays = div()
            .flex()
            .py_2()
            .text_color(cx.theme().muted_foreground)
            .children(
                ["일", "월", "화", "수", "목", "금", "토"]
                    .map(|name| div().flex_1().text_center().child(name)),
            );

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_sm()
            .child(toolbar)
            .child(weekdays)
            .children(dates.chunks(7).map(|week| {
                div()
                    .flex()
                    .flex_1()
                    .children(week.iter().map(|&day| self.cell(day, local_date, cx)))
            }))
    }
}

fn main() {
    gpui_kit::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            gpui_kit::init(cx);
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
            match gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| MonthView::new())) {
                Ok(_) => cx.activate(true),
                Err(error) => {
                    eprintln!("Could not open Mogu: {error}");
                    cx.quit();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::{Calendar, Date, Datelike, MonthView, today};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext, TestAppContext, WindowOptions};

    #[gpui_kit::test]
    fn select_day_and_navigate_with_month_buttons(cx: &mut TestAppContext) {
        let date = Date::from_ymd_opt(2026, 12, 24).unwrap();
        let (handle, view) = cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
                cx.new(|_| MonthView {
                    calendar: Calendar::new(date).unwrap(),
                })
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(date.num_days_from_ce(), cx);
            assert_eq!(view.read(cx).calendar.selected, Some(date));
            window.click("next", cx);
            assert_eq!(
                view.read(cx).calendar.month.first().to_string(),
                "2027-01-01"
            );
            assert_eq!(view.read(cx).calendar.selected, None);
            window.click("previous", cx);
            assert!(view.read(cx).calendar.month.contains(date));
            window.click("today", cx);
            assert!(view.read(cx).calendar.month.contains(today()));
        })
        .unwrap();
    }
}
