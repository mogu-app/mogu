use super::*;

impl MonthView {
    pub(crate) fn closed_schedule_notice(
        &mut self,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if cx.has_active_drag() || self.grid.panel.is_some() || self.board.identity().is_none() {
            return None;
        }
        let notice = self.schedule_notice(colors, cx)?;
        Some(
            div()
                .absolute()
                .bottom(px(8.))
                .right(px(8.))
                .w(px(360.))
                .shadow_md()
                .occlude()
                .child(notice)
                .into_any_element(),
        )
    }

    pub(in crate::grid) fn schedule_notice_height(&self) -> Pixels {
        let s = &self.schedule;
        if s.saving.is_none() && s.feedback.is_none() {
            px(0.)
        } else if s.saving.is_none() && s.undo.is_some() && matches!(s.feedback, Some(Err(_))) {
            px(60.)
        } else {
            px(36.)
        }
    }

    pub(in crate::grid) fn schedule_notice(
        &mut self,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let s = &self.schedule;
        let target = s.undo.as_ref().filter(|_| s.saving.is_none()).map(|undo| {
            let current = undo.issue.due_date;
            let dates = if let Some(previous) = undo.previous {
                move_label(previous, current)
            } else {
                crate::date_label(current, &locale())
            };
            (undo.issue.identifier.clone(), dates)
        });
        let message = if s.saving.is_some() {
            tr("마감일 저장 중…", "Saving due date…").to_owned()
        } else {
            match s.feedback? {
                Ok(()) => {
                    if let Some((id, date)) = &target {
                        format!("{id} · {date}")
                    } else {
                        tr("마감일 변경을 취소했어요", "Due date change undone").into()
                    }
                }
                Err(EditError::Conflict) => tr(
                    "마감일이 달라져 저장하지 않았어요.",
                    "Due date changed elsewhere. Nothing was saved.",
                )
                .into(),
                Err(EditError::Unconfirmed) => tr(
                    "저장을 확인할 수 없어요. Linear에서 마감일을 확인하세요.",
                    "Save not confirmed. Check the due date in Linear.",
                )
                .into(),
                Err(EditError::Rejected(LoadError::Forbidden)) => tr(
                    "이 이슈의 마감일을 바꿀 권한이 없어요.",
                    "You cannot edit the due date on this issue.",
                )
                .into(),
                Err(EditError::Rejected(e)) => explanation(Failure::Linear(e)),
            }
        };
        let failed = matches!(s.feedback, Some(Err(_))) && s.saving.is_none();
        let height = self.schedule_notice_height();
        let label = tr("실행 취소", "Undo");
        let hint = message.clone();
        let hide = tr("닫기", "Dismiss");
        Some(
            Type::Caption
                .apply(div())
                .id("schedule-notice")
                .role(if failed { Role::Alert } else { Role::Status })
                .test_support()
                .aria_label(message.clone())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .bg(colors.subtle)
                .px(px(6.))
                .h(height)
                .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .when(target.is_none() || failed, |s| {
                            s.child(div().truncate().child(message))
                        })
                        .when_some(target, |row, (id, date)| {
                            let description = format!("{id} · {date} · {label}");
                            row.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .id("schedule-target")
                                            .test_support()
                                            .aria_label(format!("{id} · {date}"))
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .flex_1()
                                            .min_w_0()
                                            .child(div().min_w_0().truncate().child(id))
                                            .child(div().min_w_0().truncate().child(date)),
                                    )
                                    .child(
                                        control(
                                            "schedule-undo",
                                            description.clone(),
                                            &self.grid.handle("panel-schedule-undo", cx),
                                            colors,
                                        )
                                        .tooltip(move |w, cx| {
                                            Tooltip::new(description.clone()).build(w, cx)
                                        })
                                        .rounded(px(6.))
                                        .p(px(2.))
                                        .flex_none()
                                        .hover(|s| s.bg(colors.divider))
                                        .font_weight(FontWeight::BOLD)
                                        .child(label)
                                        .on_click(
                                            cx.listener(|view, _, w, cx| {
                                                view.undo_due(w, cx);
                                            }),
                                        ),
                                    ),
                            )
                        }),
                )
                .when(s.saving.is_none(), |row| {
                    row.child(
                        control(
                            "schedule-dismiss",
                            hide,
                            &self.grid.handle("panel-schedule-dismiss", cx),
                            colors,
                        )
                        .flex_none()
                        .rounded(px(6.))
                        .hover(|s| s.bg(colors.divider))
                        .child(Icon::new(IconName::Close).size(px(14.)))
                        .on_click(cx.listener(|view, _, w, cx| {
                            w.focus(&view.refresh_focus, cx);
                            view.schedule.feedback = None;
                            view.schedule.undo = None;
                            cx.notify();
                        })),
                    )
                })
                .into_any_element(),
        )
    }
}
