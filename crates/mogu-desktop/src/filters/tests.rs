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
            assert_eq!(
                toggle.label(),
                Some(format!("{label} · 팀 Server").as_str())
            );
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
        assert_eq!(view.read(cx).board.count(month), 3);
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
        w.click(option(1), cx);
        assert!(w.find("filter-toggle").label().unwrap().contains("미지정"));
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
        assert_eq!(w.find("filter-toggle").label(), Some("필터"));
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
        assert!(
            w.find("filter-toggle")
                .label()
                .unwrap()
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
                Accent::Custom(0x4263eb),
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

#[gpui_kit::test]
fn long_conditions_and_stale_time_fit_the_english_toolbar(cx: &mut TestAppContext) {
    use std::time::Duration;
    // Locale is process-global.
    if std::env::var_os("MOGU_ENGLISH_LAYOUT").is_none() {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .env("MOGU_ENGLISH_LAYOUT", "1")
                .args([
                    "filters::tests::long_conditions_and_stale_time_fit_the_english_toolbar",
                    "--exact"
                ])
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let (handle, view) = collapsed(cx);
    cx.update_window(handle, |_, w, cx| {
        gpui_kit::component::set_locale("en");
        view.update(cx, |v, cx| {
            let mut account = demo::identity();
            account.workspace.name = "Very long workspace name ".repeat(4);
            let epoch = v.board.begin_session();
            assert!(v.board.attach(epoch, account, None));
            let mut filters = v.board.filters().clone();
            filters.teams.insert("server".into());
            filters.projects.extend(["Atlas".into(), "Boreal".into()]);
            v.apply_filters(filters, w, cx);
            let key = v.board.request(v.calendar.month.range()).unwrap();
            let mut issues = demo::issues();
            for issue in &mut issues {
                if issue.team.id == "server" {
                    issue.team.name = "Infrastructure ".repeat(8);
                }
            }
            v.receive(key, Ok(issues), w, cx);
            v.demo = false;
        });
        w.render_frame(cx);
        w.click("filter-toggle", cx);
        w.click("filter-toggle", cx);
        assert_eq!(w.find("filter-toggle").focused(), Some(true));
        assert!(w.try_find("filter-details").is_none());
        w.press("enter", cx);
        w.press("escape", cx);
        let hint = w.find("filter-details");
        let label = hint.label().unwrap();
        assert!(
            label.contains("Infrastructure") && label.contains("Atlas") && label.contains("Boreal")
        );
        assert_eq!(Some(label), w.find("filter-toggle").label());
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(899));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("updated").is_none());
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    for width in [640., 979., 980., 981., 1160., 1440.] {
        cx.simulate_window_resize(handle, size(px(width), px(440.)));
        cx.update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            let time = w.find("updated").bounds();
            assert!(time.left() >= w.find("next").bounds().right());
            let end = w
                .find(if width < 980. { "refresh" } else { "mine" })
                .bounds()
                .left();
            assert!(time.right() <= end, "{width} {time:?} {end:?}");
            assert!(w.find("panel-sidebar").bounds().right() <= px(width));
            if width >= 980. {
                assert!(
                    w.find("filter-toggle").bounds().right() <= w.find("refresh").bounds().left()
                );
            }
            assert!(!view.read(cx).board.loading());
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn outside_ids_and_custom_assignees_can_be_cleared(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, cx| {
            let mut filters = v.board.filters().clone();
            filters
                .projects
                .extend(["same-prefix-a-123456".into(), "same-prefix-b-123456".into()]);
            filters.assignees.insert("alex".into());
            v.apply_filters(filters, w, cx);
        });
        w.render_frame(cx);
        w.click("filter-project", cx);
        let a = w.find(option(3));
        let b = w.find(option(4));
        assert_ne!(a.label(), b.label());
        assert!(a.label().unwrap().contains("…123456"));
        w.click(option(3), cx);
        assert!(
            view.read(cx)
                .board
                .filters()
                .projects
                .contains("same-prefix-b-123456")
        );
        w.press("escape", cx);
        w.click("filter-reset", cx);
        assert!(view.read(cx).board.filters().is_all());
        view.update(cx, |v, cx| {
            let mut filters = v.board.filters().clone();
            filters.assignees.insert("outside".into());
            v.apply_filters(filters, w, cx);
        });
        w.render_frame(cx);
        w.click("recover", cx);
        assert!(view.read(cx).board.filters().is_all());
    })
    .unwrap();
}

#[gpui_kit::test]
fn keyboard_refresh_hint_disappears_on_mouse_input(cx: &mut TestAppContext) {
    let (handle, _) = collapsed(cx);
    cx.simulate_window_resize(handle, size(px(1100.), px(600.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("filter-toggle", cx);
        w.press("escape", cx);
        w.press("tab", cx);
        assert_eq!(w.find("refresh").focused(), Some(true));
        assert_eq!(w.find("refresh-details").label(), w.find("refresh").label());
        w.click("refresh", cx);
        assert!(w.try_find("refresh-details").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn active_filter_count_uses_the_picked_color_and_ignores_mine(cx: &mut TestAppContext) {
    use crate::{Accent, Mode};
    use gpui_kit::rgb;
    let (handle, view) = collapsed(cx);
    for (width, mode) in [(640., Mode::Light), (1280., Mode::Dark)] {
        cx.simulate_window_resize(handle, size(px(width), px(640.)));
        cx.update_window(handle, |_, w, cx| {
            view.update(cx, |v, cx| {
                v.mode = mode;
                v.accent = Accent::Custom(0x4263eb);
                cx.notify();
            });
            w.render_frame(cx);
            assert!(w.try_find("filter-count").is_none());
            w.click("filter-toggle", cx);
            w.click("filter-team", cx);
            w.click(option(0), cx);
            w.press("escape", cx);
            w.click("filter-toggle", cx);
            let badge = w.find("filter-count");
            assert_eq!(badge.label(), Some("1"));
            let bounds = badge.bounds().scale(w.scale_factor());
            assert!(w.painted_quads().iter().any(
                |q| q.bounds == bounds && q.background.as_solid() == Some(rgb(0x4263eb).into())
            ));
            w.click("filter-toggle", cx);
            w.click("filter-reset", cx);
            w.click("filter-toggle", cx);
            assert!(w.try_find("filter-count").is_none());
        })
        .unwrap();
    }
}
