use super::*;

#[derive(Default)]
pub(super) struct Grid {
    scroll: ScrollHandle,
    month: Option<mogu_calendar::Month>,
}

impl MonthView {
    pub(super) fn grid_changed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        if self.grid.month != Some(self.calendar.month) || self.board.identity().is_none() {
            self.grid.scroll.set_offset(point(px(0.), px(0.)));
            self.grid.month = Some(self.calendar.month);
        }
    }

    pub(super) fn render_grid(
        &self,
        _window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let language = locale();
        let dates: Vec<_> = self.calendar.month.visible_dates().collect();
        let local_date = today();
        let weekdays = Type::Caption
            .apply(div())
            .flex()
            .py(px(GAP))
            .bg(colors.subtle)
            .text_color(colors.muted)
            .children(
                (if is_english(&language) {
                    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
                } else {
                    ["일", "월", "화", "수", "목", "금", "토"]
                })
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

        let content =
            div()
                .flex()
                .flex_col()
                .size_full()
                .min_w(px((mogu_calendar::MIN_CELL_WIDTH * 7) as f32))
                .min_h(px(34. + dates.len() as f32 / 7. * 69.))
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
                                    div().flex().flex_1().min_w_0().bg(colors.surface).child(
                                        self.cell(
                                            row * 7 + col,
                                            day,
                                            local_date,
                                            &language,
                                            colors,
                                            cx,
                                        ),
                                    )
                                }))
                        })),
                );
        div()
            .id("calendar-scroll")
            .flex_1()
            .min_h_0()
            .overflow_scroll()
            .track_scroll(&self.grid.scroll)
            .child(content)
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
