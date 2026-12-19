use super::*;

impl MonthView {
    fn show_workspaces(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.compose.has_draft() || cx.has_active_drag() || self.access.workspaces.busy {
            return;
        }
        let spaces = &mut self.access.workspaces;
        spaces.open = true;
        spaces.failed = None;
        spaces.adding = false;
        spaces.error = None;
        spaces.rows = self
            .local
            .prefs
            .workspace_slots
            .keys()
            .map(|slot| (*slot, cx.focus_handle().tab_stop(true)))
            .collect();
        w.focus(spaces.rows.get(&spaces.slot).unwrap_or(&spaces.add), cx);
        let unknown: Vec<_> = spaces
            .rows
            .keys()
            .copied()
            .filter(|s| *s != spaces.slot && !spaces.names.contains_key(s))
            .collect();
        for slot in unknown {
            self.load_workspace(slot, false, w, cx);
        }
        cx.notify();
    }

    fn close_workspaces(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let spaces = &mut self.access.workspaces;
        if spaces.selecting.take().is_some() {
            spaces.busy = false;
        }
        if spaces.adding {
            self.access.browser.scope_details = false;
            self.access.browser.initial_edit = false;
        }
        spaces.dismiss();
        w.focus(&spaces.trigger, cx);
        cx.notify();
    }

    pub(crate) fn workspace_control(&self, c: Palette, cx: &mut Context<Self>) -> Div {
        let spaces = &self.access.workspaces;
        let label = tr("워크스페이스 전환", "Switch workspace");
        let name = self
            .board
            .identity()
            .map_or(label, |i| &i.workspace.name)
            .to_owned();
        let title = format!("{label} · {name}");
        div().flex_none().child(
            control("workspace-switch", title.clone(), &spaces.trigger, c)
                .aria_expanded(spaces.open)
                .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx))
                .rounded(px(10.))
                .hover(|s| s.bg(c.subtle))
                .on_click(cx.listener(|v, _, w, cx| v.show_workspaces(w, cx)))
                .child(
                    Type::Button
                        .apply(div())
                        .flex()
                        .items_center()
                        .h(px(BUTTON))
                        .max_w(px(136.))
                        .px(px(6.))
                        .gap(px(5.))
                        .child(div().min_w_0().truncate().child(name))
                        .child(Icon::new(IconName::ChevronDown).size(px(14.))),
                ),
        )
    }

    fn workspace_keys(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        if key == "escape" {
            self.close_workspaces(w, cx);
            cx.stop_propagation();
            return;
        }
        if !matches!(key, "up" | "down" | "tab") {
            return;
        }
        let spaces = &self.access.workspaces;
        let mut options = vec![];
        let id = self.access.id.focus_handle(cx);
        if !spaces.busy {
            if spaces.adding {
                options.extend([
                    &self.access.scope_read,
                    &self.access.scope_edit,
                    &self.access.scope_info,
                ]);
                if self.client_id().is_none() {
                    options.push(&id);
                }
                options.push(&self.access.submit);
            } else {
                options.extend(spaces.rows.values());
                if spaces.failed.is_some() {
                    options.push(&spaces.manage);
                }
                if self.access.connected() || self.local.prefs.pending_slot.is_some() {
                    options.push(&spaces.add);
                }
                if self.local.prefs.pending_slot.is_some() {
                    options.push(&spaces.forget);
                }
            }
        }
        options.push(&spaces.close);
        let index = options.iter().position(|h| h.is_focused(w)).unwrap_or(0);
        let delta = if key == "up" || e.keystroke.modifiers.shift {
            options.len() - 1
        } else {
            1
        };
        w.focus(options[(index + delta) % options.len()], cx);
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn workspace_menu(
        &self,
        w: &Window,
        c: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let spaces = &self.access.workspaces;
        if !spaces.open || !matches!(self.access.step, Step::Connected | Step::Form) {
            return None;
        }
        let forget = tr(
            "이 기기에서 미완료 연결 지우기",
            "Forget pending connection on this device",
        );
        let cancel = tr("취소", "Cancel");
        let close = tr("닫기", "Close");
        let add = if self.local.prefs.pending_slot.is_some() {
            tr("연결 다시 확인", "Check pending connection")
        } else {
            tr("워크스페이스 추가", "Add workspace")
        };
        let connect = tr("Linear 연결하기 ↗", "Connect Linear ↗");
        let heading = if spaces.adding {
            add
        } else {
            tr("워크스페이스", "Workspaces")
        };
        let panel = div()
            .absolute()
            .top(px(54.))
            .right(px(24.))
            .w(px(356.))
            .id("workspace-menu")
            .test_support()
            .occlude()
            .bg(c.surface)
            .max_h(w.viewport_size().height - px(72.))
            .overflow_y_scroll()
            .border_1()
            .border_color(c.divider)
            .shadow_lg()
            .rounded(px(14.))
            .p(px(12.))
            .on_mouse_down_out(cx.listener(|v, _: &MouseDownEvent, w, cx| {
                if !v.access.workspaces.busy {
                    v.close_workspaces(w, cx);
                }
            }))
            .on_key_down(cx.listener(Self::workspace_keys))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl(px(GAP))
                    .child(Type::Button.apply(div()).child(heading))
                    .child(
                        control(
                            "workspace-close",
                            if spaces.busy { cancel } else { close },
                            &spaces.close,
                            c,
                        )
                        .rounded(px(GAP))
                        .hover(|s| s.bg(c.subtle))
                        .on_click(cx.listener(|v, _, w, cx| v.close_workspaces(w, cx)))
                        .child(
                            div()
                                .p(px(5.))
                                .child(Icon::new(IconName::Close).size(px(16.))),
                        ),
                    ),
            )
            .when(spaces.busy, |s| {
                s.child(
                    div()
                        .p(px(GAP))
                        .text_color(c.muted)
                        .child(if spaces.cancel.is_some() {
                            tr(
                                "브라우저에서 워크스페이스를 선택해 승인하세요.",
                                "Choose a workspace and approve in your browser.",
                            )
                        } else {
                            tr("연결 확인 중…", "Checking connection…")
                        }),
                )
            })
            .when(!spaces.busy && spaces.adding, |s| {
                s.child(self.scope_picker(c, cx))
                    .when(self.client_id().is_none(), |s| {
                        s.child(
                            Type::Caption
                                .apply(div())
                                .mt(px(GAP))
                                .child(tr("Mogu의 공개 Client ID", "Mogu public Client ID")),
                        )
                        .child(Input::new(&self.access.id).h(px(40.)))
                    })
                    .child(
                        control("workspace-connect", connect, &self.access.submit, c)
                            .mt(px(GAP))
                            .rounded(px(10.))
                            .on_click(cx.listener(|v, _, w, cx| v.add_workspace(w, cx)))
                            .child(
                                Type::Button
                                    .apply(div())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(BUTTON))
                                    .rounded(px(GAP))
                                    .bg(c.accent.fill)
                                    .text_color(c.accent.foreground)
                                    .child(connect),
                            ),
                    )
            })
            .when(!spaces.busy && !spaces.adding, |s| {
                s.children(spaces.rows.iter().map(|(&slot, focus)| {
                    let current = slot == spaces.slot;
                    let loading = spaces.loading.contains(&slot);
                    let (name, viewer) = spaces
                        .names
                        .get(&slot)
                        .map(|i| (i.workspace.name.clone(), i.viewer.name.clone()))
                        .unwrap_or_else(|| {
                            (
                                format!(
                                    "{} {}",
                                    tr("워크스페이스", "Workspace"),
                                    slot.saturating_add(1)
                                ),
                                if loading {
                                    tr("확인 중…", "Checking…")
                                } else {
                                    tr("연결 확인", "Check connection")
                                }
                                .to_owned(),
                            )
                        });
                    let label = format!("{name} · {viewer}");
                    control(("workspace-option", slot as usize), label.clone(), focus, c)
                        .aria_selected(current)
                        .rounded(px(GAP))
                        .hover(|s| s.bg(c.subtle))
                        .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            if current {
                                v.close_workspaces(w, cx)
                            } else {
                                v.load_workspace(slot, true, w, cx)
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .px(px(6.))
                                .py(px(4.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Type::Button.apply(div()).truncate().child(name))
                                        .child(
                                            Type::Caption
                                                .apply(div())
                                                .text_color(c.muted)
                                                .truncate()
                                                .child(viewer),
                                        ),
                                )
                                .when(current, |s| {
                                    s.child(Icon::new(IconName::Check).size(px(16.)))
                                }),
                        )
                }))
                .when(
                    self.access.connected() || self.local.prefs.pending_slot.is_some(),
                    |s| {
                        s.child(div().h(px(1.)).my(px(5.)).bg(c.divider)).child(
                            control("workspace-add", add, &spaces.add, c)
                                .rounded(px(GAP))
                                .hover(|s| s.bg(c.subtle))
                                .on_click(cx.listener(|v, _, w, cx| {
                                    if v.local.prefs.pending_slot.is_some() {
                                        v.add_workspace(w, cx);
                                        return;
                                    }
                                    v.access.workspaces.failed = None;
                                    v.access.workspaces.error = None;
                                    v.access.workspaces.adding = true;
                                    v.access.browser.scope_details = false;
                                    v.access.browser.initial_edit = false;
                                    w.focus(&v.access.scope_read, cx);
                                    cx.notify();
                                }))
                                .child(
                                    Type::Button
                                        .apply(div())
                                        .flex()
                                        .h(px(BUTTON))
                                        .items_center()
                                        .gap(px(GAP))
                                        .pl(px(6.))
                                        .child(Icon::new(IconName::Plus).size(px(16.)))
                                        .child(add),
                                ),
                        )
                    },
                )
            })
            .when(
                !spaces.busy && self.local.prefs.pending_slot.is_some(),
                |s| {
                    s.child(
                        control("workspace-forget-pending", forget, &spaces.forget, c)
                            .rounded(px(GAP))
                            .hover(|s| s.bg(c.subtle))
                            .on_click(cx.listener(|v, _, w, cx| v.forget_pending_workspace(w, cx)))
                            .child(
                                Type::Caption
                                    .apply(div())
                                    .text_color(c.muted)
                                    .p(px(GAP))
                                    .child(forget),
                            ),
                    )
                },
            )
            .when(!spaces.busy && !spaces.adding, |s| {
                s.children(spaces.failed.map(|slot| {
                    let name = spaces
                        .names
                        .get(&slot)
                        .map(|i| i.workspace.name.clone())
                        .unwrap_or_else(|| {
                            format!(
                                "{} {}",
                                tr("워크스페이스", "Workspace"),
                                slot.saturating_add(1)
                            )
                        });
                    let label = format!("{} · {}", name, tr("연결 관리", "Manage connection"));
                    control("workspace-manage", label.clone(), &spaces.manage, c)
                        .rounded(px(GAP))
                        .hover(|s| s.bg(c.subtle))
                        .on_click(cx.listener(|v, _, w, cx| v.manage_failed_workspace(w, cx)))
                        .child(Type::Button.apply(div()).p(px(GAP)).truncate().child(label))
                }))
            })
            .children(spaces.error.map(|e| {
                Type::Caption
                    .apply(div())
                    .id("workspace-error")
                    .test_support()
                    .p(px(GAP))
                    .text_color(c.error)
                    .child(if matches!(e, Failure::OAuth(Error::AlreadyConnected)) {
                        tr(
                            "이미 연결한 워크스페이스입니다. 목록에서 선택하세요.",
                            "Already connected. Choose the workspace from the list.",
                        )
                        .to_owned()
                    } else {
                        explanation(e)
                    })
            }));
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .child(panel),
        )
    }
}
