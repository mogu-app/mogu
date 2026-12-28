use super::*;
use mogu_calendar::day_rows;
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

const SIDEBAR: &str = "panel-sidebar";

#[derive(Default)]
pub(super) struct Grid {
    scroll: ScrollHandle,
    wheel: wheel::Wheel,
    #[cfg(test)]
    unphased_wheel: bool,
    slide: Option<motion::Slide>,
    column: Column,
    month: Option<mogu_calendar::Month>,
    epoch: u64,
    // Writes belong to this session, independent of the visible month and panel.
    pending_states: HashMap<String, std::sync::Arc<mogu_core::WorkflowState>>,
    panel: Option<Panel>,
    split: panel::Split,
    panel_width: Option<Pixels>,
    focus: HashMap<String, FocusHandle>,
    last_cell: Option<CellFocus>,
    reveal_day: Option<Date>,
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

enum PanelEntry {
    Day,
    Item(String),
    Sidebar,
}

impl PanelEntry {
    // An issue or overflow button can disappear when the date changes.
    fn after_date_change(&self) -> Self {
        match self {
            Self::Sidebar => Self::Sidebar,
            _ => Self::Day,
        }
    }
}

struct Panel {
    drag_origin: Pixels,
    transition: transition::Transition,
    date: Date,
    entry: PanelEntry,
    via_list: bool,
    detail: Option<String>,
    list_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    opening: Option<std::sync::Arc<()>>,
    failed: bool,
}

fn status_dot<D>(issue: &Issue<D>, colors: Palette, adjacent: bool) -> Div {
    status_color_dot(issue.state_color, colors, adjacent)
}

fn status_color_dot(color: Option<u32>, colors: Palette, adjacent: bool) -> Div {
    let background = if adjacent {
        colors.adjacent
    } else {
        colors.surface
    };
    let mut fill = color
        .filter(|rgb| *rgb <= 0xffffff)
        .map(rgb)
        .unwrap_or(colors.muted);
    if adjacent {
        fill = background.blend(Rgba { a: 0.65, ..fill });
    }
    div().size(px(8.)).flex_none().rounded_full().bg(fill).when(
        theme::contrast(fill, background) < 3. || theme::contrast(fill, colors.card) < 3.,
        |dot| dot.border_1().border_color(colors.muted),
    )
}

// Present fewer fields as the seven equal columns narrow. Input, focus and
// accessible names remain on the original targets.
#[derive(Clone, Copy, Default)]
struct Column(Pixels);

impl Column {
    fn identifiers(self) -> bool {
        self.0 >= px(132.)
    }

    fn titles(self) -> bool {
        self.0 >= px(64.)
    }

    fn add_button(self) -> bool {
        self.0 >= px(84.)
    }

    fn rows(self, height: u32, count: usize) -> (usize, usize) {
        if !self.titles() && count > 1 {
            (0, count)
        } else {
            day_rows(height, count)
        }
    }

    fn overflow(self, count: usize, english: bool) -> String {
        if self.identifiers() {
            more(count, english)
        } else {
            format!("+{count}")
        }
    }
}

fn issue_contents<T: Styled + ParentElement + FluentBuilder>(
    row: T,
    issue: &Issue,
    colors: Palette,
    current: bool,
    column: Column,
) -> T {
    row.child(status_dot(issue, colors, !current))
        .when(column.identifiers(), |row| {
            row.child(
                div()
                    .max_w(column.0 * 0.4)
                    .min_w_0()
                    .truncate()
                    .font_features(tabular())
                    .when(current, |s| s.text_color(colors.muted))
                    .child(issue.identifier.clone()),
            )
        })
        .when(column.titles(), |row| {
            row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .child(issue.title.replace(['\r', '\n'], " ")),
            )
        })
        .when(!column.titles(), |row| row.justify_center())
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
    ) -> impl IntoElement + ParentElement + StatefulInteractiveElement + Styled + use<> {
        let handle = &self.focus[&key];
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
            .track_focus(handle)
            .aria_label(label.clone())
            .aria_selected(selected)
            .cursor_pointer()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(if self.column.identifiers() { 6. } else { 4. }))
            .h(px(24.))
            .px(px(if self.column.identifiers() { 4. } else { 2. }))
            .border_2()
            .border_color(transparent_black())
            .rounded(px(6.))
            .text_color(if current {
                colors.text
            } else {
                colors.adjacent_text
            })
            .when(issue.is_some(), |s| s.bg(colors.card))
            .hover(|s| s.bg(colors.surface).border_color(colors.divider))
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
                view.enter_day(date, PanelEntry::Item(key.clone()), id.clone(), window, cx);
            }));
        row = if let Some(i) = issue {
            issue_contents(
                row.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx)),
                i,
                colors,
                current,
                self.column,
            )
        } else {
            row.when(self.column.identifiers(), |s| s.pl(px(18.)))
                .when(!self.column.titles(), |s| s.px(px(0.)).justify_center())
                .when(current, |s| s.text_color(colors.muted))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(self.column.overflow(hidden, is_english(&locale()))),
                )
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
    match (date.weekday().num_days_from_sunday(), holiday, current) {
        (0, _, true) | (_, true, true) => colors.holiday,
        (0, _, false) | (_, true, false) => colors.adjacent_holiday,
        (6, _, true) => colors.saturday,
        (6, _, false) => colors.adjacent_saturday,
        (_, _, true) => colors.text,
        (_, _, false) => colors.adjacent_text,
    }
}

fn day_number(date: Date, current: bool, is_today: bool, colors: Palette, column: Column) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(DAY))
        .flex_none()
        .when(!is_today && column.titles(), |s| {
            s.justify_start().pl(px(4.))
        })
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

impl MonthView {
    pub(super) fn sidebar_control(
        &self,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.grid.panel.is_some();
        let (label, icon) = if open {
            (
                tr("사이드바 닫기", "Close sidebar"),
                assets::IconName::PanelRightClose,
            )
        } else {
            (
                tr("오늘 일정 열기", "Open today’s sidebar"),
                assets::IconName::PanelRightOpen,
            )
        };
        control(SIDEBAR, label, &self.sidebar_focus, colors)
            .aria_expanded(open)
            .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
            .flex_none()
            .rounded(px(GAP))
            .when(open, |s| s.bg(colors.subtle))
            .hover(|s| s.bg(if open { colors.divider } else { colors.subtle }))
            .on_click(cx.listener(|view, _, window, cx| view.toggle_sidebar(today(), window, cx)))
            .child(
                div()
                    .size(px(BUTTON))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size(px(20.))),
            )
    }

    fn toggle_sidebar(&mut self, now: Date, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid.panel.is_some() {
            self.close_panel(window, cx);
            window.focus(&self.sidebar_focus, cx);
            return;
        }
        self.navigate_at(Navigation::Today, now, window, cx);
        self.grid.reveal_day = Some(now);
        self.enter_day(now, PanelEntry::Sidebar, None, window, cx);
    }

    pub(super) fn grid_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                    panel.entry = panel.entry.after_date_change();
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
        panel.entry = panel.entry.after_date_change();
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
        let week = motion::week_height(area.height, dates.len());
        let height = f32::from(week - px(1.)) as u32;
        let open = self.grid.panel.is_some();
        let panel = resize::PanelLayout::new(area.width, self.grid.panel_width);
        let viewport = if open {
            area.width - panel.width
        } else {
            area.width
        };
        // Subtract the six separators before choosing the row contents.
        let column = Column((viewport - px(6.)) / 7.);
        self.grid.column = column;
        let mut rows = Vec::new();
        let mut focused = None;
        let mut keys = HashSet::new();
        for (index, issues) in days.iter().enumerate() {
            let date = dates[index];
            let (shown, hidden) = column.rows(height, issues.len());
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
                let row = self
                    .grid
                    .issue_row(date, issue, hidden, key, colors, cx)
                    .when_some(
                        issue.filter(|i| !self.grid.pending_states.contains_key(&i.id)),
                        |row, i| self.schedule.draggable(row, i, Some(date), None, colors),
                    );
                // Returning focus after a pointer click must not open a keyboard hint.
                let hint =
                    issue.filter(|_| window.last_input_was_keyboard() && handle.is_focused(window));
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
                                    .line_clamp(3)
                                    .px(px(10.))
                                    .py(px(5.))
                                    .rounded(px(6.))
                                    .bg(colors.text)
                                    .text_color(colors.surface)
                                    .child(if column.identifiers() {
                                        i.state.clone()
                                    } else {
                                        format!("{} {} · {}", i.identifier, i.title, i.state)
                                    }),
                            ),
                    ))
                }));
            }
            if self.access.client.is_some() && column.add_button() {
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
        // Closing the panel can replace its compact entry button with issue
        // rows. The previous frame then had focus in the panel, not a cell.
        if focused.is_none()
            && self.grid.focus.iter().any(|(k, h)| {
                !keys.contains(k)
                    && !k.starts_with("panel-")
                    && !k.starts_with("list-")
                    && h.is_focused(window)
            })
            && let Some(index) = self
                .grid
                .last_cell
                .as_ref()
                .map(|cell| cell.index)
                .or_else(|| {
                    dates
                        .iter()
                        .position(|&d| Some(d) == self.calendar.selected)
                })
        {
            window.focus(&self.day_focus[index], cx);
            focused = Some(index);
        }
        self.grid.focus.retain(|key, _| {
            keys.contains(key) || key.starts_with("panel-") || (open && key.starts_with("list-"))
        });
        // Opening from the toolbar puts focus inside the panel. Reveal its week once,
        // then let the user scroll the calendar independently of the panel.
        if let Some(date) = self.grid.reveal_day.take() {
            focused = dates.iter().position(|d| *d == date);
        }
        let target = focused.map(|index| CellFocus {
            index,
            viewport: size(viewport, area.height),
            pitch: size(column.0, week),
        });
        // Offsets are deliberately excluded so manual scrolling survives redraws.
        if let Some(index) = focused
            && target != self.grid.last_cell
        {
            let y = px(34.) + week * (index / 7) as f32;
            let offset = self.grid.scroll.offset();
            // Keep an already visible cell still between mouse-down (focus)
            // and mouse-up (activation). Only reveal the clipped edge.
            self.grid.scroll.set_offset(point(
                px(0.),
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
                        .min_w_0()
                        .when(column.titles(), |s| s.pl(px(14.)))
                        .when(!column.titles(), |s| s.text_center())
                        .when(i == 0, |s| s.text_color(colors.holiday))
                        .when(i == 6, |s| s.text_color(colors.saturday))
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
                .min_w_0()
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
                                                if e.bounds.contains(&p)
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
                    .overflow_y_scroll()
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
        let column = self.grid.column;
        let number = day_number(date, current, is_today, colors, column);
        let compact_holiday = !column.titles() && holiday.is_some();
        let face = Type::Date
            .apply(div().group("day-face"))
            .size_full()
            .p(px(theme::DAY_PADDING))
            .when(!column.titles(), |s| s.px(px(0.)))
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
                    .when(!column.titles(), |s| s.justify_center())
                    .gap(px(4.))
                    .child(number)
                    .when_some(holiday.filter(|_| column.titles()), |row, label| {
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
                    .when(self.access.client.is_some() && column.add_button(), |row| {
                        let key = format!("add-{date}");
                        let handle = self.grid.focus[&key].clone();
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
            name.clone(),
            &self.day_focus[index],
            colors,
        )
        .aria_selected(selected)
        .when(compact_holiday, |s| {
            s.tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
        })
        // Hover replaces the tint so the two backgrounds never stack behind text.
        .when(current && selected && !cx.has_active_drag(), |s| {
            s.bg(colors.day_tint(true))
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
                .bg(colors.day_tint(current))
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
            view.enter_day(date, PanelEntry::Day, None, window, cx);
        }))
        .child(face)
    }
}
