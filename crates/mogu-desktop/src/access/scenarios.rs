//! Drive the real connection, GraphQL, refresh, filter and panel code together.
//! Only the OS, external opener and HTTP boundary are replaced.
use super::oauth::GrantRequest::{self, InitialEdit, Upgrade};
use super::{Arc, Failure, LinearClient, LoadError, Step, StorageError};
use crate::credentials::{Key, Vault};
use crate::{Calendar, Date, MonthView, demo};
use gpui_kit::Focusable;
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
    slots: std::collections::HashMap<u64, Fixture>,
    workspace: Option<Named>,
    key: Option<Key>,
    reads: usize,
    grant: Option<mogu_linear::OAuthAccess>,
    oauth_opens: usize,
    authorizations: Vec<GrantRequest>,
    approval: Option<futures::channel::oneshot::Sender<mogu_oauth::Result<()>>>,
    oauth_delete_failed: bool,
    revoke_failed: bool,
    oauth_open_failed: bool,
    verify_failed: bool,
    identity_failed: bool,
    blocked: Option<futures::channel::oneshot::Receiver<()>>,
    prefs: Preferences,
    prefs_unreadable: bool,
    prefs_reads: usize,
    prefs_writes: usize,
    fail_delete: bool,
    fail_page_two: bool,
    failure: Option<LoadError>,
    rescheduled: Option<Option<Date>>,
}

#[derive(Clone, Default)]
pub(crate) struct Fixture(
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
    pub(crate) fn load_preferences(&self) -> std::io::Result<Preferences> {
        let mut state = self.0.lock().unwrap();
        state.prefs_reads += 1;
        if state.prefs_unreadable {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(state.prefs.clone())
    }

    pub(crate) fn save_preferences(&self, prefs: &Preferences) -> bool {
        let mut state = self.0.lock().unwrap();
        state.prefs_writes += 1;
        state.prefs = prefs.clone();
        true
    }

    pub(super) fn slot(&self, slot: u64) -> Self {
        if slot == 0 {
            return self.clone();
        }
        self.0
            .lock()
            .unwrap()
            .slots
            .entry(slot)
            .or_default()
            .clone()
    }

    pub(super) fn marker(&self) -> mogu_platform::DisconnectMarker {
        self.marker_for(0)
    }

    pub(super) fn marker_for(&self, slot: u64) -> mogu_platform::DisconnectMarker {
        let dir = self.1.get_or_init(|| tempfile::tempdir().unwrap());
        mogu_platform::DisconnectMarker::in_directory_for_slot(dir.path(), slot)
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
        self.respond(key, None)
    }

    fn respond(self, key: Key, grant: Option<mogu_linear::OAuthAccess>) -> LinearClient {
        let send = move |body: Value| {
            let query = body["query"].as_str().unwrap();
            assert!(query.starts_with("query ") && !query.contains("mutation"));
            let mut identity = demo::identity();
            if let Some(workspace) = self.0.lock().unwrap().workspace.clone() {
                identity.workspace = workspace;
            }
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
                                "team": named(&row.team), "state": {"id": row.state_id, "name": row.state},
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
            } else if query.starts_with("query Undated(") {
                data["issues"] =
                    json!({"nodes":[],"pageInfo":{"hasNextPage":false,"endCursor":null}});
            } else if query.starts_with("query Teams(") {
                data["teams"] = json!({"nodes":[],"pageInfo":{"hasNextPage":false}});
            } else {
                assert!(query.starts_with("query Identity "));
                if self.0.lock().unwrap().identity_failed {
                    return Err(LoadError::Network);
                }
            }
            Ok(json!({"data": data}))
        };
        if let Some(scope) = grant {
            LinearClient::offline_oauth(scope, send)
        } else {
            LinearClient::offline(send)
        }
    }

    pub(super) fn open(&self, id: &str) -> mogu_oauth::Result<(Self, bool)> {
        let mut state = self.0.lock().unwrap();
        state.oauth_opens += 1;
        if state.oauth_open_failed || (state.grant.is_some() && id != "Example123") {
            return Err(mogu_oauth::Error::Storage);
        }
        Ok((self.clone(), state.grant.is_some()))
    }

    pub(super) fn verify(&self, _: Self) -> Result<LinearClient, Failure> {
        if self.0.lock().unwrap().verify_failed {
            return Err(Failure::OAuth(mogu_oauth::Error::Network));
        }
        let grant = self.0.lock().unwrap().grant;
        Ok(self
            .clone()
            .respond(crate::credentials::parse_key("fixture").unwrap(), grant))
    }

    pub(super) fn remove_session(&self, _: Option<Self>) -> mogu_oauth::Result<bool> {
        let mut state = self.0.lock().unwrap();
        if state.oauth_delete_failed {
            return Err(mogu_oauth::Error::Storage);
        }
        Ok(state.grant.take().is_none() || !state.revoke_failed)
    }

    pub(super) fn authorize(
        &self,
        _: Self,
        expected: Option<mogu_oauth::Account>,
        request: super::oauth::GrantRequest,
    ) -> mogu_oauth::Result<super::oauth::Pending> {
        if let Some(expected) = expected {
            assert!(
                expected.workspace_id == demo::identity().workspace.id
                    && expected.user_id == demo::identity().viewer.id
            );
        }
        let (sender, wait) = futures::channel::oneshot::channel();
        let mut state = self.0.lock().unwrap();
        assert_eq!(request == GrantRequest::Upgrade, state.grant.is_some());
        state.approval = Some(sender);
        state.authorizations.push(request);
        let device = self.clone();
        let pending = self.clone();
        Ok(super::oauth::Pending {
            cancel: Box::new(move || {
                device.0.lock().unwrap().approval.take();
            }),
            finish: Box::pin(async move {
                wait.await.map_err(|_| mogu_oauth::Error::Cancelled)??;
                pending.0.lock().unwrap().grant = Some(mogu_linear::OAuthAccess::Issues);
                Ok(())
            }),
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
                    view.access.fixture = store;
                    view
                })
            })
            .unwrap()
        });
        cx.simulate_window_resize(handle, size(px(1400.), px(960.)));
        let app = Self { handle, view };
        app.run(cx, |view, w, cx| {
            view.update(cx, |v, cx| v.restore(w, cx));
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
            if w.try_find("advanced").is_some() {
                w.click("advanced", cx);
                w.click("personal", cx);
            }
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
    with_device(cx, Fixture::default())
}

fn legacy_read(cx: &mut TestAppContext) -> (Fixture, Session) {
    let device = Fixture::default();
    {
        let mut state = device.0.lock().unwrap();
        state.prefs.set_oauth_client_id("Example123");
        state.grant = Some(mogu_linear::OAuthAccess::ReadOnly);
    }
    let (device, app) = with_device(cx, device);
    app.run(cx, |view, _, cx| {
        assert!(!view.read(cx).access.client.as_ref().unwrap().can_edit());
        assert!(device.0.lock().unwrap().authorizations.is_empty());
    });
    (device, app)
}

fn with_device(cx: &mut TestAppContext, device: Fixture) -> (Fixture, Session) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::set_locale("ko");
    });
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
        for _ in 0..3 {
            w.press("down", cx);
        }
        assert_eq!(w.find("list-APP-3").focused(), Some(true));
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
        assert_eq!(w.find("mine").selected(), Some(true));
        assert_eq!(view.read(cx).board.count(month), 3);
        w.click("all", cx);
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

impl Session {
    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        self.run(cx, |_, w, cx| w.click(id, cx));
    }

    fn input_id(&self, cx: &mut TestAppContext, id: &'static str) {
        self.run(cx, |view, w, cx| {
            view.read(cx)
                .access
                .id
                .clone()
                .update(cx, |field, cx| field.set_value(id, w, cx));
            w.click("continue", cx);
        });
    }

    fn replace_id(&self, cx: &mut TestAppContext, value: &str, chunk: usize) {
        use gpui_kit::EntityInputHandler;
        self.run(cx, |view, w, cx| {
            let input = view.read(cx).access.id.clone();
            input.update(cx, |field, cx| {
                field.set_value("Previous", w, cx);
                field.select_all(w, cx);
                for start in (0..value.len()).step_by(chunk) {
                    field.replace_text_in_range(None, &value[start..start + chunk], w, cx);
                }
                assert_eq!(field.value().as_ref(), value);
            });
        });
        self.click(cx, "continue");
    }
}

impl Fixture {
    fn answer(&self, cx: &mut TestAppContext, result: mogu_oauth::Result<()>) {
        self.0
            .lock()
            .unwrap()
            .approval
            .take()
            .unwrap()
            .send(result)
            .unwrap();
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn full_length_client_id_reaches_edit_consent_by_typing_or_paste(cx: &mut TestAppContext) {
    let id = "0123456789abcdef0123456789ABCDEF";
    for chunk in [1, id.len()] {
        let (device, app) = start(cx);
        app.click(cx, "continue");
        app.replace_id(cx, id, chunk);
        app.run(cx, |view, _, cx| {
            assert!(view.read(cx).access.step == Step::Waiting);
            let state = device.0.lock().unwrap();
            assert_eq!(state.prefs.oauth_client_id(), Some(id));
            assert_eq!(state.authorizations, [InitialEdit]);
        });
        app.click(cx, "cancel");
        app.run(cx, |_, w, _| w.remove_window());
    }
}

#[gpui_kit::test]
fn invalid_client_id_never_submits_an_earlier_value_or_prefix(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.click(cx, "continue");
    for invalid in [
        "z123456789abcdef0123456789ABCDEF",
        "0123456789abcdef0123456789ABCDEF0",
        "0123456789abcdef012345678",
        "lin_api_fake",
    ] {
        for chunk in [1, invalid.len()] {
            app.replace_id(cx, invalid, chunk);
            app.run(cx, |view, _, cx| {
                let access = &view.read(cx).access;
                assert_eq!(
                    access.error,
                    Some(Failure::OAuth(mogu_oauth::Error::ClientId))
                );
                assert!(access.id.read(cx).value().is_empty());
                let state = device.0.lock().unwrap();
                assert!(state.prefs.oauth_client_id().is_none());
                assert!(state.authorizations.is_empty());
            });
        }
    }
}

#[gpui_kit::test]
fn browser_retry_requests_editing_after_cancel_and_timeout(cx: &mut TestAppContext) {
    use mogu_oauth::Error;
    let (device, app) = start(cx);
    app.click(cx, "continue");
    for invalid in ["lin_api_fake", "clientSecret", "lin_oauth_fake"] {
        app.input_id(cx, invalid);
        app.run(cx, |view, _, cx| {
            assert_eq!(
                view.read(cx).access.error,
                Some(Failure::OAuth(Error::ClientId))
            );
            assert!(device.0.lock().unwrap().prefs.oauth_client_id().is_none());
        });
    }
    app.input_id(cx, "Example123");
    app.run(cx, |view, w, cx| {
        assert!(view.read(cx).access.step == Step::Waiting);
        assert!(w.try_find("continue").is_none());
        view.update(cx, |v, cx| v.start_browser(w, cx));
    });
    assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit]);
    app.click(cx, "cancel");
    app.run(cx, |view, _, cx| {
        assert_eq!(
            view.read(cx).access.error,
            Some(Failure::OAuth(Error::Cancelled))
        )
    });
    app.click(cx, "continue");
    device.answer(cx, Err(Error::Timeout));
    app.click(cx, "continue");
    device.answer(cx, Ok(()));
    assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit; 3]);
    app.run(cx, |view, _, cx| {
        assert!(view.read(cx).access.client.as_ref().unwrap().can_edit())
    });
}

#[gpui_kit::test]
fn legacy_upgrade_only_replaces_the_session_after_approval(cx: &mut TestAppContext) {
    use mogu_oauth::Error;
    let (device, app) = legacy_read(cx);
    app.december(cx);
    app.click(cx, "all");
    app.click(cx, "account");
    app.click(cx, "enable-edit");
    app.click(cx, "continue");
    device.answer(cx, Err(Error::Denied));
    app.run(cx, |view, _, cx| assert!(view.read(cx).access.connected()));
    app.count(cx, 5);
    for error in [
        Error::AccountMismatch,
        Error::Storage,
        Error::InvalidResponse,
    ] {
        app.click(cx, "account");
        app.click(cx, "enable-edit");
        app.click(cx, "continue");
        device.answer(cx, Err(error));
        app.run(cx, |view, _, cx| {
            let access = &view.read(cx).access;
            assert_eq!(access.error, Some(Failure::OAuth(error)));
            assert!(!access.client.as_ref().unwrap().can_edit());
        });
        app.click(cx, "cancel");
        app.count(cx, 5);
    }
    let old = app.run(cx, |view, w, cx| {
        let old = view.update(cx, |v, _| {
            v.board.request(v.calendar.month.range()).unwrap()
        });
        w.click("account", cx);
        w.click("enable-edit", cx);
        w.click("continue", cx);
        old
    });
    device.answer(cx, Ok(()));
    app.run(cx, |view, w, cx| {
        view.update(cx, |v, cx| {
            v.receive(old, Err(LoadError::Unauthorized), w, cx)
        });
        let v = view.read(cx);
        assert!(v.access.connected() && v.access.client.as_ref().unwrap().can_edit());
        assert_eq!(v.calendar.month.first(), day(1));
    });
    app.count(cx, 5);
}

#[gpui_kit::test]
fn initial_connection_never_adopts_another_instances_grant(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.click(cx, "advanced");
    device.0.lock().unwrap().grant = Some(mogu_linear::OAuthAccess::Issues);
    app.input_id(cx, "Example123");
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.access.client.is_none());
        assert_eq!(
            v.access.error,
            Some(Failure::OAuth(mogu_oauth::Error::AlreadyConnected))
        );
        assert!(v.local.prefs.oauth_client_id().is_none());
    });
    let state = device.0.lock().unwrap();
    assert!(state.authorizations.is_empty());
    assert!(matches!(
        state.grant,
        Some(mogu_linear::OAuthAccess::Issues)
    ));
}

#[gpui_kit::test]
fn configured_login_has_one_edit_action_and_no_scope_choice(cx: &mut TestAppContext) {
    let device = Fixture::default();
    device
        .0
        .lock()
        .unwrap()
        .prefs
        .set_oauth_client_id("Example123");
    let (device, app) = with_device(cx, device);
    app.run(cx, |_, w, cx| {
        assert!(w.try_find("scope-read").is_none() && w.try_find("scope-edit").is_none());
        assert!(w.try_find("personal").is_none());
        assert!(collapsed_scope_summary(w).contains("편집"));
        assert!(device.0.lock().unwrap().authorizations.is_empty());
        w.click("continue", cx);
    });
    assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit]);
    device.answer(cx, Ok(()));
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.access.connected() && v.access.client.as_ref().unwrap().can_edit());
    });
    app.click(cx, "account");
    app.run(cx, |_, w, _| assert!(w.try_find("enable-edit").is_none()));
    app.click(cx, "disconnect");
    app.click(cx, "continue");
    app.run(cx, |_, w, _| assert!(w.try_find("scope-read").is_none()));
}

#[gpui_kit::test]
fn scope_info_never_starts_authorization_or_survives_a_screen_change(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.run(cx, |_, w, cx| {
        w.click("scope-info", cx);
        assert_edit_disclosure(w.find("scope-details").label().unwrap(), "ko");
        w.click("scope-info", cx);
        assert!(w.try_find("scope-details").is_none());
        w.click("scope-info", cx);
        w.click("advanced", cx);
        assert!(w.try_find("scope-details").is_none());
        w.click("personal", cx);
        assert!(w.try_find("scope-info").is_none());
        w.click("cancel", cx);
        assert!(w.try_find("personal").is_none());
        assert!(w.try_find("scope-details").is_none());
    });
    assert!(device.0.lock().unwrap().authorizations.is_empty());
}

#[gpui_kit::test]
fn initial_denial_never_falls_back_to_read_or_retries_automatically(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.click(cx, "continue");
    app.input_id(cx, "Example123");
    device.answer(cx, Err(mogu_oauth::Error::Denied));
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        assert!(v.access.step == Step::Form && v.access.client.is_none());
        assert!(w.try_find("scope-read").is_none());
        assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit]);
    });
    app.click(cx, "continue");
    device.answer(cx, Ok(()));
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.access.connected() && v.access.client.as_ref().unwrap().can_edit());
        assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit; 2]);
    });
}

#[gpui_kit::test]
fn personal_upgrade_requires_one_approval_and_disconnect_removes_both(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.enter(cx, "fixture");
    app.click(cx, "account");
    app.click(cx, "enable-edit");
    app.click(cx, "continue");
    app.input_id(cx, "Example123");
    device.answer(cx, Ok(()));
    assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit]);
    app.run(cx, |view, _, cx| assert!(view.read(cx).access.connected()));
    app.run(cx, |_, w, _| w.remove_window());
    let reads = device.0.lock().unwrap().reads;
    let app = Session::open(cx, &device);
    assert_eq!(device.0.lock().unwrap().reads, reads);
    let client = app.run(cx, |view, _, cx| {
        view.read(cx).access.client.clone().unwrap()
    });
    assert!(client.can_edit());
    device.0.lock().unwrap().oauth_delete_failed = true;
    app.click(cx, "account");
    app.click(cx, "disconnect");
    app.click(cx, "continue");
    assert!(!client.can_edit() && device.marker().pending().unwrap());
    device.0.lock().unwrap().oauth_delete_failed = false;
    app.click(cx, "continue");
    assert!(!device.marker().pending().unwrap());
    app.run(cx, |_, w, _| w.remove_window());
    let next = Session::open(cx, &device);
    next.run(cx, |view, _, cx| {
        assert!(view.read(cx).access.step == Step::Form)
    });
    let state = device.0.lock().unwrap();
    assert!(state.key.is_none() && state.grant.is_none());
}

fn assert_edit_disclosure(message: &str, language: &str) {
    let required = if language == "ko" {
        ["첨부", "업로드", "구독·해제", "수정", "read,issues:create"]
    } else {
        [
            "attachments",
            "uploads",
            "unsubscribing",
            "updating issues",
            "read,issues:create",
        ]
    };
    for word in required {
        assert!(message.contains(word), "missing {word} in {message}");
    }
}

fn collapsed_scope_summary(w: &Window) -> String {
    assert!(w.try_find("scope-details").is_none());
    let summary = w.find("scope-description").label().unwrap().to_lowercase();
    assert!(!summary.trim().is_empty());
    assert!(!summary.contains("issues:create"));
    assert!(
        !summary
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == "read")
    );
    summary
}

fn check_read_only_disconnect(w: &mut Window, cx: &mut App, language: &str) {
    w.click("account", cx);
    w.press("shift-tab", cx);
    w.render_frame(cx);
    assert_eq!(w.find("disconnect").focused(), Some(true));
    let read = if language == "ko" {
        "조회 전용"
    } else {
        "Read only"
    };
    let permission = w.find("settings-permission");
    assert_eq!(permission.label(), Some(read));
    assert!(permission.bounds().right() <= w.find("enable-edit").bounds().left());
    w.press("enter", cx);
    w.render_frame(cx);
    assert_eq!(w.find("cancel").focused(), Some(true));
    assert!(w.try_find("enable-edit").is_none());
    let area = w.find("settings-scroll").bounds();
    let target = w.find("disconnect-target").bounds();
    let cancel = w.find("cancel").bounds();
    let confirm = w.find("continue").bounds();
    let copy = w.find("access-copy");
    assert!(copy.label().unwrap().contains(if language == "ko" {
        "이 기기"
    } else {
        "this device"
    }));
    assert!(target.right() <= cancel.left() && cancel.right() <= confirm.left());
    assert!(target.top() < confirm.bottom() && target.bottom() > confirm.top());
    assert!(copy.bounds().top() >= confirm.bottom());
    for item in [target, cancel, confirm, copy.bounds()] {
        assert!(item.left() >= area.left() && item.right() <= area.right());
        assert!(
            item.top() >= area.top() && item.bottom() <= area.bottom(),
            "{item:?} in {area:?}"
        );
    }
    w.press("tab", cx);
    assert_eq!(w.find("continue").focused(), Some(true));
    w.press("escape", cx);
    assert_eq!(w.find("disconnect").focused(), Some(true));
    w.press("escape", cx);
}

#[gpui_kit::test]
fn oauth_layout_and_scope_across_languages_and_modes(cx: &mut TestAppContext) {
    if std::env::var_os("MOGU_OAUTH_LAYOUT_TEST").is_none() {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .env("MOGU_OAUTH_LAYOUT_TEST", "1")
                .arg("oauth_layout_and_scope_across_languages_and_modes")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let (device, app) = start(cx);
    app.run(cx, |_, w, _| w.activate_window());
    for language in ["ko", "en"] {
        for mode in ["light", "dark"] {
            for (width, height, scale) in [(640., 440., 2.), (1050., 730., 1.5)] {
                cx.simulate_window_resize(app.handle, size(px(width), px(height)));
                cx.simulate_window_scale_factor_change(app.handle, scale);
                app.run(cx, |view, w, cx| {
                    view.update(cx, |v, cx| {
                        v.local.prefs.mode = mode.into();
                        v.local.prefs.language = language.into();
                        v.apply_preferences(w, cx);
                        cx.notify();
                    });
                    w.render_frame(cx);
                    assert_eq!(w.try_find("preview").is_some(), width > 900.);
                    assert!(
                        w.try_find("scope-read").is_none() && w.try_find("scope-edit").is_none()
                    );
                    assert!(w.try_find("personal").is_none());
                    let edit_summary = collapsed_scope_summary(w);
                    assert!(edit_summary.contains(if language == "ko" {
                        "편집"
                    } else {
                        "edit"
                    }));
                    w.focus(&view.read(cx).access.scope_info.clone(), cx);
                    let button = w.find("continue").bounds();
                    assert!(button.origin.y >= px(0.) && button.bottom() <= px(height));
                    let info = w.find("scope-info").bounds();
                    w.press("space", cx);
                    assert_edit_disclosure(w.find("scope-details").label().unwrap(), language);
                    assert_eq!(info, w.find("scope-info").bounds());
                    w.press("tab", cx);
                    w.render_frame(cx);
                    assert_eq!(w.find("continue").focused(), Some(true));
                    let submit = w.find("continue").bounds();
                    assert!(
                        submit.origin.y >= px(0.) && submit.bottom() <= px(height),
                        "{language} {width} {mode}: {submit:?}, offset {:?} max {:?}",
                        view.read(cx).access.scroll.offset(),
                        view.read(cx).access.scroll.max_offset()
                    );
                    w.press("escape", cx);
                    assert_eq!(collapsed_scope_summary(w), edit_summary);
                    assert_eq!(
                        w.find("access-heading").label(),
                        Some(if language == "ko" {
                            "마감일을 한눈에"
                        } else {
                            "Deadlines at a glance"
                        })
                    );
                });
            }
        }
    }
    assert!(device.0.lock().unwrap().authorizations.is_empty());
    cx.simulate_window_resize(app.handle, size(px(640.), px(440.)));
    cx.simulate_window_scale_factor_change(app.handle, 2.);
    app.click(cx, "advanced");
    app.run(cx, |_, w, cx| {
        let button = w.find("continue").bounds();
        assert!(button.origin.y >= px(0.) && button.bottom() <= px(440.));
        w.click("scope-info", cx);
    });
    app.run(cx, |_, w, cx| {
        assert_eq!(w.find("scope-info").focused(), Some(true));
        w.press("tab", cx);
    });
    app.run(cx, |view, w, cx| {
        assert!(view.read(cx).access.id.focus_handle(cx).is_focused(w));
        w.render_frame(cx);
        let input = w.find("client-id-field").bounds();
        assert!(
            input.origin.y >= px(0.) && input.bottom() <= px(440.),
            "input {input:?} offset {:?} max {:?}",
            view.read(cx).access.scroll.offset(),
            view.read(cx).access.scroll.max_offset()
        );
        w.press("escape", cx);
    });
    app.input_id(cx, "Example123");
    device.answer(cx, Ok(()));
    assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit]);
    app.run(cx, |_, w, _| w.remove_window());
    let (device, app) = legacy_read(cx);
    app.run(cx, |_, w, _| w.activate_window());
    cx.simulate_window_resize(app.handle, size(px(640.), px(440.)));
    cx.simulate_window_scale_factor_change(app.handle, 2.);
    for language in ["en", "ko"] {
        for mode in ["light", "dark"] {
            app.run(cx, |view, w, cx| {
                view.update(cx, |v, cx| {
                    v.local.prefs.mode = mode.into();
                    v.local.prefs.language = language.into();
                    v.apply_preferences(w, cx);
                    v.request_edit_access(w, cx);
                });
                w.render_frame(cx);
                assert!(
                    !w.find("access-copy")
                        .label()
                        .unwrap()
                        .contains("issues:create")
                );
                assert!(!collapsed_scope_summary(w).is_empty());
                assert_eq!(w.find("cancel").focused(), Some(true));
                w.click("scope-info", cx);
                assert_edit_disclosure(w.find("scope-details").label().unwrap(), language);
                w.press("escape", cx);
                assert!(w.try_find("scope-details").is_none());
                assert_eq!(w.find("scope-info").focused(), Some(true));
                assert!(view.read(cx).access.step == Step::Consent);
                w.press("escape", cx);
                assert!(view.read(cx).access.connected());
                view.update(cx, |v, cx| v.request_edit_access(w, cx));
                w.render_frame(cx);
                w.click("scope-info", cx);
            });
            app.run(cx, |_, w, cx| {
                w.press("tab", cx);
            });
            app.run(cx, |view, w, cx| {
                assert_eq!(w.find("continue").focused(), Some(true));
                assert!(
                    w.find("continue").bounds().bottom() <= px(440.),
                    "approval {:?} scroll {:?} max {:?}",
                    w.find("continue").bounds(),
                    view.read(cx).access.scroll.offset(),
                    view.read(cx).access.scroll.max_offset()
                );
                w.click("cancel", cx);
                assert!(view.read(cx).access.connected());
                assert!(!view.read(cx).access.browser.scope_details);
                check_read_only_disconnect(w, cx, language);
                assert!(view.read(cx).access.connected());
            });
        }
    }
    assert!(device.0.lock().unwrap().authorizations.is_empty());
}

#[gpui_kit::test]
fn storage_failure_does_not_open_browser_or_restore_a_different_account(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.run(cx, |view, w, cx| {
        view.update(cx, |v, cx| v.local.use_test_writer(cx, |_| false));
        w.click("advanced", cx);
    });
    app.input_id(cx, "Example123");
    app.run(cx, |view, w, cx| {
        assert_eq!(
            view.read(cx).access.error,
            Some(Failure::OAuth(mogu_oauth::Error::Storage))
        );
        assert!(device.0.lock().unwrap().authorizations.is_empty());
        w.remove_window();
    });
    let reads = {
        let mut state = device.0.lock().unwrap();
        state.key = crate::credentials::parse_key("other");
        state.prefs.set_oauth_client_id("Example123");
        state.oauth_open_failed = true;
        state.reads
    };
    let next = Session::open(cx, &device);
    next.run(cx, |view, w, cx| {
        assert!(view.read(cx).access.browser.blocked);
        assert!(w.try_find("personal").is_none());
        assert_eq!(device.0.lock().unwrap().reads, reads);
    });
}

#[gpui_kit::test]
fn retry_empty_oauth_store_restores_a_key_or_waits_for_connect(cx: &mut TestAppContext) {
    for has_key in [false, true] {
        let device = Fixture::default();
        {
            let mut state = device.0.lock().unwrap();
            state.prefs.set_oauth_client_id("Example123");
            state.oauth_open_failed = true;
            if has_key {
                state.key = crate::credentials::parse_key("fixture");
            }
        }
        let (device, app) = with_device(cx, device);
        device.0.lock().unwrap().oauth_open_failed = false;
        app.click(cx, "continue");
        assert!(device.0.lock().unwrap().authorizations.is_empty());
        app.run(cx, |view, w, cx| {
            let access = &view.read(cx).access;
            if has_key {
                assert!(access.connected() && !access.client.as_ref().unwrap().can_edit());
            } else {
                assert!(access.step == Step::Form && w.try_find("scope-info").is_some());
                w.click("continue", cx);
            }
        });
        if !has_key {
            assert_eq!(device.0.lock().unwrap().authorizations, [InitialEdit]);
            app.click(cx, "cancel");
        }
        app.run(cx, |_, w, _| w.remove_window());
    }
}

#[gpui_kit::test]
fn missing_client_id_blocks_cross_account_restore_and_removes_hidden_grant(
    cx: &mut TestAppContext,
) {
    let (device, app) = start(cx);
    app.enter(cx, "other");
    app.run(cx, |_, w, _| w.remove_window());
    let reads = {
        let mut state = device.0.lock().unwrap();
        state.grant = Some(mogu_linear::OAuthAccess::Issues);
        state.oauth_delete_failed = true;
        state.reads
    };
    let app = Session::open(cx, &device);
    app.run(cx, |view, w, cx| {
        assert_eq!(device.0.lock().unwrap().reads, reads);
        assert!(view.read(cx).access.client.is_none());
        assert!(w.try_find("personal").is_none());
        w.click("remove-key", cx);
        w.click("continue", cx);
    });
    assert!(device.marker().pending().unwrap());
    app.run(cx, |_, w, _| w.remove_window());
    let retry = Session::open(cx, &device);
    device.0.lock().unwrap().oauth_delete_failed = false;
    retry.click(cx, "continue");
    assert!(!device.marker().pending().unwrap());
    assert!(device.0.lock().unwrap().grant.is_none());
    retry.click(cx, "advanced");
    retry.input_id(cx, "Example123");
    retry.run(cx, |view, w, cx| {
        assert!(view.read(cx).access.step == Step::Waiting);
        w.click("cancel", cx);
    });
}

#[gpui_kit::test]
fn failed_revocation_warning_survives_local_deletion_retry(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.click(cx, "advanced");
    app.input_id(cx, "Example123");
    device.answer(cx, Ok(()));
    {
        let mut state = device.0.lock().unwrap();
        state.revoke_failed = true;
        state.fail_delete = true;
    }
    app.click(cx, "account");
    app.click(cx, "disconnect");
    app.click(cx, "continue");
    assert!(device.marker().pending().unwrap());
    assert!(device.0.lock().unwrap().grant.is_none());
    device.0.lock().unwrap().fail_delete = false;
    app.click(cx, "continue");
    app.run(cx, |view, _, cx| {
        assert!(view.read(cx).access.step == Step::Form);
        assert!(view.read(cx).access.browser.remote_warning);
    });
    assert!(!device.marker().pending().unwrap());
}

#[gpui_kit::test]
fn personal_disconnect_checks_oauth_even_without_a_known_session(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.enter(cx, "fixture");
    device.0.lock().unwrap().grant = Some(mogu_linear::OAuthAccess::ReadOnly);
    app.click(cx, "account");
    app.click(cx, "disconnect");
    app.click(cx, "continue");
    assert!(device.0.lock().unwrap().grant.is_none());
    assert!(!device.marker().pending().unwrap());
}

#[gpui_kit::test]
fn saved_edit_grant_retries_verification_without_reusing_read_client(cx: &mut TestAppContext) {
    let (device, app) = legacy_read(cx);
    app.december(cx);
    app.click(cx, "all");
    let late = app.run(cx, |view, w, cx| {
        let late = view.update(cx, |v, _| {
            v.board.request(v.calendar.month.range()).unwrap()
        });
        w.click("account", cx);
        w.click("enable-edit", cx);
        w.click("continue", cx);
        late
    });
    device.0.lock().unwrap().verify_failed = true;
    device.answer(cx, Ok(()));
    app.run(cx, |view, w, cx| {
        view.update(cx, |v, cx| {
            v.receive(late, Err(LoadError::Unauthorized), w, cx)
        });
        assert!(view.read(cx).access.client.is_none());
        assert!(w.try_find("cancel").is_none());
        w.press("escape", cx);
        assert!(!view.read(cx).access.connected());
        w.click("remove-key", cx);
        w.click("cancel", cx);
    });
    {
        let mut state = device.0.lock().unwrap();
        state.verify_failed = false;
        state.identity_failed = true;
    }
    app.click(cx, "continue");
    app.run(cx, |view, _, cx| {
        assert!(view.read(cx).access.client.is_none());
        assert_eq!(
            view.read(cx).access.error,
            Some(Failure::Linear(LoadError::Network))
        );
    });
    device.0.lock().unwrap().identity_failed = false;
    app.click(cx, "continue");
    app.count(cx, 5);
    app.click(cx, "next");
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.access.connected() && v.access.client.as_ref().unwrap().can_edit());
        assert_eq!(v.calendar.month.first(), day(31).succ_opt().unwrap());
        assert_eq!(device.0.lock().unwrap().authorizations, [Upgrade]);
    });
}

#[gpui_kit::test]
fn edit_cancel_keeps_read_but_committed_grant_can_be_removed_after_identity_failure(
    cx: &mut TestAppContext,
) {
    let (device, app) = legacy_read(cx);
    let read = app.run(cx, |view, _, cx| {
        view.read(cx).access.client.clone().unwrap()
    });
    app.click(cx, "account");
    app.click(cx, "enable-edit");
    app.click(cx, "continue");
    app.click(cx, "cancel");
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.access.connected() && Arc::ptr_eq(&read, v.access.client.as_ref().unwrap()));
    });
    app.click(cx, "account");
    app.click(cx, "enable-edit");
    app.click(cx, "continue");
    device.0.lock().unwrap().identity_failed = true;
    device.answer(cx, Ok(()));
    app.click(cx, "remove-key");
    app.click(cx, "continue");
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.access.step == Step::Form && v.access.client.is_none());
        assert!(v.board.identity().is_none());
        assert!(device.0.lock().unwrap().grant.is_none());
        assert!(!device.marker().pending().unwrap());
    });
}

#[gpui_kit::test]
fn calendar_edit_entry_points_require_consent_and_a_fresh_action(cx: &mut TestAppContext) {
    use gpui_kit::{ScrollDelta, point};
    use mogu_calendar::Datelike;
    let (device, app) = legacy_read(cx);
    app.december(cx);
    let add = |w: &mut Window, cx: &mut App| {
        w.hover(day(8).num_days_from_ce(), cx);
        w.click("add-2026-12-08", cx);
    };
    app.run(cx, |view, w, cx| {
        add(w, cx);
        assert!(view.read(cx).access.step == Step::Consent);
        assert!(w.try_find("composer").is_none());
        w.click("cancel", cx);
        w.click(day(8).num_days_from_ce(), cx);
        w.click("panel-new", cx);
        assert!(view.read(cx).access.step == Step::Consent);
        assert!(w.try_find("composer").is_none());
        w.click("cancel", cx);
        w.click("issue-API-1", cx);
        w.click("panel-state", cx);
        assert!(view.read(cx).access.step == Step::Consent);
        w.click("continue", cx);
    });
    device.answer(cx, Err(mogu_oauth::Error::Denied));
    app.run(cx, |view, w, cx| {
        assert!(!view.read(cx).access.client.as_ref().unwrap().can_edit());
        assert!(view.read(cx).board.visible_issue("API-1").is_some());
        if w.try_find("panel-close").is_some() {
            w.click("panel-close", cx);
        }
        add(w, cx);
        w.click("continue", cx);
    });
    device.answer(cx, Ok(()));
    assert_eq!(device.0.lock().unwrap().authorizations, [Upgrade; 2]);
    app.run(cx, |view, w, cx| {
        assert!(view.read(cx).access.client.as_ref().unwrap().can_edit());
        assert!(w.try_find("composer").is_none());
        assert!(view.read(cx).board.filters().is_mine("viewer"));
        add(w, cx);
    });
    app.run(cx, |view, w, cx| {
        assert!(w.try_find("composer").is_some());
        w.scroll("composer", ScrollDelta::Lines(point(0., -1.)), cx);
        assert!(view.read(cx).calendar.month.contains(day(8)));
        w.click("compose-details", cx);
        w.scroll(
            ("compose-field", 3usize),
            ScrollDelta::Lines(point(0., -1.)),
            cx,
        );
        assert!(view.read(cx).calendar.month.contains(day(8)));
        w.click("compose-close", cx);
        assert!(w.try_find("composer").is_none());
        w.click(day(8).num_days_from_ce(), cx);
        w.click("panel-new", cx);
        assert!(w.try_find("composer").is_some());
        w.click("compose-close", cx);
        assert_eq!(w.find("panel-new").focused(), Some(true));
        assert_eq!(view.read(cx).calendar.selected, Some(day(8)));
    });
}

mod workspaces;
