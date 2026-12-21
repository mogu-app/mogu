use super::*;

fn preview(c: Palette) -> Div {
    let month = mogu_calendar::Month::new(2026, 12).unwrap();
    let dates = month.visible_dates().collect::<Vec<_>>();
    let names = if is_english(&locale()) {
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
    } else {
        ["일", "월", "화", "수", "목", "금", "토"]
    };
    let violet = rgb(0x8873df);
    let teal = rgb(0x35a48c);
    let blue = rgb(0x558ce0);
    let dot = |color, size| div().flex_none().size(px(size)).rounded_full().bg(color);
    let day = |date: &Date| {
        let current = month.contains(*date);
        let sunday = date.weekday().num_days_from_sunday() == 0;
        let n = if current { date.day() } else { 0 };
        let marks: &[Rgba] = match n {
            2 | 14 | 30 => &[violet],
            8 | 22 => &[teal],
            4 | 16 | 28 => &[blue],
            10 => &[blue, teal],
            24 => &[violet, blue],
            _ => &[],
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .h(px(42.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .when(sunday || n == 25, |s| s.text_color(c.holiday))
                    .when(!current, |s| s.text_color(c.adjacent_text).opacity(0.65))
                    .when(n == 24, |s| {
                        s.rounded_full()
                            .bg(rgb(0xffd84d))
                            .text_color(rgb(0x161616))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(date.day().to_string()),
            )
            .child(
                div()
                    .flex()
                    .mt(px(2.))
                    .gap(px(3.))
                    .children(marks.iter().map(|&color| dot(color, 5.))),
            )
    };
    let weekdays = Type::Caption
        .apply(div())
        .flex()
        .mb(px(8.))
        .text_color(c.muted)
        .children(names.into_iter().enumerate().map(|(i, name)| {
            div()
                .flex_1()
                .flex()
                .justify_center()
                .when(i == 0, |s| s.text_color(c.holiday))
                .child(name)
        }));
    let issue = |id: &'static str, title: &'static str, color| {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(28.))
            .child(dot(color, 8.))
            .child(
                Type::Caption
                    .apply(div())
                    .w(px(52.))
                    .text_color(c.muted)
                    .child(id),
            )
            .child(div().truncate().child(title))
    };
    let agenda = div()
        .mx(px(10.))
        .mt(px(8.))
        .pt(px(16.))
        .border_t_1()
        .border_color(c.divider)
        .child(
            Type::Button
                .apply(div())
                .mb(px(8.))
                .child(tr("12월 24일 목요일", "Thursday, December 24")),
        )
        .child(issue(
            "APP-24",
            tr("월간 화면 다듬기", "Polish the month view"),
            violet,
        ))
        .child(issue(
            "API-18",
            tr("알림 설정 검토", "Review notification settings"),
            blue,
        ));
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(c.adjacent)
        .child(
            div()
                .id("preview")
                .role(Role::Image)
                .test_support()
                .aria_label(tr("12월 월간 달력 예시", "Sample December calendar"))
                .w(relative(0.88))
                .max_w(px(396.))
                .p(px(20.))
                .rounded(px(18.))
                .border_1()
                .border_color(c.divider)
                .bg(c.surface)
                .child(
                    Type::Month
                        .apply(div())
                        .ml(px(10.))
                        .mb(px(16.))
                        .text_size(px(21.))
                        .line_height(px(30.))
                        .child("2026. 12"),
                )
                .child(weekdays)
                .children(
                    dates
                        .as_chunks::<7>()
                        .0
                        .iter()
                        .map(|week| div().flex().children(week.iter().map(day))),
                )
                .child(agenda),
        )
}

impl MonthView {
    pub(super) fn permission_notice(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let a = &self.access;
        let expanded = a.browser.scope_details;
        let description = tr(
            "Linear 이슈를 조회하고 편집해요.",
            "View and edit Linear issues.",
        );
        let info = tr("권한 안내", "Permissions");
        let details = tr(
            "Linear의 read,issues:create에는 일반 이슈 수정, 첨부 생성, 파일 업로드, 구독·해제도 포함돼요. Mogu는 이슈 생성, 상태 변경과 마감일 지정·취소에만 쓰기 권한을 사용해요.",
            "Linear’s read,issues:create also allows updating issues, adding attachments, file uploads, and subscribing or unsubscribing. Mogu only creates issues, changes status and sets or clears due dates.",
        );
        let privacy = tr(
            "달력과 마감일 미지정 목록은 기기에서 필터링하고, 인증 정보는 OS 보안 저장소에 보관해요.",
            "Mogu filters calendar and undated issues on this device and keeps credentials in the OS secure store.",
        );
        let independent = tr(
            "Mogu는 Linear와 연동하는 독립 캘린더입니다.",
            "Mogu is an independent calendar for Linear.",
        );
        div()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(
                Type::Caption
                    .apply(div())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(4.))
                    .text_color(colors.muted)
                    .child(
                        div()
                            .id("scope-description")
                            .role(Role::Label)
                            .test_support()
                            .aria_label(description)
                            .min_w_0()
                            .child(description),
                    )
                    .child(
                        control("scope-info", info, &a.scope_info, colors)
                            .flex_none()
                            .aria_expanded(expanded)
                            .rounded(px(6.))
                            .hover(|s| s.bg(colors.subtle).text_color(colors.text))
                            .on_click(cx.listener(|v, _, w, cx| {
                                v.access.browser.scope_details = !v.access.browser.scope_details;
                                w.focus(&v.access.scope_info, cx);
                                cx.notify();
                            }))
                            .child(
                                div().flex().items_center().gap(px(3.)).child(info).child(
                                    Icon::new(if expanded {
                                        IconName::ChevronUp
                                    } else {
                                        IconName::ChevronDown
                                    })
                                    .size(px(13.)),
                                ),
                            ),
                    ),
            )
            .when(expanded, |s| {
                s.child(
                    Type::Caption
                        .apply(div())
                        .id("scope-details")
                        .role(Role::Label)
                        .test_support()
                        .aria_label(format!("{details} {privacy} {independent}"))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .p(px(12.))
                        .rounded(px(8.))
                        .bg(colors.subtle)
                        .text_color(colors.muted)
                        .child(div().text_color(colors.text).child(details))
                        .child(div().child(privacy))
                        .child(div().child(independent)),
                )
            })
    }

    pub(crate) fn access_screen(
        &self,
        window: &Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let a = &self.access;
        let stage = a.step;
        if stage == Step::Settings || (stage == Step::Confirm && !a.from_form) {
            return self.settings_screen(colors, cx);
        }
        let form = stage == Step::Form;
        let consent = stage == Step::Consent;
        let leaving = matches!(stage, Step::Confirm | Step::DeleteFailed | Step::Deleting);
        let personal = form && a.browser.personal;
        let advanced = (form || consent) && a.browser.advanced;
        let needs_id = self.client_id().is_none() && !advanced;
        let can_configure = !a.browser_session() && !personal;
        let connecting = form && can_configure && !a.browser.blocked;
        let show_permissions = connecting || consent;
        let waiting = stage == Step::Waiting;
        let busy = matches!(stage, Step::Deleting | Step::Checking);
        let heading = match stage {
            Step::PreferencesFailed => tr(
                "기기 설정을 읽지 못했습니다",
                "Couldn’t read device settings",
            ),
            Step::Checking => tr("연결 확인 중…", "Checking connection…"),
            Step::Deleting => tr("연결 해제 중…", "Disconnecting…"),
            Step::Waiting => tr("브라우저에서 승인해 주세요", "Approve in your browser"),
            Step::Consent if !a.browser_session() => tr("편집 권한 연결하기", "Connect to edit"),
            Step::Consent => tr("편집을 허용할까요?", "Allow editing?"),
            _ if leaving => tr("Linear 연결을 해제할까요?", "Disconnect Linear?"),
            _ if form && a.browser_session() => tr("연결을 확인해 주세요", "Check your connection"),
            _ if personal => tr("개인 키로 조회하기", "View with a personal key"),
            _ => tr("마감일을 한눈에", "Deadlines at a glance"),
        };
        let copy = match stage {
            Step::PreferencesFailed => tr(
                "저장된 연결과 필터를 보호하기 위해 로그인을 멈췄습니다. 설정 파일에 접근할 수 있는지 확인한 뒤 다시 시도하세요.",
                "Sign-in paused to protect your saved connections and filters. Check access to the settings file and try again.",
            ),
            Step::Waiting => tr(
                "승인 대기 중 · 5분 이내에 Linear에서 워크스페이스와 권한을 확인하세요.",
                "Waiting for approval. Check the workspace and permissions in Linear within five minutes.",
            ),
            Step::Consent => tr(
                "같은 계정과 워크스페이스에서 승인한 뒤 달력에서 다시 시도해 주세요.",
                "Approve with the same account and workspace, then try again in the calendar.",
            ),
            _ if leaving => tr(
                "이 기기에서 이 연결과 필터만 삭제합니다. 다른 연결과 Linear 이슈는 유지됩니다.",
                "Only this connection and its filters will be removed from this device. Other connections and Linear issues stay unchanged.",
            ),
            _ if busy || connecting => "",
            _ if form && a.browser_session() => tr(
                "저장된 권한으로 계정 확인을 다시 시도하거나 연결을 해제하세요.",
                "Retry account verification with the saved grant or disconnect.",
            ),
            _ if form && a.browser.blocked && needs_id => tr(
                "이전 연결을 확인할 수 없습니다. 기존 공개 Client ID를 입력하거나 연결을 해제하세요.",
                "Cannot check the previous connection. Enter the original public Client ID or disconnect.",
            ),
            _ if personal => tr(
                "읽기 권한이 있는 개인 API 키를 입력하세요.",
                "Enter a Personal API Key with read access.",
            ),
            _ => tr(
                "Linear를 연결하면 이번 달 내 이슈가 보여요.",
                "Connect Linear to see your issues this month.",
            ),
        };
        let label = match stage {
            Step::Confirm => tr("연결 해제", "Disconnect"),
            Step::PreferencesFailed | Step::RestoreFailed | Step::DeleteFailed => {
                tr("다시 시도", "Retry")
            }
            _ if personal => {
                if a.error.is_some() {
                    tr("다시 시도", "Retry")
                } else {
                    tr("연결", "Connect")
                }
            }
            _ if needs_id => tr("Client ID 설정", "Set up Client ID"),
            _ if a.browser.blocked || a.error.is_some() => tr("다시 시도", "Retry"),
            Step::Consent => tr("편집 승인 요청 ↗", "Request editing access ↗"),
            _ => tr("Linear 연결하기 ↗", "Connect Linear ↗"),
        };
        let link = |id: &'static str, label: &'static str, focus: &FocusHandle| {
            control(id, label, focus, colors)
                .rounded(px(GAP))
                .hover(|s| s.bg(colors.subtle))
                .text_color(colors.muted)
                .child(
                    Type::Caption
                        .apply(div())
                        .px(px(3.))
                        .py(px(2.))
                        .child(label),
                )
        };
        let cancel = if consent {
            tr("조회로 돌아가기", "Return to calendar")
        } else {
            tr("취소", "Cancel")
        };
        let registered = self
            .local
            .prefs
            .workspace_slots
            .contains_key(&a.workspaces.slot);
        let remove = if a.browser_session() || a.browser.blocked || (registered && !a.saved_key) {
            tr("연결 해제", "Disconnect")
        } else {
            tr("저장한 키 삭제", "Remove saved key")
        };
        let links = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(4.))
            .when((form || consent) && can_configure && !advanced, |s| {
                s.child(
                    link("advanced", tr("고급 설정", "Advanced"), &a.advanced)
                        .on_click(cx.listener(|v, _, w, cx| v.show_advanced(w, cx))),
                )
            })
            .when(
                connecting && advanced && self.access.workspaces.slot == 0,
                |s| {
                    s.child(
                        link(
                            "personal",
                            tr("개인 키로 조회", "Personal key"),
                            &a.personal,
                        )
                        .on_click(cx.listener(|v, _, w, cx| {
                            v.access.scroll.set_offset(point(px(0.), px(0.)));
                            v.access.browser.advanced = false;
                            v.access.browser.scope_details = false;
                            v.access.browser.personal = true;
                            v.access.error = None;
                            v.access.key.update(cx, |i, cx| i.focus(w, cx));
                            cx.notify();
                        })),
                    )
                },
            )
            .when(connecting && !advanced, |s| s.child(div().flex_1()))
            .when(form || stage == Step::PreferencesFailed, |s| {
                s.child(
                    link("language", tr("English", "한국어"), &a.change_language).on_click(
                        cx.listener(|v, _, w, cx| {
                            v.local.prefs.language = tr("en", "ko").into();
                            v.apply_preferences(w, cx);
                            if v.access.step == Step::Form {
                                v.persist(cx);
                            }
                            cx.notify();
                        }),
                    ),
                )
            })
            .when(
                form && (registered || a.saved_key || a.browser_session() || a.browser.blocked),
                |s| {
                    s.child(link("remove-key", remove, &a.remove).on_click(cx.listener(
                        |v, _, w, cx| {
                            v.access.from_form = true;
                            v.access.step = Step::Confirm;
                            w.focus(&v.access.secondary, cx);
                            cx.notify();
                        },
                    )))
                },
            )
            .when(
                stage == Step::Confirm || consent || waiting || personal || advanced,
                |s| {
                    s.child(link("cancel", cancel, &a.secondary).on_click(cx.listener(
                        |v, _, w, cx| {
                            v.access.browser.scope_details = false;
                            v.access_back(w, cx);
                        },
                    )))
                },
            );
        let height = window.viewport_size().height;
        let compact = height < px(560.);
        // Anchor the form to its collapsed height so opening the disclosure
        // leaves the same button under the pointer. Allow scrolling on short windows.
        let centered = (height - px(if compact { 228. } else { 298. })) / 2.;
        let expanded_room = height - px(if compact { 382. } else { 470. });
        let form_top = centered.min(expanded_room).max(px(0.));
        let body = div()
            .flex()
            .flex_none()
            .when(show_permissions && !advanced, |s| s.pt(form_top))
            .when(!show_permissions || advanced, |s| s.my_auto())
            .flex_col()
            .w_full()
            .max_w(px(if compact { 432. } else { 352. }))
            .gap(px(if compact { 8. } else { 12. }))
            .child(
                svg()
                    .data(include_bytes!(
                        "../../../../logo/svg/mogu-logo-horizontal-black.svg"
                    ))
                    .text_color(colors.logo)
                    .w(px(96.))
                    .h(px(30.))
                    .mb(px(if compact { 0. } else { 20. })),
            )
            .child(
                Type::Month
                    .apply(div())
                    .id("access-heading")
                    .role(Role::Heading)
                    .test_support()
                    .aria_label(heading)
                    .when(connecting && !compact, |s| s.mb(px(12.)).text_size(px(28.)))
                    .child(heading),
            )
            .when(stage == Step::Confirm, |s| {
                let target = self.disconnect_target();
                s.child(
                    Type::Button
                        .apply(div())
                        .id("disconnect-target")
                        .role(Role::Label)
                        .test_support()
                        .aria_label(target.clone())
                        .child(target),
                )
            })
            .when(!copy.is_empty(), |s| {
                s.child(
                    div()
                        .id("access-copy")
                        .test_support()
                        .aria_label(copy)
                        .text_color(colors.muted)
                        .child(copy),
                )
            });
        let instructions = tr(
            "등록한 Linear OAuth 앱의 공개 Client ID만 입력하세요. 비밀값이나 개인 키는 넣지 마세요. 앱에 다음 리디렉션 주소를 등록하세요.",
            "Use only your registered Linear OAuth app’s public Client ID. Never enter a secret or key. Register this redirect URI.",
        );
        let local_warning = tr(
            "기기 설정을 읽거나 저장하지 못했습니다.",
            "Couldn’t read or save settings.",
        );
        let remote_warning = tr(
            "기기에서 삭제했습니다. Linear에서 앱 권한 해제를 확인하세요.",
            "Removed locally. Check app revocation in Linear.",
        );
        let body = body
            .when(show_permissions, |s| {
                s.child(self.permission_notice(colors, cx))
            })
            .when(advanced, |s| {
                s.child(Type::Caption.apply(div()).child(instructions))
                    .child(Type::Caption.apply(div()).child(mogu_oauth::REDIRECT_URI))
                    .child(
                        div()
                            .id("client-id-field")
                            .test_support()
                            .child(Input::new(&a.id).h(px(40.))),
                    )
            })
            .when(personal, |s| {
                s.child(
                    Input::new(&a.key)
                        .content_type(InputContentType::Password)
                        .h(px(40.)),
                )
            })
            .when(self.local.warning, |s| {
                s.child(div().text_color(colors.warning).child(local_warning))
            })
            .when(a.browser.remote_warning && form, |s| {
                s.child(div().text_color(colors.warning).child(remote_warning))
            })
            .when_some(a.error.filter(|_| stage != Step::Confirm), |s, error| {
                s.child(div().text_color(colors.error).child(explanation(error)))
            });
        let privacy = tr(
            "달력과 마감일 미지정 목록은 기기에서 필터링합니다. 인증 정보는 OS 보안 저장소에 보관합니다.",
            "Mogu filters calendar and undated issues on this device. Credentials stay in the OS secure store.",
        );
        let independent = tr(
            "Mogu는 Linear와 연동하는 독립 캘린더입니다.",
            "Mogu is an independent calendar for Linear.",
        );
        let body = body
            .when(!busy && !waiting, |s| {
                s.child(
                    control("continue", label, &a.submit, colors)
                        .rounded(px(12.))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if stage != view.access.step {
                                return;
                            }
                            if stage == Step::PreferencesFailed {
                                view.restore(window, cx);
                            } else if stage == Step::RestoreFailed {
                                view.restore_connection(window, cx);
                                cx.notify();
                            } else if leaving {
                                view.disconnect(window, cx);
                            } else if personal {
                                view.authenticate(view.access.retry_saved, window, cx);
                            } else {
                                view.start_browser(window, cx);
                            }
                        }))
                        .when(connecting, |s| s.mx(px(-4.)).mt(px(2.)))
                        .child(
                            button_face(label, None, colors)
                                .h(px(44.))
                                .when(connecting, |s| {
                                    s.border_color(colors.accent.fill)
                                        .hover(|s| s.opacity(0.88))
                                }),
                        ),
                )
            })
            .when(!connecting && form, |s| {
                s.child(
                    Type::Caption
                        .apply(div())
                        .text_color(colors.muted)
                        .child(div().child(privacy)),
                )
            })
            .child(links)
            .when(
                form && (self.local.prefs.workspace_slots.len() > 1
                    || self.local.prefs.pending_slot.is_some()),
                |s| s.child(self.workspace_control(colors, cx)),
            )
            .when(!show_permissions && !leaving && !busy, |s| {
                s.child(
                    Type::Caption
                        .apply(div())
                        .mt(px(12.))
                        .text_color(colors.muted)
                        .child(independent),
                )
            });
        let wide =
            window.viewport_size().width >= px(900.) && window.viewport_size().height >= px(500.);
        Type::Body
            .apply(div().font(theme::system_font()))
            .size_full()
            .flex()
            .bg(colors.surface)
            .text_color(colors.text)
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape"
                    && !v.access.key.read(cx).is_composing()
                    && !v.access.id.read(cx).is_composing()
                {
                    v.access_back(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .id("access-scroll")
                    .track_scroll(&a.scroll)
                    .overflow_y_scroll()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .p(px(24.))
                    .child(body),
            )
            .when(wide && !leaving, |s| s.child(preview(colors)))
            .children(self.workspace_menu(window, colors, cx))
    }
}
