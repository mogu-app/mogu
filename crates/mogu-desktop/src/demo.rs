//! Offline sample for installation checks, debug previews and GPUI tests.
use super::{Calendar, Context, Date, MonthView, Window};
use mogu_core::{Identity, Issue, Named};

fn named(id: &str, name: &str) -> Named {
    Named {
        id: id.into(),
        name: name.into(),
    }
}

pub fn identity() -> Identity {
    Identity {
        viewer: named("viewer", "유나"),
        workspace: named("demo", "Mogu Demo"),
    }
}

pub fn issues() -> Vec<Issue> {
    let rows = [
        (
            "APP-1",
            "월간 화면 키보드 탐색",
            24,
            "In Progress",
            "viewer",
            "Atlas",
        ),
        (
            "APP-2",
            "Prototype the new onboarding experience",
            24,
            "Todo",
            "viewer",
            "Boreal",
        ),
        (
            "APP-3",
            "사용자 환경설정 동기화",
            24,
            "Done",
            "alex",
            "Atlas",
        ),
        (
            "API-1",
            "마감일 조회 범위 확인",
            24,
            "Canceled",
            "viewer",
            "Atlas",
        ),
        ("API-2", "Review year-end reports", 31, "Backlog", "", ""),
        ("APP-5", "새해 일정 확인", 32, "Todo", "viewer", "Atlas"),
    ];
    let first = Date::from_ymd_opt(2026, 12, 1).unwrap();
    rows.into_iter()
        .map(|(id, title, day, state, user, project)| Issue {
            id: id.into(),
            identifier: id.into(),
            title: title.into(),
            state: state.into(),
            state_id: Some(format!("{}-{state}", &id[..3])),
            state_color: Some(match state {
                "In Progress" => 0xe6ac2c,
                "Todo" => 0x8791a2,
                "Done" => 0x4c9e78,
                "Canceled" => 0xb36a72,
                _ => 0xa8a8ab,
            }),
            due_date: first.iter_days().nth(day - 1).unwrap(),
            team: if id.starts_with("API") {
                named("server", "Server")
            } else {
                named("app", "앱")
            },
            assignee: match user {
                "" => None,
                "viewer" => Some(identity().viewer),
                _ => Some(named(user, "Alex")),
            },
            project: (!project.is_empty()).then(|| named(project, project)),
            url: format!("https://linear.app/demo/issue/{id}"),
        })
        .collect()
}

pub(super) fn dated<D, T>(row: Issue<D>, due_date: T) -> Issue<T> {
    Issue {
        id: row.id,
        identifier: row.identifier,
        title: row.title,
        due_date,
        state: row.state,
        state_id: row.state_id,
        state_color: row.state_color,
        team: row.team,
        assignee: row.assignee,
        project: row.project,
        url: row.url,
    }
}

pub(super) fn undated() -> Vec<mogu_core::UndatedIssue> {
    let sample = issues();
    [
        (0, "APP-18", "캘린더 단축키 안내"),
        (1, "APP-21", "Review onboarding copy"),
        (2, "APP-32", "주간 리포트"),
        (3, "API-8", "연결 오류 안내"),
    ]
    .into_iter()
    .map(|(idx, id, title)| Issue {
        id: id.to_owned(),
        identifier: id.to_owned(),
        title: title.to_owned(),
        due_date: (),
        url: format!("https://linear.app/demo/issue/{id}"),
        ..dated(sample[idx].clone(), ())
    })
    .collect()
}

impl MonthView {
    pub(super) fn start_demo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.demo = true;
        let epoch = self.board.begin_session();
        self.board.attach(epoch, identity(), None);
        self.access.show_test_calendar();
        self.calendar = Calendar::new(Date::from_ymd_opt(2026, 12, 24).unwrap()).unwrap();
        self.refresh(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, WindowOptions};
    use mogu_core::LoadError;

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<MonthView>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::component::set_locale("ko");
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    let mut view =
                        MonthView::new(Date::from_ymd_opt(2026, 12, 24).unwrap(), window, cx);
                    view.start_demo(window, cx);
                    view
                })
            })
            .unwrap()
        })
    }

    #[gpui_kit::test]
    fn switching_scope_keeps_the_month_and_saves_an_explicit_all(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let month = view.read(cx).calendar.month;
            assert_eq!(view.read(cx).board.count(month), 3);
            assert_eq!(window.find("mine").selected(), Some(true));
            let initial = view.read(cx).board.last_success();
            window.click("all", cx);
            assert_eq!(window.find("all").selected(), Some(true));
            assert_eq!(view.read(cx).board.count(month), 5);
            assert_eq!(view.read(cx).board.last_success(), initial);
            assert!(
                view.read(cx)
                    .local
                    .prefs
                    .filters(&identity())
                    .is_some_and(|f| f.is_all())
            );
            window.click("next", cx);
            let january = view.read(cx).calendar.month;
            assert_eq!(view.read(cx).board.count(january), 1);
            assert_eq!(
                view.read(cx)
                    .board
                    .on_day(Date::from_ymd_opt(2026, 12, 31).unwrap())
                    .len(),
                1
            );
            window.click("previous", cx);
            assert_eq!(view.read(cx).calendar.month, month);
            assert_eq!(view.read(cx).board.count(month), 5);
            window.click("mine", cx);
            assert_eq!(view.read(cx).board.count(month), 3);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn only_the_latest_failure_may_clear_the_session(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let month = view.read(cx).calendar.month;
            let saved = view.read(cx).board.last_success();
            view.update(cx, |view, cx| {
                let old = view.board.request(month.range()).unwrap();
                let current = view.board.request(month.range()).unwrap();
                view.receive(old, Err(LoadError::Unauthorized), window, cx);
                assert!(view.board.loading() && view.access.connected());
                view.receive(current, Err(LoadError::Network), window, cx);
            });
            window.render_frame(cx);
            assert_eq!(view.read(cx).board.count(month), 3);
            assert_eq!(view.read(cx).board.last_success(), saved);
            assert!(window.try_find("updated").is_some());
            window.click("recover", cx);
            assert!(window.try_find("updated").is_none());
            assert!(view.read(cx).board.error().is_none());
            view.update(cx, |view, cx| {
                let active = view.board.request(month.range()).unwrap();
                view.receive(active, Err(LoadError::Unauthorized), window, cx);
            });
            assert!(view.read(cx).board.issues().is_empty());
            assert!(view.read(cx).board.identity().is_none());
            assert!(!view.read(cx).access.connected());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn no_deadlines_for_me_keeps_the_scope_switch_without_an_extra_row(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |view, cx| {
                let range = view.calendar.month.range();
                let key = view.board.request(range).unwrap();
                let team_only = issues()
                    .into_iter()
                    .filter(|i| i.assignee.is_none())
                    .collect();
                view.receive(key, Ok(team_only), window, cx);
            });
            window.render_frame(cx);
            assert!(window.try_find("notice").is_none());
            window.click("all", cx);
            let state = view.read(cx);
            assert!(state.board.filters().is_all());
            assert_eq!(state.board.count(state.calendar.month), 1);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn filter_recovery_only_when_reset_would_show_issues(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle, |_, window, cx| {
            view.update(cx, |app, cx| {
                let mut filters = app.board.filters().clone();
                filters.teams.insert("outside".into());
                app.apply_filters(filters, window, cx);
            });
            window.render_frame(cx);
            assert_eq!(window.find("recover").label(), Some("조건 지우기"));
            window.click("previous", cx);
            assert!(window.try_find("notice").is_none());
            window.click("next", cx);
            window.click("recover", cx);
            let state = view.read(cx);
            assert_eq!(state.board.count(state.calendar.month), 3);
            assert!(window.try_find("notice").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn first_load_and_failure_have_no_time_or_count(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle, |_, w, cx| {
            let key = view.update(cx, |v, cx| {
                let epoch = v.board.begin_session();
                let mut account = identity();
                account.viewer.id = "another".into();
                assert!(v.board.attach(epoch, account, None));
                cx.notify();
                v.board.request(v.calendar.month.range()).unwrap()
            });
            w.render_frame(cx);
            assert_eq!(w.find("summary").label(), Some("불러오는 중…"));
            assert_eq!(w.find("refresh").label(), Some("새로고침"));
            view.update(cx, |v, cx| v.receive(key, Err(LoadError::Network), w, cx));
            w.render_frame(cx);
            assert!(w.try_find("summary").is_none());
            assert!(w.try_find("updated").is_none());
            assert!(w.try_find("recover").is_some());
        })
        .unwrap();
    }
}
