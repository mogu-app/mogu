use crate::{Date, Datelike, MonthView, set_locale};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Entity, InputEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, TestAppContext, Window, WindowOptions, px, size,
};
use mogu_core::LoadError;
use mogu_linear::OAuthAccess;
use mogu_linear::{EditError, LinearClient};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::Mutex;

mod dated;

fn day(n: u32) -> Date {
    Date::from_ymd_opt(2026, 12, n).unwrap()
}

#[derive(Default)]
struct Server {
    due: Option<String>,
    writes: Vec<Value>,
    reads: usize,
    uncertain: bool,
    fail_read: bool,
    check_error: Option<LoadError>,
    expired: bool,
}

struct Fixture {
    handle: AnyWindowHandle,
    view: Entity<MonthView>,
    server: Arc<Mutex<Server>>,
}

impl Fixture {
    fn calendar(cx: &mut TestAppContext, access: OAuthAccess) -> Self {
        let server = Arc::new(Mutex::new(Server::default()));
        let fake = server.clone();
        let client = LinearClient::offline_oauth(access, move |req| {
            let mut db = fake.lock().unwrap();
            let mut data = json!({"viewer":{"id":"viewer","name":"Test"},"organization":{"id":"demo","name":"Demo"}});
            let query = req["query"].as_str().unwrap();
            let change = query.starts_with("mutation ChangeDueDate");
            if change {
                let v = &req["variables"];
                assert_eq!(v["id"], "APP-18");
                assert_eq!(v["input"], json!({"dueDate":v["input"]["dueDate"]}));
                db.writes.push(v["input"]["dueDate"].clone());
                db.due = v["input"]["dueDate"].as_str().map(str::to_string);
                if db.uncertain {
                    return Err(LoadError::Network);
                }
            }
            let issue = json!({"id":"APP-18","identifier":"APP-18","title":"캘린더 단축키","dueDate":db.due,
                    "state":{"id":"s","name":"In Review","color":"#5634ab"},"team":{"id":"app","name":"Team"},
                    "project":{"id":"proj","name":"Orbit"},"assignee":{"id":"viewer","name":"Test"},
                    "url":"https://linear.app/demo/issue/APP-18"});
            if change {
                data["issueUpdate"] = json!({"success":true,"issue":issue});
            } else if query.starts_with("query CurrentDueDate") {
                if let Some(error) = db.check_error {
                    return Err(error);
                }
                data["issue"] = issue;
            } else if !query.starts_with("query Identity") {
                let undated = query.starts_with("query Undated");
                if undated {
                    db.reads += 1;
                    if db.expired {
                        return Err(LoadError::Unauthorized);
                    }
                    if db.fail_read {
                        return Err(LoadError::Network);
                    }
                } else {
                    assert!(query.starts_with("query Calendar"));
                }
                let nodes = if db.due.is_none() == undated {
                    vec![issue]
                } else {
                    Vec::new()
                };
                data["issues"] =
                    json!({"nodes":nodes,"pageInfo":{"hasNextPage":false,"endCursor":null}});
            }
            Ok(json!({"data":data}))
        });
        client.identity().unwrap();
        let (handle, view) = cx.update(|cx| {
            gpui_kit::init(cx);
            set_locale("ko");
            gpui_kit::open_window(WindowOptions::default(), cx, |w, cx| {
                cx.new(|cx| {
                    let mut v = MonthView::new(day(21), w, cx);
                    v.start_demo(w, cx);
                    v.demo = false;
                    v.access.client = Some(Arc::new(client));
                    v
                })
            })
            .unwrap()
        });
        cx.simulate_window_resize(handle, size(px(1550.), px(960.)));
        Self {
            handle,
            view,
            server,
        }
    }

    fn new(cx: &mut TestAppContext, access: OAuthAccess) -> Self {
        let f = Self::calendar(cx, access);
        f.run(cx, |w, cx| w.click(day(21).num_days_from_ce(), cx));
        f
    }

    fn run(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
        cx.run_until_parked();
        cx.update_window(self.handle, |_, w, cx| {
            w.render_frame(cx);
            f(w, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn drag_other_day_preserves_selection_and_undo_restores_null(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| {
        w.drag_to("undated-APP-18", day(23).num_days_from_ce(), cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(f.server.lock().unwrap().writes, vec![json!("2026-12-23")]);
        assert_eq!(f.view.read(cx).calendar.selected, Some(day(21)));
        assert!(w.try_find("undated-APP-18").is_none());
        assert!(w.try_find("issue-APP-18").is_some());
        assert_eq!(f.view.read(cx).board.on_day(day(23)).len(), 1);
        w.click("schedule-undo", cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(
            f.server.lock().unwrap().writes,
            vec![json!("2026-12-23"), Value::Null]
        );
        assert!(w.try_find("undated-APP-18").is_some());
        assert!(w.try_find("issue-APP-18").is_none());
        assert_eq!(f.view.read(cx).calendar.selected, Some(day(21)));
        assert!(w.try_find("schedule-undo").is_none());
    });
}

fn escape_then_release(f: &Fixture, source: &'static str, cx: &mut TestAppContext) {
    f.run(cx, |w, cx| {
        let from = w.find(source).bounds().center();
        let position = w.find(day(23).num_days_from_ce()).bounds().center();
        let button = MouseButton::Left;
        for event in [
            MouseDownEvent {
                button,
                position: from,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            MouseMoveEvent {
                position,
                pressed_button: Some(button),
                ..Default::default()
            }
            .to_platform_input(),
        ] {
            w.dispatch_event(event, cx);
            w.render_frame(cx);
        }
        assert!(cx.has_active_drag());
        w.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: Some(button),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.render_frame(cx);
        assert_eq!(w.find("drag-date").label(), Some("2026. 12. 23.(수)"));
        let left = w.find(day(20).num_days_from_ce()).bounds().left_center();
        w.dispatch_event(
            MouseMoveEvent {
                position: left,
                pressed_button: Some(button),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.render_frame(cx);
        let preview = w.find("schedule-preview").bounds();
        assert!(preview.left() >= px(0.) && preview.right() < w.viewport_size().width);
        w.press("enter", cx);
        w.press("space", cx);
        w.press("tab", cx);
        w.focus(&f.view.read(cx).refresh_focus.clone(), cx);
        w.press("escape", cx);
        assert!(!cx.has_active_drag());
        w.dispatch_event(
            MouseUpEvent {
                button,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.render_frame(cx);
        assert!(w.try_find("day-panel").is_some());
    });
}

#[gpui_kit::test]
fn escape_then_release_and_drops_outside_calendar_never_write(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| w.drag_to("undated-APP-18", "month-heading", cx));
    escape_then_release(&f, "undated-APP-18", cx);
    cx.simulate_window_resize(f.handle, size(px(810.), px(720.)));
    f.run(cx, |w, cx| {
        assert_eq!(
            w.find("calendar-scroll").bounds().right(),
            w.find("day-panel").bounds().left()
        );
        w.drag_to("undated-APP-18", "day-empty", cx);
    });
    assert!(f.server.lock().unwrap().writes.is_empty());
}

#[gpui_kit::test]
fn read_only_requests_consent_without_sending_a_change(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::ReadOnly);
    f.run(cx, |w, cx| {
        w.drag_to("undated-APP-18", day(23).num_days_from_ce(), cx);
        assert!(!cx.has_active_drag());
        assert!(w.try_find("assign-APP-18").is_none());
        w.click("undated-search", cx);
        w.press("tab", cx);
        assert_eq!(w.find("undated-enable").focused(), Some(true));
        w.press("enter", cx);
        assert!(!f.view.read(cx).access.connected());
        w.click("cancel", cx);
    });
    assert!(f.server.lock().unwrap().writes.is_empty());
}

#[gpui_kit::test]
fn keyboard_assign_in_narrow_window_and_undo_respect_later_change(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    cx.simulate_window_resize(f.handle, size(px(760.), px(650.)));
    f.run(cx, |w, cx| {
        assert_eq!(
            w.find("calendar-scroll").bounds().right(),
            w.find("day-panel").bounds().left()
        );
        w.click("undated-search", cx);
        w.press("tab", cx);
        assert_eq!(w.find("assign-APP-18").focused(), Some(true));
        w.press("enter", cx);
    });
    f.server.lock().unwrap().due = Some("2026-12-28".into());
    f.run(cx, |w, cx| {
        assert_eq!(f.view.read(cx).board.on_day(day(21)).len(), 1);
        w.click("schedule-undo", cx);
    });
    f.run(cx, |w, cx| {
        assert!(w.try_find("schedule-undo").is_none());
        assert_eq!(f.view.read(cx).board.on_day(day(28)).len(), 1);
        assert_eq!(
            f.view.read(cx).schedule.feedback,
            Some(Err(EditError::Conflict))
        );
    });
    assert_eq!(f.server.lock().unwrap().writes.len(), 1);
}

#[gpui_kit::test]
fn uncertain_save_reads_back_once_and_does_not_resubmit(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.server.lock().unwrap().uncertain = true;
    f.run(cx, |w, cx| {
        w.click("assign-APP-18", cx);
        f.view
            .update(cx, |v, cx| v.assign("APP-18", day(21), w, cx));
    });
    f.run(cx, |w, cx| {
        assert_eq!(
            f.view.read(cx).schedule.feedback,
            Some(Err(EditError::Unconfirmed))
        );
        assert!(w.try_find("undated-APP-18").is_none());
        assert!(w.try_find("issue-APP-18").is_some());
        assert!(w.try_find("schedule-undo").is_none());
    });
    let db = f.server.lock().unwrap();
    assert_eq!(db.writes.len(), 1);
    assert_eq!(db.reads, 2);
}

#[gpui_kit::test]
fn search_filters_scroll_and_collapse_survive_day_changes(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| {
        // A long queue exercises virtualized row focus and both independent scroll offsets.
        f.view.update(cx, |v, cx| {
            let sample = v.schedule.rows[0].clone();
            for n in 19..=100 {
                let id = format!("APP-{n}");
                v.schedule.rows.push(mogu_core::Issue {
                    id: id.clone(),
                    identifier: id,
                    ..sample.clone()
                });
            }
            v.schedule.matched = None;
            cx.notify();
        });
        w.render_frame(cx);
        w.click("undated-search", cx);
        w.input("단축키", cx);
        assert!(w.try_find("undated-APP-18").is_some());
        let input = f.view.read(cx).schedule.search.clone().unwrap();
        assert_eq!(input.read(cx).value().as_ref(), "단축키");
        w.press("tab", cx);
        for _ in 0..18 {
            w.press("down", cx);
        }
        assert_eq!(w.find("assign-APP-36").focused(), Some(true));
        let scroll = f.view.read(cx).schedule.scroll.clone();
        let y = || scroll.0.borrow().base_handle.offset().y;
        let start = y();
        assert!(start < px(0.));
        w.click_at(
            day(24).num_days_from_ce(),
            gpui_kit::point(px(11.), px(11.)),
            cx,
        );
        assert_eq!(w.find("panel-date").label(), Some("2026. 12. 24.(목)"));
        assert!(w.try_find("list-APP-1").is_some());
        assert_eq!(y(), start);
        w.click("undated-toggle", cx);
        w.press("enter", cx);
        assert_eq!(y(), start);
        w.click("panel-next-day", cx);
        assert_eq!(w.find("panel-date").label(), Some("2026. 12. 25.(금)"));
        assert_eq!(y(), start);
        assert_eq!(input.read(cx).value().as_ref(), "단축키");
        for (query, expected) in [("app-18", true), ("xyz", false), ("ORBit", true)] {
            input.update(cx, |s, cx| s.set_value(query, w, cx));
            w.render_frame(cx);
            assert_eq!(w.try_find("undated-APP-18").is_some(), expected);
            if query == "xyz" || query == "app-18" {
                let summary = if expected {
                    "검색 결과 1건"
                } else {
                    "검색 결과 0건"
                };
                w.click("undated-toggle", cx);
                w.click("panel-next-day", cx);
                assert!(w.find("undated-toggle").label().unwrap().contains(summary));
                w.click("undated-toggle", cx);
                assert_eq!(input.read(cx).value().as_ref(), query);
            }
        }
        f.view.update(cx, |v, cx| {
            let mut filters = v.board.filters().clone();
            filters.projects.insert("unrelated".into());
            v.board.set_filters(filters);
            v.grid_changed(w, cx);
            cx.notify();
        });
        w.render_frame(cx);
        assert!(w.try_find("undated-empty").is_some());
        assert!(w.try_find("undated-APP-18").is_none());
        assert_eq!(f.server.lock().unwrap().reads, 1);
    });
}

#[gpui_kit::test]
fn manual_reload_error_retry_and_empty_success_are_distinct(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.server.lock().unwrap().fail_read = true;
    f.run(cx, |w, cx| w.click("refresh", cx));
    {
        let mut db = f.server.lock().unwrap();
        db.fail_read = false;
        db.due = Some("2026-12-19".into());
    }
    f.run(cx, |w, cx| {
        assert!(w.try_find("undated-error").is_some());
        assert!(w.try_find("undated-empty").is_none());
        w.click("undated-retry", cx);
    });
    f.run(cx, |w, _| {
        assert!(w.try_find("undated-empty").is_some());
        assert!(w.try_find("undated-error").is_none());
    });
    assert_eq!(f.server.lock().unwrap().reads, 3);
}

#[gpui_kit::test]
fn switching_sessions_discards_old_search_results_and_pending_save(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| {
        w.click("undated-search", cx);
        w.input("Orbit", cx);
        let original = f.view.read(cx).schedule.search.clone().unwrap();
        f.view.update(cx, |v, cx| {
            v.assign("APP-18", day(21), w, cx);
            assert!(v.schedule.saving_date("APP-18"));
            v.access.client = None;
            v.start_demo(w, cx);
            v.enter_day(day(22), crate::grid::PanelEntry::Day, None, w, cx);
        });
        w.render_frame(cx);
        let current = f.view.read(cx).schedule.search.as_ref().unwrap();
        assert_ne!(current.entity_id(), original.entity_id());
        assert!(current.read(cx).value().is_empty());
    });
    f.run(cx, |w, cx| {
        let v = f.view.read(cx);
        assert!(v.schedule.undo.is_none() && v.schedule.saving.is_none());
        assert!(v.board.on_day(day(21)).is_empty());
        assert!(w.try_find("schedule-notice").is_none());
        assert!(w.try_find("undated-APP-21").is_some());
    });
}

#[gpui_kit::test]
fn adjacent_date_and_existing_issue_rows_are_drop_targets(cx: &mut TestAppContext) {
    for (target, expected) in [
        ("issue-APP-1", day(24)),
        ("adjacent", Date::from_ymd_opt(2027, 1, 1).unwrap()),
    ] {
        let f = Fixture::new(cx, OAuthAccess::Issues);
        f.run(cx, |w, cx| {
            let dest = if target == "adjacent" {
                w.find(expected.num_days_from_ce())
            } else {
                w.find(target)
            };
            w.drag(
                w.find("undated-APP-18").bounds().center(),
                dest.bounds().center(),
                cx,
            );
        });
        f.run(cx, |_, cx| {
            assert_eq!(f.view.read(cx).board.on_day(expected).len(), 1);
            assert_eq!(f.view.read(cx).calendar.selected, Some(day(21)));
        });
    }
}

#[gpui_kit::test]
fn expired_list_or_save_drops_connection_but_issue_denial_preserves_it(cx: &mut TestAppContext) {
    for read in [true, false] {
        let f = Fixture::new(cx, OAuthAccess::Issues);
        f.server.lock().unwrap().check_error = Some(LoadError::Forbidden);
        f.run(cx, |w, cx| w.click("assign-APP-18", cx));
        f.run(cx, |w, cx| {
            assert!(f.view.read(cx).access.connected());
            f.server.lock().unwrap().check_error = Some(LoadError::Unauthorized);
            f.server.lock().unwrap().expired = true;
            w.click(if read { "refresh" } else { "assign-APP-18" }, cx);
        });
        f.run(cx, |_, cx| {
            let v = f.view.read(cx);
            assert!(v.access.client.is_none() && v.board.identity().is_none());
            assert!(v.schedule.search.is_none() && v.schedule.rows.is_empty());
            assert!(v.schedule.undo.is_none());
            assert!(f.server.lock().unwrap().writes.is_empty());
        });
    }
}

#[gpui_kit::test]
fn second_failure_names_the_previous_undo_target(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| w.click("assign-APP-18", cx));
    for err in [EditError::Rejected(LoadError::Network), EditError::Conflict] {
        f.run(cx, |w, cx| {
            f.view
                .update(cx, |v, cx| v.saved_due(Err(err), false, w, cx));
            w.render_frame(cx);
            let button = w.find("schedule-undo");
            let label = button.label().unwrap();
            assert!(label.contains("APP-18") && label.contains("2026. 12. 21.(월)"));
            assert!(w.find("schedule-target").bounds().right() <= button.bounds().left());
            w.click("schedule-target", cx);
            assert!(f.view.read(cx).schedule.saving.is_none());
        });
    }
    assert_eq!(f.server.lock().unwrap().writes.len(), 1);
}

#[gpui_kit::test]
fn closing_refreshes_on_reopen_and_wheel_returns_focus_to_the_calendar(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| {
        w.click("panel-close", cx);
        f.server.lock().unwrap().due = Some("2026-12-26".into());
        w.click(day(22).num_days_from_ce(), cx);
    });
    f.run(cx, |w, cx| {
        assert!(w.try_find("undated-empty").is_some());
        assert_eq!(f.server.lock().unwrap().reads, 2);
        w.click("undated-search", cx);
        w.scroll(
            "calendar-scroll",
            gpui_kit::ScrollDelta::Lines(gpui_kit::point(0., -1.)),
            cx,
        );
        let view = f.view.read(cx);
        assert!(view.grid.panel.is_none());
        assert!(view.day_focus.iter().any(|h| h.is_focused(w)));
    });
}

#[gpui_kit::test]
fn refresh_during_save_waits_and_reads_the_updated_queue_once(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| {
        f.view.update(cx, |v, cx| {
            v.assign("APP-18", day(21), w, cx);
            v.schedule.invalidate();
            v.sync_schedule(w, cx);
            assert!(v.schedule.saving_date("APP-18"));
            assert_eq!(f.server.lock().unwrap().reads, 1);
        });
    });
    let server = f.server.lock().unwrap();
    assert_eq!(server.reads, 2);
    assert_eq!(server.writes.len(), 1);
}

#[gpui_kit::test]
fn every_weekday_accepts_drops_in_small_and_default_windows(cx: &mut TestAppContext) {
    for (width, height) in [(640., 440.), (1050., 730.)] {
        let f = Fixture::new(cx, OAuthAccess::Issues);
        cx.simulate_window_resize(f.handle, size(px(width), px(height)));
        for n in 6..=12 {
            f.run(cx, |w, cx| {
                let target = w.find(day(n).num_days_from_ce()).bounds();
                let calendar = w.find("calendar-scroll").bounds();
                assert!(calendar.contains(&target.center()));
                assert!(target.left() >= calendar.left());
                assert!(target.right() <= w.find("day-panel").bounds().left());
                w.drag(
                    w.find("undated-APP-18").bounds().center(),
                    target.center(),
                    cx,
                );
            });
            f.run(cx, |w, cx| {
                assert_eq!(f.server.lock().unwrap().due, Some(day(n).to_string()));
                assert_eq!(f.view.read(cx).calendar.selected, Some(day(21)));
                w.click("schedule-undo", cx);
            });
        }
        assert_eq!(f.server.lock().unwrap().writes.len(), 14);
    }
}

#[gpui_kit::test]
fn saturday_drop_next_to_panel_divider_saves_once(cx: &mut TestAppContext) {
    for (width, height) in [(640., 440.), (1050., 730.)] {
        let f = Fixture::new(cx, OAuthAccess::Issues);
        cx.simulate_window_resize(f.handle, size(px(width), px(height)));
        f.run(cx, |w, cx| {
            let saturday = w.find(day(12).num_days_from_ce()).bounds();
            let mut target = saturday.center();
            target.x = w.find("day-panel").bounds().left() - px(2.);
            assert!(saturday.contains(&target));
            w.drag(w.find("undated-APP-18").bounds().center(), target, cx);
        });
        assert_eq!(f.server.lock().unwrap().writes, vec![json!("2026-12-12")]);
    }
}

#[gpui_kit::test]
fn schedule_notice_preserves_grid_and_undo_after_close(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    cx.simulate_window_resize(f.handle, size(px(640.), px(440.)));
    let mut before = None;
    f.run(cx, |w, cx| {
        f.view.update(cx, |v, cx| {
            v.grid.panel_width = Some(px(280.));
            cx.notify();
        });
        w.render_frame(cx);
        let panel = w.find("day-panel").bounds();
        assert_eq!(panel.size.width, px(280.));
        let date = w.find("panel-date").bounds();
        let mut right = date.right();
        for key in [
            "panel-previous-day",
            "panel-next-day",
            "panel-new",
            "panel-close",
        ] {
            let bounds = w.find(key).bounds();
            assert!(bounds.left() >= right && bounds.right() <= panel.right());
            assert_eq!(bounds.center().y, date.center().y);
            right = bounds.right();
        }
        before = Some(w.find("calendar-scroll").bounds());
        let button = w.find("assign-APP-18").bounds();
        w.click("undated-search", cx);
        w.press("tab", cx);
        assert_eq!(button, w.find("assign-APP-18").bounds());
        assert!(
            w.find("assign-APP-18")
                .label()
                .unwrap()
                .contains("12월 21일로 지정")
        );
        w.press("enter", cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(before, Some(w.find("calendar-scroll").bounds()));
        w.click("undated-toggle", cx);
        assert!(w.try_find("schedule-undo").is_some());
        w.click("panel-close", cx);
        assert!(w.try_find("day-panel").is_none());
        let closed = w.find("calendar-scroll").bounds();
        w.click("schedule-target", cx);
        assert!(f.view.read(cx).schedule.saving.is_none());
        assert!(w.try_find("day-panel").is_none());
        w.click("schedule-undo", cx);
        assert_eq!(w.find("calendar-scroll").bounds(), closed);
    });
    assert_eq!(
        f.server.lock().unwrap().writes,
        vec![json!("2026-12-21"), Value::Null]
    );
}

#[gpui_kit::test]
fn narrow_panel_keeps_new_issue_below_the_heading_in_both_languages(cx: &mut TestAppContext) {
    // Kit shares the locale across test threads.
    if std::env::var_os("MOGU_PANEL_LANG_TEST").is_none() {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .env("MOGU_PANEL_LANG_TEST", "1")
                .arg("narrow_panel_keeps_new_issue_below_the_heading_in_both_languages")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let f = Fixture::new(cx, OAuthAccess::Issues);
    for (language, label, date) in [
        ("ko", "새 이슈", "2027. 01. 01.(금)"),
        ("en", "New issue", "Fri, Jan 1, 2027"),
    ] {
        for height in [730., 440.] {
            cx.simulate_window_resize(f.handle, size(px(640.), px(height)));
            f.run(cx, |w, cx| {
                set_locale(language);
                f.view.update(cx, |v, cx| {
                    v.grid.panel_width = Some(px(280.));
                    v.enter_day(
                        Date::from_ymd_opt(2027, 1, 1).unwrap(),
                        crate::grid::PanelEntry::Day,
                        None,
                        w,
                        cx,
                    );
                });
                w.render_frame(cx);
                let panel = w.find("day-panel").bounds();
                assert_eq!(panel.size.width, px(280.));
                let heading = w.find("panel-date").bounds();
                assert_eq!(w.find("panel-date").label(), Some(date));
                assert_eq!(w.find("panel-new").label(), Some(label));
                let new = w.find("panel-new").bounds();
                let next = w.find("panel-next-day").bounds();
                let close = w.find("panel-close").bounds();
                assert_eq!(next.center().y, heading.center().y);
                assert!(heading.right() <= w.find("panel-previous-day").bounds().left());
                assert!(close.right() <= panel.right());
                if height == 730. {
                    assert!(new.top() >= close.bottom());
                    assert!(new.size.width > px(40.));
                } else {
                    assert_eq!(new.center().y, heading.center().y);
                    assert!(next.right() <= new.left() && new.right() <= close.left());
                }
            });
        }
    }
}
