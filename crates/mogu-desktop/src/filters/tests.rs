use crate::{Date, MonthView, demo};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, TestAppContext, WindowBounds, WindowOptions,
    point, px, size,
};
use mogu_core::UNASSIGNED;

fn collapsed(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<MonthView>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit::component::set_locale("ko");
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.), px(0.)),
                size(px(640.), px(440.)),
            ))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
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

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<MonthView>) {
    let (handle, view) = collapsed(cx);
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("filter-toggle", cx);
    })
    .unwrap();
    (handle, view)
}

#[gpui_kit::test]
fn toolbar_keeps_conditions_and_restores_keyboard_focus(cx: &mut TestAppContext) {
    let (handle, view) = collapsed(cx);
    let label = "필터";
    for width in [640., 980.] {
        cx.simulate_window_resize(handle, size(px(width), px(600.)));
        cx.update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            let toggle = w.find("filter-toggle");
            assert!(w.try_find("filter-team").is_none());
            assert_eq!(toggle.label(), Some(label));
            let next = w.find("next").bounds();
            assert_eq!(toggle.bounds().top() >= next.bottom(), width < 980.);
            assert!(toggle.bounds().right() <= px(width));
            if width >= 980. {
                assert!(w.find("updated").bounds().right() <= w.find("mine").bounds().left());
                assert!(toggle.bounds().right() <= w.find("refresh").bounds().left());
            }
            w.click("filter-toggle", cx);
            assert_eq!(w.find("filter-team").focused(), Some(true));
            w.press("enter", cx);
            w.click(option(0), cx);
            w.press("escape", cx);
            assert!(w.try_find("filter-menu").is_none());
            assert_eq!(w.find("filter-team").focused(), Some(true));
            w.press("escape", cx);
            assert!(w.try_find("filter-team").is_none());
            let toggle = w.find("filter-toggle");
            assert_eq!(toggle.focused(), Some(true));
            assert_eq!(toggle.label(), Some(format!("{label} · 1").as_str()));
            assert_eq!(view.read(cx).board.filters().teams.len(), 1);
            w.press("space", cx);
            w.click("filter-reset", cx);
            w.click("filter-toggle", cx);
            assert!(view.read(cx).board.filters().teams.is_empty());
        })
        .unwrap();
    }
}

fn option(index: usize) -> (&'static str, usize) {
    ("filter-option", index)
}

#[gpui_kit::test]
fn combines_projects_and_team_without_refreshing(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        let month = view.read(cx).calendar.month;
        let loaded = view.read(cx).board.last_success();
        w.click("filter-project", cx);
        let button = w.find("filter-project").bounds();
        let menu = w.find("filter-menu").bounds();
        assert!(button.top() > w.find("mine").bounds().top());
        assert!(
            menu.top() > button.bottom() && menu.top() <= button.bottom() + px(8.),
            "{menu:?} {button:?}"
        );
        assert!(menu.left() >= px(8.) && menu.right() <= px(632.) && menu.bottom() <= px(432.));
        assert_eq!(w.find(option(0)).focused(), Some(true));
        w.press("space", cx);
        assert_eq!(view.read(cx).board.count(month), 2);
        w.press("down", cx);
        w.press("enter", cx);
        assert_eq!(view.read(cx).board.count(month), 3);
        w.press("escape", cx);
        assert_eq!(w.find("filter-project").focused(), Some(true));
        assert!(w.try_find("filter-menu").is_none());
        w.click("filter-team", cx);
        w.click(option(1), cx);
        assert_eq!(view.read(cx).board.count(month), 2);
        w.click("all", cx);
        assert!(w.try_find("filter-menu").is_none());
        assert_eq!(view.read(cx).board.count(month), 3);
        let saved = view
            .read(cx)
            .local
            .prefs
            .filters(&demo::identity())
            .unwrap();
        assert!(saved.is_all() && saved.teams.contains("app") && saved.projects.len() == 2);
        w.click("mine", cx);
        assert_eq!(view.read(cx).board.count(month), 2);
        w.click("filter-reset", cx);
        assert_eq!(view.read(cx).board.count(month), 5);
        assert_eq!(view.read(cx).board.last_success(), loaded);
        view.update(cx, |v, cx| {
            let epoch = v.board.begin_session();
            assert!(v.board.attach(epoch, demo::identity(), Some(saved)));
            v.refresh(w, cx);
        });
        w.render_frame(cx);
        assert_eq!(view.read(cx).board.count(month), 3);
        w.click("filter-toggle", cx);
        w.click("filter-project", cx);
        assert_eq!(w.find(option(1)).selected(), Some(true));
        w.click(option(0), cx);
        assert_eq!(view.read(cx).board.count(month), 1);
        w.click("filter-done", cx);
        assert_eq!(w.find("filter-project").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn shortcuts_missing_values_and_dismissal(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("filter-assignee", cx);
        w.click(option(1), cx);
        for id in ["mine", "all"] {
            assert_eq!(w.find(id).selected(), Some(false));
        }
        w.click(option(1), cx);
        assert_eq!(w.find("mine").selected(), Some(true));
        w.click(option(0), cx);
        assert_eq!(w.find("all").selected(), Some(true));
        w.click(option(2), cx);
        assert!(view.read(cx).board.filters().assignees.contains(UNASSIGNED));
        w.click("filter-project", cx);
        assert_eq!(w.find(option(0)).label().unwrap(), "Atlas");
        w.click(option(2), cx);
        assert!(view.read(cx).board.filters().projects.contains(UNASSIGNED));
        assert_eq!(view.read(cx).board.count(view.read(cx).calendar.month), 1);
        w.click("filter-project", cx);
        assert!(w.try_find("filter-menu").is_none());
        w.click("filter-team", cx);
        w.click("month-heading", cx);
        assert!(w.try_find("filter-menu").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn unavailable_selection_can_be_removed_and_session_change_closes_menu(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("filter-project", cx);
        w.click(option(1), cx);
        w.click("next", cx);
        w.click("next", cx);
        w.click("filter-project", cx);
        assert!(w.find(option(1)).label().unwrap().contains("Boreal"));
        assert_eq!(w.find(option(1)).focused(), Some(true));
        w.press("space", cx);
        assert!(view.read(cx).board.filters().projects.is_empty());
        w.press("escape", cx);
        assert_eq!(w.find("filter-project").focused(), Some(true));
        w.click("filter-assignee", cx);
        assert!(w.find(option(0)).label().unwrap().contains("유나"));
        view.update(cx, |v, cx| {
            let epoch = v.board.begin_session();
            let mut identity = demo::identity();
            identity.viewer.id = "other".into();
            identity.viewer.name = "Other".into();
            assert!(v.board.attach(epoch, identity, None));
            cx.notify();
        });
        w.render_frame(cx);
        assert!(w.try_find("filter-menu").is_none());
        assert!(w.try_find("filter-assignee").is_none());
        w.click("filter-toggle", cx);
        w.click("filter-assignee", cx);
        assert!(w.find(option(0)).label().unwrap().contains("Other"));
        assert!(w.try_find(option(2)).is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn duplicate_names_and_keyboard_scrolling_at_minimum_size(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        let long_name = "Very long project name 긴 프로젝트 이름 ".repeat(5);
        view.update(cx, |v, cx| {
            let mut issues = demo::issues();
            let mut issue = issues[0].clone();
            for index in 0..16 {
                issue.id = format!("issue-{index}");
                issue.project = Some(mogu_core::Named {
                    id: format!("project-{index:02}"),
                    name: long_name.clone(),
                });
                issues.push(issue.clone());
            }
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(issues), w, cx);
        });
        w.render_frame(cx);
        w.click("filter-project", cx);
        let list = w.find("filter-list").bounds();
        assert!(
            w.find("filter-menu").bounds().bottom() <= px(432.),
            "{:?} {:?} {:?}",
            w.find("filter-project").bounds(),
            w.find("filter-menu").bounds(),
            list
        );
        for _ in 0..15 {
            w.press("down", cx);
        }
        let row = w.find(option(15));
        assert_eq!(row.focused(), Some(true));
        assert!(row.label().unwrap().ends_with("project-13"));
        assert!(
            row.bounds().bottom() <= list.bottom(),
            "{:?} {list:?}",
            row.bounds()
        );
        w.press("enter", cx);
        assert!(
            view.read(cx)
                .board
                .filters()
                .projects
                .contains("project-13")
        );
        w.press("escape", cx);
        w.press("enter", cx);
        let row = w.find(option(15));
        assert_eq!(row.focused(), Some(true));
        assert!(row.bounds().bottom() <= list.bottom());
        w.press("tab", cx);
        assert_eq!(w.find("filter-done").focused(), Some(true));
        w.press("enter", cx);
        assert!(w.try_find("filter-menu").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn tab_leaves_the_menu_and_restores_normal_navigation(cx: &mut TestAppContext) {
    let (handle, _view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("filter-project", cx);
        w.press("tab", cx);
        assert_eq!(w.find("filter-done").focused(), Some(true));
        w.press("tab", cx);
        assert!(w.try_find("filter-menu").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn selected_row_keeps_focus_and_accent_across_themes(cx: &mut TestAppContext) {
    use crate::{Accent, Mode};
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("filter-assignee", cx);
        w.press("down", cx);
        w.press("up", cx);
        for mode in [Mode::Light, Mode::Dark] {
            for accent in [
                Accent::ButterYellow,
                Accent::TangerineOrange,
                Accent::CoralPink,
                Accent::Lime,
                Accent::Lavender,
                Accent::Monochrome,
            ] {
                view.update(cx, |v, cx| {
                    v.mode = mode;
                    v.accent = accent;
                    cx.notify();
                });
                w.render_frame(cx);
                let row = w.find(option(0));
                assert_eq!(row.focused(), Some(true));
                assert_eq!(row.selected(), Some(true));
                let colors = mode.resolve(w.appearance(), accent);
                let scale = w.scale_factor();
                let bounds = row.bounds().scale(scale);
                let quads = w.painted_quads();
                assert!(
                    quads
                        .iter()
                        .any(|q| q.bounds == bounds && q.border_color == colors.focus.into())
                );
                assert!(
                    quads
                        .iter()
                        .any(|q| q.bounds == bounds.inset(px(4.).scale(scale))
                            && q.background.as_solid() == Some(colors.accent.fill.into()))
                );
            }
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn first_response_keeps_unassigned_focused_and_visible(cx: &mut TestAppContext) {
    let (handle, view) = collapsed(cx);
    cx.update_window(handle, |_, w, cx| {
        let key = view.update(cx, |v, _| {
            let epoch = v.board.begin_session();
            assert!(v.board.attach(epoch, demo::identity(), None));
            v.board.request(v.calendar.month.range()).unwrap()
        });
        w.render_frame(cx);
        w.click("filter-toggle", cx);
        w.click("filter-project", cx);
        assert_eq!(w.find(option(0)).focused(), Some(true));
        assert_eq!(w.find(option(0)).label().unwrap(), "미지정");
        view.update(cx, |v, cx| v.receive(key, Ok(demo::issues()), w, cx));
        w.render_frame(cx);
        assert_eq!(w.find(option(2)).focused(), Some(true));
        w.press("space", cx);
        let projects = &view.read(cx).board.filters().projects;
        assert!(projects.len() == 1 && projects.contains(UNASSIGNED));

        view.update(cx, |v, cx| {
            let mut issues = demo::issues();
            for i in 0..10 {
                let mut issue = issues[0].clone();
                issue.id = format!("extra-{i}");
                issue.project = Some(mogu_core::Named {
                    id: issue.id.clone(),
                    name: issue.id.clone(),
                });
                issues.push(issue);
            }
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(issues), w, cx);
        });
        w.render_frame(cx);
        let last = w.find(option(12));
        assert_eq!(last.focused(), Some(true));
        assert!(last.bounds().bottom() <= w.find("filter-list").bounds().bottom());
        w.press("up", cx);
        assert_eq!(w.find(option(11)).focused(), Some(true));
        // A different option now occupies the same index.
        view.update(cx, |v, cx| {
            let mut issues = v.board.issues().to_vec();
            let replaced = issues
                .iter_mut()
                .find(|issue| issue.id == "extra-9")
                .unwrap();
            replaced.project = Some(mogu_core::Named {
                id: "replacement".into(),
                name: "Replacement".into(),
            });
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(issues), w, cx);
        });
        w.render_frame(cx);
        assert_eq!(w.find(option(11)).label().unwrap(), "Replacement");
        assert_eq!(w.find("filter-done").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn scope_and_options_publish_toggle_state(cx: &mut TestAppContext) {
    let (handle, _view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("mine").checked(), Some(true));
        assert_eq!(w.find("all").checked(), Some(false));
        w.click("filter-assignee", cx);
        assert_eq!(w.find(option(0)).checked(), Some(true));
        assert_eq!(w.find(option(1)).checked(), Some(false));
        w.press("space", cx);
        assert_eq!(w.find(option(0)).checked(), Some(false));
        assert_eq!(w.find("mine").checked(), Some(false));
        assert_eq!(w.find("all").checked(), Some(true));
        w.click(option(1), cx);
        assert_eq!(w.find(option(1)).checked(), Some(true));
        assert_eq!(w.find("all").checked(), Some(false));
    })
    .unwrap();
}
