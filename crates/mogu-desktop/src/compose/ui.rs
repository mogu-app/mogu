use super::*;
use gpui_kit::assets::IconName as Glyph;
use std::collections::HashMap;

pub(super) const KEEP: usize = 8;
const DISCARD: usize = 9;
const CHECK: usize = 10;
const CLOSE: usize = 4;
const DETAILS: usize = 5;
const SUBMIT: usize = 6;
const RETRY: usize = 7;

pub(super) struct Menu {
    field: Field,
    cursor: usize,
    scroll: ScrollHandle,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Team => tr("팀", "Team"),
            Self::Assignee => tr("담당자", "Assignee"),
            Self::State => tr("상태", "Status"),
            Self::Project => tr("프로젝트", "Project"),
        }
    }
    fn empty(self) -> &'static str {
        match self {
            Self::Team => tr("팀 선택", "Select team"),
            Self::Assignee => tr("미지정", "Unassigned"),
            Self::State => tr("팀 기본값", "Team default"),
            Self::Project => tr("없음", "None"),
        }
    }
    fn icon(self) -> Glyph {
        match self {
            Self::Team => Glyph::Users,
            Self::Assignee => Glyph::UserRound,
            Self::State => Glyph::CircleDashed,
            Self::Project => Glyph::Folder,
        }
    }
}

// Keep the distinguishing part visible even when a long name is truncated.
// The tooltip and accessible name always include the full ID for duplicates.
struct ChoiceLabel<'a> {
    name: &'a str,
    full: String,
    marker: Option<String>,
}

impl<'a> ChoiceLabel<'a> {
    fn render(self) -> Div {
        div()
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(div().min_w_0().truncate().child(self.name.to_owned()))
            .when_some(self.marker, |row, marker| {
                row.child(Type::Caption.apply(div()).flex_none().child(marker))
            })
    }
}

fn short_id(id: &str) -> &str {
    let start = id.char_indices().rev().nth(4).map_or(0, |(start, _)| start);
    &id[start..]
}

#[derive(Default)]
struct Duplicates<'a> {
    names: HashMap<&'a str, usize>,
    endings: HashMap<(&'a str, &'a str), usize>,
}

impl<'a> Duplicates<'a> {
    fn in_rows(rows: &[(Option<&'a str>, &'a str)]) -> Self {
        let mut counts = Self::default();
        for &(id, name) in rows {
            *counts.names.entry(name).or_default() += 1;
            if let Some(id) = id {
                *counts.endings.entry((name, short_id(id))).or_default() += 1;
            }
        }
        counts
    }

    fn label(&self, index: usize, (id, name): (Option<&str>, &'a str)) -> ChoiceLabel<'a> {
        if let Some(id) = id
            && self.names[name] > 1
        {
            let end = short_id(id);
            // If the shortened IDs collide, use the same list position on
            // the menu and button. Selection and submission still use IDs.
            let marker = if self.endings[&(name, end)] > 1 {
                format!("#{}", index + 1)
            } else if end == id {
                id.to_owned()
            } else {
                format!("…{end}")
            };
            return ChoiceLabel {
                name,
                full: format!("{name} · {id}"),
                marker: Some(marker),
            };
        }
        ChoiceLabel {
            name,
            full: name.to_owned(),
            marker: None,
        }
    }
}

impl Draft {
    fn choices(&self, field: Field) -> Vec<(Option<&str>, &str)> {
        let mut rows = vec![];
        if field != Field::Team {
            rows.push((None, field.empty()));
        }
        let named = match field {
            Field::Team => &self.teams,
            _ => {
                let Some(options) = &self.options else {
                    return rows;
                };
                match field {
                    Field::Assignee => &options.members,
                    Field::Project => &options.projects,
                    Field::State => {
                        rows.extend(
                            options
                                .states
                                .iter()
                                .map(|s| (Some(s.id.as_str()), s.name.as_str())),
                        );
                        return rows;
                    }
                    Field::Team => unreachable!(),
                }
            }
        };
        rows.extend(named.iter().map(|n| (Some(n.id.as_str()), n.name.as_str())));
        rows
    }

    fn selected(&self, field: Field) -> Option<&str> {
        match field {
            Field::Team => self.team.as_ref().map(|t| t.id.as_str()),
            Field::Assignee => self.assignee.as_deref(),
            Field::State => self.state.as_deref(),
            Field::Project => self.project.as_deref(),
        }
    }

    fn field_button(&self, field: Field, c: Palette, cx: &mut Context<MonthView>) -> AnyElement {
        let rows = self.choices(field);
        let cursor = rows
            .iter()
            .position(|(id, _)| *id == self.selected(field))
            .unwrap_or(0);
        let value = if self.selected(field).is_some() {
            Duplicates::in_rows(&rows).label(cursor, rows[cursor])
        } else {
            ChoiceLabel {
                name: field.empty(),
                full: field.empty().to_owned(),
                marker: None,
            }
        };
        let enabled = !self.locked()
            && if field == Field::Team {
                !rows.is_empty()
            } else {
                self.options.is_some()
            };
        let reset = self.cleared[field as usize];
        let hint = tr("팀 변경으로 해제", "Team changed");
        let mut name = format!("{} · {}", field.label(), value.full);
        if reset {
            name.push_str(&format!(" · {hint}"));
        }
        let button = control(
            ("compose-field", field as usize),
            name.clone(),
            &self.focus[field as usize].clone().tab_stop(enabled),
            c,
        )
        .flex_1()
        .min_w_0()
        .rounded(px(8.))
        .flex()
        .items_center()
        .gap(px(5.))
        .h(px(if reset { 52. } else { 38. }))
        .tooltip(move |w, cx| Tooltip::new(name.clone()).build(w, cx))
        .when(!enabled, |s| s.text_color(c.muted).cursor_default())
        .when(enabled, |s| {
            s.hover(|s| s.bg(c.subtle))
                .on_click(cx.listener(move |view, _, w, cx| {
                    let Some(d) = view.editable_draft(cx) else {
                        return;
                    };
                    let scroll = ScrollHandle::new();
                    scroll.scroll_to_item(cursor);
                    d.menu = Some(Menu {
                        field,
                        cursor,
                        scroll,
                    });
                    w.focus(&d.focus[field as usize], cx);
                    cx.notify();
                }))
        })
        .child(Icon::new(field.icon()).size(px(15.)))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(value.render())
                .when(reset, |s| {
                    s.child(Type::Caption.apply(div()).text_color(c.muted).child(hint))
                }),
        )
        .child(Icon::new(IconName::ChevronDown).size(px(14.)));
        div()
            .flex()
            .items_center()
            .min_w_0()
            .when(!self.expanded, |s| s.flex_1())
            .when(self.expanded, |s| {
                s.child(div().w(px(94.)).text_color(c.muted).child(field.label()))
            })
            .child(button)
            .into_any_element()
    }

    fn message(&self, cx: &App) -> Option<String> {
        let text = match self.phase {
            Phase::Loading => tr("불러오는 중…", "Loading…"),
            Phase::Sending => tr("만드는 중…", "Creating…"),
            Phase::MissingTitle if !self.title.read(cx).value().trim().is_empty() => return None,
            Phase::MissingTitle => tr("제목을 입력해 주세요.", "Enter a title."),
            Phase::Expired => tr(
                "편집 권한이 만료되었습니다. 초안을 복사하고 닫은 뒤 설정에서 연결을 해제하고 다시 연결하세요. 다시 만들기 전에 Linear에서 생성 여부를 확인하세요.",
                "Edit access expired. Copy your draft and close it, then disconnect and reconnect in Settings. Check Linear before creating again.",
            ),
            Phase::Unconfirmed => match &self.lookup {
                Lookup::Idle => tr(
                    "생성 여부 미확인 · 같은 팀, 마감일, 제목으로 조회하세요.",
                    "Creation unconfirmed. Check by team, due date and title.",
                ),
                Lookup::Checking => tr("생성 여부 조회 중…", "Checking for a matching issue…"),
                Lookup::Empty => tr(
                    "일치하는 이슈가 없습니다. 생성 여부는 아직 알 수 없습니다.",
                    "No match found. Creation is still unconfirmed.",
                ),
                Lookup::Failed => tr(
                    "조회할 수 없습니다. 생성 여부는 아직 알 수 없습니다.",
                    "Lookup unavailable. Creation is still unconfirmed.",
                ),
                Lookup::Candidate(id) => {
                    return Some(format!(
                        "{id} · {}",
                        tr(
                            "같은 조건의 이슈입니다. Linear에서 확인하세요.",
                            "Possible match. Verify in Linear."
                        )
                    ));
                }
            },
            Phase::Rejected(e) | Phase::LoadFailed(e) => match e {
                LoadError::Unauthorized | LoadError::Forbidden => tr(
                    "Linear 편집 권한을 확인해 주세요.",
                    "Check your Linear edit access.",
                ),
                _ => return Some(access::explanation(connection::Failure::Linear(e))),
            },
            Phase::Ready if self.teams.is_empty() => {
                tr("사용 가능한 팀이 없습니다.", "No teams available.")
            }
            Phase::Ready => return None,
        };
        Some(text.into())
    }

    fn menu_view(&self, menu: &Menu, c: Palette, cx: &mut Context<MonthView>) -> Div {
        let field = menu.field;
        let rows = self.choices(field);
        let duplicates = Duplicates::in_rows(&rows);
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                control(
                    "compose-back",
                    field.label(),
                    &self.focus[field as usize],
                    c,
                )
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(42.))
                .on_click(cx.listener(|v, _, w, cx| v.choose(None, w, cx)))
                .child(Icon::new(IconName::ChevronLeft).size(px(16.)))
                .child(field.label()),
            )
            .child(
                div()
                    .id("compose-options")
                    .overflow_y_scroll()
                    .track_scroll(&menu.scroll)
                    .min_h_0()
                    .max_h(px(260.))
                    .children(rows.into_iter().enumerate().map(|(i, (id, name))| {
                        let label = duplicates.label(i, (id, name));
                        let tooltip = label.full.clone();
                        div()
                            .id(("compose-option", i))
                            .test_support()
                            .role(Role::Button)
                            .aria_label(label.full.clone())
                            .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
                            .aria_selected(id == self.selected(field))
                            .flex()
                            .items_center()
                            .px(px(12.))
                            .h(px(36.))
                            .cursor_pointer()
                            .rounded(px(6.))
                            .when(menu.cursor != i, |s| s.hover(|s| s.bg(c.subtle)))
                            .when(menu.cursor == i, |s| {
                                s.bg(c.accent.fill).text_color(c.accent.foreground)
                            })
                            .on_click(cx.listener(move |v, _, w, cx| v.choose(Some(i), w, cx)))
                            .child(label.render())
                            .when(id == self.selected(field), |s| {
                                s.child(Icon::new(IconName::Check).size(px(15.)))
                            })
                    })),
            )
    }
}

impl MonthView {
    pub(super) fn choose(&mut self, index: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.editable_draft(cx) else {
            return;
        };
        let Some(menu) = d.menu.take() else { return };
        w.focus(&d.focus[menu.field as usize], cx);
        cx.notify();
        let Some(i) = index else { return };
        let value = d.choices(menu.field)[i].0.map(str::to_owned);
        d.cleared[menu.field as usize] = false;
        match menu.field {
            Field::Team => {
                if value.as_deref() != d.selected(Field::Team) {
                    d.set_team(d.teams[i].clone());
                    self.load_choices(w, cx);
                }
            }
            Field::Assignee => {
                d.manual_assignee = true;
                d.assignee = value;
            }
            Field::State => d.state = value,
            Field::Project => d.project = value,
        }
    }

    fn compose_keys(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &mut self.compose.draft else {
            return;
        };
        if d.composing(cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        if d.resume_focus.is_some() {
            match key {
                "escape" => self.close_composer(w, cx),
                "tab" => w.focus(
                    &d.focus[if d.focus[KEEP].is_focused(w) {
                        DISCARD
                    } else {
                        KEEP
                    }],
                    cx,
                ),
                _ => return,
            }
        } else if let Some(menu) = &d.menu {
            let count = d.choices(menu.field).len();
            let menu = d.menu.as_mut().unwrap();
            match key {
                "escape" => self.choose(None, w, cx),
                "enter" | "space" => {
                    let i = menu.cursor;
                    self.choose(Some(i), w, cx);
                }
                "up" | "down" | "tab" => {
                    menu.cursor = if key == "up" || event.keystroke.modifiers.shift {
                        (menu.cursor + count - 1) % count
                    } else {
                        (menu.cursor + 1) % count
                    };
                    menu.scroll.scroll_to_item(menu.cursor);
                    cx.notify();
                }
                _ => return,
            }
        } else if key == "escape" {
            self.close_composer(w, cx);
        } else if key == "tab" {
            let mut order = vec![d.focus[CLOSE].clone(), d.title.focus_handle(cx)];
            if d.expanded {
                order.push(d.description.focus_handle(cx))
            }
            if !d.locked() {
                if !d.teams.is_empty() {
                    order.push(d.focus[0].clone());
                }
                if d.options.is_some() {
                    order.extend_from_slice(&d.focus[1..if d.expanded { 4 } else { 3 }]);
                }
                if matches!(d.phase, Phase::LoadFailed(_)) {
                    order.push(d.focus[RETRY].clone());
                }
                if !d.expanded {
                    order.push(d.focus[DETAILS].clone());
                }
                if d.options.is_some() {
                    order.push(d.focus[SUBMIT].clone());
                }
            }
            if d.phase == Phase::Unconfirmed {
                order.push(d.focus[CHECK].clone());
            }
            if matches!(d.phase, Phase::Unconfirmed | Phase::Expired) {
                order.push(d.focus[SUBMIT].clone());
            }
            if event.keystroke.modifiers.shift {
                order.reverse();
            }
            let i = order
                .iter()
                .position(|h| h.is_focused(w))
                .map_or(0, |i| (i + 1) % order.len());
            w.focus(&order[i], cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }
}

impl MonthView {
    fn compose_form(&self, d: &Draft, compact: bool, c: Palette, cx: &mut Context<Self>) -> Div {
        let date = crate::date_label(d.date, &locale());
        let due = || {
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(Icon::new(Glyph::Calendar).size(px(16.)))
                .child(date.clone())
        };
        let header = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .flex_none()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(tr("새 이슈", "New issue")),
            )
            .when(!d.expanded, |s| s.child(due()))
            .child(div().flex_1())
            .when(d.expanded, |s| {
                s.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(c.muted)
                        .child(self.board.identity().unwrap().workspace.name.clone()),
                )
            })
            .child(
                control(
                    "compose-close",
                    if d.locked() {
                        tr("닫기", "Close")
                    } else {
                        tr("취소", "Cancel")
                    },
                    &d.focus[CLOSE],
                    c,
                )
                .rounded(px(6.))
                .hover(|s| s.bg(c.subtle))
                .on_click(cx.listener(|v, _, w, cx| v.close_composer(w, cx)))
                .child(Icon::new(IconName::Close).size(px(18.))),
            );
        let fields = div()
            .flex()
            .gap(px(if compact { 0. } else { 6. }))
            .when(d.expanded, |s| {
                s.flex_col()
                    .border_t_1()
                    .border_color(c.divider)
                    .pt(px(if compact { 2. } else { 12. }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(38.))
                            .child(
                                div()
                                    .w(px(99.))
                                    .text_color(c.muted)
                                    .child(tr("마감일", "Due date")),
                            )
                            .child(due()),
                    )
            })
            .children(
                [Field::Team, Field::Assignee, Field::State, Field::Project]
                    .into_iter()
                    .take(if d.expanded { 4 } else { 3 })
                    .map(|field| d.field_button(field, c, cx)),
            );
        let body = div()
            .id("compose-body")
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(if compact { 4. } else { 12. }))
                    .py(px(if compact { 2. } else { 10. }))
                    .child(
                        Input::new(&d.title)
                            .aria_label(tr("이슈 제목", "Issue title"))
                            .disabled(d.phase == Phase::Sending)
                            .readonly(d.locked())
                            .appearance(false)
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD),
                    )
                    .when(d.expanded, |s| {
                        s.child(
                            Textarea::new(&d.description)
                                .aria_label(tr("설명", "Description"))
                                .disabled(d.phase == Phase::Sending)
                                .readonly(d.locked())
                                .appearance(false)
                                .h(px(if compact { 46. } else { 92. })),
                        )
                    })
                    .child(fields),
            );
        let enabled = !d.locked() && d.options.is_some();
        let submit = tr("Linear에 만들기", "Create in Linear");
        let footer = div()
            .flex_none()
            .flex()
            .items_center()
            .border_t_1()
            .border_color(c.divider)
            .pt(px(10.))
            .when(!d.expanded && !d.locked(), |s| {
                s.child(
                    control(
                        "compose-details",
                        tr("세부 정보", "Details"),
                        &d.focus[DETAILS],
                        c,
                    )
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(6.))
                    .hover(|s| s.bg(c.subtle))
                    .on_click(cx.listener(|v, _, w, cx| {
                        if let Some(d) = v.editable_draft(cx) {
                            d.expanded = true;
                            d.description.update(cx, |field, cx| field.focus(w, cx));
                            cx.notify();
                        }
                    }))
                    .child(Icon::new(IconName::PanelRight).size(px(16.)))
                    .child(tr("세부 정보", "Details")),
                )
            })
            .child(div().flex_1())
            .when(d.phase == Phase::Unconfirmed, |s| {
                let label = tr("결과 조회", "Check result");
                s.child(
                    control("compose-refresh", label, &d.focus[CHECK], c)
                        .on_click(cx.listener(|v, _, w, cx| v.check_creation(w, cx)))
                        .child(button_face(label, None, c)),
                )
            })
            .when(
                matches!(d.phase, Phase::Expired | Phase::Unconfirmed),
                |s| {
                    let label = tr("초안 복사", "Copy draft");
                    s.child(
                        control("compose-copy", label, &d.focus[SUBMIT], c)
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.sync_composer();
                                if let Some(d) = &v.compose.draft
                                    && matches!(d.phase, Phase::Expired | Phase::Unconfirmed)
                                {
                                    let mut text = d.title.read(cx).value().to_string();
                                    let description = d.description.read(cx).value();
                                    if !description.is_empty() {
                                        text.push_str("\n\n");
                                        text.push_str(&description);
                                    }
                                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                                }
                                cx.notify();
                            }))
                            .child(button_face(label, None, c)),
                    )
                },
            )
            .when(
                !matches!(d.phase, Phase::Unconfirmed | Phase::Expired),
                |s| {
                    s.child(
                        control(
                            "compose-submit",
                            submit,
                            &d.focus[SUBMIT].clone().tab_stop(enabled),
                            c,
                        )
                        .when(enabled, |s| {
                            s.on_click(cx.listener(|v, _, w, cx| v.submit_composer(w, cx)))
                        })
                        .when(!enabled, |s| s.opacity(0.55).cursor_default())
                        .child(button_face(submit, None, c)),
                    )
                },
            );
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_1()
            .child(header)
            .child(body)
            .child(div().flex_1())
            .when_some(d.message(cx), |s, message| {
                s.child(
                    div()
                        .id("compose-message")
                        .test_support()
                        .aria_label(message.clone())
                        .text_color(if matches!(d.phase, Phase::Loading | Phase::Sending) {
                            c.muted
                        } else {
                            c.error
                        })
                        .child(message),
                )
            })
            .when(matches!(d.phase, Phase::LoadFailed(_)), |s| {
                s.child(
                    control(
                        "compose-retry",
                        tr("다시 시도", "Retry"),
                        &d.focus[RETRY],
                        c,
                    )
                    .on_click(cx.listener(|v, _, w, cx| {
                        if let Some(d) = &v.compose.draft {
                            w.focus(&d.title.focus_handle(cx), cx);
                        }
                        v.load_choices(w, cx)
                    }))
                    .child(tr("다시 시도", "Retry")),
                )
            })
            .child(footer)
    }

    pub(crate) fn compose_layer(
        &self,
        w: &Window,
        c: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(d) = &self.compose.draft else {
            let message = self.compose.notice.clone()?;
            return Some(
                div()
                    .absolute()
                    .bottom(px(18.))
                    .right(px(20.))
                    .max_w(w.viewport_size().width - px(40.))
                    .id("compose-notice")
                    .test_support()
                    .occlude()
                    .role(Role::Button)
                    .aria_label(message.clone())
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(10.))
                    .shadow_md()
                    .bg(c.text)
                    .text_color(c.surface)
                    .p(px(12.))
                    .cursor_pointer()
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.compose.notice = None;
                        cx.notify();
                    }))
                    .child(message)
                    .child(Icon::new(IconName::Close).size(px(16.)))
                    .into_any_element(),
            );
        };
        let size = w.viewport_size();
        let width = (size.width - px(16.)).min(px(if d.expanded { 400. } else { 440. }));
        let height = if d.expanded {
            size.height
        } else {
            (size.height - px(16.)).min(px(if d.menu.is_some() {
                340.
            } else if d.message(cx).is_some() {
                312.
            } else {
                244.
            }))
        };
        let left = if d.expanded {
            size.width - width
        } else if d.anchor.x + width + px(36.) < size.width {
            d.anchor.x + px(28.)
        } else {
            (d.anchor.x - width - px(28.))
                .max(px(8.))
                .min(size.width - width - px(8.))
        };
        let top = if d.expanded {
            px(0.)
        } else {
            (d.anchor.y - height / 2.)
                .max(px(8.))
                .min(size.height - height - px(8.))
        };
        let content = match &d.menu {
            Some(menu) => d.menu_view(menu, c, cx),
            None if d.resume_focus.is_some() => {
                let keep = tr("계속 작성", "Keep editing");
                let discard = tr("폐기", "Discard");
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .pt(px(16.))
                    .child(tr("작성 중인 초안을 폐기할까요?", "Discard this draft?"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                control("compose-keep", keep, &d.focus[KEEP], c)
                                    .on_click(cx.listener(|v, _, w, cx| v.close_composer(w, cx)))
                                    .child(button_face(keep, None, c)),
                            )
                            .child(
                                control("compose-discard", discard, &d.focus[DISCARD], c)
                                    .on_click(cx.listener(|v, _, w, cx| v.discard_composer(w, cx)))
                                    .child(discard),
                            ),
                    )
            }
            None => self.compose_form(d, size.height < px(540.), c, cx),
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .track_focus(&d.backdrop)
                .occlude()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                // The input's Escape action unmarks text and propagates before
                // key-down listeners run. Consume that first Escape here.
                .capture_action(cx.listener(
                    |view, _: &gpui_kit::component::input::Escape, w, cx| {
                        let Some(d) = &view.compose.draft else { return };
                        if d.title.read(cx).is_composing() {
                            d.title.update(cx, |field, cx| field.unmark_text(w, cx));
                        } else if d.description.read(cx).is_composing() {
                            d.description
                                .update(cx, |field, cx| field.unmark_text(w, cx));
                        } else {
                            return;
                        }
                        cx.stop_propagation();
                    },
                ))
                .capture_key_down(cx.listener(Self::compose_keys))
                .child(
                    div()
                        .absolute()
                        .left(left)
                        .top(top)
                        .w(width)
                        .h(height)
                        .id("composer")
                        .test_support()
                        .bg(c.surface)
                        .border_1()
                        .border_color(c.divider)
                        .shadow_lg()
                        .when(!d.expanded, |s| s.rounded(px(14.)))
                        .px(px(18.))
                        .py(px(12.))
                        .flex()
                        .flex_col()
                        .child(content),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Duplicates;

    #[test]
    fn compact_markers_distinguish_matching_id_endings_and_reserved_labels() {
        let rows = [
            (None, "None"),
            (Some("project-1-same"), "None"),
            (Some("project-2-same"), "None"),
            (Some("project-3-other"), "None"),
            (Some("project-4-other"), "Unique"),
        ];
        let counts = Duplicates::in_rows(&rows);
        let markers: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(i, row)| counts.label(i, row).marker)
            .collect();
        assert_eq!(
            markers,
            [
                None,
                Some("#2".into()),
                Some("#3".into()),
                Some("…other".into()),
                None
            ]
        );
    }
}
