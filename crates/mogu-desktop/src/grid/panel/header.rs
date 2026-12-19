use super::*;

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
            .p(px(5.))
            .rounded(px(6.))
            .when(day.is_none(), |s| {
                s.opacity(0.4)
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            })
            .when_some(day, |s, day| {
                s.hover(|s| s.bg(colors.subtle)).on_click(cx.listener(
                    move |view, _, window, cx| {
                        view.enter_day(day, String::new(), None, window, cx);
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
            .p(px(5.))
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
        detail: bool,
        compact: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let panel = self.grid.panel.as_ref().unwrap();
        let date = panel.date;
        let via_list = panel.via_list;
        let count = self.board.on_day(date).len();
        let lang = locale();
        let english = is_english(&lang);
        let count_label = if english {
            format!("· {count} {}", if count == 1 { "issue" } else { "issues" })
        } else {
            format!("· {count}건")
        };
        let connected = self.access.client.is_some();
        let close = self.grid.handle("panel-close", cx);
        let top = div()
            .flex()
            .items_center()
            .flex_none()
            .px(px(if compact && !detail { 8. } else { 16. }))
            .h(px(if compact && !detail { 44. } else { 54. }))
            .gap(px(if detail { 6. } else { 2. }))
            .when(detail, |s| s.border_b_1().border_color(colors.divider))
            .when(detail && via_list, |s| {
                s.child(
                    control(
                        "panel-back",
                        tr("뒤로", "Back"),
                        &self.grid.handle("panel-back", cx),
                        colors,
                    )
                    .p(px(6.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| view.back(window, cx)))
                    .child(Icon::new(IconName::ChevronLeft).size(px(18.))),
                )
            })
            .child(
                Type::Button
                    .apply(div())
                    .id("panel-date")
                    .test_support()
                    .aria_label(date.to_string())
                    .when(detail, |s| s.flex_none())
                    .when(!detail, |s| {
                        s.min_w_0()
                            .truncate()
                            .text_color(colors.muted)
                            .text_size(px(13.))
                            .ml(px(6.))
                    })
                    .child(if detail || compact {
                        date.to_string()
                    } else {
                        month_heading(date, &lang).1
                    }),
            )
            .child(
                Type::Caption
                    .apply(div())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(colors.muted)
                    .child(count_label),
            )
            .when(!detail, |s| {
                s.when(compact && connected, |s| {
                    s.child(self.new_issue(date, true, colors, cx))
                })
                .child(self.step_day(date, false, colors, cx))
                .child(self.step_day(date, true, colors, cx))
            })
            .child(
                control("panel-close", tr("닫기", "Close"), &close, colors)
                    .p(px(6.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| view.close_panel(window, cx)))
                    .child(Icon::new(IconName::Close).size(px(18.))),
            );
        if detail || compact {
            return top;
        }
        let day = if english {
            date.day().to_string()
        } else {
            format!("{}일", date.day())
        };
        let weekday = if english {
            date.format("%A").to_string()
        } else {
            [
                "일요일",
                "월요일",
                "화요일",
                "수요일",
                "목요일",
                "금요일",
                "토요일",
            ][date.weekday().num_days_from_sunday() as usize]
                .to_owned()
        };
        div().flex_none().child(top).child(
            div()
                .h(px(42.))
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(22.))
                .pr(px(16.))
                .child(Type::Month.apply(div()).text_size(px(30.)).child(day))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(17.))
                        .text_color(colors.muted)
                        .child(weekday),
                )
                .when(connected, |s| {
                    s.child(self.new_issue(date, false, colors, cx))
                }),
        )
    }
}
