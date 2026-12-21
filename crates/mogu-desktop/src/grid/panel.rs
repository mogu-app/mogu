use super::*;

mod header;
mod split;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct Split {
    pub(crate) collapsed: bool,
    preferred: Option<Pixels>,
    drag_origin: Pixels,
}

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
        let area = size(area.width, area.height - self.schedule_notice_height());
        let active = self
            .grid
            .focus
            .iter()
            .find(|(_, h)| h.is_focused(window))
            .map(|(key, _)| PanelFocus {
                key: key.clone(),
                size: if panel.detail.is_some() {
                    area
                } else {
                    size(
                        area.width,
                        area.height - self.grid.split.layout(area.height).height,
                    )
                },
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
        entry: PanelEntry,
        detail: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.calendar.selected = Some(date);
        self.grid.panel_focus = None;
        self.grid.panel = Some(Panel {
            drag_origin: px(0.),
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
        self.focus_panel(window, cx);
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
            let handle = match &panel.entry {
                PanelEntry::Sidebar => &self.sidebar_focus,
                PanelEntry::Item(key) => self.grid.focus.get(key).unwrap_or(&self.day_focus[index]),
                PanelEntry::Day => &self.day_focus[index],
            };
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
            let project = i.project.as_ref().map_or("", |p| p.name.as_str());
            let show_name = !self.board.identity().is_some_and(|identity| {
                self.board.filters().is_mine(&identity.viewer.id)
                    && i.assignee
                        .as_ref()
                        .is_some_and(|a| a.id == identity.viewer.id)
            });
            let mut hint = format!("{} {} · {}", i.identifier, i.title, i.state);
            if show_name {
                hint.push_str(&format!(" · {name}"));
            }
            if !project.is_empty() {
                hint.push_str(&format!(" · {project}"));
            }
            let row = control(SharedString::from(key), hint.clone(), &handle, colors);
            let row = row.when(!self.grid.pending_states.contains_key(&i.id), |row| {
                self.schedule
                    .draggable(row, i, Some(i.due_date), Some(handle), colors)
            });
            row.flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(8.))
                .h(px(56.))
                .rounded(px(8.))
                .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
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
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(status_dot(i, colors, false))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(i.title.replace(['\r', '\n'], " ")),
                                ),
                        )
                        .child(
                            Type::Caption
                                .apply(div())
                                .ml(px(16.))
                                .font_features(tabular())
                                .text_color(colors.muted)
                                .flex()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex_none()
                                        .max_w(px(96.))
                                        .truncate()
                                        .child(i.identifier.clone()),
                                )
                                .when(show_name, |row| {
                                    row.child(
                                        div()
                                            .flex_none()
                                            .max_w(px(78.))
                                            .truncate()
                                            .child(name.to_owned()),
                                    )
                                })
                                .when(!project.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(project.to_owned()),
                                    )
                                }),
                        ),
                )
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(px(14.))
                        .text_color(colors.muted),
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
            .when(count == 0, |list| {
                let empty = tr("이날 마감인 이슈가 없습니다.", "No issues due on this day.");
                list.child(
                    div()
                        .id("day-empty")
                        .test_support()
                        .aria_label(empty)
                        .px(px(8.))
                        .py(px(12.))
                        .text_color(colors.muted)
                        .child(empty),
                )
            })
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

        let date = crate::date_label(issue.due_date, &locale());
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
            .child(
                panel
                    .transition
                    .render(issue, (&state, &action), area, colors, self, cx),
            )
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
        layout: resize::PanelLayout,
        area: Size<Pixels>,
        window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let detail = self.grid.panel.as_ref().unwrap().detail.is_some();
        let split = self
            .grid
            .split
            .layout(area.height - self.schedule_notice_height());
        let header = self.panel_header(layout.width, split.compact, colors, cx);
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
            .w(layout.width)
            .bg(colors.surface)
            .child(layout.handle(self.grid.handle("panel-resize", cx), colors, cx))
            .child(header)
            .child(if detail {
                self.detail(window.viewport_size(), colors, cx)
            } else {
                self.list(colors, cx)
            })
            .when(!detail, |panel| {
                let collapsed = self.grid.split.collapsed;
                panel.child(
                    div()
                        .id("panel-undated")
                        .test_support()
                        .relative()
                        .flex_none()
                        .h(split.height)
                        .flex()
                        .flex_col()
                        .when(collapsed, |s| s.border_t_1().border_color(colors.divider))
                        .when(!collapsed, |s| {
                            s.child(split.handle(self.grid.handle("panel-split", cx), colors, cx))
                        })
                        .child(self.undated_list(colors, split.height, window, cx)),
                )
            })
            .children(self.schedule_notice(colors, cx))
    }
}
