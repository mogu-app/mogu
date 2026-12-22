//! Keep session and grid identity on all completions, including failed reads.
use super::access::{explanation, tr};
use super::connection::Failure;
use super::*;
use futures::{
    StreamExt,
    channel::{mpsc, oneshot},
};
use mogu_core::{Filters, Issue, LoadError, RequestKey};
use mogu_platform::Preferences;
use std::time::{Duration, SystemTime};

const STALE_AFTER: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub(super) struct LocalSettings {
    pub prefs: Preferences,
    pub warning: bool,
    writer: Option<mpsc::UnboundedSender<Write>>,
    revision: u64,
    stale_timer: Option<Task<()>>,
    stale_snapshot: Option<SystemTime>,
}

#[cfg(test)]
impl LocalSettings {
    pub(super) fn use_test_writer(
        &mut self,
        cx: &App,
        save: impl Fn(&Preferences) -> bool + Send + 'static,
    ) {
        self.writer = Some(start_writer(cx, save));
    }
}

type Write = (Preferences, oneshot::Sender<bool>);

fn start_writer(
    cx: &App,
    save: impl Fn(&Preferences) -> bool + Send + 'static,
) -> mpsc::UnboundedSender<Write> {
    let (sender, mut queue) = mpsc::unbounded::<Write>();
    let mut worker = Some(cx.background_spawn(async move {
        while let Some(mut item) = queue.next().await {
            // Each item is a complete snapshot. Skip superseded writes in a burst.
            while let Ok(newer) = queue.try_recv() {
                item = newer;
            }
            let (prefs, result) = item;
            let _ = result.send(save(&prefs));
        }
    }));
    // App shutdown can start after the view has already been released.
    // The drain must make progress without another foreground event.
    let close = sender.clone();
    cx.on_app_quit(move |_| {
        close.close_channel();
        let worker = worker.take();
        async move {
            if let Some(task) = worker {
                task.await;
            }
        }
    })
    .detach();
    sender
}

#[derive(IntoElement)]
struct RefreshFace {
    label: &'static str,
    hint: Option<filters::KeyboardHint>,
    colors: Palette,
}

impl RenderOnce for RefreshFace {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let face = button_face(self.label, Some(IconName::RefreshCw), self.colors);
        face.when_some(self.hint, |face, hint| hint.attach(face, window))
    }
}

impl MonthView {
    pub(super) fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(test))]
        let (load, save) = (Preferences::load, |prefs: &Preferences| {
            prefs.save().is_ok()
        });
        #[cfg(test)]
        let (load, save) = {
            let reader = self.access.fixture.clone();
            let writer = self.access.fixture.clone();
            (
                move || reader.load_preferences(),
                move |prefs: &Preferences| writer.save_preferences(prefs),
            )
        };
        self.access.checking();
        cx.notify();
        let loaded = cx.background_spawn(async move { load() });
        cx.spawn_in(window, async move |view, cx| {
            let prefs = loaded.await;
            let _ = view.update_in(cx, |view, window, cx| {
                // An absent file already loads as Ok(default). Never sign in to
                // slot zero or replace another workspace's unreadable settings.
                let Ok(prefs) = prefs else {
                    view.access.preferences_failed(window, cx);
                    return;
                };
                view.local.prefs = prefs;
                view.local.writer = Some(start_writer(cx, save));
                view.apply_preferences(window, cx);
                view.restore_connection(window, cx);
            });
        })
        .detach();
    }

    pub(super) fn enqueue_save(&mut self) -> Option<oneshot::Receiver<bool>> {
        self.enqueue_snapshot(self.local.prefs.clone())
    }

    pub(super) fn enqueue_snapshot(
        &mut self,
        prefs: Preferences,
    ) -> Option<oneshot::Receiver<bool>> {
        let writer = self.local.writer.as_ref()?;
        let (reply, result) = oneshot::channel();
        self.local.revision += 1;
        // A closed writer drops the reply and the receiver reports failure.
        let _ = writer.unbounded_send((prefs, reply));
        Some(result)
    }

    pub(super) fn persist(&mut self, cx: &mut Context<Self>) {
        let Some(result) = self.enqueue_save() else {
            return;
        };
        let revision = self.local.revision;
        let hold = self.updates.defer_restart();
        cx.spawn(async move |view, cx| {
            let success = result.await.unwrap_or(false);
            drop(hold);
            let _ = view.update(cx, |view, cx| {
                if revision == view.local.revision {
                    view.local.warning = !success;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn clear_account(&mut self) -> Option<oneshot::Receiver<bool>> {
        self.request_lifetime = None;
        if let Some(identity) = self.board.identity() {
            self.local.prefs.clear_filters(identity);
        } else if let Some((workspace, user)) = self
            .local
            .prefs
            .workspace_slots
            .get(&self.local.prefs.active_slot)
            .cloned()
        {
            self.local.prefs.clear_filters(&mogu_core::Identity {
                workspace: mogu_core::Named {
                    id: workspace,
                    name: String::new(),
                },
                viewer: mogu_core::Named {
                    id: user,
                    name: String::new(),
                },
            });
        } else {
            self.local.prefs.clear_last_filters();
        }
        self.enqueue_save()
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
        if self.demo {
            if let Some(key) = self.board.request(self.calendar.month.range()) {
                let mut issues = super::demo::issues();
                issues.extend_from_slice(self.schedule.demo_assigned(&self.board));
                self.receive(key, Ok(issues), window, cx);
            }
            return;
        }
        let Some(client) = self.access.client.clone() else {
            return;
        };
        let Some(key) = self.board.request(self.calendar.month.range()) else {
            return;
        };
        let active = std::sync::Arc::new(());
        let token = std::sync::Arc::downgrade(&active);
        self.request_lifetime = Some(active);
        let pending = cx.background_spawn(async move {
            client.issues_while(key.range, || token.strong_count() > 0)
        });
        cx.spawn_in(window, async move |view, cx| {
            let Some(result) = pending.await.transpose() else {
                return;
            };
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
        let now = SystemTime::now();
        if self.access.changing_grant() || !self.board.finish(key, result, now) {
            return;
        }
        self.request_lifetime = None;
        if self.board.error().is_none() {
            self.local.stale_snapshot = None;
            let timer = cx.background_executor().timer(STALE_AFTER);
            self.local.stale_timer = Some(cx.spawn(async move |view, cx| {
                timer.await;
                let _ = view.update(cx, |view, cx| {
                    if view.board.last_success() == Some(now) {
                        view.local.stale_snapshot = Some(now);
                        cx.notify();
                    }
                });
            }));
        }
        if let Some(error @ (LoadError::Unauthorized | LoadError::Forbidden)) = self.board.error() {
            self.expire_connection(error, window, cx);
            return;
        }
        self.grid_changed(window, cx);
        cx.notify();
    }

    pub(crate) fn expire_connection(
        &mut self,
        error: LoadError,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_lifetime = None;
        self.board.begin_session();
        self.access.expire(error, window, cx);
        self.calendar.selected = None;
        self.grid_changed(window, cx);
        cx.notify();
    }

    pub(super) fn sync_bar(&self, compact: bool, colors: Palette, cx: &mut Context<Self>) -> Div {
        let refresh = tr("새로고침", "Refresh");
        let previous = self.board.last_success();
        let progress = if previous.is_some() {
            tr("새로고침 중…", "Refreshing…")
        } else {
            tr("불러오는 중…", "Loading…")
        };
        let visible = self.board.error().is_some()
            || previous.is_some_and(|t| {
                self.local.stale_snapshot == Some(t)
                    || t.elapsed().unwrap_or_default() >= STALE_AFTER
            });
        let when = previous.map(|time| {
            let clock = mogu_platform::local_time(time);
            let label = format!("{} {clock}", tr("마지막 갱신", "Updated"));
            (label, clock)
        });
        let hint = when.as_ref().map_or_else(
            || refresh.to_owned(),
            |(label, _)| format!("{refresh} · {label}"),
        );
        Type::Caption
            .apply(div())
            .flex()
            .items_center()
            .gap(px(GAP))
            .flex_1()
            .min_w_0()
            .ml(px(if compact { 8. } else { 18. }))
            .text_color(colors.muted)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .items_start()
                    .when(self.board.loading(), |s| {
                        s.child(
                            div()
                                .id("summary")
                                .test_support()
                                .aria_label(progress)
                                .truncate()
                                .child(progress),
                        )
                    })
                    .children(when.filter(|_| visible).map(|(time, clock)| {
                        div()
                            .id("updated")
                            .test_support()
                            .aria_label(time.clone())
                            .text_color(colors.warning)
                            .truncate()
                            .child(if compact { clock } else { time })
                    })),
            )
            .when(!compact, |row| row.child(self.scope_bar(colors, cx)))
            .child(
                control("refresh", hint.clone(), &self.refresh_focus, colors)
                    .tooltip({
                        let tooltip = hint.clone();
                        move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx)
                    })
                    .rounded(px(12.))
                    .flex_none()
                    .hover(|s| s.bg(colors.subtle))
                    .on_click(cx.listener(|view, _, window, cx| {
                        if !view.board.loading() {
                            view.schedule.invalidate();
                            view.refresh(window, cx);
                        }
                    }))
                    .child(RefreshFace {
                        label: refresh,
                        colors,
                        hint: previous.map(|_| filters::KeyboardHint {
                            id: "refresh-details",
                            details: hint,
                            focus: self.refresh_focus.clone(),
                            colors,
                        }),
                    }),
            )
    }

    pub(super) fn status(&self, colors: Palette, cx: &mut Context<Self>) -> Div {
        let row =
            Type::Caption
                .apply(div())
                .text_color(colors.muted)
                .when(self.access.remote_warning(),|s|s.child(
                    div().id("disconnect-warning").test_support().px(px(24.)).text_color(colors.warning)
                        .child(tr("이전 연결을 기기에서 삭제했습니다. Linear에서 해당 앱 권한 해제를 확인하세요.",
                            "Previous connection removed locally. Check its app permissions in Linear."))))
                .when(self.local.warning, |s| {
                    s.child(div().px(px(24.)).text_color(colors.warning).child(tr(
                        "기기 설정을 읽거나 저장하지 못했습니다.",
                        "Couldn’t read or save settings.",
                    )))
                });
        let failed = self.board.error();
        let (message, label) = if let Some(error) = failed {
            (
                explanation(Failure::Linear(error)),
                tr("다시 시도", "Retry"),
            )
        } else {
            let cleared = self.cleared_filters();
            let month = self.calendar.month;
            if self.extra_filter_count() == 0
                || self.board.loading()
                || self.board.count(month) != 0
                || !self
                    .board
                    .issues()
                    .iter()
                    .any(|i| month.contains(i.due_date) && cleared.matches(i))
            {
                return row;
            }
            (
                tr(
                    "조건에 맞는 이슈가 없습니다.",
                    "No issues match these filters.",
                )
                .into(),
                tr("조건 지우기", "Reset filters"),
            )
        };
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
                .child(
                    control("recover", label, &self.recover_focus, colors)
                        .flex_none()
                        .rounded(px(GAP))
                        .text_color(colors.text)
                        .on_click(cx.listener(move |view, _, window, cx| {
                            window.focus(&view.refresh_focus, cx);
                            if failed.is_some() {
                                view.refresh(window, cx);
                            } else {
                                view.apply_filters(view.cleared_filters(), window, cx);
                            }
                        }))
                        .child(Type::Button.apply(div()).py(px(4.)).child(label)),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Preferences, start_writer};
    use gpui_kit::TestAppContext;
    use std::sync::{Arc, Mutex};

    #[gpui_kit::test]
    fn app_shutdown_flushes_the_latest_change_after_the_view_is_gone(cx: &mut TestAppContext) {
        let saved = Arc::new(Mutex::new(String::new()));
        let out = saved.clone();
        let sender = cx.update(|cx| {
            start_writer(cx, move |prefs| {
                out.lock().unwrap().clone_from(&prefs.language);
                true
            })
        });
        for language in ["ko", "en"] {
            let mut prefs = Preferences::default();
            prefs.language = language.into();
            let (reply, receipt) = futures::channel::oneshot::channel();
            assert!(sender.unbounded_send((prefs, reply)).is_ok());
            drop(receipt);
        }
        drop(sender);
        cx.quit();
        assert_eq!(saved.lock().unwrap().as_str(), "en");
    }
}
