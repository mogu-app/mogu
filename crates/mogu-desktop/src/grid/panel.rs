use super::*;

fn missing() -> &'static str {
    tr("미지정", "Unassigned")
}

#[derive(PartialEq)]
pub(super) struct PanelFocus {
    key: String,
    size: Size<Pixels>,
    failed: bool,
}

impl MonthView {
    pub(super) fn sync_panel_focus(
        &mut self,
        area: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_picker_focus(window, cx);
        let Some(panel) = &self.grid.panel else {
            self.grid.panel_focus = None;
            return;
        };
        let active = self
            .grid
            .focus
            .iter()
            .find(|(_, h)| h.is_focused(window))
            .map(|(key, _)| PanelFocus {
                key: key.clone(),
                size: size(area.width.min(px(PANEL_WIDTH as f32)), area.height),
                failed: panel.failed,
            });
        if active == self.grid.panel_focus {
            return;
        }
        if let Some(PanelFocus { key, .. }) = &active {
            if key == "panel-state" || key == "panel-action" {
                panel.detail_scroll.scroll_to_item(2);
            }
            if key == "panel-source" {
                panel.detail_scroll.scroll_to_bottom();
            }
            if let Some(id) = key.strip_prefix("list-") {
                if let Some(index) = self
                    .board
                    .on_day(panel.date)
                    .iter()
                    .position(|i| i.id == id)
                {
                    panel.list_scroll.scroll_to_item(index);
                } else {
                    self.focus_panel(window, cx);
                }
            }
        }
        self.grid.panel_focus = active;
    }

    pub(super) fn enter_day(
        &mut self,
        date: Date,
        entry: String,
        detail: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.calendar.selected = Some(date);
        self.grid.panel = (!self.board.on_day(date).is_empty()).then(|| Panel {
            transition: Default::default(),
            date,
            entry,
            via_list: detail.is_none(),
            detail,
            list_scroll: ScrollHandle::default(),
            detail_scroll: ScrollHandle::default(),
            opening: None,
            failed: false,
        });
        if self.grid.panel.is_some() {
            self.focus_panel(window, cx);
        }
        cx.notify();
    }

    pub(super) fn focus_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &self.grid.panel else {
            return;
        };
        let mut key = "panel-close".to_owned();
        if panel.detail.is_none()
            && let Some(i) = self.board.on_day(panel.date).first()
        {
            key = format!("list-{}", i.id);
        }
        window.focus(&self.grid.handle(&key, cx), cx);
    }

    pub(super) fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.grid.panel.take() else {
            return;
        };
        if let Some(index) = self
            .calendar
            .month
            .visible_dates()
            .position(|date| date == panel.date)
        {
            let handle = self
                .grid
                .focus
                .get(&panel.entry)
                .unwrap_or(&self.day_focus[index]);
            window.focus(handle, cx);
        }
        cx.notify();
    }

    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.grid.panel
            && panel.via_list
            && let Some(id) = panel.detail.take()
        {
            panel.transition = Default::default();
            panel.opening = None;
            panel.failed = false;
            if let Some(index) = self
                .board
                .on_day(panel.date)
                .iter()
                .position(|i| i.id == id)
            {
                panel.list_scroll.scroll_to_item(index);
            }
            window.focus(&self.grid.handle(&format!("list-{id}"), cx), cx);
            cx.notify();
        } else {
            self.close_panel(window, cx)
        }
    }

    fn list(&mut self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let panel = self.grid.panel.as_ref().unwrap();
        let scroll = panel.list_scroll.clone();
        let issues = self.board.on_day(panel.date);
        let count = issues.len();
        let rows = issues.iter().enumerate().map(|(index, i)| {
            let key = format!("list-{}", i.id);
            let handle = self.grid.handle(&key, cx);
            let id = i.id.clone();
            let name = i.assignee.as_ref().map_or(missing(), |a| a.name.as_str());
            control(
                SharedString::from(key),
                format!("{} {} · {} · {name}", i.identifier, i.title, i.state),
                &handle,
                colors,
            )
            .flex_none()
            .py(px(12.))
            .hover(|s| s.bg(colors.subtle))
            .on_key_down(cx.listener(move |view, e: &KeyDownEvent, window, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                let next = match e.keystroke.key.as_str() {
                    "up" => index.saturating_sub(1),
                    "down" => (index + 1).min(count - 1),
                    _ => return,
                };
                if let Some(panel) = &view.grid.panel
                    && let Some(target) = view.board.on_day(panel.date).get(next)
                {
                    panel.list_scroll.scroll_to_item(next);
                    window.focus(&view.grid.handle(&format!("list-{}", target.id), cx), cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |view, _, window, cx| {
                if let Some(panel) = &mut view.grid.panel {
                    panel.detail = Some(id.clone());
                    panel.detail_scroll = ScrollHandle::default();
                    view.focus_panel(window, cx);
                    cx.notify();
                }
            }))
            .child(
                Type::Caption
                    .apply(div())
                    .font_features(tabular())
                    .text_color(colors.muted)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(status_dot(i, colors, false))
                    .child(i.identifier.clone())
                    .child(div().flex_1().min_w_0().child(i.state.clone()))
                    .child(div().max_w(px(88.)).truncate().child(name.to_owned())),
            )
            .child(
                div()
                    .mt(px(5.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(i.title.clone()),
            )
        });
        div()
            .id("day-list")
            .test_support()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(16.))
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(rows)
            .into_any_element()
    }

    fn detail(
        &mut self,
        area: Size<Pixels>,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.grid.handle("panel-state", cx);
        let action = self.grid.handle("panel-action", cx);
        let source = self.grid.handle("panel-source", cx);
        let panel = self.grid.panel.as_ref().unwrap();
        let Some(issue) = panel
            .detail
            .as_deref()
            .and_then(|id| self.board.visible_issue(id))
        else {
            return div().into_any_element();
        };
        let date = if is_english(&locale()) {
            issue.due_date.format("%a, %b %-d, %Y").to_string()
        } else {
            let weekday = ["일", "월", "화", "수", "목", "금", "토"]
                [issue.due_date.weekday().num_days_from_sunday() as usize];
            format!("{} ({weekday})", issue.due_date.format("%Y년 %-m월 %-d일"))
        };
        let fields = [
            ("due", tr("마감일", "Due date"), date.as_str()),
            (
                "assignee",
                tr("담당자", "Assignee"),
                issue
                    .assignee
                    .as_ref()
                    .map_or(missing(), |v| v.name.as_str()),
            ),
            ("team", tr("팀", "Team"), issue.team.name.as_str()),
            (
                "project",
                tr("프로젝트", "Project"),
                issue
                    .project
                    .as_ref()
                    .map_or(missing(), |v| v.name.as_str()),
            ),
        ];
        let label = if panel.failed {
            tr("다시 시도", "Retry")
        } else if panel.opening.is_some() {
            tr("여는 중…", "Opening…")
        } else {
            tr("Linear에서 열기", "Open in Linear")
        };
        div()
            .id("issue-detail")
            .test_support()
            .aria_label(issue.identifier.clone())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&panel.detail_scroll)
            .flex()
            .flex_col()
            .gap(px(18.))
            .p(px(20.))
            .child(
                Type::Caption
                    .apply(div())
                    .font_features(tabular())
                    .text_color(colors.muted)
                    .child(issue.identifier.clone()),
            )
            .child(
                div()
                    .id("detail-title")
                    .flex_none()
                    .mt(px(-10.))
                    .mb(px(10.))
                    .test_support()
                    .aria_label(issue.title.clone())
                    .text_size(px(20.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(issue.title.clone()),
            )
            .child(panel.transition.render(
                issue,
                (&state, &action),
                area,
                colors,
                self.demo && self.access.client.is_none(),
                cx,
            ))
            .children(fields.into_iter().map(|(key, label, value)| {
                div()
                    .id(SharedString::from(format!("detail-{key}")))
                    .flex_none()
                    .test_support()
                    .aria_label(value.to_owned())
                    .flex()
                    .items_start()
                    .gap(px(GAP))
                    .child(
                        div()
                            .w(px(86.))
                            .flex_none()
                            .text_color(colors.muted)
                            .child(label),
                    )
                    .child(div().flex_1().min_w_0().child(value.to_owned()))
            }))
            .child(div().flex_1())
            .when(panel.failed, |s| {
                s.child(div().text_color(colors.error).child(tr(
                    "Linear에서 열 수 없습니다.",
                    "Could not open in Linear.",
                )))
            })
            .child(
                control("panel-source", label, &source, colors)
                    .flex_none()
                    .p(px(0.))
                    .rounded(px(10.))
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, _, cx| view.open_source(cx)))
                    .child(
                        Type::Button
                            .apply(div())
                            .rounded(px(8.))
                            .border_1()
                            .border_color(colors.divider)
                            .flex()
                            .justify_center()
                            .items_center()
                            .gap(px(GAP))
                            .py(px(10.))
                            .child(label)
                            .child(Icon::new(IconName::ExternalLink).size(px(16.))),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn panel(
        &mut self,
        area: Size<Pixels>,
        viewport: Size<Pixels>,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let close = self.grid.handle("panel-close", cx);
        let back = self.grid.handle("panel-back", cx);
        let panel = self.grid.panel.as_ref().unwrap();
        let date = panel.date.to_string();
        let detail = panel.detail.is_some();
        let count = self.board.on_day(panel.date).len();
        let count_label = if is_english(&locale()) {
            format!("· {count} {}", if count == 1 { "issue" } else { "issues" })
        } else {
            format!("· {count}건")
        };
        let header = div()
            .flex()
            .items_center()
            .flex_none()
            .px(px(16.))
            .py(px(10.))
            .border_b_1()
            .border_color(colors.divider)
            .gap(px(6.))
            .when(detail && panel.via_list, |s| {
                s.child(
                    control("panel-back", tr("뒤로", "Back"), &back, colors)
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
                    .aria_label(date.clone())
                    .flex_none()
                    .child(date),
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
            .child(
                control("panel-close", tr("닫기", "Close"), &close, colors)
                    .p(px(6.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| view.close_panel(window, cx)))
                    .child(Icon::new(IconName::Close).size(px(18.))),
            );
        div()
            .id("day-panel")
            .on_key_down(cx.listener(|view, event, window, cx| view.state_key(event, window, cx)))
            .test_support()
            .occlude()
            .on_key_down(cx.listener(|view, e: &KeyDownEvent, _, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                let Some(panel) = &view.grid.panel else {
                    return;
                };
                if panel.detail.is_none() {
                    return;
                }
                let scroll = &panel.detail_scroll;
                let mut offset = scroll.offset();
                let page = scroll.bounds().size.height;
                offset.y += match e.keystroke.key.as_str() {
                    "up" => px(40.),
                    "down" => px(-40.),
                    "pageup" => page,
                    "pagedown" => -page,
                    _ => return,
                };
                scroll.set_offset(offset);
                cx.stop_propagation();
                cx.notify();
            }))
            .flex_none()
            .flex()
            .flex_col()
            .h_full()
            .w(area.width.min(px(PANEL_WIDTH as f32)))
            .bg(colors.surface)
            .border_l_1()
            .border_color(colors.divider)
            .when(self.grid.overlay, |s| {
                s.absolute().right_0().top_0().shadow_lg()
            })
            .child(header)
            .child(if detail {
                self.detail(viewport, colors, cx)
            } else {
                self.list(colors, cx)
            })
    }
}
