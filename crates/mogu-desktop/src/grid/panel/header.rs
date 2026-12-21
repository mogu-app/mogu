use super::*;

pub(super) fn list_date(date: Date, month_year: i32, narrow: bool, language: &str) -> String {
    let other_year = date.year() != month_year;
    if is_english(language) {
        let pattern = match (narrow, other_year) {
            (true, true) => "%a, %b %-d, %Y",
            (true, false) => "%a, %b %-d",
            (false, true) => "%A, %b %-d, %Y",
            (false, false) => "%A, %b %-d",
        };
        return date.format(pattern).to_string();
    }
    let weekday =
        ["일", "월", "화", "수", "목", "금", "토"][date.weekday().num_days_from_sunday() as usize];
    let prefix = if other_year {
        format!("{}년 ", date.year())
    } else {
        String::new()
    };
    let suffix = if narrow {
        format!("({weekday})")
    } else {
        format!(" {weekday}요일")
    };
    format!("{prefix}{}월 {}일{suffix}", date.month(), date.day())
}

impl MonthView {
    fn step_day(
        &mut self,
        date: Date,
        next: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (key, label, icon, day) = if next {
            (
                "panel-next-day",
                tr("다음 날", "Next day"),
                IconName::ChevronRight,
                date.succ_opt(),
            )
        } else {
            (
                "panel-previous-day",
                tr("이전 날", "Previous day"),
                IconName::ChevronLeft,
                date.pred_opt(),
            )
        };
        let day = day.filter(|d| self.calendar.month.visible_dates().any(|v| v == *d));
        let focus = self.grid.handle(key, cx).tab_stop(day.is_some());
        control(key, label, &focus, colors)
            .flex_none()
            .p(px(4.))
            .rounded(px(6.))
            .when(day.is_none(), |s| {
                s.opacity(0.4)
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            })
            .when_some(day, |s, day| {
                s.hover(|s| s.bg(colors.subtle)).on_click(cx.listener(
                    move |view, _, window, cx| {
                        let Some(panel) = &view.grid.panel else {
                            return;
                        };
                        view.enter_day(day, panel.entry.after_date_change(), None, window, cx);
                        let another = if next { day.succ_opt() } else { day.pred_opt() };
                        if view
                            .calendar
                            .month
                            .visible_dates()
                            .any(|v| Some(v) == another)
                        {
                            window.focus(&focus, cx);
                        }
                    },
                ))
            })
            .child(Icon::new(icon).size(px(16.)))
    }

    fn new_issue(
        &mut self,
        date: Date,
        compact: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focus = self.grid.handle("panel-new", cx);
        let label = tr("새 이슈", "New issue");
        control("panel-new", label, &focus, colors)
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(6.))
            .p(px(4.))
            .text_color(colors.muted)
            .hover(|s| s.bg(colors.subtle))
            .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
            .on_click(cx.listener(move |view, event: &ClickEvent, w, cx| {
                if view.access.client.as_ref().is_some_and(|c| c.can_edit()) {
                    view.open_composer(date, event.position(), focus.clone(), w, cx);
                } else {
                    view.request_edit_access(w, cx);
                }
            }))
            .child(Icon::new(IconName::Plus).size(px(16.)))
            .when(!compact, |s| s.child(label))
    }

    pub(super) fn panel_header(
        &mut self,
        width: Pixels,
        compact: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let panel = self.grid.panel.as_ref().unwrap();
        let date = panel.date;
        let via_list = panel.via_list;
        let detail = panel.detail.is_some();
        let narrow = compact || width < px(320.);
        let connected = self.access.client.is_some();
        let close = self.grid.handle("panel-close", cx);
        let top = div()
            .flex()
            .items_center()
            .flex_none()
            .px(px(10.))
            .h(px(if compact { 44. } else { 54. }))
            .gap(px(2.))
            .when(detail, |s| s.border_b_1().border_color(colors.divider))
            .when(detail && via_list, |s| {
                let list = tr("목록", "List");
                s.child(
                    control(
                        "panel-back",
                        list,
                        &self.grid.handle("panel-back", cx),
                        colors,
                    )
                    .flex()
                    .flex_none()
                    .items_center()
                    .p(px(4.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| view.back(window, cx)))
                    .child(Icon::new(IconName::ChevronLeft).size(px(16.)))
                    .child(list),
                )
            })
            .when(detail, |s| s.child(div().flex_1()))
            .when(!detail, |s| {
                s.child(
                    Type::Button
                        .apply(div())
                        .id("panel-date")
                        .test_support()
                        .aria_label(crate::date_label(date, &locale()))
                        .flex_1()
                        .min_w_0()
                        .ml(px(4.))
                        .text_size(px(if narrow { 13. } else { 15. }))
                        .whitespace_nowrap()
                        .child(list_date(
                            date,
                            self.calendar.month.first().year(),
                            narrow,
                            &locale(),
                        )),
                )
                .child(self.step_day(date, false, colors, cx))
                .child(self.step_day(date, true, colors, cx))
                .when(compact && connected, |s| {
                    s.child(self.new_issue(date, true, colors, cx))
                })
            })
            .child(
                control("panel-close", tr("닫기", "Close"), &close, colors)
                    .flex_none()
                    .p(px(4.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| view.close_panel(window, cx)))
                    .child(Icon::new(IconName::Close).size(px(16.))),
            );
        if detail || compact || !connected {
            return top;
        }
        div().flex_none().child(top).child(
            div()
                .flex()
                .items_center()
                .h(px(40.))
                .pl(px(10.))
                .child(self.new_issue(date, false, colors, cx)),
        )
    }
}
