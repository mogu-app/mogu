use super::Datelike;
use super::{Arc, Date, LinearClient, LoadError, MonthView, Phase, set_locale};
use gpui_kit::Focusable;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Entity, EntityInputHandler, TestAppContext, Window,
    WindowOptions, px, size,
};
use mogu_linear::OAuthAccess;
use serde_json::{Value, json};
use std::sync::Mutex;

#[derive(Default)]
struct Traffic {
    writes: Vec<Value>,
    refreshes: usize,
    fail_write: bool,
    fail_read: bool,
    single_team: bool,
    matches: Vec<Value>,
    expire_during_request: std::sync::Weak<LinearClient>,
    requests: usize,
}

struct Session {
    window: AnyWindowHandle,
    view: Entity<MonthView>,
    traffic: Arc<Mutex<Traffic>>,
}

fn page(nodes: Value) -> Value {
    json!({"nodes":nodes,"pageInfo":{"hasNextPage":false,"endCursor":null}})
}

fn open_date(w: &mut Window, cx: &mut App) {
    w.hover(
        Date::from_ymd_opt(2026, 12, 8).unwrap().num_days_from_ce(),
        cx,
    );
    w.click("add-2026-12-08", cx);
}

impl Session {
    fn client(log: Arc<Mutex<Traffic>>) -> LinearClient {
        LinearClient::offline_oauth(OAuthAccess::Issues, move |body| {
            let mut log = log.lock().unwrap();
            log.requests += 1;
            if let Some(client) = std::mem::take(&mut log.expire_during_request).upgrade() {
                client.disconnect();
            }
            let mut data = json!({"viewer":{"id":"me","name":"Viewer"},"organization":{"id":"org","name":"Workspace"}});
            let team = &body["variables"]["team"];
            let mut owner = json!({"id":team,"name":"Team"});
            match body["query"]
                .as_str()
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap()
                .split('(')
                .next()
                .unwrap()
            {
                "Teams" => {
                    if log.fail_read {
                        return Err(LoadError::Network);
                    }
                    data["teams"] = page(if log.single_team {
                        json!([{"id":"a","name":"A"}])
                    } else {
                        json!([
                            {"id":"a","name":"A"},{"id":"b","name":"A"},
                            {"id":"c","name":"B"},{"id":"z","name":"A"}
                        ])
                    });
                }
                "Members" => {
                    owner["members"] = page(if team == "a" || team == "z" {
                        json!([{"id":"me","name":"Viewer"},{"id":"other","name":"Viewer"}])
                    } else {
                        json!([])
                    })
                }
                "States" => {
                    owner["states"] = page(if team == "b" {
                        json!([{"id":"new","name":"New","type":"unstarted","position":0}])
                    } else {
                        json!([
                            {"id":"todo","name":"Todo","type":"unstarted","position":0},
                            {"id":"next","name":"Todo","type":"unstarted","position":1}
                        ])
                    })
                }
                "Projects" => {
                    owner["projects"] = page(json!([
                        {"id":"p","name":"Project"},
                        {"id":"project-1-same","name":"Project"},
                        {"id":"project-2-same","name":"Project"}
                    ]))
                }
                "CreateIssue" => {
                    log.writes.push(body["variables"]["input"].clone());
                    if log.fail_write {
                        return Err(LoadError::Network);
                    }
                    data["issueCreate"] = json!({"success":true,"issue":{
                        "id":"one","identifier":"TEST-1","title":"한글","dueDate":"2026-12-08",
                        "team":{"id":body["variables"]["input"]["teamId"],"name":"A"},"state":{"id":"todo","name":"Todo"},
                        "assignee":null,"project":{"id":"p","name":"Project"},"url":"https://linear.app/test/issue/TEST-1"
                    }});
                }
                "Calendar" => {
                    log.refreshes += 1;
                    data["issues"] = page(json!(log.matches));
                }
                _ => (),
            }
            data["team"] = owner;
            Ok(json!({"data":data}))
        })
    }

    fn new(cx: &mut TestAppContext) -> Self {
        let traffic = Arc::new(Mutex::new(Traffic::default()));
        let client = Self::client(traffic.clone());
        let identity = client.identity().unwrap();
        let (window, view) = cx.update(|cx| {
            gpui_kit::init(cx);
            set_locale("ko");
            gpui_kit::open_window(WindowOptions::default(), cx, |w, cx| {
                cx.new(|cx| {
                    let mut view = MonthView::new(Date::from_ymd_opt(2026, 12, 8).unwrap(), w, cx);
                    view.access.show_test_calendar();
                    view.access.client = Some(Arc::new(client));
                    let epoch = view.board.begin_session();
                    assert!(view.board.attach(epoch, identity, None));
                    view
                })
            })
            .unwrap()
        });
        cx.simulate_window_resize(window, size(px(1100.), px(780.)));
        Self {
            window,
            view,
            traffic,
        }
    }

    fn run(
        &self,
        cx: &mut TestAppContext,
        action: impl FnOnce(&Entity<MonthView>, &mut Window, &mut App),
    ) {
        cx.run_until_parked();
        cx.update_window(self.window, |_, w, cx| {
            w.render_frame(cx);
            action(&self.view, w, cx);
        })
        .unwrap();
    }

    fn start(&self, cx: &mut TestAppContext) {
        self.run(cx, |_, w, cx| open_date(w, cx));
        self.run(cx, |v, w, cx| {
            let input = v.read(cx).compose.draft.as_ref().unwrap().title.clone();
            input.update(cx, |field, cx| {
                field.replace_and_mark_text_in_range(None, "한", Some(1..1), w, cx)
            });
            w.press("enter", cx);
            input.update(cx, |field, cx| field.set_value("한글", w, cx));
            w.click(("compose-field", 0usize), cx);
            w.click(("compose-option", 0usize), cx);
        });
    }
}

#[gpui_kit::test]
fn expand_preserves_fields_and_submits_once(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.start(cx);
    app.run(cx, |v, w, cx| {
        assert!(!v.read(cx).restart_allowed(cx));
        let draft = v.read(cx).compose.draft.as_ref().unwrap();
        assert_eq!(draft.assignee.as_deref(), Some("me"));
        w.click(("compose-field", 1usize), cx);
        w.click(("compose-option", 0usize), cx);
        w.click(("compose-field", 2usize), cx);
        w.press("down", cx);
        w.press("enter", cx);
        w.click("compose-details", cx);
        let draft = v.read(cx).compose.draft.as_ref().unwrap();
        assert!(draft.expanded);
        assert_eq!(draft.state.as_deref(), Some("todo"));
        assert_eq!(draft.title.read(cx).value().as_ref(), "한글");
        draft
            .description
            .clone()
            .update(cx, |input, cx| input.set_value("메모", w, cx));
    });
    cx.simulate_window_resize(app.window, size(px(640.), px(440.)));
    cx.simulate_window_scale_factor_change(app.window, 2.);
    app.run(cx, |_, w, cx| {
        assert!(app.traffic.lock().unwrap().writes.is_empty());
        w.click(("compose-field", 3usize), cx);
        w.click(("compose-option", 1usize), cx);
        w.click("compose-submit", cx);
        w.click("compose-submit", cx);
    });
    app.run(cx, |v, w, cx| {
        let log = app.traffic.lock().unwrap();
        let expected = json!({
            "title":"한글","stateId":"todo","teamId":"a","dueDate":"2026-12-08",
            "assigneeId":null,"projectId":"p","description":"메모"
        });
        assert_eq!(log.writes, vec![expected]);
        assert_eq!(log.refreshes, 1);
        assert!(w.find("compose-notice").label().unwrap().contains("필터"));
        assert!(v.read(cx).board.filters().is_mine("me"));
    });
}

#[gpui_kit::test]
fn cancel_retry_and_unconfirmed_write(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.traffic.lock().unwrap().fail_read = true;
    app.run(cx, |_, w, cx| open_date(w, cx));
    app.run(cx, |_, w, cx| {
        app.traffic.lock().unwrap().fail_read = false;
        w.click("compose-retry", cx);
    });
    app.run(cx, |v, w, cx| {
        w.press("escape", cx);
        assert!(v.read(cx).compose.draft.is_none());
        assert_eq!(w.find("add-2026-12-08").focused(), Some(true));
        assert!(app.traffic.lock().unwrap().writes.is_empty());
    });
    app.start(cx);
    app.run(cx, |_, w, cx| {
        w.click(("compose-field", 2usize), cx);
        w.click(("compose-option", 1usize), cx);
        w.click(("compose-field", 0usize), cx);
        w.click(("compose-option", 1usize), cx);
    });
    app.run(cx, |v, w, cx| {
        let draft = v.read(cx).compose.draft.as_ref().unwrap();
        assert!(draft.assignee.is_none() && draft.state.is_none());
        assert!(
            w.find(("compose-field", 2usize))
                .label()
                .unwrap()
                .contains("해제")
        );
        assert!(
            !w.find(("compose-field", 1usize))
                .label()
                .unwrap()
                .contains("해제")
        );
        app.traffic.lock().unwrap().fail_write = true;
        w.click("compose-submit", cx);
    });
    app.run(cx, |v, w, cx| {
        let draft = v.read(cx).compose.draft.as_ref().unwrap();
        assert!(draft.phase == Phase::Unconfirmed);
        assert_eq!(draft.title.read(cx).value().as_ref(), "한글");
        v.update(cx, |v, cx| v.submit_composer(w, cx));
        w.click("compose-refresh", cx);
    });
    app.run(cx, |v, w, cx| {
        assert!(
            w.find("compose-message")
                .label()
                .unwrap()
                .contains("일치하는")
        );
        assert!(w.try_find("compose-submit").is_none());
        let draft = v.read(cx).compose.draft.as_ref().unwrap();
        assert_eq!(draft.team.as_ref().unwrap().id, "b");
        w.focus(&draft.title.focus_handle(cx), cx);
        w.press("x", cx);
        w.click("compose-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("한글")
        );
        v.update(cx, |v, cx| v.submit_composer(w, cx));
    });
    app.traffic.lock().unwrap().matches.push(json!({
        "id":"one","identifier":"TEST-1","title":"한글","dueDate":"2026-12-08",
        "team":{"id":"b","name":"A"},"state":{"id":"new","name":"New"},
        "assignee":null,"project":null,"url":"https://linear.app/test/issue/TEST-1"
    }));
    app.run(cx, |_, w, cx| w.click("compose-refresh", cx));
    app.run(cx, |v, w, cx| {
        assert!(
            w.find("compose-message")
                .label()
                .unwrap()
                .contains("TEST-1")
        );
        assert!(v.read(cx).compose.draft.as_ref().unwrap().phase == Phase::Unconfirmed);
    });
    app.run(cx, |_, _, _| {
        let log = app.traffic.lock().unwrap();
        assert_eq!(log.writes.len(), 1);
        assert_eq!(log.refreshes, 2);
    });
}

#[gpui_kit::test]
fn new_session_discards_draft_and_pending_response(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.run(cx, |v, w, cx| {
        open_date(w, cx);
        v.update(cx, |v, cx| {
            v.board.begin_session();
            v.access.form();
            cx.notify();
        });
    });
    app.run(cx, |v, _, cx| assert!(v.read(cx).compose.draft.is_none()));
}

#[gpui_kit::test]
fn quick_form_requires_explicit_submit_even_after_composition(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.run(cx, |v, w, cx| {
        v.update(cx, |v, cx| {
            v.mode = super::Mode::Dark;
            cx.notify();
        });
        w.render_frame(cx);
        open_date(w, cx);
    });
    app.run(cx, |v, w, cx| {
        let d = v.read(cx).compose.draft.as_ref().unwrap();
        assert!(d.title.focus_handle(cx).is_focused(w));
        w.press("tab", cx);
        assert_eq!(w.find(("compose-field", 0usize)).focused(), Some(true));
        w.press("enter", cx);
        w.press("enter", cx);
    });
    app.run(cx, |v, w, cx| {
        w.click("compose-submit", cx);
        assert_eq!(
            w.find("compose-message").label().unwrap(),
            "제목을 입력해 주세요."
        );
        let input = v.read(cx).compose.draft.as_ref().unwrap().title.clone();
        input.update(cx, |field, cx| {
            field.replace_and_mark_text_in_range(None, "한글", Some(2..2), w, cx)
        });
        w.press("enter", cx);
        input.update(cx, |field, cx| {
            field.replace_and_mark_text_in_range(None, "한글", Some(2..2), w, cx)
        });
        w.press("escape", cx);
        assert!(w.try_find("compose-keep").is_none());
        assert!(v.read(cx).compose.draft.is_some());
        input.update(cx, |field, cx| {
            field.replace_text_in_range(None, "한글", w, cx)
        });
        w.press("enter", cx);
        assert!(v.read(cx).compose.draft.as_ref().unwrap().phase != Phase::Sending);
        w.click("compose-submit", cx);
    });
    app.run(cx, |_, _, _| {
        let log = app.traffic.lock().unwrap();
        assert_eq!(log.writes.len(), 1);
        assert_eq!(log.writes[0]["assigneeId"], "me");
        assert!(log.writes[0].get("stateId").is_none());
    });
}

#[gpui_kit::test]
fn duplicate_names_show_ids_and_submit_the_selected_records(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.run(cx, |_, w, cx| open_date(w, cx));
    app.run(cx, |v, w, cx| {
        let input = v.read(cx).compose.draft.as_ref().unwrap().title.clone();
        input.update(cx, |input, cx| input.set_value("한글", w, cx));
        w.click(("compose-field", 0usize), cx);
        for (index, name) in ["A · a", "A · b", "A · z", "B"].into_iter().enumerate() {
            assert_eq!(w.find(("compose-option", index)).label().unwrap(), name);
        }
        w.click(("compose-option", 2usize), cx);
    });
    app.run(cx, |_, w, cx| {
        let field = |i: usize| ("compose-field", i);
        let row = |i: usize| ("compose-option", i);
        assert_eq!(w.find(field(0)).label().unwrap(), "팀 · A · z");
        assert_eq!(w.find(field(1)).label().unwrap(), "담당자 · Viewer · me");
        for (i, first, second) in [
            (1, "Viewer · me", "Viewer · other"),
            (2, "Todo · todo", "Todo · next"),
        ] {
            w.click(field(i), cx);
            assert_eq!(w.find(row(1)).label().unwrap(), first);
            assert_eq!(w.find(row(2)).label().unwrap(), second);
            w.click(row(2), cx);
            assert!(w.find(field(i)).label().unwrap().ends_with(second));
        }
        w.click("compose-details", cx);
        assert_eq!(w.find(field(1)).label().unwrap(), "담당자 · Viewer · other");
        assert_eq!(w.find(field(2)).label().unwrap(), "상태 · Todo · next");
        w.click(field(3), cx);
        assert_eq!(w.find(row(2)).label().unwrap(), "Project · project-1-same");
        assert_eq!(w.find(row(3)).label().unwrap(), "Project · project-2-same");
        w.click(row(3), cx);
        assert_eq!(
            w.find(field(3)).label().unwrap(),
            "프로젝트 · Project · project-2-same"
        );
        w.click("compose-submit", cx);
    });
    app.run(cx, |v, _, cx| {
        assert!(v.read(cx).compose.draft.is_none());
        let log = app.traffic.lock().unwrap();
        let expected = json!({
            "title":"한글","dueDate":"2026-12-08","teamId":"z",
            "assigneeId":"other","stateId":"next","projectId":"project-2-same"
        });
        assert_eq!(log.writes, vec![expected]);
    });
}

fn assert_expired(v: &Entity<MonthView>, w: &mut Window, cx: &mut App) {
    let d = v.read(cx).compose.draft.as_ref().unwrap();
    assert!(d.phase == Phase::Expired);
    assert_eq!(d.title.read(cx).value().as_ref(), "한글");
    assert!(d.menu.is_none());
    assert!(w.find_all("compose-submit").is_empty());
    assert!(w.find_all("compose-retry").is_empty());
    assert!(w.find_all("compose-refresh").is_empty());
    let message = w.find("compose-message").label().unwrap().to_owned();
    assert!(message.contains("만료") && message.contains("복사") && message.contains("다시 연결"));
    v.update(cx, |v, cx| {
        v.submit_composer(w, cx);
        v.load_choices(w, cx);
        assert!(v.compose.draft.as_ref().unwrap().phase == Phase::Expired);
    });
}

#[gpui_kit::test]
fn expired_before_submit_keeps_copyable_draft_until_close(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.start(cx);
    app.run(cx, |v, w, cx| {
        // The grant can disappear between paint and the button callback.
        v.update(cx, |v, cx| {
            v.access.client.as_ref().unwrap().disconnect();
            v.submit_composer(w, cx);
            assert!(v.compose.draft.as_ref().unwrap().phase == Phase::Expired);
        });
    });
    app.run(cx, |v, w, cx| {
        assert_expired(v, w, cx);
        w.click("compose-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("한글")
        );
        w.click("compose-close", cx);
        w.click("compose-discard", cx);
        assert!(v.read(cx).compose.draft.is_none());
    });
    app.run(cx, |_, _, _| {
        assert!(app.traffic.lock().unwrap().writes.is_empty())
    });
}

#[gpui_kit::test]
fn expired_during_create_preserves_details_without_replay(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.start(cx);
    app.run(cx, |v, w, cx| {
        w.click("compose-details", cx);
        w.click(("compose-field", 3usize), cx);
        w.click(("compose-option", 1usize), cx);
        let d = v.read(cx).compose.draft.as_ref().unwrap();
        d.description
            .clone()
            .update(cx, |field, cx| field.set_value("설명", w, cx));
        app.traffic.lock().unwrap().expire_during_request =
            Arc::downgrade(v.read(cx).access.client.as_ref().unwrap());
        w.click("compose-submit", cx);
    });
    cx.simulate_window_resize(app.window, size(px(640.), px(440.)));
    app.run(cx, |v, w, cx| {
        assert_expired(v, w, cx);
        let d = v.read(cx).compose.draft.as_ref().unwrap();
        assert!(d.expanded);
        assert_eq!(d.description.read(cx).value().as_ref(), "설명");
        assert_eq!(d.assignee.as_deref(), Some("me"));
        assert_eq!(d.project.as_deref(), Some("p"));
        w.click("compose-copy", cx);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("한글\n\n설명")
        );
        w.press("escape", cx);
        w.click("compose-discard", cx);
        assert!(v.read(cx).compose.draft.is_none());
    });
    app.run(cx, |_, _, _| {
        let log = app.traffic.lock().unwrap();
        assert_eq!(log.writes.len(), 1);
        assert_eq!(log.refreshes, 0);
    });
}

#[gpui_kit::test]
fn expired_team_options_cannot_retry_or_cross_accounts(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.run(cx, |_, w, cx| open_date(w, cx));
    app.run(cx, |v, w, cx| {
        let d = v.read(cx).compose.draft.as_ref().unwrap();
        d.title
            .clone()
            .update(cx, |field, cx| field.set_value("한글", w, cx));
        app.traffic.lock().unwrap().expire_during_request =
            Arc::downgrade(v.read(cx).access.client.as_ref().unwrap());
        w.click(("compose-field", 0usize), cx);
        w.click(("compose-option", 0usize), cx);
    });
    app.run(cx, |v, w, cx| {
        assert_expired(v, w, cx);
        let d = v.read(cx).compose.draft.as_ref().unwrap();
        assert_eq!(d.team.as_ref().unwrap().id, "a");
        assert!(d.options.is_none());
        v.update(cx, |v, cx| {
            let epoch = v.board.begin_session();
            assert!(v.board.attach(epoch, crate::demo::identity(), None));
            cx.notify();
        });
    });
    app.run(cx, |v, w, cx| {
        assert!(v.read(cx).compose.draft.is_none());
        assert!(w.find_all("composer").is_empty());
        let log = app.traffic.lock().unwrap();
        assert!(log.writes.is_empty());
        assert_eq!(log.requests, 3);
    });
}

#[gpui_kit::test]
fn replacing_client_for_same_account_drops_expired_draft(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.start(cx);
    app.run(cx, |v, w, cx| {
        w.click(("compose-field", 1usize), cx);
        v.update(cx, |v, cx| {
            v.access.client.as_ref().unwrap().disconnect();
            cx.notify();
        });
    });
    let replacement = Session::client(app.traffic.clone());
    let identity = replacement.identity().unwrap();
    app.run(cx, |v, w, cx| {
        assert_expired(v, w, cx);
        v.update(cx, |v, cx| {
            assert!(v.board.identity() == Some(&identity));
            v.access.client = Some(Arc::new(replacement));
            cx.notify();
        });
    });
    app.run(cx, |v, w, cx| {
        assert!(v.read(cx).compose.draft.is_none());
        assert!(w.find_all("compose-copy").is_empty());
    });
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn settings_shortcut_cannot_interrupt_a_draft(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    cx.update(crate::mac_menu::init);
    app.start(cx);
    app.run(cx, |v, w, cx| {
        assert!(!w.is_action_available(&crate::mac_menu::OpenSettings, cx));
        w.press("cmd-,", cx);
        let draft = v.read(cx).compose.draft.as_ref().unwrap();
        assert_eq!(draft.title.read(cx).value().as_ref(), "한글");
        assert!(w.try_find("settings-close").is_none());
    });
}

#[gpui_kit::test]
fn defaults_menu_and_reverted_edits_close_without_confirmation(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.traffic.lock().unwrap().single_team = true;
    app.run(cx, |_, w, cx| open_date(w, cx));
    app.run(cx, |v, w, cx| {
        assert_eq!(
            v.read(cx)
                .compose
                .draft
                .as_ref()
                .unwrap()
                .assignee
                .as_deref(),
            Some("me")
        );
        w.click(("compose-field", 2usize), cx);
        w.press("escape", cx);
        w.click(("compose-field", 1usize), cx);
        w.click(("compose-option", 0usize), cx);
        w.press("escape", cx);
        assert_eq!(w.find("compose-keep").focused(), Some(true));
        w.press("enter", cx);
        w.click(("compose-field", 1usize), cx);
        w.click(("compose-option", 1usize), cx);
        w.press("escape", cx);
        assert!(v.read(cx).compose.draft.is_none());
    });
}

#[gpui_kit::test]
fn keep_draft_preserves_compatible_choices_after_team_change(cx: &mut TestAppContext) {
    let app = Session::new(cx);
    app.start(cx);
    app.run(cx, |_, w, cx| {
        w.click("compose-details", cx);
        for field in [1usize, 2, 3] {
            w.click(("compose-field", field), cx);
            w.click(("compose-option", 2usize), cx);
        }
        w.click(("compose-field", 0usize), cx);
        w.click(("compose-option", 2usize), cx);
    });
    app.run(cx, |v, w, cx| {
        w.click("compose-close", cx);
        w.press("escape", cx);
        let d = v.read(cx).compose.draft.as_ref().unwrap();
        assert_eq!(d.title.read(cx).value().as_ref(), "한글");
        assert_eq!(d.assignee.as_deref(), Some("other"));
        assert_eq!(d.state.as_deref(), Some("next"));
        assert_eq!(d.project.as_deref(), Some("project-1-same"));
        assert_eq!(d.cleared, [false; 4]);
        w.press("escape", cx);
        w.click("compose-discard", cx);
        assert!(v.read(cx).compose.draft.is_none());
    });
}
