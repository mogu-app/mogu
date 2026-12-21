use super::*;

impl MonthView {
    pub(super) fn settings_connection(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let settings = &self.access.settings;
        let disconnect = if self.demo {
            tr("데모 종료", "End demo")
        } else {
            tr("연결 해제", "Disconnect")
        };
        let leave = control("disconnect", disconnect, &settings.disconnect, colors)
            .flex_none()
            .rounded(px(GAP))
            .hover(|s| s.bg(colors.subtle))
            .on_click(cx.listener(|view, _, window, cx| {
                if view.demo {
                    cx.quit();
                    return;
                }
                view.access.from_form = false;
                view.access.step = Step::Confirm;
                window.focus(&view.access.secondary, cx);
                cx.notify();
            }))
            .child(
                Type::Button
                    .apply(div())
                    .p(px(GAP))
                    .text_color(colors.error)
                    .child(disconnect),
            );
        let identity = self.board.identity().map(|identity| {
            let workspace = &identity.workspace.name;
            let viewer = &identity.viewer.name;
            let label = format!("{workspace} · {viewer}");
            div()
                .id("settings-identity")
                .role(Role::Label)
                .test_support()
                .aria_label(label.clone())
                .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
                .child(
                    Type::Button
                        .apply(div())
                        .truncate()
                        .child(workspace.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(colors.muted)
                        .child(viewer.clone()),
                )
        });
        div()
            .flex()
            .items_center()
            .gap(px(GAP))
            .child(div().flex_1().min_w_0().children(identity))
            .when(
                self.access.client.as_ref().is_some_and(|c| !c.can_edit()),
                |row| {
                    let label = tr("편집 권한 요청", "Enable editing");
                    row.child(
                        control("enable-edit", label, &settings.edit, colors)
                            .flex_none()
                            .rounded(px(GAP))
                            .hover(|s| s.bg(colors.subtle))
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.request_edit_access(window, cx)
                            }))
                            .child(Type::Button.apply(div()).p(px(GAP)).child(label)),
                    )
                },
            )
            .child(leave)
    }
}
