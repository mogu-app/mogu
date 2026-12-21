use super::*;
use mogu_core::{Board, Filters, Named, UNASSIGNED};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Team,
    Assignee,
    Project,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choices {
    Selected,
    Menu,
}

struct Choice {
    id: String,
    name: String,
    abbreviated: bool,
}

impl Choice {
    fn description(&self) -> String {
        if self.abbreviated {
            format!("{} · {}", self.name, self.id)
        } else {
            self.name.clone()
        }
    }
}

impl Field {
    fn button(self) -> (&'static str, &'static str) {
        match self {
            Self::Team => ("filter-team", tr("팀", "Team")),
            Self::Assignee => ("filter-assignee", tr("담당자", "Assignee")),
            Self::Project => ("filter-project", tr("프로젝트", "Project")),
        }
    }

    fn selected(self, filters: &Filters) -> &BTreeSet<String> {
        match self {
            Self::Team => &filters.teams,
            Self::Assignee => &filters.assignees,
            Self::Project => &filters.projects,
        }
    }

    fn toggle(self, filters: &mut Filters, id: &str) {
        let ids = match self {
            Self::Team => &mut filters.teams,
            Self::Assignee => &mut filters.assignees,
            Self::Project => &mut filters.projects,
        };
        if !ids.remove(id) {
            ids.insert(id.to_owned());
        }
    }

    fn value<D>(self, issue: &mogu_core::Issue<D>) -> Option<&Named> {
        match self {
            Self::Team => Some(&issue.team),
            Self::Assignee => issue.assignee.as_ref(),
            Self::Project => issue.project.as_ref(),
        }
    }
    fn options(
        self,
        board: &Board,
        undated: &[mogu_core::UndatedIssue],
        viewer: &Named,
        choices: Choices,
    ) -> Vec<Choice> {
        let selected = self.selected(board.filters());
        let candidates = board
            .issues()
            .iter()
            .filter_map(|i| self.value(i))
            .chain(undated.iter().filter_map(|i| self.value(i)))
            .chain((self == Self::Assignee).then_some(viewer))
            .map(|item| (item.id.as_str(), item.name.as_str()))
            .chain((self != Self::Team).then_some((UNASSIGNED, tr("미지정", "Unassigned"))));

        // Keep the collapsed summary proportional in storage and sorting to the
        // selection. A second borrowed pass detects collisions with unselected IDs.
        let mut names = BTreeMap::new();
        for (id, name) in candidates.clone() {
            if choices == Choices::Menu || selected.contains(id) {
                names.insert(id, name);
            }
        }
        let mut labels = BTreeMap::new();
        for (&id, &name) in &names {
            labels.insert(name, Some(id));
        }
        for (id, name) in candidates {
            if let Some(unique) = labels.get_mut(name)
                && *unique != Some(id)
            {
                *unique = None;
            }
        }
        let mut rows = Vec::new();
        for (id, name) in &names {
            let label = if self == Self::Assignee && *id == viewer.id {
                format!("{} · {name}", tr("본인", "Me"))
            } else if labels[name].is_none() {
                format!("{name} · {id}")
            } else {
                name.to_string()
            };
            rows.push(Choice {
                id: id.to_string(),
                name: label,
                abbreviated: false,
            });
        }
        rows.sort_by_cached_key(|row| {
            (
                !(self == Self::Assignee && row.id == viewer.id),
                row.id == UNASSIGNED,
                row.name.to_lowercase(),
            )
        });
        // Preferences store IDs only. Keep absent choices removable in empty months.
        for (index, id) in selected.iter().enumerate() {
            if !names.contains_key(id.as_str()) {
                let abbreviated = id.chars().count() > 12;
                rows.push(Choice {
                    id: id.clone(),
                    abbreviated,
                    name: if abbreviated {
                        let start = id.char_indices().rev().nth(5).unwrap().0;
                        let tail = &id[start..];
                        format!("#{} …{tail} · {}", index + 1, tr("범위 밖", "Out of range"))
                    } else {
                        format!("{id} · {}", tr("현재 범위에 없음", "Outside this range"))
                    },
                });
            }
        }
        rows
    }
}

struct RowFocus {
    id: String,
    handle: FocusHandle,
}

struct Menu {
    epoch: u64,
    field: Field,
    rows: Vec<RowFocus>,
    scroll: ScrollHandle,
}

impl Menu {
    // The element IDs are positional, but a response may move a focused option.
    fn sync_rows(
        &mut self,
        items: &[Choice],
        done: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<MonthView>,
    ) {
        if self
            .rows
            .iter()
            .map(|r| &r.id)
            .eq(items.iter().map(|item| &item.id))
        {
            return;
        }
        let mut previous: BTreeMap<_, _> = self.rows.drain(..).map(|r| (r.id, r.handle)).collect();
        for item in items {
            let handle = previous
                .remove(&item.id)
                .unwrap_or_else(|| cx.focus_handle());
            if handle.is_focused(window) {
                self.scroll.scroll_to_item(self.rows.len());
            }
            self.rows.push(RowFocus {
                id: item.id.clone(),
                handle,
            });
        }
        if previous.values().any(|handle| handle.is_focused(window)) {
            window.focus(done, cx);
        }
    }

    fn focus_at(
        &self,
        index: usize,
        done: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<MonthView>,
    ) {
        if let Some(row) = self.rows.get(index) {
            window.focus(&row.handle, cx);
            self.scroll.scroll_to_item(index);
        } else {
            window.focus(done, cx);
        }
    }
}

pub(super) struct FilterBar {
    scope: [FocusHandle; 2],
    toggle: FocusHandle,
    expanded: Option<u64>,
    triggers: [FocusHandle; 3],
    reset: FocusHandle,
    done: FocusHandle,
    menu: Option<Menu>,
}

impl FilterBar {
    pub fn new(cx: &mut Context<MonthView>) -> Self {
        Self {
            expanded: None,
            toggle: cx.focus_handle().tab_stop(true),
            scope: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            triggers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            reset: cx.focus_handle().tab_stop(true),
            done: cx.focus_handle().tab_stop(true),
            menu: None,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<MonthView>) {
        if let Some(menu) = self.menu.take() {
            window.focus(&self.triggers[menu.field as usize], cx);
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<MonthView>) {
        let Some(menu) = &self.menu else { return };
        let stroke = &event.keystroke;
        if event.prefer_character_input || stroke.modifiers.modified() {
            return;
        }
        let len = menu.rows.len();
        let current = menu
            .rows
            .iter()
            .position(|row| row.handle.is_focused(window))
            .unwrap_or(len);
        let next = match stroke.key.as_str() {
            "escape" => {
                self.close(window, cx);
                cx.stop_propagation();
                return;
            }
            "tab" if current == len => {
                self.close(window, cx);
                return;
            }
            "tab" => len,
            "up" | "left" => {
                if current == 0 {
                    len
                } else {
                    current - 1
                }
            }
            "down" | "right" => (current + 1) % (len + 1),
            _ => return,
        };
        cx.stop_propagation();
        menu.focus_at(next, &self.done, window, cx);
        cx.notify();
    }
}

fn face(label: SharedString, selected: bool, colors: Palette) -> Div {
    Type::Button
        .apply(div())
        .flex()
        .items_center()
        .h(px(BUTTON))
        .gap(px(6.))
        .px(px(10.))
        .rounded(px(GAP))
        .text_color(colors.muted)
        .when(selected, |s| {
            s.bg(colors.accent.fill)
                .text_color(colors.accent.foreground)
        })
        .when(selected, |s| {
            s.child(Icon::new(IconName::Check).size(px(14.)))
        })
        .child(div().min_w_0().truncate().child(label))
}

#[derive(IntoElement)]
struct FilterSummary {
    first: String,
    count: usize,
    hint: KeyboardHint,
}

impl RenderOnce for FilterSummary {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let width = window.viewport_size().width;
        // At 980 the scope moves back onto the navigation row.
        let narrow = width < px(760.) || (px(980.)..px(1160.)).contains(&width);
        let label = if narrow {
            tr("필터", "Filters").to_owned()
        } else {
            self.first
        };
        let count = if narrow || self.count == 1 {
            self.count.to_string()
        } else {
            format!("+{}", self.count - 1)
        };
        let accent = self.hint.colors.accent;
        let row = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().max_w(px(128.)).truncate().child(label))
            .child(
                Type::Caption
                    .apply(div())
                    .id("filter-count")
                    .test_support()
                    .aria_label(count.clone())
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(20.))
                    .min_w(px(20.))
                    .px(px(4.))
                    .rounded_full()
                    .bg(accent.fill)
                    .text_color(accent.foreground)
                    .child(count),
            );
        self.hint.attach(row, window)
    }
}

pub(super) struct KeyboardHint {
    pub id: &'static str,
    pub details: String,
    pub focus: FocusHandle,
    pub colors: Palette,
}

impl KeyboardHint {
    pub(super) fn attach(self, row: Div, window: &Window) -> Div {
        row.when(
            window.last_input_was_keyboard() && self.focus.is_focused(window),
            |row| {
                row.child(deferred(
                    anchored()
                        .offset(point(px(0.), px(BUTTON)))
                        .snap_to_window_with_margin(px(GAP))
                        .child(
                            Type::Caption
                                .apply(div())
                                .id(self.id)
                                .test_support()
                                .aria_label(self.details.clone())
                                .max_w(px(380.))
                                .max_h(px(280.))
                                .overflow_y_scroll()
                                .p(px(GAP))
                                .rounded(px(GAP))
                                .bg(self.colors.text)
                                .text_color(self.colors.surface)
                                .child(self.details),
                        ),
                ))
            },
        )
    }
}

impl MonthView {
    pub(super) fn cleared_filters(&self) -> Filters {
        let mut cleared = Filters::default();
        if let Some(account) = self.board.identity()
            && self.board.filters().is_mine(&account.viewer.id)
        {
            cleared.set_mine(&account.viewer.id);
        }
        cleared
    }

    fn fold_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filters.menu = None;
        self.filters.expanded = None;
        window.focus(&self.filters.toggle, cx);
        cx.notify();
    }

    pub(super) fn extra_filter_count(&self) -> usize {
        let filters = self.board.filters();
        let mine = self
            .board
            .identity()
            .is_some_and(|i| filters.is_mine(&i.viewer.id));
        filters.teams.len()
            + filters.projects.len()
            + if mine { 0 } else { filters.assignees.len() }
    }

    pub(super) fn scope_bar(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let Some(account) = self.board.identity() else {
            return div();
        };
        let filters = self.board.filters();
        let options = [
            (
                "mine",
                tr("내 이슈", "My issues"),
                filters.is_mine(&account.viewer.id),
            ),
            ("all", tr("전체 이슈", "All issues"), filters.is_all()),
        ];
        let expanded = self.filters.expanded == Some(self.board.epoch());
        let count = self.extra_filter_count();
        let (tint, ink) = colors.active_filter();
        let title = tr("필터", "Filters");
        let mut details = title.to_owned();
        let mut first = None;
        for field in [Field::Team, Field::Assignee, Field::Project] {
            let selected = field.selected(filters);
            if selected.is_empty()
                || (field == Field::Assignee && filters.is_mine(&account.viewer.id))
            {
                continue;
            }
            for row in field.options(
                &self.board,
                self.schedule.rows(),
                &account.viewer,
                Choices::Selected,
            ) {
                details.push_str(&format!(" · {} {}", field.button().1, row.description()));
                first.get_or_insert(row.name);
            }
        }
        let hint = details.clone();
        div()
            .flex()
            .flex_none()
            .children(
                options
                    .into_iter()
                    .enumerate()
                    .map(|(i, (id, label, selected))| {
                        control(id, label, &self.filters.scope[i], colors)
                            .flex_none()
                            .aria_selected(selected)
                            .aria_toggled(if selected {
                                Toggled::True
                            } else {
                                Toggled::False
                            })
                            .rounded(px(12.))
                            .hover(|s| s.bg(colors.subtle))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                let Some(identity) = view.board.identity() else {
                                    return;
                                };
                                let mut filters = view.board.filters().clone();
                                if i == 0 {
                                    filters.set_mine(&identity.viewer.id);
                                } else {
                                    filters.set_all();
                                }
                                view.apply_filters(filters, window, cx);
                            }))
                            .child(
                                Type::Button
                                    .apply(div())
                                    .flex()
                                    .items_center()
                                    .px(px(6.))
                                    .h(px(BUTTON))
                                    .border_b_2()
                                    .border_color(if selected {
                                        Hsla::from(colors.text)
                                    } else {
                                        transparent_black()
                                    })
                                    .text_color(if selected { colors.text } else { colors.muted })
                                    .child(label),
                            )
                    }),
            )
            .items_center()
            .child(div().mx(px(GAP)).w(px(1.)).h(px(16.)).bg(colors.divider))
            .child(
                control(
                    "filter-toggle",
                    details.clone(),
                    &self.filters.toggle,
                    colors,
                )
                .when(count > 0, |s| {
                    s.tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                })
                .rounded(px(GAP))
                .aria_expanded(expanded)
                .when(count > 0, |s| {
                    s.bg(tint).hover(|s| s.border_color(colors.accent.stroke))
                })
                .when(count == 0, |s| {
                    s.when(expanded, |s| s.bg(colors.subtle))
                        .hover(|s| s.bg(colors.subtle))
                })
                .on_click(cx.listener(move |view, _, window, cx| {
                    if expanded {
                        view.fold_filters(window, cx);
                    } else {
                        view.filters.expanded = Some(view.board.epoch());
                        window.focus(&view.filters.triggers[0], cx);
                        cx.notify();
                    }
                }))
                .child(
                    Type::Button
                        .apply(div())
                        .flex()
                        .items_center()
                        .h(px(BUTTON))
                        .px(px(6.))
                        .gap(px(6.))
                        .text_color(if count > 0 {
                            ink
                        } else if expanded {
                            colors.text
                        } else {
                            colors.muted
                        })
                        .child(Icon::new(assets::IconName::Settings2).size(px(16.)))
                        .map(|s| match first {
                            Some(first) => s.child(FilterSummary {
                                first,
                                count,
                                hint: KeyboardHint {
                                    id: "filter-details",
                                    details,
                                    focus: self.filters.toggle.clone(),
                                    colors,
                                },
                            }),
                            None => s.child(title),
                        }),
                ),
            )
    }

    pub(super) fn filter_bar(
        &mut self,
        window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        if self.filters.expanded != Some(self.board.epoch()) {
            self.filters.menu = None;
            return div();
        }
        if self.filters.menu.as_ref().is_some_and(|m| {
            m.epoch != self.board.epoch()
                || !(self.filters.done.is_focused(window)
                    || self.filters.triggers[m.field as usize].is_focused(window)
                    || m.rows.iter().any(|row| row.handle.is_focused(window)))
        }) {
            self.filters.menu = None;
        }
        let reset = tr("조건 지우기", "Reset filters");
        let mut bar = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .px(px(20.))
            .pb(px(6.))
            .items_center()
            .on_key_down(cx.listener(|view, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape"
                    && !e.prefer_character_input
                    && !e.keystroke.modifiers.modified()
                    && view.filters.menu.is_none()
                {
                    view.fold_filters(window, cx);
                    cx.stop_propagation();
                }
            }));
        for field in [Field::Team, Field::Assignee, Field::Project] {
            bar = bar.child(self.dropdown(field, window, colors, cx));
        }
        bar.child(
            control("filter-reset", reset, &self.filters.reset, colors)
                .flex_none()
                .rounded(px(12.))
                .hover(|s| s.bg(colors.subtle))
                .on_click(cx.listener(|view, _, window, cx| {
                    view.apply_filters(view.cleared_filters(), window, cx);
                }))
                .child(
                    Type::Body
                        .apply(div())
                        .text_color(colors.muted)
                        .h(px(30.))
                        .flex()
                        .items_center()
                        .px(px(10.))
                        .child(reset),
                ),
        )
    }

    fn dropdown(
        &mut self,
        field: Field,
        window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (id, title) = field.button();
        let selected = field.selected(self.board.filters());
        let open = self.filters.menu.as_ref().is_some_and(|m| m.field == field);
        let viewer = &self.board.identity().unwrap().viewer;
        let mine = field == Field::Assignee && self.board.filters().is_mine(&viewer.id);
        let rows = if open || (selected.len() == 1 && !mine) {
            field.options(
                &self.board,
                self.schedule.rows(),
                viewer,
                if open {
                    Choices::Menu
                } else {
                    Choices::Selected
                },
            )
        } else {
            Vec::new()
        };
        let label: SharedString = match selected.len() {
            0 => title.into(),
            1 if mine => format!("{} · {}", tr("본인", "Me"), viewer.name).into(),
            1 => rows
                .iter()
                .find(|r| selected.contains(&r.id))
                .unwrap()
                .name
                .clone()
                .into(),
            n => format!("{title} {n}").into(),
        };
        let trigger = control(
            id,
            if selected.is_empty() {
                title.into()
            } else {
                SharedString::from(format!("{title} · {label}"))
            },
            &self.filters.triggers[field as usize],
            colors,
        )
        .aria_expanded(open)
        .aria_selected(!selected.is_empty())
        .rounded(px(12.))
        .hover(|s| s.bg(colors.subtle))
        .on_click(cx.listener(move |view, _, window, cx| {
            if open {
                view.filters.close(window, cx);
                return;
            }
            let Some(identity) = view.board.identity() else {
                return;
            };
            let items = field.options(
                &view.board,
                view.schedule.rows(),
                &identity.viewer,
                Choices::Menu,
            );
            let first = items
                .iter()
                .position(|r| field.selected(view.board.filters()).contains(&r.id))
                .unwrap_or(0);
            let mut menu = Menu {
                epoch: view.board.epoch(),
                field,
                rows: Vec::new(),
                scroll: ScrollHandle::new(),
            };
            menu.sync_rows(&items, &view.filters.done, window, cx);
            menu.focus_at(first, &view.filters.done, window, cx);
            view.filters.menu = Some(menu);
            cx.notify();
        }))
        .child(
            face(label, !selected.is_empty() && !mine, colors)
                .h(px(30.))
                .when(selected.is_empty() || mine, |s| s.bg(colors.subtle))
                .child(div().flex_1())
                .child(Icon::new(IconName::ChevronDown).size(px(14.))),
        );
        let wrapper = div().relative().flex_none().w(px(144.)).child(trigger);
        if !open {
            return wrapper;
        }
        // Outside clicks arrive during capture. Let the trigger's own click
        // close the menu so a second click cannot immediately reopen it.
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let target = bounds.clone();
        let menu = self
            .filter_menu(rows, window, colors, cx)
            .on_mouse_down_out(
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    if !bounds.get().contains(&event.position) {
                        view.filters.close(window, cx);
                    }
                }),
            );
        wrapper
            .on_children_prepainted(move |children, _, _| target.set(children[0]))
            .child(
                deferred(
                    anchored()
                        .offset(point(px(4.), px(4.)))
                        .snap_to_window_with_margin(px(GAP))
                        .child(menu),
                )
                .priority(2),
            )
    }

    fn filter_menu(
        &mut self,
        rows: Vec<Choice>,
        window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl StatefulInteractiveElement + IntoElement + use<> {
        let menu = self.filters.menu.as_mut().unwrap();
        let field = menu.field;
        let epoch = menu.epoch;
        menu.sync_rows(&rows, &self.filters.done, window, cx);
        let selected = field.selected(self.board.filters());
        let list = div()
            .id("filter-list")
            .test_support()
            .overflow_y_scroll()
            .track_scroll(&menu.scroll)
            // Reserve toolbar, two wrapped rows, menu padding and footer.
            .max_h((window.viewport_size().height - px(250.)).clamp(px(44.), px(308.)))
            .when(rows.is_empty(), |s| {
                s.child(
                    div()
                        .p(px(GAP))
                        .text_color(colors.muted)
                        .child(tr("항목 없음", "No options")),
                )
            })
            .children(rows.into_iter().enumerate().map(|(index, row)| {
                let checked = selected.contains(&row.id);
                let focus = menu.rows[index].handle.clone();
                let tip: SharedString = row.description().into();
                let name: SharedString = row.name.into();
                control(("filter-option", index), tip.clone(), &focus, colors)
                    .aria_selected(checked)
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .rounded(px(10.))
                    .hover(|s| s.bg(colors.subtle))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        if view.board.epoch() != epoch {
                            return;
                        }
                        let mut filters = view.board.filters().clone();
                        field.toggle(&mut filters, &row.id);
                        view.apply_filters(filters, window, cx);
                        window.focus(&focus, cx);
                    }))
                    .child(face(name, checked, colors).rounded(px(6.)))
            }));
        let done = tr("완료", "Done");
        div()
            .id("filter-menu")
            .test_support()
            .occlude()
            .w(px(240.))
            .p(px(GAP))
            .rounded(px(12.))
            .bg(colors.surface)
            .border_1()
            .border_color(colors.divider)
            .shadow(vec![BoxShadow {
                inset: false,
                color: black().opacity(0.12),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
            }])
            .on_key_down(cx.listener(|view, event, window, cx| view.filters.key(event, window, cx)))
            .child(list)
            .child(
                div().flex().justify_end().child(
                    control("filter-done", done, &self.filters.done, colors)
                        .rounded(px(12.))
                        .on_click(cx.listener(|view, _, window, cx| view.filters.close(window, cx)))
                        .child(button_face(done, None, colors)),
                ),
            )
    }
}
