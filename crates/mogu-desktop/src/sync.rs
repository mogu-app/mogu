//! Keep session and grid identity on all completions, including failed reads.
use super::access::{explanation, tr};
use super::connection::Failure;
use super::*;
use mogu_core::{Filters, Issue, LoadError, RequestKey};
use mogu_platform::Preferences;
use std::time::SystemTime;

#[derive(Default)]
pub(super) struct LocalSettings {
    pub prefs: Preferences,
    pub warning: bool,
    persistent: bool,
    writing: Option<Task<()>>,
    revision: u64,
}

impl MonthView {
    pub(super) fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.local.persistent = true;
        self.access.checking();
        cx.on_app_quit(|view, _| {
            let pending = view.local.writing.take();
            async move {
                if let Some(task) = pending {
                    task.await;
                }
            }
        })
        .detach();
        let loaded = cx.background_spawn(async { Preferences::load() });
        cx.spawn_in(window, async move |view, cx| {
            let prefs = loaded.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.local.warning = prefs.is_err();
                view.local.prefs = prefs.unwrap_or_default();
                set_locale(&view.local.prefs.language);
                view.access.form();
                view.authenticate(true, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn persist(&mut self, cx: &mut Context<Self>) {
        if !self.local.persistent {
            return;
        }
        // Make the deletion on disconnect run *after* all older writes.
        let previous = self.local.writing.take();
        self.local.revision += 1;
        let revision = self.local.revision;
        let prefs = self.local.prefs.clone();
        self.local.writing = Some(cx.spawn(async move |view, cx| {
            if let Some(task) = previous {
                task.await;
            }
            let result = cx
                .background_executor()
                .spawn(async move { prefs.save() })
                .await;
            let _ = view.update(cx, |view, cx| {
                if revision == view.local.revision {
                    view.local.warning = result.is_err();
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn clear_account(&mut self, cx: &mut Context<Self>) {
        if let Some(identity) = self.board.identity() {
            self.local.prefs.clear_filters(identity);
            self.persist(cx);
        }
    }

    pub(super) fn apply_filters(
        &mut self,
        filters: Filters,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.board.filters() == &filters {
            return;
        }
        if let Some(identity) = self.board.identity() {
            self.local.prefs.set_filters(identity, filters.clone());
            self.board.set_filters(filters);
            self.grid_changed(window, cx);
            self.persist(cx);
            cx.notify();
        }
    }

    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(any(test, debug_assertions))]
        if self.demo {
            if let Some(key) = self.board.request(self.calendar.month.range()) {
                self.receive(key, Ok(super::demo::issues()), window, cx);
            }
            return;
        }
        let Some(client) = self.access.client.clone() else {
            return;
        };
        let Some(key) = self.board.request(self.calendar.month.range()) else {
            return;
        };
        let pending = cx.background_spawn(async move { client.issues(key.range) });
        cx.spawn_in(window, async move |view, cx| {
            let result = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.receive(key, result, window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn receive(
        &mut self,
        key: RequestKey,
        result: Result<Vec<Issue>, LoadError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.board.finish(key, result, SystemTime::now()) {
            return;
        }
        if let Some(error @ (LoadError::Unauthorized | LoadError::Forbidden)) = self.board.error() {
            self.board.begin_session();
            self.access.expire(error, window, cx);
            self.calendar.selected = None;
        }
        self.grid_changed(window, cx);
        cx.notify();
    }

    pub(super) fn sync_bar(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let refresh = tr("새로고침", "Refresh");
        let previous = self.board.last_success();
        let progress = match (self.board.loading(), previous) {
            (true, None) => tr("불러오는 중…", "Loading…").to_owned(),
            (true, Some(_)) => tr("새로고침 중…", "Refreshing…").to_owned(),
            (false, None) => String::new(),
            (false, Some(_)) => {
                let count = self.board.count(self.calendar.month);
                if is_english(&locale()) {
                    format!("{count} due this month")
                } else {
                    format!("이번 달 마감 {count}건")
                }
            }
        };
        let when = previous.map(|time| {
            format!(
                "{} {}",
                tr("마지막 갱신", "Updated"),
                mogu_platform::local_time(time)
            )
        });
        Type::Caption
            .apply(div())
            .flex()
            .items_center()
            .gap(px(GAP))
            .min_w_0()
            .text_color(colors.muted)
            .child(
                div()
                    .id("summary")
                    .test_support()
                    .aria_label(progress.clone())
                    .truncate()
                    .child(progress),
            )
            .children(when.map(|time| div().truncate().child(time)))
            .child(
                control("refresh", refresh, &self.refresh_focus, colors)
                    .rounded(px(12.))
                    .flex_none()
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| {
                        if !view.board.loading() {
                            view.refresh(window, cx);
                        }
                    }))
                    .child(button_face(refresh, Some(IconName::RefreshCw), colors)),
            )
    }

    pub(super) fn status(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let failed = self.board.error();
        let empty = !self.board.loading()
            && self.board.last_success().is_some()
            && self.board.count(self.calendar.month) == 0;
        let filters = self.board.filters();
        let mine = self
            .board
            .identity()
            .is_some_and(|i| filters.is_mine(&i.viewer.id))
            && filters.teams.is_empty()
            && filters.projects.is_empty();
        let (message, action) = if let Some(error) = failed {
            (
                explanation(Failure::Linear(error)),
                Some(tr("다시 시도", "Retry")),
            )
        } else if empty && mine {
            (
                tr(
                    "이번 달 내 마감이 없습니다.",
                    "You have no deadlines this month.",
                )
                .into(),
                Some(tr("전체 이슈 보기", "Show all issues")),
            )
        } else if empty && filters != &Filters::default() {
            (
                tr(
                    "조건에 맞는 이슈가 없습니다.",
                    "No issues match these filters.",
                )
                .into(),
                Some(tr("전체 초기화", "Reset filters")),
            )
        } else if empty {
            (
                tr(
                    "이번 달에 마감되는 이슈가 없습니다.",
                    "No issues are due this month.",
                )
                .into(),
                None,
            )
        } else {
            (String::new(), None)
        };
        let row =
            Type::Caption
                .apply(div())
                .text_color(colors.muted)
                .when(self.local.warning, |s| {
                    s.child(div().px(px(24.)).text_color(colors.warning).child(tr(
                        "기기 설정을 읽거나 저장하지 못했습니다.",
                        "Couldn’t read or save settings.",
                    )))
                });
        if message.is_empty() {
            return row;
        }
        row.child(
            div()
                .id("notice")
                .test_support()
                .aria_label(message.clone())
                .flex()
                .items_center()
                .px(px(24.))
                .gap(px(GAP))
                .min_h(px(32.))
                .bg(colors.subtle)
                .child(
                    div()
                        .flex_1()
                        .when(failed.is_some(), |s| s.text_color(colors.warning))
                        .child(message),
                )
                .when_some(action, |s, label| {
                    s.child(
                        control("recover", label, &self.recover_focus, colors)
                            .flex_none()
                            .rounded(px(GAP))
                            .text_color(colors.text)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                window.focus(&view.refresh_focus, cx);
                                if failed.is_some() {
                                    view.refresh(window, cx);
                                } else {
                                    view.apply_filters(Filters::default(), window, cx);
                                }
                            }))
                            .child(Type::Button.apply(div()).py(px(4.)).child(label)),
                    )
                }),
        )
    }
}
