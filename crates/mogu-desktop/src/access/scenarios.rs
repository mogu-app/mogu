//! Drive the real connection, GraphQL, refresh, filter and panel code together.
//! Only the OS, external opener and HTTP boundary are replaced.
use super::{Arc, Failure, LinearClient, LoadError, Step, StorageError};
use crate::credentials::{Key, Vault};
use crate::{Calendar, Date, MonthView, demo};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Entity, Task, TestAppContext, Window, WindowOptions, px, size,
};
use mogu_core::Named;
use mogu_platform::Preferences;
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
struct State {
    key: Option<Key>,
    reads: usize,
    blocked: Option<futures::channel::oneshot::Receiver<()>>,
    prefs: Preferences,
    fail_delete: bool,
    fail_page_two: bool,
    failure: Option<LoadError>,
    rescheduled: Option<Option<Date>>,
}

#[derive(Clone, Default)]
pub(super) struct Fixture(
    Arc<Mutex<State>>,
    Arc<std::sync::OnceLock<tempfile::TempDir>>,
);

impl Vault for Fixture {
    async fn read(&self) -> Result<Option<Key>, StorageError> {
        let mut state = self.0.lock().unwrap();
        state.reads += 1;
        Ok(state.key.clone())
    }

    async fn save(&self, key: &Key) -> Result<(), StorageError> {
        self.0.lock().unwrap().key = Some(key.clone());
        Ok(())
    }
}

fn named(row: &Named) -> Value {
    json!({"id": row.id, "name": row.name})
}

impl Fixture {
    pub(super) fn marker(&self) -> mogu_platform::DisconnectMarker {
        let dir = self.1.get_or_init(|| tempfile::tempdir().unwrap());
        mogu_platform::DisconnectMarker::in_directory(dir.path())
    }

    pub(super) fn remove(&self, cx: &App) -> Task<Result<(), StorageError>> {
        let mut state = self.0.lock().unwrap();
        if let Some(wait) = state.blocked.take() {
            return cx.background_spawn(async move {
                let _ = wait.await;
                Err(StorageError::Delete)
            });
        }
        if state.fail_delete {
            return Task::ready(Err(StorageError::Delete));
        }
        state.key = None;
        Task::ready(Ok(()))
    }

    pub(super) fn client(self, key: Key) -> LinearClient {
        LinearClient::offline(move |body| {
            let query = body["query"].as_str().unwrap();
            assert!(query.starts_with("query ") && !query.contains("mutation"));
            let mut identity = demo::identity();
            match key.as_str() {
                "fixture" => (),
                "other" => identity.viewer.id = "alex".into(),
                _ => return Err(LoadError::Unauthorized),
            }
            let mut data = json!({"viewer": named(&identity.viewer), "organization": named(&identity.workspace)});
            if query.starts_with("query Calendar(") {
                let state = self.0.lock().unwrap();
                if let Some(failure) = state.failure {
                    return Err(failure);
                }
                let vars = &body["variables"];
                let first = vars["first"].as_str().unwrap().parse::<Date>().unwrap();
                let last = vars["last"].as_str().unwrap().parse::<Date>().unwrap();
                let second = !vars["after"].is_null();
                if second {
                    assert_eq!(vars["after"], "page-two");
                    if state.fail_page_two {
                        return Err(LoadError::Network);
                    }
                }
                let mut rows: Vec<_> = demo::issues()
                    .into_iter()
                    .filter_map(|mut row| {
                        if row.id == "APP-1"
                            && let Some(date) = state.rescheduled
                        {
                            row.due_date = date?;
                        }
                        (first..=last).contains(&row.due_date).then(|| {
                            json!({
                                "id": row.id, "identifier": row.identifier, "title": row.title,
                                "dueDate": row.due_date.to_string(), "url": row.url,
                                "team": named(&row.team), "state": {"name": row.state},
                                "assignee": row.assignee.as_ref().map(named),
                                "project": row.project.as_ref().map(named)
                            })
                        })
                    })
                    .collect();
                let more = !second && rows.len() > 2;
                if second {
                    rows = rows.split_off(2);
                } else {
                    rows.truncate(2);
                }
                data["issues"] = json!({"nodes":rows, "pageInfo":{
                    "hasNextPage": more, "endCursor":more.then_some("page-two")
                }});
            } else {
                assert!(query.starts_with("query Identity "));
            }
            Ok(json!({"data": data}))
        })
    }
}

fn day(n: u32) -> Date {
    Date::from_ymd_opt(2026, 12, n).unwrap()
}

struct Session {
    handle: AnyWindowHandle,
    view: Entity<MonthView>,
}

impl Session {
    fn open(cx: &mut TestAppContext, fixture: &Fixture) -> Self {
        let store = fixture.clone();
        let (handle, view) = cx.update(|cx| {
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    let mut view = MonthView::new(day(24), window, cx);
                    view.access.fixture = store.clone();
                    view.local.prefs = store.0.lock().unwrap().prefs.clone();
                    view.local.use_test_writer(cx, move |prefs| {
                        store.0.lock().unwrap().prefs = prefs.clone();
                        true
                    });
                    view
                })
            })
            .unwrap()
        });
        cx.simulate_window_resize(handle, size(px(1400.), px(960.)));
        let app = Self { handle, view };
        app.run(cx, |view, w, cx| {
            view.update(cx, |v, cx| {
                v.apply_preferences(w, cx);
                v.authenticate(true, w, cx);
            });
        });
        app
    }

    fn run<T>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&Entity<MonthView>, &mut Window, &mut App) -> T,
    ) -> T {
        let value = cx
            .update_window(self.handle, |_, w, cx| {
                w.render_frame(cx);
                f(&self.view, w, cx)
            })
            .unwrap();
        cx.run_until_parked();
        value
    }

    fn enter(&self, cx: &mut TestAppContext, text: &'static str) {
        self.run(cx, |view, w, cx| {
            view.update(cx, |v, cx| {
                v.access
                    .key
                    .update(cx, |input, cx| input.set_value(text, w, cx))
            });
            w.render_frame(cx);
            w.click("continue", cx);
        });
    }

    fn december(&self, cx: &mut TestAppContext) {
        self.run(cx, |view, w, cx| {
            view.update(cx, |v, cx| {
                assert!(v.access.connected() && !v.demo);
                v.calendar = Calendar::new(day(24)).unwrap();
                v.refresh(w, cx);
            });
        });
    }

    fn count(&self, cx: &mut TestAppContext, n: usize) {
        self.run(cx, |view, _, cx| {
            let v = view.read(cx);
            assert!(!v.board.loading());
            assert_eq!(v.board.count(v.calendar.month), n);
        });
    }
}

fn start(cx: &mut TestAppContext) -> (Fixture, Session) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::set_locale("ko");
    });
    let device = Fixture::default();
    let app = Session::open(cx, &device);
    (device, app)
}

#[gpui_kit::test]
fn filter_write_failure_keeps_disconnect_pending_after_key_removal(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.enter(cx, "fixture");
    app.december(cx);
    app.run(cx, |_, w, cx| w.click("all", cx));
    assert!(
        device
            .0
            .lock()
            .unwrap()
            .prefs
            .filters(&demo::identity())
            .is_some()
    );
    app.run(cx, |view, w, cx| {
        view.update(cx, |v, cx| v.local.use_test_writer(cx, |_| false));
        w.click("account", cx);
        w.click("disconnect", cx);
        w.click("continue", cx);
    });
    app.run(cx, |view, w, cx| {
        assert!(view.read(cx).access.step == Step::DeleteFailed);
        assert!(device.0.lock().unwrap().key.is_none());
        assert!(device.marker().pending().unwrap());
        w.remove_window();
    });
    let next = Session::open(cx, &device);
    next.run(cx, |view, w, cx| {
        assert!(view.read(cx).access.step == Step::DeleteFailed);
        w.click("continue", cx);
    });
    assert!(
        device
            .0
            .lock()
            .unwrap()
            .prefs
            .filters(&demo::identity())
            .is_none()
    );
    assert!(!device.marker().pending().unwrap());
}

#[gpui_kit::test]
fn closing_during_delete_prevents_even_reading_the_previous_key(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.enter(cx, "fixture");
    let (release, wait) = futures::channel::oneshot::channel();
    device.0.lock().unwrap().blocked = Some(wait);
    app.run(cx, |view, w, cx| {
        w.click("account", cx);
        w.click("disconnect", cx);
        w.click("continue", cx);
        assert!(view.read(cx).access.step == Step::Deleting);
        assert!(device.marker().pending().unwrap());
        w.remove_window();
    });
    let reads = device.0.lock().unwrap().reads;
    let next = Session::open(cx, &device);
    next.run(cx, |view, _, cx| {
        let state = device.0.lock().unwrap();
        assert!(state.key.is_some() && state.reads == reads);
        let v = view.read(cx);
        assert!(v.access.step == Step::DeleteFailed && v.board.identity().is_none());
    });
    drop(release);
    next.run(cx, |_, w, cx| w.click("continue", cx));
    assert!(!device.marker().pending().unwrap());
    assert!(device.0.lock().unwrap().key.is_none());
}

#[gpui_kit::test]
fn reconnect_restores_scope_and_disconnect_clears_it(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.enter(cx, "invalid");
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert_eq!(
            v.access.error,
            Some(Failure::Linear(LoadError::Unauthorized))
        );
        assert!(v.access.key.read(cx).value().is_empty());
        assert!(v.board.identity().is_none());
        assert!(device.0.lock().unwrap().key.is_none());
    });
    app.enter(cx, "fixture");
    app.december(cx);
    app.count(cx, 3);
    app.run(cx, |view, w, cx| {
        assert_eq!(
            view.read(cx).board.identity().unwrap().workspace.name,
            "Mogu Demo"
        );
        w.click("all", cx);
    });
    app.count(cx, 5);
    app.run(cx, |_, w, _| w.remove_window());
    let app = Session::open(cx, &device);
    app.december(cx);
    app.count(cx, 5);
    device.0.lock().unwrap().fail_delete = true;
    app.run(cx, |_, w, cx| {
        w.click("account", cx);
        w.click("disconnect", cx);
        w.click("continue", cx);
    });
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        assert!(v.access.step == Step::DeleteFailed);
        assert!(v.board.identity().is_none() && v.board.issues().is_empty());
        assert!(v.access.client.is_none());
        w.remove_window();
    });
    // The previous key still exists. Relaunch must not read or submit it.
    let app = Session::open(cx, &device);
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        assert!(v.access.step == Step::DeleteFailed);
        assert!(v.board.identity().is_none() && v.board.issues().is_empty());
        device.0.lock().unwrap().fail_delete = false;
        w.click("continue", cx);
    });
    app.run(cx, |view, w, cx| {
        let saved = device.0.lock().unwrap();
        assert!(saved.key.is_none() && saved.prefs.filters(&demo::identity()).is_none());
        assert!(view.read(cx).access.step == Step::Form);
        w.remove_window();
    });
    let app = Session::open(cx, &device);
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.access.step == Step::Form && v.board.issues().is_empty());
        assert!(v.access.key.read(cx).value().is_empty());
    });
    app.enter(cx, "other");
    app.december(cx);
    app.count(cx, 1);
    app.run(cx, |view, _, cx| {
        assert!(view.read(cx).board.visible_issue("APP-3").is_some())
    });
}

#[gpui_kit::test]
fn grid_filters_and_original_share_the_same_snapshot(cx: &mut TestAppContext) {
    static OPENED: AtomicBool = AtomicBool::new(false);
    let (_device, app) = start(cx);
    app.enter(cx, "fixture");
    app.december(cx);
    let top = app.run(cx, |_, w, cx| {
        w.click("all", cx);
        w.find("calendar-scroll").bounds().origin.y
    });
    cx.simulate_window_resize(app.handle, size(px(1400.), top + px(34. + 121. * 5.)));
    app.run(cx, |view, w, cx| {
        let month = view.read(cx).calendar.month;
        assert!(w.try_find("issue-API-1").is_some() && w.try_find("issue-APP-1").is_some());
        assert_eq!(w.find("more-2026-12-24").label(), Some("+2개 더 보기"));
        w.click("more-2026-12-24", cx);
        for id in ["list-API-1", "list-APP-1", "list-APP-2", "list-APP-3"] {
            assert!(w.try_find(id).is_some());
        }
        w.click("list-APP-3", cx);
        assert_eq!(w.find("detail-state").label(), Some("Done"));
        w.click("panel-close", cx);
        w.click("filter-toggle", cx);
        w.click("filter-team", cx);
        w.click(("filter-option", 1usize), cx);
        w.click("filter-assignee", cx);
        w.click(("filter-option", 0usize), cx);
        assert_eq!(view.read(cx).board.count(month), 2);
        assert!(view.read(cx).board.visible_issue("APP-5").is_some());
        w.click("filter-project", cx);
        w.click(("filter-option", 0usize), cx);
        assert_eq!(view.read(cx).board.count(month), 1);
        assert!(view.read(cx).board.visible_issue("APP-1").is_some());
        w.click(("filter-option", 1usize), cx);
        assert_eq!(view.read(cx).board.count(month), 2);
        w.click("filter-done", cx);
        w.click("filter-reset", cx);
        assert_eq!(view.read(cx).board.count(month), 5);
        view.update(cx, |v, _| {
            v.grid.opener = Some(|url| {
                assert_eq!(url, "https://linear.app/demo/issue/API-2");
                OPENED.store(true, Ordering::SeqCst);
                true
            })
        });
        w.click("issue-API-2", cx);
        for id in ["detail-assignee", "detail-project"] {
            assert_eq!(w.find(id).label(), Some("미지정"));
        }
    });
    for width in [800., 1400.] {
        cx.simulate_window_resize(app.handle, size(px(width), px(800.)));
        app.run(cx, |_, w, _| {
            assert_eq!(w.find("issue-detail").label(), Some("API-2"))
        });
    }
    assert!(!OPENED.load(Ordering::SeqCst));
    app.run(cx, |_, w, cx| w.click("panel-source", cx));
    assert!(OPENED.swap(false, Ordering::SeqCst));
}

#[gpui_kit::test]
fn pagination_refresh_and_late_december_cannot_mix_months(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    device.0.lock().unwrap().fail_page_two = true;
    app.enter(cx, "fixture");
    app.december(cx);
    app.run(cx, |view, w, cx| {
        let board = &view.read(cx).board;
        assert!(board.issues().is_empty() && board.last_success().is_none());
        assert_eq!(board.error(), Some(LoadError::Network));
        device.0.lock().unwrap().fail_page_two = false;
        w.click("recover", cx);
    });
    app.run(cx, |_, w, cx| w.click("all", cx));
    app.count(cx, 5);
    device.0.lock().unwrap().rescheduled = Some(Some(day(25)));
    app.run(cx, |_, w, cx| w.click("refresh", cx));
    app.run(cx, |view, w, cx| {
        let board = &view.read(cx).board;
        assert_eq!(board.on_day(day(24)).len(), 3);
        assert_eq!(board.on_day(day(25)).len(), 1);
        assert_eq!(board.on_day(day(25))[0].id, "APP-1");
        device.0.lock().unwrap().rescheduled = Some(None);
        w.click("refresh", cx);
    });
    app.count(cx, 4);
    let delayed = app.run(cx, |view, w, cx| {
        assert!(view.read(cx).board.visible_issue("APP-1").is_none());
        let key = view.update(cx, |v, _| {
            v.board.request(v.calendar.month.range()).unwrap()
        });
        w.click("next", cx);
        key
    });
    app.count(cx, 1);
    app.run(cx, |view, w, cx| {
        view.update(cx, |v, cx| v.receive(delayed, Ok(demo::issues()), w, cx));
        let v = view.read(cx);
        assert_eq!(v.calendar.month.first(), day(31).succ_opt().unwrap());
        assert_eq!(v.board.count(v.calendar.month), 1);
        assert!(v.board.visible_issue("API-2").is_some());
        assert!(v.board.visible_issue("APP-5").is_some());
        device.0.lock().unwrap().failure = Some(LoadError::Network);
        w.click("refresh", cx);
    });
    app.run(cx, |view, w, cx| {
        assert_eq!(view.read(cx).board.error(), Some(LoadError::Network));
        assert!(w.try_find("issue-APP-5").is_some() && w.try_find("notice").is_some());
        device.0.lock().unwrap().failure = Some(LoadError::Unauthorized);
        w.click("recover", cx);
    });
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        assert!(v.access.step == Step::Form && v.board.issues().is_empty());
        assert!(w.try_find("issue-APP-5").is_none());
    });
}
