use super::*;
use std::cell::Cell;

const ROW_HEIGHT: Pixels = px(58.);

pub(super) struct Matches {
    filters: mogu_core::Filters,
    query: String,
    indices: Rc<Vec<usize>>,
}

#[derive(Clone, Copy)]
struct Target {
    position: Point<Pixels>,
    date: Date,
}

#[derive(Clone)]
pub(in crate::grid) struct DragIssue {
    id: String,
    team: String,
    identifier: String,
    title: String,
    color: Option<u32>,
    from: Option<Date>,
    session: std::rc::Weak<()>,
    target: Rc<Cell<Option<Target>>>,
}

impl DragIssue {
    pub(in crate::grid) fn mark(&self, date: Date, position: Point<Pixels>) {
        self.target.set(Some(Target { position, date }));
    }
}

impl Schedule {
    pub(in crate::grid) fn draggable<T: StatefulInteractiveElement + Styled, D>(
        &self,
        row: T,
        issue: &Issue<D>,
        from: Option<Date>,
        focus: Option<FocusHandle>,
        colors: Palette,
    ) -> T {
        if self.saving.is_some() {
            return row;
        }
        let drag = DragIssue {
            id: issue.id.clone(),
            team: issue.team.id.clone(),
            identifier: issue.identifier.clone(),
            title: issue.title.replace(['\r', '\n'], " "),
            color: issue.state_color,
            from,
            session: Rc::downgrade(&self.drag_session),
            target: Rc::default(),
        };
        let client = self.client.clone();
        row.cursor(CursorStyle::OpenHand)
            .on_drag(drag, move |drag, offset, w, cx| {
                if let Some(focus) = &focus {
                    w.focus(focus, cx);
                }
                cx.new(|_| Preview {
                    drag: drag.clone(),
                    offset,
                    editable: client
                        .as_ref()
                        .is_none_or(|client| client.upgrade().is_some_and(|c| c.can_edit())),
                    colors,
                })
            })
    }
}

struct Preview {
    drag: DragIssue,
    offset: Point<Pixels>,
    editable: bool,
    colors: Palette,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let c = self.colors;
        let cursor = window.mouse_position();
        // GPUI anchors at the original grip. Keep the smaller card in the
        // window even after grabbing the far edge of a widened panel.
        let left = (cursor.x + px(12.))
            .min(window.viewport_size().width - px(260.))
            .max(px(0.));
        let top = if cursor.y < px(108.) {
            cursor.y + px(14.)
        } else {
            cursor.y - px(108.)
        };
        let target = self
            .drag
            .target
            .get()
            .filter(|target| target.position == window.mouse_position());
        Type::Body
            .apply(div())
            .id("schedule-preview")
            .test_support()
            .relative()
            .left(self.offset.x + left - cursor.x)
            .top(self.offset.y + top - cursor.y)
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(10.))
            .w(px(252.))
            .rounded(px(10.))
            .border_1()
            .border_color(c.divider)
            .shadow_lg()
            .bg(c.surface)
            .text_color(c.text)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(status_color_dot(self.drag.color, c, false))
                    .when(self.drag.from.is_some(), |s| {
                        s.child(
                            div()
                                .truncate()
                                .max_w(px(86.))
                                .child(self.drag.identifier.clone()),
                        )
                    })
                    .child(div().min_w_0().truncate().child(self.drag.title.clone())),
            )
            .child(
                Type::Caption
                    .apply(div())
                    .flex()
                    .justify_between()
                    .items_center()
                    .text_color(c.muted)
                    .when_some(self.drag.from, |s, from| {
                        s.child(
                            div()
                                .flex_none()
                                .child(from.format("%Y. %m. %d.").to_string()),
                        )
                        .child("→")
                    })
                    .when(self.drag.from.is_none(), |s| {
                        s.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(self.drag.identifier.clone()),
                        )
                    })
                    .when_some(target, |s, Target { date: day, .. }| {
                        s.child(
                            div()
                                .id("drag-date")
                                .test_support()
                                .flex_none()
                                .aria_label(crate::date_label(day, &locale()))
                                .rounded(px(5.))
                                .px(px(6.))
                                .bg(c.accent.fill)
                                .text_color(c.accent.foreground)
                                .child(day.format("%Y. %m. %d.").to_string()),
                        )
                    }),
            )
            .child(
                Type::Caption
                    .apply(div())
                    .text_color(c.muted)
                    .child(if !self.editable {
                        tr("편집 권한이 필요해요", "Edit access required")
                    } else if target.is_some_and(|t| Some(t.date) == self.drag.from) {
                        tr("현재 마감일", "Current due date")
                    } else {
                        tr(
                            "Linear의 공유 마감일이 바뀝니다",
                            "Changes the shared due date in Linear",
                        )
                    }),
            )
    }
}

fn grip(colors: Palette) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(3.))
        .children((0..3).map(|_| {
            div()
                .flex()
                .gap(px(2.))
                .children((0..2).map(|_| div().size(px(2.)).rounded_full().bg(colors.muted)))
        }))
}

impl MonthView {
    pub(in crate::grid) fn drop_issue(
        &mut self,
        drag: &DragIssue,
        day: Date,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !drag
            .session
            .ptr_eq(&Rc::downgrade(&self.schedule.drag_session))
            || !self.calendar.month.range().contains(day)
        {
            return;
        }
        if let Some(from) = drag.from {
            if from == day {
                return;
            }
            let Some(issue) = self.board.visible_issue(&drag.id) else {
                return;
            };
            if issue.team.id != drag.team || issue.due_date != from {
                if self
                    .schedule
                    .undo
                    .as_ref()
                    .is_some_and(|last| last.issue.id == drag.id)
                {
                    self.schedule.undo = None;
                }
                self.schedule.feedback = Some(Err(EditError::Conflict));
                cx.notify();
                return;
            }
            self.save_due(Change::Move(issue.clone(), day), false, w, cx);
        } else if self.can_schedule()
            && self
                .schedule
                .rows
                .iter()
                .any(|i| i.id == drag.id && i.team.id == drag.team)
        {
            self.assign(&drag.id, day, w, cx);
        }
    }

    fn matching_rows(&mut self, cx: &App) -> Rc<Vec<usize>> {
        let query = self
            .schedule
            .search
            .as_ref()
            .map(|q| q.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        if let Some(cached) = &self.schedule.matched
            && &cached.filters == self.board.filters()
            && cached.query == query
        {
            return cached.indices.clone();
        }
        let indices = Rc::new(
            self.schedule
                .rows
                .iter()
                .enumerate()
                .filter_map(|(idx, row)| {
                    (self.board.filters().matches(row)
                        && (query.is_empty()
                            || row.identifier.to_lowercase().contains(&query)
                            || row.title.to_lowercase().contains(&query)
                            || row
                                .project
                                .as_ref()
                                .is_some_and(|p| p.name.to_lowercase().contains(&query))))
                    .then_some(idx)
                })
                .collect::<Vec<_>>(),
        );
        self.schedule.matched = Some(Matches {
            filters: self.board.filters().clone(),
            query,
            indices: indices.clone(),
        });
        indices
    }

    fn sync_queue_focus(
        &mut self,
        rows: &[usize],
        height: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = &mut self.schedule;
        let Some((id, _)) = s.buttons.iter().find(|(_, f)| f.is_focused(window)) else {
            s.focused = None;
            return;
        };
        let index = rows.iter().position(|&i| &s.rows[i].id == id);
        if let Some(n) = index
            && matches!(s.load, Load::Ready)
            && !self.grid.split.collapsed
        {
            if s.focused != Some((n, height)) {
                s.focused = Some((n, height));
                s.scroll.scroll_to_item(n, ScrollStrategy::Nearest);
                return;
            }
            let state = s.scroll.0.borrow();
            let Some(size) = state.last_item_size else {
                return;
            };
            let h = ROW_HEIGHT;
            let center = state.base_handle.offset().y + h * (n as f32 + 0.5);
            if center >= px(0.) && center < size.item.height {
                return;
            }
        }
        // A removed or manually scrolled-off row cannot receive the next key.
        s.focused = None;
        if !self.grid.split.collapsed
            && let Some(search) = &s.search
        {
            window.focus(&search.focus_handle(cx), cx);
        } else {
            window.focus(&self.grid.handle("panel-undated-toggle", cx), cx);
        }
    }

    pub(in crate::grid) fn undated_list(
        &mut self,
        colors: Palette,
        height: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let collapsed = self.grid.split.collapsed;
        let title = tr("마감일 미지정", "No due date");
        let rows = self.matching_rows(cx);
        self.sync_queue_focus(&rows, height, window, cx);
        let count = rows.len();
        let summary = if collapsed
            && self
                .schedule
                .matched
                .as_ref()
                .is_some_and(|m| !m.query.is_empty())
        {
            if is_english(&locale()) {
                format!(
                    "{count} {}",
                    if count == 1 {
                        "search result"
                    } else {
                        "search results"
                    }
                )
            } else {
                format!("검색 결과 {count}건")
            }
        } else {
            count.to_string()
        };
        let toggle = control(
            "undated-toggle",
            if matches!(self.schedule.load, Load::Ready) {
                format!("{title} · {summary}")
            } else {
                title.to_owned()
            },
            &self.grid.handle("panel-undated-toggle", cx),
            colors,
        )
        .flex()
        .items_center()
        .gap(px(8.))
        .mt(px(5.))
        .h(px(37.))
        .flex_none()
        .px(px(16.))
        .aria_expanded(!collapsed)
        .on_click(cx.listener(|view, _, _, cx| {
            view.grid.split.collapsed = !view.grid.split.collapsed;
            view.grid.panel_focus = None;
            cx.notify();
        }))
        .child(Type::Button.apply(div()).child(title))
        .when(matches!(self.schedule.load, Load::Ready), |s| {
            s.child(
                Type::Caption
                    .apply(div())
                    .px(px(6.))
                    .rounded_full()
                    .bg(colors.subtle)
                    .text_color(colors.muted)
                    .child(summary),
            )
        })
        .child(div().flex_1())
        .child(
            Icon::new(if collapsed {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            })
            .size(px(16.)),
        );
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(toggle);
        if collapsed {
            return body.into_any_element();
        }
        let Some(input) = self.schedule.search.as_ref() else {
            return body.into_any_element();
        };
        let search = div()
            .id("undated-search")
            .test_support()
            .flex()
            .items_center()
            .gap(px(4.))
            .mx(px(14.))
            .mb(px(6.))
            .flex_none()
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(input)
                        .aria_label(tr("이슈 검색", "Search issues"))
                        .cleanable(true)
                        .h(px(32.)),
                ),
            )
            .when(!self.can_schedule(), |s| {
                let label = tr("편집 권한 요청", "Enable editing");
                s.child(
                    control(
                        "undated-enable",
                        label,
                        &self.grid.handle("panel-undated-enable", cx),
                        colors,
                    )
                    .flex_none()
                    .text_size(px(12.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(colors.subtle))
                    .child(label)
                    .on_click(cx.listener(|v, _, w, cx| v.request_edit_access(w, cx))),
                )
            });
        let body = body.child(search);
        let message = Type::Caption
            .apply(div())
            .px(px(18.))
            .py(px(6.))
            .text_color(colors.muted);
        match self.schedule.load {
            Load::Idle | Load::Reading(_) => body
                .child(message.child(tr("불러오는 중…", "Loading…")))
                .into_any_element(),
            Load::Error(e) => {
                let label = tr("다시 시도", "Retry");
                body.child(
                    div()
                        .id("undated-error")
                        .test_support()
                        .overflow_y_scroll()
                        .child(message.child(explanation(Failure::Linear(e))))
                        .child(
                            control(
                                "undated-retry",
                                label,
                                &self.grid.handle("panel-undated-retry", cx),
                                colors,
                            )
                            .ml(px(14.))
                            .child(label)
                            .on_click(cx.listener(|view, _, w, cx| {
                                view.schedule.invalidate();
                                w.focus(&view.grid.handle("panel-undated-toggle", cx), cx);
                                cx.notify();
                            })),
                        ),
                )
                .into_any_element()
            }
            Load::Ready if rows.is_empty() => {
                let text = if input.read(cx).value().trim().is_empty() {
                    tr("미지정 이슈가 없어요", "No issues without a due date")
                } else {
                    tr("검색 결과가 없어요", "No matches")
                };
                body.child(
                    message
                        .id("undated-empty")
                        .test_support()
                        .aria_label(text)
                        .child(text),
                )
                .into_any_element()
            }
            Load::Ready => {
                let view = cx.entity();
                let list = uniform_list("undated-items", rows.len(), move |range, w, cx| {
                    view.update(cx, |view, cx| {
                        range
                            .map(|n| view.queue_item(n, &rows, colors, w, cx))
                            .collect()
                    })
                })
                .track_scroll(&self.schedule.scroll)
                .flex_1()
                .min_h_0();
                body.child(list).into_any_element()
            }
        }
    }

    fn button(&mut self, index: usize, cx: &mut App) -> FocusHandle {
        let id = &self.schedule.rows[index].id;
        self.schedule
            .buttons
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn queue_item(
        &mut self,
        n: usize,
        rows: &Rc<Vec<usize>>,
        colors: Palette,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focus = self.button(rows[n], cx);
        let row = &self.schedule.rows[rows[n]];
        let day = self.grid.panel.as_ref().unwrap().date;
        let editable = self.can_schedule();
        let saving = self.schedule.saving.is_some();
        let focused = focus.is_focused(w);
        let meta = row.project.as_ref().map_or_else(
            || row.identifier.clone(),
            |p| format!("{}  ·  {}", row.identifier, p.name),
        );
        let label = if is_english(&locale()) {
            format!("Set {}", day.format("%b %-d"))
        } else {
            format!("{}월 {}일로 지정", day.month(), day.day())
        };
        let info = format!("{} {} · {}", meta, row.title, row.state);
        let hint = format!("{info} · {} · {label}", crate::date_label(day, &locale()));
        let handle = focus.clone();
        let card = div()
            .id(SharedString::from(format!("undated-{}", row.id)))
            .test_support()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(8.))
            .items_center()
            .aria_label(info.clone())
            .tooltip(move |w, cx| Tooltip::new(info.clone()).build(w, cx))
            .when(editable && !saving, |s| {
                self.schedule
                    .draggable(s.child(grip(colors)), row, None, Some(handle), colors)
            })
            .child(status_dot(row, colors, false).mb(px(18.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(div().truncate().child(row.title.replace(['\r', '\n'], " ")))
                    .child(
                        Type::Caption
                            .apply(div())
                            .truncate()
                            .text_color(colors.muted)
                            .child(meta),
                    ),
            );
        let id = row.id.clone();
        let rows = rows.clone();
        let cta = control(
            SharedString::from(format!("assign-{id}")),
            hint.clone(),
            &focus,
            colors,
        )
        .rounded(px(8.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(px(100.))
        .p(px(0.))
        .h(px(30.))
        .text_size(px(12.))
        .text_color(colors.muted)
        .hover(|s| s.bg(colors.divider).text_color(colors.text))
        .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
        .relative()
        .when(!focused, |s| {
            s.child(
                div()
                    .absolute()
                    .right(px(5.))
                    .top(px(5.))
                    .group_hover("undated-row", |s| s.opacity(0.))
                    .child(Icon::new(IconName::Plus).size(px(16.))),
            )
        })
        .child(
            div()
                .when(!focused, |s| {
                    s.opacity(0.).group_hover("undated-row", |s| s.opacity(1.))
                })
                .child(label),
        )
        .on_key_down(cx.listener(move |view, e: &KeyDownEvent, w, cx| {
            if e.keystroke.modifiers.modified() {
                return;
            }
            let next = match e.keystroke.key.as_str() {
                "up" => n.saturating_sub(1),
                "down" => (n + 1).min(rows.len() - 1),
                _ => return,
            };
            let focus = view.button(rows[next], cx);
            view.schedule
                .scroll
                .scroll_to_item(next, ScrollStrategy::Nearest);
            w.focus(&focus, cx);
            cx.stop_propagation();
            cx.notify();
        }))
        .when(!saving, |s| {
            s.on_click(cx.listener(move |view, _, w, cx| {
                if !cx.has_active_drag() {
                    view.assign(&id, day, w, cx);
                }
            }))
        });
        div()
            .h(ROW_HEIGHT)
            .px(px(10.))
            .py(px(2.))
            .child(
                div()
                    .group("undated-row")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .size_full()
                    .rounded(px(9.))
                    .hover(|s| s.bg(colors.subtle))
                    .when(focused, |s| s.bg(colors.subtle))
                    .when(saving, |s| s.opacity(0.55))
                    .child(card)
                    .when(editable, |s| s.child(cta)),
            )
            .into_any_element()
    }
}
