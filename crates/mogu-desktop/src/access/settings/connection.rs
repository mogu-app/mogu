use super::*;

fn action_face(label: &'static str, colors: Palette) -> Div {
    Type::Button
        .apply(div())
        .flex()
        .items_center()
        .justify_center()
        .h(px(BUTTON))
        .min_w(px(64.))
        .px(px(14.))
        .rounded(px(GAP))
        .whitespace_nowrap()
        .border_1()
        .border_color(colors.divider)
        .bg(colors.surface)
        .child(label)
}

impl MonthView {
    fn connection_identity(&self, colors: Palette, confirming: bool) -> impl IntoElement + use<> {
        let (workspace, viewer) = self.connection_names();
        let permission = if self.demo {
            tr("데모", "Demo")
        } else if self.access.client.as_ref().is_some_and(|c| c.can_edit()) {
            tr("조회 및 편집", "Read and edit")
        } else {
            tr("조회 전용", "Read only")
        };
        let mark = workspace.trim().chars().next().unwrap_or('·').to_string();
        let label = match &viewer {
            Some(name) => format!("{workspace} · {name}"),
            None => workspace.clone(),
        };
        div()
            .id(if confirming {
                "disconnect-target"
            } else {
                "settings-identity"
            })
            .role(Role::Label)
            .test_support()
            .aria_label(label.clone())
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(14.))
            .child(
                Type::Button
                    .apply(div())
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(42.))
                    .rounded(px(11.))
                    .border_1()
                    .border_color(colors.divider)
                    .bg(colors.surface)
                    .text_size(px(18.))
                    .child(mark),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Type::Button.apply(div()).truncate().child(workspace))
                    .child(
                        Type::Caption
                            .apply(div())
                            .flex()
                            .items_center()
                            .min_w_0()
                            .gap(px(6.))
                            .text_color(colors.muted)
                            .when_some(viewer, |s, name| {
                                s.child(div().min_w_0().truncate().child(name))
                                    .child(div().flex_none().child("·"))
                            })
                            .child(
                                div()
                                    .id("settings-permission")
                                    .role(Role::Label)
                                    .test_support()
                                    .aria_label(permission)
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .child(permission),
                            ),
                    ),
            )
    }

    pub(super) fn settings_connection(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let settings = &self.access.settings;
        let confirming = self.access.step == Step::Confirm;
        let disconnect = if self.demo {
            tr("데모 종료", "End demo")
        } else {
            tr("연결 해제", "Disconnect")
        };
        let action = |id: &'static str, label: &'static str, focus: &FocusHandle| {
            control(id, label, focus, colors)
                .flex_none()
                .rounded(px(12.))
                .hover(|s| s.bg(colors.divider))
        };
        let row = div()
            .flex()
            .items_center()
            .child(self.connection_identity(colors, confirming));
        let row = if confirming {
            let cancel = tr("취소", "Cancel");
            row.child(
                action("cancel", cancel, &settings.edit)
                    .aria_description(self.disconnect_target())
                    .on_click(cx.listener(|view, _, w, cx| view.cancel_disconnect(w, cx)))
                    .child(action_face(cancel, colors)),
            )
            .child(
                action("continue", disconnect, &settings.disconnect)
                    .aria_description(self.disconnect_target())
                    .on_click(cx.listener(|view, event: &ClickEvent, window, cx| {
                        // The first and final actions can sit under the same pointer.
                        if view.access.step != Step::Confirm || view.access.from_form {
                            return;
                        }
                        if event.click_count() > 1 {
                            window.focus(&view.access.settings.edit, cx);
                            return;
                        }
                        view.disconnect(window, cx);
                    }))
                    .child(action_face(disconnect, colors).text_color(colors.error)),
            )
        } else {
            let label = tr("편집 권한 요청", "Enable editing");
            row.when(
                self.access.client.as_ref().is_some_and(|c| !c.can_edit()),
                |s| {
                    s.child(
                        action("enable-edit", label, &settings.edit)
                            .on_click(cx.listener(|view, _, w, cx| view.request_edit_access(w, cx)))
                            .child(action_face(label, colors)),
                    )
                },
            )
            .child(
                action("disconnect", disconnect, &settings.disconnect)
                    .on_click(cx.listener(|view, _, window, cx| {
                        if view.demo {
                            cx.quit();
                            return;
                        }
                        view.access.from_form = false;
                        view.access.step = Step::Confirm;
                        window.focus(&view.access.settings.edit, cx);
                        cx.notify();
                    }))
                    .child(
                        Type::Button
                            .apply(div())
                            .px(px(12.))
                            .h(px(BUTTON))
                            .flex()
                            .items_center()
                            .text_color(colors.muted)
                            .child(disconnect),
                    ),
            )
        };
        div()
            .rounded(px(12.))
            .bg(colors.subtle)
            .px(px(16.))
            .py(px(17.))
            .child(row)
            .when(confirming, |s| {
                let copy = tr(
                    "이 기기에서 이 연결과 필터만 삭제해요. Linear 이슈는 유지돼요.",
                    "Only this connection and its filters are removed from this device. Linear issues stay unchanged.",
                );
                s.child(
                    Type::Caption
                        .apply(div())
                        .id("access-copy")
                        .test_support()
                        .aria_label(copy)
                        .mt(px(14.))
                        .pt(px(12.))
                        .border_t_1()
                        .border_color(colors.divider)
                        .text_color(colors.muted)
                        .child(copy),
                )
            })
    }
}
