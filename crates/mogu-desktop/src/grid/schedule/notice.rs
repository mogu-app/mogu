use super::*;

impl MonthView {
    pub(crate) fn schedule_notice(
        &mut self,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let s = &self.schedule;
        let message = if s.saving {
            tr("마감일 저장 중…", "Saving due date…").to_owned()
        } else {
            match s.feedback? {
                Ok(()) => {
                    if let Some(issue) = &s.undo {
                        if is_english(&locale()) {
                            format!(
                                "{} · Due {}",
                                issue.identifier,
                                issue.due_date.format("%b %-d, %Y")
                            )
                        } else {
                            format!(
                                "{} · {} 마감",
                                issue.identifier,
                                issue.due_date.format("%Y. %m. %d")
                            )
                        }
                    } else {
                        tr("마감일 지정을 취소했어요", "Due date removed").into()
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
        let undo = s.undo.as_ref().filter(|_| !s.saving).map(|i| {
            let label = tr("실행 취소", "Undo");
            if matches!(s.feedback, Some(Err(_))) {
                format!("{} · {} · {label}", i.identifier, i.due_date)
            } else {
                label.to_owned()
            }
        });
        let hide = tr("닫기", "Dismiss");
        Some(
            Type::Caption
                .apply(div())
                .id("schedule-notice")
                .role(if matches!(s.feedback, Some(Err(_))) && !s.saving {
                    Role::Alert
                } else {
                    Role::Status
                })
                .test_support()
                .aria_label(message.clone())
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .bg(colors.subtle)
                .px(px(12.))
                .h(px(36.))
                .child(div().min_w_0().truncate().child(message))
                .when_some(undo, |row, undo| {
                    row.child(
                        control(
                            "schedule-undo",
                            undo.clone(),
                            &self.grid.handle("panel-schedule-undo", cx),
                            colors,
                        )
                        .rounded(px(6.))
                        .flex_none()
                        .font_weight(FontWeight::BOLD)
                        .hover(|s| s.bg(colors.divider))
                        .child(undo)
                        .on_click(cx.listener(|view, _, w, cx| {
                            view.undo_due(w, cx);
                        })),
                    )
                })
                .when(!s.saving, |row| {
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
