use super::{Action, ErrorKind, UpdateStatus, Updater, installed};
use crate::{Date, MonthView};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, WindowOptions, px, size};
use gpui_updater::{Asset, DriverEvent, DriverEvents, Release, UpdateDriver, UpdateError, Version};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Calls {
    events: Option<DriverEvents>,
    checks: usize,
    downloads: usize,
    restarts: usize,
}

struct Driver(Rc<RefCell<Calls>>);

impl UpdateDriver for Driver {
    fn start(&mut self, events: DriverEvents) {
        self.0.borrow_mut().events = Some(events);
    }
    fn check(&mut self) {
        self.0.borrow_mut().checks += 1;
        self.0
            .borrow()
            .events
            .as_ref()
            .unwrap()
            .emit(DriverEvent::Checking);
    }
    fn install(&mut self) {
        self.0.borrow_mut().downloads += 1;
        self.0
            .borrow()
            .events
            .as_ref()
            .unwrap()
            .emit(DriverEvent::Downloading {
                downloaded: 17,
                total: Some(50),
            });
    }
    fn cancel(&mut self) {
        self.0
            .borrow()
            .events
            .as_ref()
            .unwrap()
            .emit(DriverEvent::Settled);
    }
    fn relaunch(&mut self) {
        self.0.borrow_mut().restarts += 1;
    }
}

struct Fixture {
    handle: AnyWindowHandle,
    view: Entity<MonthView>,
    calls: Rc<RefCell<Calls>>,
}

impl Fixture {
    fn open(cx: &mut TestAppContext) -> Self {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let (handle, view) = cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    let mut view =
                        MonthView::new(Date::from_ymd_opt(2026, 12, 24).unwrap(), window, cx);
                    view.start_updates(window, cx);
                    assert!(!view.updates.enabled());
                    view.access.show_test_calendar();
                    let updater = cx.new(|cx| Updater::with_driver(Driver(calls.clone()), cx));
                    view.observe_updates(updater, cx);
                    view
                })
            })
            .unwrap()
        });
        cx.simulate_window_resize(handle, size(px(640.), px(440.)));
        cx.update_window(handle, |_, w, _| w.activate_window())
            .unwrap();
        cx.run_until_parked();
        Self {
            handle,
            view,
            calls,
        }
    }

    fn emit(&self, event: DriverEvent, cx: &mut TestAppContext) {
        self.calls.borrow().events.as_ref().unwrap().emit(event);
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn checks_once_cancels_without_restarting_and_resumes_by_keyboard(cx: &mut TestAppContext) {
    let app = Fixture::open(cx);
    app.view
        .update(cx, |v, cx| v.update_action(Action::Check, cx));
    assert_eq!(app.calls.borrow().checks, 1);
    let release = Release::new(
        Version::new(0, 0, 6),
        Asset::new("sample.dmg", "https://example.org/sample.dmg", 50),
    );
    app.emit(DriverEvent::Found(release), cx);
    assert_eq!(app.calls.borrow().downloads, 1);
    cx.update_window(app.handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("account", cx);
        w.press("shift-tab", cx);
        w.render_frame(cx);
        assert!(w.find("update-status").label().unwrap().contains("34%"));
        let button = w.find("update-action");
        assert_eq!(button.focused(), Some(true));
        assert!(button.bounds().bottom() <= w.find("settings-scroll").bounds().bottom());
        w.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(app.handle, |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(app.calls.borrow().downloads, 1);
        w.click("update-action", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(app.calls.borrow().downloads, 2);
    app.emit(DriverEvent::Installing, cx);
    app.view
        .update(cx, |v, cx| v.update_action(Action::Restart, cx));
    assert_eq!(app.calls.borrow().restarts, 0);
    app.emit(DriverEvent::ReadyToRelaunch(Version::new(0, 0, 6)), cx);
    cx.update_window(app.handle, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.find("update-status").label().unwrap().contains("0.0.6"));
        w.click("update-action", cx);
        app.view
            .update(cx, |v, cx| v.update_action(Action::Restart, cx));
    })
    .unwrap();
    assert_eq!(app.calls.borrow().restarts, 1);
}

#[gpui_kit::test]
fn restart_requires_a_ready_update_and_no_pending_work(cx: &mut TestAppContext) {
    let app = Fixture::open(cx);
    app.emit(DriverEvent::ReadyToRelaunch(Version::new(0, 0, 6)), cx);
    cx.update_window(app.handle, |_, w, cx| {
        let hold = app.view.update(cx, |v, _| {
            let mut identity = crate::demo::identity();
            identity.workspace.name = "Long workspace name".repeat(4);
            let epoch = v.board.begin_session();
            assert!(v.board.attach(epoch, identity, None));
            v.updates.defer_restart()
        });
        w.render_frame(cx);
        w.click("update-restart", cx);
        app.view.update(cx, |v, cx| {
            v.update_action(Action::Restart, cx);
            drop(hold);
            assert!(v.restart_allowed(cx));
            v.access.checking();
            v.update_action(Action::Restart, cx);
            v.access.show_test_calendar();
            cx.notify();
        });
        assert_eq!(app.calls.borrow().restarts, 0);
        w.render_frame(cx);
        let button = w.find("update-restart").bounds();
        let sidebar = w.find("panel-sidebar").bounds();
        assert!(w.find("refresh").bounds().right() <= w.find("workspace-switch").bounds().left());
        assert!(w.find("filter-toggle").bounds().right() <= button.left());
        assert!(button.right() <= w.viewport_size().width);
        assert!(sidebar.bottom() <= button.top());
        assert!(sidebar.right() <= w.viewport_size().width);
        w.click("update-restart", cx);
    })
    .unwrap();
    assert_eq!(app.calls.borrow().restarts, 1);
}

#[gpui_kit::test]
fn failed_verification_only_offers_a_fresh_check(cx: &mut TestAppContext) {
    let app = Fixture::open(cx);
    app.emit(
        DriverEvent::Failed(UpdateError::new(ErrorKind::Verification, "private path")),
        cx,
    );
    cx.update_window(app.handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("account", cx);
        w.press("shift-tab", cx);
        w.render_frame(cx);
        assert!(!w.find("update-status").label().unwrap().contains("private"));
        app.view
            .update(cx, |v, cx| v.update_action(Action::Download, cx));
        w.click("update-action", cx);
    })
    .unwrap();
    assert_eq!(app.calls.borrow().checks, 2);
    assert_eq!(app.calls.borrow().downloads, 0);
    app.emit(DriverEvent::UpToDate, cx);
    app.view.update(cx, |v, cx| {
        assert_eq!(v.updates.status(cx), Some(&UpdateStatus::UpToDate));
    });
}

#[test]
fn unpackaged_executables_are_never_eligible() {
    assert!(!installed(std::path::Path::new("target/release/mogu")));
    assert!(!installed(std::path::Path::new("target/release/mogu.exe")));
    #[cfg(target_os = "macos")]
    assert!(installed(std::path::Path::new(
        "/Applications/Mogu.app/Contents/MacOS/mogu"
    )));
}

#[gpui_kit::test]
fn restart_failure_explains_recovery_and_never_reuses_a_consumed_path(cx: &mut TestAppContext) {
    let app = Fixture::open(cx);
    app.emit(DriverEvent::ReadyToRelaunch(Version::new(0, 0, 6)), cx);
    app.view
        .update(cx, |v, cx| v.update_action(Action::Restart, cx));
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(6));
    cx.run_until_parked();
    cx.update_window(app.handle, |_, w, cx| {
        w.render_frame(cx);
        let hint = w.find("update-restart-failed").label().unwrap().to_owned();
        assert!(hint.contains("Mogu"));
        w.click("account", cx);
        w.render_frame(cx);
        assert_eq!(w.find("update-status").label().unwrap(), hint);
        app.view
            .update(cx, |v, cx| v.update_action(Action::Restart, cx));
    })
    .unwrap();
    assert_eq!(app.calls.borrow().restarts, 1);
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
fn macos_defers_normal_close_only_while_installing(cx: &mut TestAppContext) {
    let app = Fixture::open(cx);
    cx.update(|cx| {
        crate::mac_menu::init(cx);
        assert!(!super::defer_close(cx));
    });
    app.emit(DriverEvent::Installing, cx);
    cx.update_window(app.handle, |_, w, cx| {
        w.render_frame(cx);
        w.press("cmd-w", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let guard = cx.global_mut::<super::InstallGuard>();
        assert!(std::mem::take(&mut guard.close_requested));
        assert!(super::defer_close(cx));
        assert!(cx.global::<super::InstallGuard>().close_requested);
    });
    let hold = app.view.update(cx, |v, _| v.updates.defer_restart());
    app.emit(DriverEvent::ReadyToRelaunch(Version::new(0, 0, 6)), cx);
    drop(hold);
    cx.update(|cx| {
        assert!(!super::defer_close(cx));
        assert!(!cx.global::<super::InstallGuard>().close_requested);
    });
    assert_eq!(app.calls.borrow().restarts, 0);
}

#[cfg(target_os = "macos")]
#[test]
fn delayed_close_is_consumed_once_and_cancelled_if_work_started() {
    for idle in [true, false] {
        let mut guard = super::InstallGuard {
            installing: true,
            close_requested: true,
        };
        assert!(!guard.should_quit(true, true));
        assert_eq!(guard.should_quit(false, idle), idle);
        assert!(!guard.should_quit(false, true));
    }
}
