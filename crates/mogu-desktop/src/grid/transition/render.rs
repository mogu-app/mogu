use super::*;

fn dot(color: Option<u32>, colors: Palette) -> Div {
    let fill = color
        .filter(|c| *c <= 0xffffff)
        .map(rgb)
        .unwrap_or(colors.muted);
    div()
        .size(px(8.))
        .rounded_full()
        .flex_none()
        .bg(fill)
        .when(theme::contrast(fill, colors.surface) < 3., |s| {
            s.border_1().border_color(colors.muted)
        })
}

impl Transition {
    pub(in crate::grid) fn render(
        &self,
        issue: &Issue,
        (trigger, action): (&FocusHandle, &FocusHandle),
        viewport: Size<Pixels>,
        colors: Palette,
        view: &MonthView,
        cx: &mut Context<MonthView>,
    ) -> Div {
        let missing = issue
            .state_id
            .as_deref()
            .is_none_or(|v| v.trim().is_empty());
        let pending = view
            .grid
            .pending_states
            .get(&issue.id)
            .cloned()
            .map(Feedback::Saving);
        let saving = pending.is_some();
        let label = tr("상태", "Status");
        let face = div()
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(status_dot(issue, colors, false))
            .child(div().flex_1().min_w_0().child(issue.state.clone()));
        let row = div()
            .id("detail-state")
            .test_support()
            .aria_label(issue.state.clone())
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(
                div()
                    .w(px(72.))
                    .flex_none()
                    .text_color(colors.muted)
                    .child(label),
            );
        let field = div().flex_none().flex().flex_col().gap(px(6.));
        if (view.demo && view.access.client.is_none()) || missing {
            return field
                .child(row.child(face.flex_1().min_w_0()))
                .when(missing, |s| {
                    s.child(
                        Type::Caption
                            .apply(div())
                            .text_color(colors.muted)
                            .child(tr(
                                "상태 ID가 없어 변경할 수 없습니다.",
                                "Missing status ID. Editing is unavailable.",
                            )),
                    )
                });
        }
        let icon = if saving {
            IconName::RefreshCw
        } else if self.picker.is_some() {
            IconName::ChevronUp
        } else {
            IconName::ChevronDown
        };
        let button = control(
            "panel-state",
            format!("{label} · {}", issue.state),
            trigger,
            colors,
        )
        .w_full()
        .rounded(px(8.))
        .px(px(8.))
        .py(px(4.))
        .hover(|s| s.bg(colors.subtle))
        .when(self.picker.is_some(), |s| s.bg(colors.subtle))
        .on_click(cx.listener(|v, _, w, cx| v.open_picker(w, cx)))
        .child(
            face.font_weight(FontWeight::MEDIUM)
                .child(Icon::new(icon).size(px(14.))),
        );
        let anchor = div().relative().flex_1().min_w_0().child(button).when_some(
            self.picker.as_ref(),
            |s, menu| {
                s.child(
                    deferred(
                        anchored().position(Point::default()).child(
                            div()
                                .id("state-shield")
                                .occlude()
                                .w(viewport.width)
                                .h(viewport.height)
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                                    w.prevent_default();
                                    cx.stop_propagation()
                                })
                                .on_click(cx.listener(|v, _, w, cx| {
                                    cx.stop_propagation();
                                    v.close_picker(w, cx)
                                })),
                        ),
                    )
                    .priority(3),
                )
                .child(
                    deferred(
                        anchored()
                            .offset(point(px(0.), px(36.)))
                            .snap_to_window_with_margin(px(GAP))
                            .child(menu.render(viewport, colors, cx)),
                    )
                    .priority(4),
                )
            },
        );
        field.child(row.child(anchor)).when_some(
            pending.as_ref().or(self.feedback.as_ref()),
            |s, feedback| s.child(feedback.render(issue, action, colors, cx)),
        )
    }
}

impl Picker {
    fn render(
        &self,
        viewport: Size<Pixels>,
        colors: Palette,
        cx: &mut Context<MonthView>,
    ) -> impl IntoElement + use<> {
        let mut counts = HashMap::new();
        for (state, _) in &self.rows {
            *counts.entry(&state.name).or_insert(0usize) += 1;
        }
        div()
            .id("state-menu")
            .test_support()
            .occlude()
            .w(px(202.).min(viewport.width - px(16.)))
            .max_h((viewport.height - px(96.)).clamp(px(52.), px(280.)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .rounded(px(10.))
            .border_1()
            .border_color(colors.divider)
            .bg(colors.surface)
            .p(px(4.))
            .shadow_lg()
            .when(self.rows.is_empty(), |s| {
                s.child(
                    div()
                        .p(px(GAP))
                        .child(tr("상태 불러오는 중…", "Loading statuses…")),
                )
            })
            .children(self.rows.iter().enumerate().map(|(index, (state, focus))| {
                let checked = self.expected.state_id.as_ref() == Some(&state.id);
                let token = self.token.clone();
                // Keep the distinguishing part visible even if a long name is truncated.
                let duplicate = counts[&state.name] > 1;
                let label = if duplicate {
                    format!("{} · {} · {}", index + 1, state.name, state.id)
                } else {
                    state.name.clone()
                };
                let tip = label.clone();
                control(("state-option", index), label, focus, colors)
                    .aria_selected(checked)
                    .rounded(px(6.))
                    .hover(|s| s.bg(colors.subtle))
                    .focus(|s| s.bg(colors.subtle))
                    .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        let Some(menu) = v
                            .grid
                            .panel
                            .as_ref()
                            .and_then(|p| p.transition.picker.as_ref())
                            .filter(|m| Arc::ptr_eq(&token, &m.token))
                        else {
                            return;
                        };
                        let change = Change {
                            expected: menu.expected.clone(),
                            target: menu.rows[index].0.clone(),
                            undo: false,
                        };
                        v.close_picker(w, cx);
                        if !checked {
                            v.save_state(change, w, cx)
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(GAP))
                            .child(dot(state.color, colors))
                            .when(duplicate, |s| {
                                s.child(
                                    Type::Caption
                                        .apply(div())
                                        .text_color(colors.muted)
                                        .child(format!("#{}", index + 1)),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(state.name.clone()),
                            )
                            .when(checked, |s| {
                                s.child(Icon::new(IconName::Check).size(px(14.)))
                            }),
                    )
            }))
    }
}

enum Action {
    Open,
    Save(Box<Change>),
    Refresh,
}

fn reason(error: LoadError) -> &'static str {
    match error {
        LoadError::Unauthorized | LoadError::Forbidden => {
            tr("편집 권한을 확인하세요.", "Check editing permissions.")
        }
        LoadError::Network => tr("네트워크 연결을 확인하세요.", "Check your connection."),
        LoadError::RateLimited { .. } => tr("잠시 후 다시 시도하세요.", "Try again later."),
        LoadError::InvalidResponse => tr(
            "팀 상태를 확인할 수 없습니다.",
            "Could not verify team statuses.",
        ),
    }
}

impl Feedback {
    fn render(
        &self,
        issue: &Issue,
        focus: &FocusHandle,
        colors: Palette,
        cx: &mut Context<MonthView>,
    ) -> impl IntoElement + use<> {
        let retry = tr("다시 시도", "Retry");
        let refresh = Some((tr("새로고침", "Refresh"), Action::Refresh));
        let (message, action) = match self {
            Self::MissingCurrent => (
                tr(
                    "현재 상태가 팀 목록에 없습니다. 새로고침하거나 Linear에서 확인하세요.",
                    "Current status missing from the team list. Refresh or check in Linear.",
                )
                .to_owned(),
                refresh,
            ),
            Self::Saving(target) => (
                format!(
                    "{}{}{}",
                    tr("", "Changing to "),
                    target.name,
                    tr("(으)로 변경하는 중…", "…")
                ),
                None,
            ),
            Self::Saved(c) => {
                let action = if !same_state(issue, &c.expected) {
                    refresh
                } else if c.undo {
                    Some((tr("실행 취소", "Undo"), Action::Save(c.clone())))
                } else {
                    None
                };
                let msg = if is_english(&locale()) {
                    format!("{} changed to {}", issue.identifier, c.expected.state)
                } else {
                    format!(
                        "{} 상태를 {}(으)로 변경했어요.",
                        issue.identifier, c.expected.state
                    )
                };
                (msg, action)
            }
            Self::Failed(err, c) => (
                format!(
                    "{} · {} {}",
                    c.target.name,
                    tr("변경하지 못했어요.", "Change failed."),
                    reason(*err)
                ),
                if same_state(issue, &c.expected) {
                    Some((retry, Action::Save(c.clone())))
                } else {
                    refresh
                },
            ),
            Self::LoadingFailed(err) => (
                format!(
                    "{} {}",
                    tr("상태를 불러오지 못했어요.", "Could not load statuses."),
                    reason(*err)
                ),
                Some((retry, Action::Open)),
            ),
            Self::Reconcile(err) => (
                if *err == EditError::Conflict {
                    tr(
                        "다른 변경이 있어 저장하지 않았어요. 최신 상태를 확인하세요.",
                        "Status changed elsewhere. Review the latest status.",
                    )
                } else {
                    tr(
                        "저장 결과를 확인할 수 없습니다. 최신 상태를 확인하세요.",
                        "Save unconfirmed. Review the latest status.",
                    )
                }
                .to_owned(),
                refresh,
            ),
        };
        let saved = matches!(self, Self::Saved(_));
        Type::Caption
            .apply(div())
            .id("state-feedback")
            .test_support()
            .aria_label(message.clone())
            .flex()
            .items_center()
            .gap(px(GAP))
            .p(px(GAP))
            .rounded(px(8.))
            .bg(colors.subtle)
            .text_color(colors.error)
            .when(saved, |s| {
                s.bg(colors.text)
                    .text_color(colors.surface)
                    .child(Icon::new(IconName::Check).size(px(14.)))
            })
            .when_some(
                if let Self::Saving(target) = self {
                    Some(target.color)
                } else {
                    None
                },
                |s, color| s.text_color(colors.muted).child(dot(color, colors)),
            )
            .child(div().flex_1().min_w_0().child(message))
            .when_some(action, |s, (label, action)| {
                // A refresh can finish between mouse-down and mouse-up. Keep
                // GPUI's pressed state local to the original operation.
                let id = match &action {
                    Action::Open => "panel-reload-states",
                    Action::Refresh => "panel-refresh",
                    Action::Save(c) if c.undo => "panel-undo",
                    Action::Save(_) => "panel-retry",
                };
                s.child(
                    control(id, label, focus, colors)
                        .flex_none()
                        .rounded(px(6.))
                        .bg(colors.surface)
                        .text_color(colors.text)
                        .on_click(cx.listener(move |v, _, w, cx| match &action {
                            Action::Open => v.open_picker(w, cx),
                            Action::Save(c) => v.save_state(*c.clone(), w, cx),
                            Action::Refresh => v.refresh(w, cx),
                        }))
                        .child(label),
                )
            })
    }
}
