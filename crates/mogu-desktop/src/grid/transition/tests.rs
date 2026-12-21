use crate::{Date, MonthView, set_locale};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Entity, TestAppContext, Window, WindowOptions, px, size,
};
use mogu_core::LoadError;
use mogu_linear::{LinearClient, OAuthAccess};
use serde_json::json;
use std::sync::Arc;
use std::sync::Mutex;

#[derive(Default)]
struct Server {
    state: String,
    writes: Vec<String>,
    deny: bool,
    uncertain: bool,
    fail_refresh: bool,
    reads: usize,
    last_range_start: Option<String>,
    checks: usize,
}

struct Fixture {
    handle: AnyWindowHandle,
    view: Entity<MonthView>,
    server: Arc<Mutex<Server>>,
}

impl Fixture {
    fn new(cx: &mut TestAppContext) -> Self {
        let server = Arc::new(Mutex::new(Server {
            state: "APP-In Progress".into(),
            ..Default::default()
        }));
        let mock = server.clone();
        let client = LinearClient::offline_oauth(OAuthAccess::Issues, move |request| {
            let mut db = mock.lock().unwrap();
            let mut data = json!({"viewer":{"id":"viewer","name":"Tester"},"organization":{"id":"demo","name":"Demo"}});
            let query = request["query"].as_str().unwrap();
            let states = json!([
                {"id":"APP-In Progress","name":"In Progress","color":"#ffffff","type":"started","position":0},
                {"id":"qa","name":"검수 중","color":"#8056c7","type":"started","position":1},
                {"id":"peer","name":"검수 중","color":"#8056c7","type":"started","position":2}
            ]);
            let page = json!({"hasNextPage":false,"endCursor":null});
            if query.contains("query States") {
                assert_eq!(request["variables"]["team"], "app");
                data["team"] = json!({"id":"app","states":{"nodes":states,"pageInfo":page}});
            } else if query.contains("query CurrentState") {
                db.checks += 1;
                if db.deny {
                    return Err(LoadError::Forbidden);
                }
                data["issue"] = json!({"id":"APP-1","team":{"id":"app"},"state":{"id":db.state}});
            } else if !query.contains("query Identity") {
                let write = query.contains("mutation ChangeState");
                if write {
                    let state = request["variables"]["state"].as_str().unwrap().to_owned();
                    db.writes.push(state.clone());
                    db.state = state;
                    if db.uncertain {
                        return Err(LoadError::Network);
                    }
                }
                let status = states
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|s| s["id"] == db.state)
                    .unwrap();
                let mut issue = json!({"id":"APP-1","identifier":"APP-1","title":"Example","dueDate":"2026-12-24",
                    "state":status,"team":{"id":"app","name":"Team"},"project":null,
                    "assignee":{"id":"viewer","name":"Tester"},"url":"https://linear.app/demo/issue/APP-1"});
                if write {
                    if db.fail_refresh {
                        issue["state"]["name"] = json!("Review");
                        issue["state"]["color"] = json!("#123456");
                    }
                    data["issueUpdate"] = json!({"success":true,"issue":issue})
                } else {
                    assert!(query.contains("query Calendar"));
                    db.reads += 1;
                    if db.fail_refresh {
                        return Err(LoadError::Network);
                    }
                    let first = request["variables"]["first"].as_str().unwrap();
                    db.last_range_start = Some(first.to_owned());
                    let nodes = if first <= "2026-12-24" {
                        vec![issue]
                    } else {
                        vec![]
                    };
                    data["issues"] = json!({"nodes":nodes,"pageInfo":page});
                }
            }
            Ok(json!({"data":data}))
        });
        client.identity().unwrap();
        let (handle, view) = cx.update(|cx| {
            gpui_kit::init(cx);
            set_locale("ko");
            gpui_kit::open_window(WindowOptions::default(), cx, |w, cx| {
                cx.new(|cx| {
                    let mut v = MonthView::new(Date::from_ymd_opt(2026, 12, 24).unwrap(), w, cx);
                    v.start_demo(w, cx);
                    v.demo = false;
                    v.access.client = Some(Arc::new(client));
                    v
                })
            })
            .unwrap()
        });
        cx.simulate_window_resize(handle, size(px(1400.), px(960.)));
        let fixture = Self {
            handle,
            view,
            server,
        };
        fixture.run(cx, |w, cx| w.click("issue-APP-1", cx));
        fixture
    }
    fn run(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
        cx.run_until_parked();
        cx.update_window(self.handle, |_, w, cx| {
            w.render_frame(cx);
            f(w, cx)
        })
        .unwrap();
    }
    fn choose(&self, cx: &mut TestAppContext) {
        self.run(cx, |w, cx| w.click("panel-state", cx));
        self.run(cx, |w, cx| {
            assert_eq!(w.find(("state-option", 0usize)).focused(), Some(true));
            w.press("down", cx);
            assert_eq!(w.find(("state-option", 1usize)).focused(), Some(true));
            w.press("enter", cx);
            assert_eq!(w.find("detail-state").label(), Some("In Progress"));
            assert!(w.find("panel-state").label().unwrap().contains("저장 중"));
            assert!(w.try_find("state-feedback").is_none());
        });
    }
}

#[gpui_kit::test]
fn settings_dismisses_pending_and_open_status_menus(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    for pending in [true, false] {
        f.run(cx, |w, cx| {
            w.click("panel-state", cx);
            if pending {
                f.view.update(cx, |v, cx| v.open_settings(w, cx));
            }
        });
        f.run(cx, |w, cx| {
            if !pending {
                assert!(w.try_find("state-menu").is_some());
                f.view.update(cx, |v, cx| v.open_settings(w, cx));
                w.render_frame(cx);
            }
            assert_eq!(w.find("settings-close").focused(), Some(true));
            w.press("escape", cx);
            w.render_frame(cx);
            assert!(w.try_find("state-menu").is_none());
            assert_eq!(w.find("account").focused(), Some(true));
            assert_eq!(w.find("issue-detail").label(), Some("APP-1"));
        });
    }
    assert!(f.server.lock().unwrap().writes.is_empty());
}

#[gpui_kit::test]
fn keyboard_cancel_outside_click_and_same_state_never_write(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.run(cx, |w, cx| {
        w.press("tab", cx);
        assert_eq!(w.find("panel-state").focused(), Some(true));
        w.press("space", cx);
    });
    f.run(cx, |w, cx| {
        let gap = w.find("state-menu").bounds().top() - w.find("panel-state").bounds().bottom();
        assert!((px(0.)..=px(8.)).contains(&gap), "Status menu gap: {gap:?}");
        w.press("escape", cx);
        assert_eq!(w.find("panel-state").focused(), Some(true));
        w.press("enter", cx);
    });
    f.run(cx, |w, cx| w.click("panel-close", cx));
    f.run(cx, |w, cx| {
        assert_eq!(w.find("panel-state").focused(), Some(true));
        w.click("panel-state", cx);
    });
    f.run(cx, |w, cx| w.press("space", cx));
    f.run(cx, |w, _| {
        assert_eq!(w.find("panel-state").focused(), Some(true))
    });
    assert!(f.server.lock().unwrap().writes.is_empty());
}

#[gpui_kit::test]
fn rejection_explicit_retry_sync_without_success_feedback(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.server.lock().unwrap().deny = true;
    f.choose(cx);
    f.run(cx, |w, cx| {
        assert!(w.find("state-feedback").label().unwrap().contains("권한"));
        assert!(f.server.lock().unwrap().writes.is_empty());
        f.server.lock().unwrap().deny = false;
        w.click("panel-retry", cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(w.find("detail-state").label(), Some("검수 중"));
        assert!(w.find("issue-APP-1").label().unwrap().contains("검수 중"));
        assert!(f.view.read(cx).board.filters().is_mine("viewer"));
        assert!(w.try_find("panel-refresh").is_none());
        assert!(w.try_find("panel-undo").is_none());
        assert!(w.try_find("state-feedback").is_none());
    });
    let db = f.server.lock().unwrap();
    assert_eq!(db.writes, ["qa"]);
    assert_eq!(db.reads, 1);
}

#[gpui_kit::test]
fn confirmed_server_status_is_visible_even_when_refresh_fails(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.server.lock().unwrap().fail_refresh = true;
    f.choose(cx);
    f.run(cx, |w, cx| {
        let board = &f.view.read(cx).board;
        assert_eq!(board.error(), Some(LoadError::Network));
        assert_eq!(
            board.visible_issue("APP-1").unwrap().state_color,
            Some(0x123456)
        );
        assert_eq!(w.find("detail-state").label(), Some("Review"));
        assert!(w.find("issue-APP-1").label().unwrap().contains("Review"));
        assert!(w.try_find("state-feedback").is_none());
        assert!(w.try_find("panel-undo").is_none());
    });
}

#[gpui_kit::test]
fn change_respects_another_users_same_named_state(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.server.lock().unwrap().state = "peer".into();
    f.choose(cx);
    f.run(cx, |w, cx| {
        assert!(
            w.find("state-feedback")
                .label()
                .unwrap()
                .contains("다른 변경")
        );
        assert_eq!(
            f.view
                .read(cx)
                .board
                .visible_issue("APP-1")
                .unwrap()
                .state_id
                .as_deref(),
            Some("peer")
        );
    });
    assert!(f.server.lock().unwrap().writes.is_empty());
}

#[gpui_kit::test]
fn uncertain_response_is_read_back_without_resubmitting(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.server.lock().unwrap().uncertain = true;
    f.choose(cx);
    f.run(cx, |w, cx| {
        assert_eq!(w.find("detail-state").label(), Some("검수 중"));
        assert_eq!(w.find("panel-refresh").label(), Some("새로고침"));
        w.click("panel-refresh", cx);
    });
    cx.run_until_parked();
    assert_eq!(f.server.lock().unwrap().writes, ["qa"]);
}

#[gpui_kit::test]
fn late_menu_and_save_cannot_take_focus_or_cross_sessions(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.run(cx, |w, cx| {
        w.click("panel-state", cx);
        w.press("escape", cx);
        w.click("issue-API-1", cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(w.find("issue-detail").label(), Some("API-1"));
        assert_eq!(w.find("panel-close").focused(), Some(true));
        w.click("issue-APP-1", cx);
        w.click("panel-state", cx);
    });
    f.run(cx, |w, cx| {
        w.click(("state-option", 1usize), cx);
        w.click("issue-API-1", cx);
        f.view.update(cx, |v, _| {
            v.board.begin_session();
        });
    });
    cx.run_until_parked();
    assert_eq!(f.server.lock().unwrap().reads, 0);
    f.view.read_with(cx, |v, _| {
        assert!(
            v.grid
                .panel
                .as_ref()
                .is_none_or(|p| p.transition.feedback.is_none())
        )
    });
}

#[gpui_kit::test]
fn compact_keyboard_menu_and_missing_id(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    cx.simulate_window_resize(f.handle, size(px(640.), px(440.)));
    cx.simulate_window_scale_factor_change(f.handle, 2.);
    f.run(cx, |w, cx| {
        f.view.update(cx, |v, cx| {
            v.mode = crate::Mode::Dark;
            let mut issues = crate::demo::issues();
            issues[0].title = "Very long title ".repeat(36);
            let request = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(request, Ok(issues), w, cx);
        });
        w.render_frame(cx);
        w.press("tab", cx);
        assert!(
            w.find("issue-detail")
                .bounds()
                .contains(&w.find("panel-state").bounds().center())
        );
        w.press("enter", cx);
    });
    f.run(cx, |w, cx| {
        w.press("end", cx);
        let last = w.find(("state-option", 2usize));
        assert_eq!(last.focused(), Some(true));
        assert!(
            w.find("state-menu")
                .bounds()
                .contains(&last.bounds().center())
        );
        w.press("tab", cx);
        assert_eq!(w.find("panel-state").focused(), Some(true));
        f.view.update(cx, |v, cx| {
            let mut issues = crate::demo::issues();
            issues[0].state_id = None;
            let request = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(request, Ok(issues), w, cx);
            v.open_picker(w, cx);
            assert!(v.grid.panel.as_ref().unwrap().transition.picker.is_none());
        });
        w.render_frame(cx);
        assert_eq!(w.find("detail-state").label(), Some("In Progress"));
    });
    assert!(f.server.lock().unwrap().writes.is_empty());
}

#[gpui_kit::test]
fn reopening_the_same_issue_only_receives_the_new_snapshot(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.run(cx, |w, cx| w.click("panel-state", cx));
    f.run(cx, |w, cx| {
        w.click(("state-option", 1usize), cx);
        w.click("panel-state", cx);
        w.click("panel-close", cx);
        w.click("issue-APP-1", cx);
        w.click("panel-state", cx);
        assert!(w.find("panel-state").label().unwrap().contains("저장 중"));
        assert!(w.try_find("state-feedback").is_none());
        assert!(
            f.view
                .read(cx)
                .grid
                .panel
                .as_ref()
                .unwrap()
                .transition
                .picker
                .is_none()
        );
        w.click("panel-close", cx);
        w.click("issue-APP-1", cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(w.find("detail-state").label(), Some("검수 중"));
        assert_eq!(w.find("panel-close").focused(), Some(true));
        let panel = f.view.read(cx).grid.panel.as_ref().unwrap();
        assert!(panel.transition.feedback.is_none());
        assert!(panel.transition.picker.is_none());
    });
    assert_eq!(f.server.lock().unwrap().writes, ["qa"]);
}

#[gpui_kit::test]
fn pending_write_survives_month_changes_and_refreshes_current_range(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.run(cx, |w, cx| w.click("panel-state", cx));
    // Queue navigation and a second submission before the first response can run.
    f.run(cx, |w, cx| {
        w.click(("state-option", 1usize), cx);
        f.view.update(cx, |v, cx| {
            let issue = v.board.visible_issue("APP-1").unwrap().clone();
            for step in [crate::Navigation::Next, crate::Navigation::Previous] {
                v.calendar.navigate(step, issue.due_date);
                v.grid_changed(w, cx);
                assert!(v.grid.pending_states.contains_key(&issue.id));
            }
            v.enter_day(
                issue.due_date,
                crate::grid::PanelEntry::Item("issue-APP-1".into()),
                Some(issue.id.clone()),
                w,
                cx,
            );
            v.open_picker(w, cx);
            assert!(v.grid.panel.as_ref().unwrap().transition.picker.is_none());
            v.save_state(
                super::Change {
                    expected: issue.clone(),
                    target: mogu_core::WorkflowState {
                        id: "peer".into(),
                        name: "검수 중".into(),
                        color: None,
                    },
                },
                w,
                cx,
            );
            assert_eq!(v.grid.pending_states[&issue.id].id, "qa");
            v.calendar.navigate(crate::Navigation::Next, issue.due_date);
            v.grid_changed(w, cx);
        });
    });
    f.run(cx, |_, cx| {
        let v = f.view.read(cx);
        assert!(v.grid.pending_states.is_empty());
        assert!(v.grid.panel.is_none());
        assert!(v.board.issues().is_empty());
        let db = f.server.lock().unwrap();
        assert_eq!(db.checks, 1);
        assert_eq!(db.writes, ["qa"]);
        assert_eq!(db.reads, 1);
        assert_eq!(db.last_range_start.as_deref(), Some("2026-12-27"));
    });
}

#[gpui_kit::test]
fn missing_current_choice_blocks_selection_until_refresh(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.run(cx, |w, cx| {
        f.view.update(cx, |v, cx| {
            let mut issues = crate::demo::issues();
            issues[0].state_id = Some("old-id-same-name".into());
            let request = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(request, Ok(issues), w, cx);
        });
        w.render_frame(cx);
        w.click("panel-state", cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(w.find("panel-state").focused(), Some(true));
        assert!(w.find("state-feedback").label().unwrap().contains("Linear"));
        assert!(
            f.view
                .read(cx)
                .grid
                .panel
                .as_ref()
                .unwrap()
                .transition
                .picker
                .is_none()
        );
        w.click("panel-refresh", cx);
    });
    f.run(cx, |w, cx| w.click("panel-state", cx));
    f.run(cx, |w, cx| {
        assert_eq!(w.find(("state-option", 0usize)).focused(), Some(true));
        assert!(
            f.view
                .read(cx)
                .grid
                .panel
                .as_ref()
                .unwrap()
                .transition
                .feedback
                .is_none()
        );
    });
    let db = f.server.lock().unwrap();
    assert_eq!(db.reads, 1);
    assert_eq!(db.checks, 0);
    assert!(db.writes.is_empty());
}

#[gpui_kit::test]
fn duplicate_names_are_distinct_and_select_by_id(cx: &mut TestAppContext) {
    let f = Fixture::new(cx);
    f.run(cx, |w, cx| w.click("panel-state", cx));
    f.run(cx, |w, cx| {
        assert_eq!(
            w.find(("state-option", 0usize)).label(),
            Some("In Progress")
        );
        for (index, id) in [(1usize, "qa"), (2, "peer")] {
            let row = w.find(("state-option", index));
            assert!(row.label().unwrap().contains(id));
        }
        w.click(("state-option", 2usize), cx);
    });
    f.run(cx, |w, cx| w.click("panel-state", cx));
    f.run(cx, |w, _| {
        assert_eq!(w.find(("state-option", 2usize)).focused(), Some(true))
    });
    assert_eq!(f.server.lock().unwrap().writes, ["peer"]);
}
