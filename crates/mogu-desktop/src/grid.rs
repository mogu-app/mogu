use super::*;
use mogu_calendar::{MIN_CELL_WIDTH, PANEL_WIDTH, day_rows, panel_fits};
use mogu_core::Issue;
use std::collections::{HashMap, HashSet};

mod motion;
mod panel;
mod resize;
mod schedule;
pub(super) use schedule::Schedule;
mod smoke;
mod source;
#[cfg(test)]
mod tests;
mod transition;
mod wheel;

#[derive(Default)]
pub(super) struct Grid {
    scroll: ScrollHandle,
    wheel: wheel::Wheel,
    slide: Option<motion::Slide>,
    measured_width: Option<u32>,
    month: Option<mogu_calendar::Month>,
    epoch: u64,
    // Writes belong to this session, independent of the visible month and panel.
    pending_states: HashMap<String, std::sync::Arc<mogu_core::WorkflowState>>,
    panel: Option<Panel>,
    split: panel::Split,
    panel_width: Option<Pixels>,
    focus: HashMap<String, FocusHandle>,
    overlay: bool,
    last_cell: Option<CellFocus>,
    panel_focus: Option<panel::PanelFocus>,
    #[cfg(test)]
    pub(super) opener: Option<fn(&str) -> bool>,
}

#[derive(PartialEq)]
struct CellFocus {
    index: usize,
    viewport: Size<Pixels>,
    pitch: Size<Pixels>,
}

struct Panel {
    drag_origin: Pixels,
    transition: transition::Transition,
    date: Date,
    entry: String,
    via_list: bool,
    detail: Option<String>,
    list_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    opening: Option<std::sync::Arc<()>>,
    failed: bool,
}

fn status_dot<D>(issue: &Issue<D>, colors: Palette, adjacent: bool) -> Div {
    let background = if adjacent {
        colors.adjacent
    } else {
        colors.surface
    };
    let mut fill = issue
        .state_color
        .filter(|rgb| *rgb <= 0xffffff)
        .map(rgb)
        .unwrap_or(colors.muted);
    if adjacent {
        fill = background.blend(Rgba { a: 0.65, ..fill });
    }
    div()
        .size(px(8.))
        .flex_none()
        .rounded_full()
        .bg(fill)
        .when(theme::contrast(fill, background) < 3., |dot| {
            dot.border_1().border_color(colors.muted)
        })
}

fn issue_contents<T: Styled + ParentElement>(
    row: T,
    issue: &Issue,
    colors: Palette,
    current: bool,
) -> T {
    row.child(status_dot(issue, colors, !current))
        .child(
            div()
                .flex_none()
                .font_features(tabular())
                .when(current, |s| s.text_color(colors.muted))
                .child(issue.identifier.clone()),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(13.))
                .child(issue.title.replace(['\r', '\n'], " ")),
        )
}

impl Grid {
    fn issue_row(
        &self,
        date: Date,
        issue: Option<&Issue>,
        hidden: usize,
        key: String,
        colors: Palette,
        cx: &mut Context<MonthView>,
    ) -> impl IntoElement + ParentElement + use<> {
        let handle = self.focus[&key].clone().tab_stop(!self.overlay);
        let current = self.month.is_some_and(|m| m.contains(date));
        let selected = issue
            .is_some_and(|i| self.panel.as_ref().and_then(|p| p.detail.as_ref()) == Some(&i.id));
        let label = issue.map_or_else(
            || more(hidden, is_english(&locale())),
            |i| format!("{} {} · {}", i.identifier, i.title, i.state),
        );
        let id = issue.map(|i| i.id.clone());

        let mut row = Type::Caption
            .apply(div())
            .id(SharedString::from(key.clone()))
            .role(Role::Button)
            .test_support()
            .track_focus(&handle)
            .aria_label(label.clone())
            .aria_selected(selected)
            .cursor_pointer()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(24.))
            .px(px(4.))
            .border_2()
            .border_color(transparent_black())
            .rounded(px(6.))
            .text_color(if current {
                colors.text
            } else {
                colors.adjacent_text
            })
            .hover(|s| s.bg(colors.subtle))
            .focus_visible(|s| s.border_color(colors.focus))
            .when(selected, |s| {
                s.font_weight(FontWeight::BOLD).child(
                    div()
                        .absolute()
                        .left(px(-2.))
                        .rounded_full()
                        .h(px(20.))
                        .w(px(3.))
                        .bg(colors.accent.stroke),
                )
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.enter_day(date, key.clone(), id.clone(), window, cx);
            }));
        row = if let Some(i) = issue {
            let state = i.state.clone();
            issue_contents(
                row.tooltip(move |window, cx| Tooltip::new(state.clone()).build(window, cx)),
                i,
                colors,
                current,
            )
        } else {
            row.pl(px(18.))
                .when(current, |s| s.text_color(colors.muted))
                .child(label)
        };

        row
    }
    fn handle(&mut self, key: &str, cx: &mut App) -> FocusHandle {
        self.focus
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }
}

fn date_ink(date: Date, current: bool, holiday: bool, colors: Palette) -> Rgba {
    let red = date.weekday().num_days_from_sunday() == 0 || holiday;
    match (current, red) {
        (true, false) => colors.text,
        (true, true) => colors.holiday,
        (false, false) => colors.adjacent_text,
        (false, true) => colors.adjacent_holiday,
    }
}

fn day_number(date: Date, current: bool, is_today: bool, colors: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(DAY))
        .flex_none()
        .when(!is_today, |s| s.justify_start().pl(px(4.)))
        .when(!current && !is_today, |s| s.font_weight(FontWeight::NORMAL))
        .when(is_today, |s| {
            s.rounded_full()
                .bg(colors.accent.fill)
                .text_color(colors.accent.foreground)
                .border_1()
                .border_color(colors.accent.stroke)
        })
        .child(date.day().to_string())
}

fn item_stack() -> Div {
    div()
        .absolute()
        .top(px(40.))
        .left(px(6.))
        .right(px(6.))
        .flex()
        .flex_col()
        .gap(px(2.))
}

fn more(count: usize, english: bool) -> String {
    if english {
        format!("+{count} more")
    } else {
        format!("+{count}개 더 보기")
    }
}

fn tabular() -> FontFeatures {
    FontFeatures(vec![("tnum".into(), 1)].into())
}

fn min_width(days: &[Vec<&Issue>], window: &Window) -> u32 {
    let measure = |text: &str, size| {
        let mut run = window.text_style().to_run(text.len());
        run.font = theme::system_font();
        run.font.features = tabular();
        run.font.weight = FontWeight::BOLD;
        f32::from(
            window
                .text_system()
                .shape_line(text.to_owned().into(), px(size), &[run], None)
                .width,
        )
    };
    let title = measure("한글…", 13.).max(measure("Win…", 13.));
    let longest = days
        .iter()
        .flatten()
        .map(|issue| measure(&issue.identifier.replace(['\r', '\n'], " "), 12.))
        .fold(0., f32::max);
    let count = days.iter().map(Vec::len).max().unwrap_or_default();
    let overflow = measure(&more(count, true), 12.).max(measure(&more(count, false), 12.));
    MIN_CELL_WIDTH.max((longest + title + 45.).max(overflow + 39.).ceil() as u32)
}

impl MonthView {
    pub(super) fn grid_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Avoid shaping every identifier on each motion frame.
        self.grid.measured_width = None;
        if self
            .grid
            .slide
            .as_ref()
            .is_some_and(|s| !s.matches(&self.board))
        {
            self.grid.slide = None;
        }
        if self.grid.month != Some(self.calendar.month)
            || self.grid.epoch != self.board.epoch()
            || self.board.identity().is_none()
        {
            self.grid = Grid {
                wheel: std::mem::take(&mut self.grid.wheel),
                split: if self.grid.epoch == self.board.epoch() {
                    std::mem::take(&mut self.grid.split)
                } else {
                    Default::default()
                },
                panel_width: self
                    .grid
                    .panel_width
                    .filter(|_| self.grid.epoch == self.board.epoch()),
                month: Some(self.calendar.month),
                epoch: self.board.epoch(),
                pending_states: if self.grid.epoch == self.board.epoch() {
                    std::mem::take(&mut self.grid.pending_states)
                } else {
                    HashMap::new()
                },
                ..Default::default()
            };
            return;
        }
        if self.calendar.selected.is_none() {
            self.grid.panel = None;
        }
        let Some(panel) = &mut self.grid.panel else {
            return;
        };
        // A new snapshot can change wrapping even when the issue ID survives.
        self.grid.panel_focus = None;
        if let Some(id) = &panel.detail {
            if let Some(issue) = self.board.visible_issue(id) {
                if panel.date != issue.due_date && panel.via_list {
                    panel.entry.clear();
                }
                panel.date = issue.due_date;
                self.calendar.selected = Some(panel.date);
                return;
            }
        } else {
            if self.grid.focus.iter().any(|(key, handle)| {
                handle.is_focused(window)
                    && key.strip_prefix("list-").is_some_and(|id| {
                        !self
                            .board
                            .visible_issue(id)
                            .is_some_and(|i| i.due_date == panel.date)
                    })
            }) {
                self.focus_panel(window, cx);
            }
            return;
        }
        panel.entry.clear();
        if self.grid.focus.values().any(|f| f.is_focused(window)) {
            self.close_panel(window, cx);
        } else {
            self.grid.panel = None;
        }
    }

    pub(super) fn render_grid(
        &self,
        _window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity();
        // Resolve after the toolbar, filters and variable-height notices have laid out.
        container_query(move |area, window, cx| {
            view.update(cx, |view, cx| view.layout_grid(area, window, colors, cx))
        })
        .flex_1()
        .min_h_0()
    }

    fn layout_grid(
        &mut self,
        area: Size<Pixels>,
        window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let dates: Vec<_> = self.calendar.month.visible_dates().collect();
        let days: Vec<_> = dates.iter().map(|&d| self.board.on_day(d)).collect();
        let width = *self
            .grid
            .measured_width
            .get_or_insert_with(|| min_width(&days, window));
        let week = motion::week_height(area.height, dates.len());
        let height = f32::from(week - px(1.)) as u32;
        let open = self.grid.panel.is_some();
        let panel = resize::PanelLayout::new(area.width, width, self.grid.panel_width);
        self.grid.overlay = open && panel.overlay;
        let mut rows = Vec::new();
        let mut focused = None;
        let mut keys = HashSet::new();
        for (index, issues) in days.iter().enumerate() {
            let date = dates[index];
            let (shown, hidden) = day_rows(height, issues.len());
            let mut items = Vec::new();
            for issue in issues
                .iter()
                .take(shown)
                .map(|i| Some(*i))
                .chain((hidden > 0).then_some(None))
            {
                let key =
                    issue.map_or_else(|| format!("more-{date}"), |i| format!("issue-{}", i.id));
                let handle = self.grid.handle(&key, cx);
                if handle.is_focused(window) {
                    focused = Some(index);
                }
                keys.insert(key.clone());
                let row = self.grid.issue_row(date, issue, hidden, key, colors, cx);
                let hint = issue.filter(|_| handle.is_focused(window) && !self.grid.overlay);
                items.push(row.when_some(hint, |row, i| {
                    row.child(deferred(
                        anchored()
                            .offset(point(px(0.), px(26.)))
                            .snap_to_window_with_margin(px(GAP))
                            .child(
                                Type::Caption
                                    .apply(div())
                                    .id("focused-status")
                                    .test_support()
                                    .aria_label(i.state.clone())
                                    .max_w(px(280.))
                                    .px(px(10.))
                                    .py(px(5.))
                                    .rounded(px(6.))
                                    .bg(colors.text)
                                    .text_color(colors.surface)
                                    .child(i.state.clone()),
                            ),
                    ))
                }));
            }
            if self.access.client.is_some() {
                let key = format!("add-{}", dates[index]);
                if self.grid.handle(&key, cx).is_focused(window) {
                    focused = Some(index);
                }
                keys.insert(key);
            }
            if self.day_focus[index].is_focused(window) {
                focused = Some(index)
            }
            rows.push(items);
        }
        // A resize or a refreshed snapshot can retire the focused button.
        if focused.is_none()
            && let Some(CellFocus { index, .. }) = self.grid.last_cell
            && self.grid.focus.iter().any(|(k, h)| {
                !keys.contains(k)
                    && !k.starts_with("panel-")
                    && !k.starts_with("list-")
                    && h.is_focused(window)
            })
        {
            window.focus(&self.day_focus[index], cx);
            focused = Some(index);
        }
        self.grid.focus.retain(|key, _| {
            keys.contains(key) || key.starts_with("panel-") || (open && key.starts_with("list-"))
        });
        if self.grid.overlay && focused.is_some() {
            self.focus_panel(window, cx);
            focused = None;
        }
        let viewport = if open && !self.grid.overlay {
            area.width - panel.width
        } else {
            area.width
        };
        let cell = viewport.max(px(width as f32 * 7.)) / 7.;
        let target = focused.map(|index| CellFocus {
            index,
            viewport: size(viewport, area.height),
            pitch: size(cell, week),
        });
        // Offsets are deliberately excluded so manual scrolling survives redraws.
        if let Some(index) = focused
            && target != self.grid.last_cell
        {
            let x = cell * (index % 7) as f32;
            let y = px(34.) + week * (index / 7) as f32;
            let offset = self.grid.scroll.offset();
            // Keep an already visible cell still between mouse-down (focus)
            // and mouse-up (activation). Only reveal the clipped edge.
            self.grid.scroll.set_offset(point(
                offset.x.max(-x).min((viewport - x - cell).max(-x)),
                offset.y.max(-y).min((area.height - y - week).max(-y)),
            ));
        }
        self.grid.last_cell = target;
        self.sync_panel_focus(size(panel.width, area.height), window, cx);
        let language = locale();
        let local_date = today();
        let weekdays = Type::Caption
            .apply(div())
            .flex()
            .py(px(GAP))
            .bg(colors.surface)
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
                        .pl(px(14.))
                        .when(i == 0, |s| s.text_color(colors.holiday))
                        .child(name)
                }),
            );

        let mut rows = rows.into_iter();
        // Handle the bubble before the scroll container updates its offset.
        let content =
            div()
                .on_scroll(cx.listener(Self::scroll_calendar))
                .flex()
                .flex_col()
                .size_full()
                .min_w(px((width * 7) as f32))
                .min_h(px(34. + dates.len() as f32 / 7. * 69.))
                .child(weekdays)
                .child(
                    self.grid.moving_weeks(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .gap(px(1.))
                            .pt(px(1.))
                            .bg(colors.divider)
                            .children(dates.chunks(7).enumerate().map(|(row, week)| {
                                div().flex().flex_1().gap(px(1.)).children(
                                    week.iter().enumerate().map(|(col, &day)| {
                                        let items = rows.next().unwrap();
                                        let scroll = self.grid.scroll.clone();
                                        let right = area.width - panel.width;
                                        div()
                                        .relative()
                                        .flex()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .bg(colors.surface)
                                        // The preview lays out before hover styles are painted.
                                        .on_drag_move(
                                            move |e: &DragMoveEvent<schedule::DragIssue>, _, cx| {
                                                let p = e.event.position;
                                                if p.x < right
                                                    && e.bounds.contains(&p)
                                                    && scroll.bounds().contains(&p)
                                                {
                                                    e.drag(cx).mark(day, p);
                                                }
                                            },
                                        )
                                        .on_drop(cx.listener(
                                            move |view, drag: &schedule::DragIssue, w, cx| {
                                                view.drop_issue(drag, day, w, cx);
                                            },
                                        ))
                                        .child(self.cell(
                                            row * 7 + col,
                                            day,
                                            local_date,
                                            &language,
                                            colors,
                                            cx,
                                        ))
                                        .when(!items.is_empty(), |s| {
                                            s.child(item_stack().children(items))
                                        })
                                    }),
                                )
                            })),
                        week,
                        colors,
                        window,
                        cx,
                    ),
                );
        div()
            .relative()
            .flex()
            .size_full()
            .overflow_hidden()
            .capture_key_down(|event, window, cx| {
                if cx.has_active_drag() {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            cx.stop_active_drag(window);
                        }
                        "enter" | "space" => {}
                        _ => return,
                    }
                    cx.stop_propagation();
                }
            })
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                if view.grid.panel.is_some()
                    && event.keystroke.key == "escape"
                    && !view.searching_with_ime(window, cx)
                    && !event.keystroke.modifiers.modified()
                {
                    view.back(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .id("calendar-scroll")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_scroll()
                    .track_scroll(&self.grid.scroll)
                    .child(content),
            )
            .when(open, |s| {
                s.child(self.panel(panel, area, window, colors, cx))
            })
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
        let ink = date_ink(date, current, holiday.is_some(), colors);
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
        let number = day_number(date, current, is_today, colors);
        let face = Type::Date
            .apply(div().group("day-face"))
            .size_full()
            .p(px(theme::DAY_PADDING))
            .border_2()
            .border_color(if selected && !cx.has_active_drag() {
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
                    })
                    .when(self.access.client.is_some(), |row| {
                        let key = format!("add-{date}");
                        let handle = self.grid.focus[&key].clone().tab_stop(!self.grid.overlay);
                        let label = format!("{} · {date}", tr("새 이슈", "New issue"));
                        row.child(div().flex_1()).child(
                            div()
                                .id(SharedString::from(key))
                                .role(Role::Button)
                                .test_support()
                                .aria_label(label.clone())
                                .track_focus(&handle)
                                .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
                                .flex_none()
                                .size(px(26.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(7.))
                                .border_2()
                                .border_color(transparent_black())
                                .text_color(colors.muted)
                                .when(!selected, |s| {
                                    s.opacity(0.).group_hover("day-face", |s| s.opacity(1.))
                                })
                                .hover(|s| {
                                    s.bg(colors.accent.fill)
                                        .text_color(colors.accent.foreground)
                                })
                                .focus_visible(|s| s.opacity(1.).border_color(colors.focus))
                                .on_click(cx.listener(move |view, event: &ClickEvent, w, cx| {
                                    cx.stop_propagation();
                                    if !view.access.client.as_ref().is_some_and(|c| c.can_edit()) {
                                        view.request_edit_access(w, cx);
                                        return;
                                    }
                                    view.grid.panel = None;
                                    view.calendar.selected = Some(date);
                                    view.open_composer(
                                        date,
                                        event.position(),
                                        handle.clone(),
                                        w,
                                        cx,
                                    );
                                }))
                                .child(Icon::new(IconName::Plus).size(px(16.))),
                        )
                    }),
            );
        control(
            date.num_days_from_ce(),
            name,
            &self.day_focus[index].clone().tab_stop(!self.grid.overlay),
            colors,
        )
        .aria_selected(selected)
        // Hover replaces the tint so the two backgrounds never stack behind text.
        .when(current && selected && !cx.has_active_drag(), |s| {
            s.bg(colors.accent.fill.alpha(0.06))
        })
        .when(!current, |s| s.bg(colors.adjacent))
        .hover(|s| {
            s.bg(if current {
                colors.subtle
            } else {
                colors.surface
            })
        })
        .drag_over::<schedule::DragIssue>(move |style, _, _, _| {
            style
                .border_color(colors.accent.stroke)
                .bg(colors.accent.fill.alpha(0.12))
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
        .on_click(cx.listener(move |view, _, window, cx| {
            view.enter_day(date, String::new(), None, window, cx);
        }))
        .child(face)
    }
}
