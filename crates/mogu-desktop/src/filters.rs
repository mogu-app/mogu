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

    fn options(self, board: &Board, viewer: &Named) -> Vec<Named> {
        let mut names = BTreeMap::new();
        for issue in board.issues() {
            let item = match self {
                Self::Team => Some(&issue.team),
                Self::Assignee => issue.assignee.as_ref(),
                Self::Project => issue.project.as_ref(),
            };
            if let Some(item) = item {
                names.insert(item.id.as_str(), item.name.as_str());
            }
        }
        if self == Self::Assignee {
            names.insert(&viewer.id, &viewer.name);
        }
        if self != Self::Team {
            names.insert(UNASSIGNED, tr("미지정", "Unassigned"));
        }
        let mut counts = BTreeMap::new();
        for &name in names.values() {
            *counts.entry(name).or_insert(0) += 1;
        }
        let mut rows = Vec::new();
        for (id, name) in &names {
            let label = if self == Self::Assignee && *id == viewer.id {
                format!("{} · {name}", tr("본인", "Me"))
            } else if counts[name] > 1 {
                format!("{name} · {id}")
            } else {
                name.to_string()
            };
            rows.push(Named {
                id: id.to_string(),
                name: label,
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
        for id in self.selected(board.filters()) {
            if !names.contains_key(id.as_str()) {
                rows.push(Named {
                    id: id.clone(),
                    name: format!("{} · {id}", tr("현재 범위에 없음", "Outside this range")),
                });
            }
        }
        rows
    }
}

struct Menu {
    epoch: u64,
    field: Field,
    rows: Vec<FocusHandle>,
    scroll: ScrollHandle,
}

pub(super) struct FilterBar {
    scope: [FocusHandle; 2],
    triggers: [FocusHandle; 3],
    reset: FocusHandle,
    done: FocusHandle,
    menu: Option<Menu>,
}

impl FilterBar {
    pub fn new(cx: &mut Context<MonthView>) -> Self {
        Self {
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
            .position(|row| row.is_focused(window))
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
        window.focus(menu.rows.get(next).unwrap_or(&self.done), cx);
        if next < len {
            menu.scroll.scroll_to_item(next);
        }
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
        .border_1()
        .border_color(colors.divider)
        .when(selected, |s| {
            s.border_color(colors.accent.stroke)
                .bg(colors.accent.fill)
                .text_color(colors.accent.foreground)
        })
        .child(div().flex_none().size(px(14.)).when(selected, |s| {
            s.child(Icon::new(IconName::Check).size(px(14.)))
        }))
        .child(div().min_w_0().truncate().child(label))
}

impl MonthView {
    pub(super) fn filter_bar(
        &mut self,
        window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(account) = self.board.identity() else {
            return div();
        };
        if self.filters.menu.as_ref().is_some_and(|m| {
            m.epoch != self.board.epoch()
                || !(self.filters.done.is_focused(window)
                    || self.filters.triggers[m.field as usize].is_focused(window)
                    || m.rows.iter().any(|row| row.is_focused(window)))
        }) {
            self.filters.menu = None;
        }
        let filters = self.board.filters();
        let options = [
            (
                "mine",
                tr("내 이슈", "My issues"),
                filters.is_mine(&account.viewer.id),
            ),
            ("all", tr("전체 이슈", "All issues"), filters.is_all()),
        ];
        let scope = div()
            .flex()
            .flex_none()
            .children(
                options
                    .into_iter()
                    .enumerate()
                    .map(|(i, (id, label, selected))| {
                        control(id, label, &self.filters.scope[i], colors)
                            .aria_selected(selected)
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
                            .child(face(label.into(), selected, colors))
                    }),
            );
        let reset = tr("전체 초기화", "Reset all");
        let mut bar = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .px(px(20.))
            .pb(px(GAP))
            .items_center()
            .child(scope);
        for field in [Field::Team, Field::Assignee, Field::Project] {
            bar = bar.child(self.dropdown(field, window, colors, cx));
        }
        bar.child(
            control("filter-reset", reset, &self.filters.reset, colors)
                .flex_none()
                .rounded(px(12.))
                .hover(|s| s.bg(colors.subtle))
                .on_click(cx.listener(|view, _, window, cx| {
                    view.apply_filters(Filters::default(), window, cx);
                }))
                .child(
                    Type::Button
                        .apply(div())
                        .h(px(BUTTON))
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
            field.options(&self.board, viewer)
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
            let items = field.options(&view.board, &identity.viewer);
            let first = items
                .iter()
                .position(|r| field.selected(view.board.filters()).contains(&r.id))
                .unwrap_or(0);
            let menu = Menu {
                epoch: view.board.epoch(),
                field,
                rows: items.iter().map(|_| cx.focus_handle()).collect(),
                scroll: ScrollHandle::new(),
            };
            window.focus(menu.rows.get(first).unwrap_or(&view.filters.done), cx);
            menu.scroll.scroll_to_item(first);
            view.filters.menu = Some(menu);
            cx.notify();
        }))
        .child(
            face(label, !selected.is_empty(), colors)
                .justify_between()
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
                        .offset(point(px(4.), px(46.)))
                        .snap_to_window_with_margin(px(GAP))
                        .child(menu),
                )
                .priority(2),
            )
    }

    fn filter_menu(
        &mut self,
        rows: Vec<Named>,
        window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl StatefulInteractiveElement + IntoElement + use<> {
        let menu = self.filters.menu.as_mut().unwrap();
        let field = menu.field;
        let epoch = menu.epoch;
        // Removing an out-of-range filter can remove its own control.
        if menu
            .rows
            .iter()
            .skip(rows.len())
            .any(|row| row.is_focused(window))
        {
            window.focus(&self.filters.done, cx);
        }
        menu.rows.resize_with(rows.len(), || cx.focus_handle());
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
                let name: SharedString = row.name.into();
                let tip = name.clone();
                control(
                    ("filter-option", index),
                    name.clone(),
                    &menu.rows[index],
                    colors,
                )
                .aria_selected(checked)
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
                    if let Some(menu) = &view.filters.menu {
                        window.focus(&menu.rows[index], cx);
                    }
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
