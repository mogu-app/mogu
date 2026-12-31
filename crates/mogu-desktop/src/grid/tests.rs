use crate::{Date, Datelike, MonthView, demo};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Entity, InputEvent, ScrollDelta, ScrollEvent, TestAppContext,
    TouchPhase, Window, WindowOptions, point, px, size,
};
use std::time::Duration;

fn day() -> Date {
    Date::from_ymd_opt(2026, 12, 24).unwrap()
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<MonthView>) {
    let (handle, view) = cx.update(|cx| {
        gpui_kit::init(cx);
        crate::set_locale("ko");
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let mut view = MonthView::new(day(), window, cx);
                view.start_demo(window, cx);
                view
            })
        })
        .unwrap()
    });
    cx.simulate_window_resize(handle, size(px(1400.), px(960.)));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let month = view.read(cx).calendar.month;
        assert_eq!(view.read(cx).board.count(month), 3);
        window.click("all", cx);
        assert_eq!(view.read(cx).board.count(month), 5);
    })
    .unwrap();
    (handle, view)
}

#[gpui_kit::test]
fn sidebar_focus_survives_panel_steps_and_calendar_scroll(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, cx| v.toggle_sidebar(day(), w, cx));
        w.render_frame(cx);
        w.click("panel-next-day", cx);
        w.press("escape", cx);
        assert_eq!(w.find(super::SIDEBAR).focused(), Some(true));
        let month = view.read(cx).calendar.month;
        w.scroll("calendar-scroll", ScrollDelta::Lines(point(0., -3.)), cx);
        assert_ne!(view.read(cx).calendar.month, month);
        assert_eq!(w.find(super::SIDEBAR).focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn sidebar_focus_survives_an_issue_moving_or_disappearing(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        for removed in [false, true] {
            view.update(cx, |v, cx| {
                v.refresh(w, cx);
                v.toggle_sidebar(day(), w, cx);
            });
            w.render_frame(cx);
            w.click("list-API-1", cx);
            view.update(cx, |v, cx| {
                let mut issues = demo::issues();
                issues
                    .iter_mut()
                    .find(|i| i.id == "API-1")
                    .unwrap()
                    .due_date = day().succ_opt().unwrap();
                if removed {
                    issues.retain(|i| i.id != "API-1");
                }
                let key = v.board.request(v.calendar.month.range()).unwrap();
                v.receive(key, Ok(issues), w, cx);
            });
            w.render_frame(cx);
            if !removed {
                assert_eq!(view.read(cx).calendar.selected, day().succ_opt());
                w.click("panel-close", cx);
            }
            assert!(w.try_find("day-panel").is_none());
            assert_eq!(w.find(super::SIDEBAR).focused(), Some(true));
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn sidebar_toggles_detail_and_returns_to_local_today(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        let button = super::SIDEBAR;
        assert_eq!(w.find(button).expanded(), Some(false));
        w.click("issue-API-1", cx);
        assert!(w.try_find("issue-detail").is_some());
        assert_eq!(w.find(button).expanded(), Some(true));
        w.click(button, cx);
        assert!(w.try_find("day-panel").is_none());
        assert_eq!(w.find(button).focused(), Some(true));
        w.press("space", cx);
        let today = crate::today();
        let v = view.read(cx);
        assert_eq!(v.calendar.selected, Some(today));
        assert_eq!(v.grid.panel.as_ref().unwrap().date, today);
        assert!(w.try_find("issue-detail").is_none());
        assert_eq!(w.find(button).expanded(), Some(true));
        w.press("escape", cx);
        assert_eq!(w.find(button).focused(), Some(true));
        assert_eq!(w.find(button).expanded(), Some(false));
        w.press("enter", cx);
        w.click("panel-close", cx);
        assert_eq!(w.find(button).focused(), Some(true));
        // The normal day entry and the Today navigation button stay independent.
        let other = if today.day() == 1 {
            today.succ_opt()
        } else {
            today.pred_opt()
        }
        .unwrap();
        w.click(other.num_days_from_ce(), cx);
        assert_eq!(view.read(cx).grid.panel.as_ref().unwrap().date, other);
        w.click("panel-close", cx);
        assert_eq!(w.find(other.num_days_from_ce()).focused(), Some(true));
        w.click(button, cx);
        assert_eq!(view.read(cx).grid.panel.as_ref().unwrap().date, today);
        w.click("today", cx);
        assert!(w.try_find("day-panel").is_none());
        assert_eq!(w.find(button).expanded(), Some(false));
    })
    .unwrap();
}

#[gpui_kit::test]
fn sidebar_reveals_today_once_and_requests_only_the_new_month(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    let now = Date::from_ymd_opt(2027, 1, 31).unwrap();
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        let old = view.update(cx, |v, cx| {
            v.grid.panel_width = Some(px(290.));
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.toggle_sidebar(now, w, cx);
            key
        });
        w.render_frame(cx);
        let v = view.read(cx);
        assert_eq!(
            v.calendar.month.first(),
            Date::from_ymd_opt(2027, 1, 1).unwrap()
        );
        assert_eq!(v.calendar.selected, Some(now));
        assert!(v.board.filters().is_all());
        assert_eq!(w.find("day-panel").bounds().size.width, px(290.));
        let viewport = w.find("calendar-scroll").bounds();
        let date = w.find(now.num_days_from_ce()).bounds();
        assert!(viewport.contains(&date.center()), "{viewport:?}, {date:?}");
        let scroll = v.grid.scroll.clone();
        scroll.set_offset(point(px(0.), px(0.)));
        w.render_frame(cx);
        assert_eq!(scroll.offset().y, px(0.));
        w.press("escape", cx);
        assert_eq!(w.find(super::SIDEBAR).focused(), Some(true));
        view.update(cx, |v, cx| {
            v.toggle_sidebar(now, w, cx);
            v.receive(old, Ok(vec![]), w, cx);
            assert_eq!(v.grid.panel.as_ref().unwrap().date, now);
            let probe = v.board.request(v.calendar.month.range()).unwrap();
            assert_eq!(probe.generation, old.generation + 2);
        });
        w.render_frame(cx);
        assert!(viewport.contains(&w.find(now.num_days_from_ce()).bounds().center()));
    })
    .unwrap();
}

#[gpui_kit::test]
fn symbol_opens_settings_without_losing_the_panel(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.click("issue-API-1", cx);
        w.click("account", cx);
        assert_eq!(w.find("settings-close").focused(), Some(true));
        w.click("dark", cx);
        w.press("escape", cx);
        assert_eq!(w.find("account").focused(), Some(true));
        assert_eq!(w.find("issue-detail").label(), Some("API-1"));
        assert_eq!(w.find(super::SIDEBAR).expanded(), Some(true));
        assert_eq!(view.read(cx).calendar.selected, Some(day()));
    })
    .unwrap();
}

#[gpui_kit::test]
fn pointer_close_restores_focus_without_the_keyboard_status_hint(cx: &mut TestAppContext) {
    let (handle, _) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.click("issue-API-1", cx);
        w.click("panel-close", cx);
        assert_eq!(w.find("issue-API-1").focused(), Some(true));
        assert!(w.try_find("focused-status").is_none());
        w.press("enter", cx);
        w.press("escape", cx);
        assert_eq!(w.find("issue-API-1").focused(), Some(true));
        assert!(w.try_find("focused-status").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn overflow_list_and_keyboard_restore(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    let top = cx
        .update_window(handle, |_, w, _| {
            w.find("calendar-scroll").bounds().origin.y
        })
        .unwrap();
    cx.simulate_window_resize(handle, size(px(1400.), top + px(34. + 121. * 5.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        let more = "more-2026-12-24";
        let date = w.find(day().num_days_from_ce()).bounds();
        assert_eq!(date.size.height, px(120.));
        let rows = ["issue-API-1", "issue-APP-1", more].map(|key| w.find(key).bounds());
        for row in rows {
            assert_eq!(row.size.height, px(24.));
            assert!(date.contains(&row.center()));
        }
        assert_eq!(rows[2].origin.y - rows[0].origin.y, px(52.));
        assert_eq!(w.find(more).label().unwrap(), "+2개 더 보기");
        w.click(more, cx);
        assert_eq!(w.find("list-API-1").focused(), Some(true));
        for key in ["list-APP-1", "list-APP-2", "list-APP-3"] {
            w.press("down", cx);
            assert_eq!(w.find(key).focused(), Some(true));
        }
        w.press("up", cx);
        w.press("space", cx);
        assert_eq!(w.find("issue-detail").label().unwrap(), "APP-2");
        assert_eq!(
            w.find("detail-title").label().unwrap(),
            demo::issues()[1].title
        );
        w.press("escape", cx);
        assert_eq!(w.find("list-APP-2").focused(), Some(true));
        w.press("escape", cx);
        assert_eq!(w.find(more).focused(), Some(true));
        w.click_at(day().num_days_from_ce(), point(px(16.), px(16.)), cx);
        w.press("enter", cx);
        assert_eq!(w.find("detail-state").label().unwrap(), "Canceled");
        w.click("panel-close", cx);
        assert!(view.read(cx).grid.panel.is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn panel_drag_keeps_selection_and_respects_the_seven_column_limit(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(1728.), px(960.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click_at(day().num_days_from_ce(), point(px(16.), px(16.)), cx);
        w.press("down", cx);
        let width = |w: &Window| w.find("day-panel").bounds().size.width;
        assert_eq!(width(w), px(324.));
        let divider = w.find("panel-resize").bounds();
        assert_eq!(w.find("panel-resize").label(), Some("패널 너비"));
        assert_eq!(divider.left(), w.find("day-panel").bounds().left());
        // Start at the inner edge of the grab band, then leave it.
        let from = divider.right_center() - point(px(1.), px(0.));
        w.drag(from, from - point(px(140.), px(20.)), cx);
        assert_eq!(width(w), px(464.));
        assert_eq!(w.find("list-APP-1").focused(), Some(true));
        w.press("enter", cx);
        assert_eq!(width(w), px(464.));
        assert_eq!(w.find("issue-detail").label(), Some("APP-1"));
        let from = w.find("panel-resize").bounds().center();
        w.drag(from, point(px(1.), from.y), cx);
        let calendar = w.find("calendar-scroll").bounds();
        assert_eq!(calendar.right(), w.find("day-panel").bounds().left());
        assert!(calendar.size.width >= px(7. * mogu_calendar::MIN_CELL_WIDTH as f32));
        assert_eq!(view.read(cx).grid.scroll.max_offset().x, px(0.));
        assert_eq!(w.find("panel-close").focused(), Some(true));
        let from = w.find("panel-resize").bounds().center();
        w.drag(from, point(px(1720.), from.y), cx);
        w.hover("calendar-scroll", cx);
        assert_eq!(width(w), px(280.));
        assert_visible(w, "day-panel", "panel-close");
        assert!(w.try_find("panel-date").is_none());
        assert!(w.find("panel-back").bounds().right() <= w.find("panel-close").bounds().left());
        assert!(
            w.find("issue-detail")
                .bounds()
                .contains(&w.find("detail-due").bounds().center())
        );
        w.double_click("panel-resize", cx);
        assert_eq!(width(w), px(324.));
        assert_eq!(view.read(cx).calendar.selected, Some(day()));
        w.press("escape", cx);
        assert_eq!(w.find("list-APP-1").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn wheel_during_panel_drag_does_not_close_the_issue(cx: &mut TestAppContext) {
    use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.click("issue-API-1", cx);
        w.hover("panel-resize", cx);
        let month = view.read(cx).calendar.month;
        let start = w.find("panel-resize").bounds().center();
        // Drag past the width limit, so the pointer is over the calendar.
        let position = w.find("calendar-scroll").bounds().center();
        let button = MouseButton::Left;
        for event in [
            MouseDownEvent {
                button,
                position: start,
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
        assert!(w.find("calendar-scroll").bounds().contains(&position));
        let down = ScrollDelta::Lines(point(0., -1.));
        w.dispatch_event(
            ScrollEvent {
                position,
                delta: down,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.render_frame(cx);
        assert_eq!(view.read(cx).calendar.month, month);
        assert_eq!(w.find("issue-detail").label(), Some("API-1"));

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
        assert!(!cx.has_active_drag());
        w.scroll("calendar-scroll", down, cx);
        assert_eq!(view.read(cx).calendar.month, month.next().unwrap());
    })
    .unwrap();
}

#[gpui_kit::test]
fn panel_keyboard_preserves_user_width_when_clamped(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_scale_factor_change(handle, 2.);
    cx.simulate_window_resize(handle, size(px(1050.), px(730.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("issue-API-1", cx);
        assert_eq!(
            w.find("calendar-scroll").bounds().right(),
            w.find("day-panel").bounds().left()
        );
        assert_eq!(w.find("panel-close").focused(), Some(true));
        w.press("shift-tab", cx);
        assert!(view.read(cx).grid.focus["panel-resize"].is_focused(w));
        w.press("left", cx);
        assert_eq!(w.find("day-panel").bounds().size.width, px(340.));
        w.press("right", cx);
        assert_eq!(w.find("day-panel").bounds().size.width, px(324.));
        for _ in 0..8 {
            w.press("left", cx);
        }
        assert_eq!(w.find("day-panel").bounds().size.width, px(452.));
        assert_eq!(w.find("calendar-scroll").bounds().size.width, px(598.));
    })
    .unwrap();
    for (width, expected) in [(640., 304.), (1728., 452.)] {
        cx.simulate_window_resize(handle, size(px(width), px(640.)));
        cx.update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            assert_eq!(w.find("day-panel").bounds().size.width, px(expected));
            assert!(view.read(cx).grid.focus["panel-resize"].is_focused(w));
            assert_eq!(w.find("issue-detail").label(), Some("API-1"));
        })
        .unwrap();
    }
    cx.update_window(handle, |_, w, cx| {
        w.press("escape", cx);
        w.click("next", cx);
        w.click("previous", cx);
        w.click("issue-API-1", cx);
        assert_eq!(w.find("day-panel").bounds().size.width, px(452.));
        w.press("shift-tab", cx);
        w.press("enter", cx);
        assert_eq!(w.find("day-panel").bounds().size.width, px(324.));
        w.press("tab", cx);
        assert_eq!(w.find("panel-close").focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn resize_and_follow_refresh(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        w.click("issue-API-2", cx);
        for key in ["detail-assignee", "detail-project"] {
            assert_eq!(w.find(key).label().unwrap(), "미지정");
        }
    })
    .unwrap();
    for (scale, width, panel_width) in [
        (1.25, 1248., 324.),
        (1.5, 1247., 324.),
        (1.75, 1050., 324.),
        (2., 640., 304.),
        (1., 1440., 324.),
    ] {
        cx.simulate_window_scale_factor_change(handle, scale);
        cx.simulate_window_resize(handle, size(px(width), px(960.)));
        cx.update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            let calendar = w.find("calendar-scroll").bounds();
            let panel = w.find("day-panel").bounds();
            // Bounds snap to whole device pixels.
            assert!((f32::from(calendar.size.width) - (width - panel_width)).abs() <= 1. / scale);
            assert!((calendar.right() - panel.left()).abs() <= px(0.01));
            assert_eq!(panel.size.width, px(panel_width));
            assert_eq!(view.read(cx).grid.scroll.max_offset().x, px(0.));
            assert_eq!(w.find("panel-close").focused(), Some(true));
            assert_eq!(w.find("detail-due").label().unwrap(), "2026. 12. 31.(목)");
        })
        .unwrap();
    }
    cx.update_window(handle, |_, w, cx| {
        w.press("escape", cx);
        assert_eq!(w.find("issue-API-2").focused(), Some(true));
        let adjacent = view
            .read(cx)
            .mode
            .resolve(w.appearance(), view.read(cx).accent)
            .adjacent;
        let row = w.find("issue-APP-5").bounds().scale(w.scale_factor());
        assert!(
            w.painted_quads()
                .iter()
                .any(|q| q.bounds.contains(&row.center())
                    && q.bounds != row
                    && q.background.as_solid() == Some(adjacent.into()))
        );
        w.click("issue-APP-5", cx);
        assert_eq!(w.find("detail-due").label().unwrap(), "2027. 01. 01.(금)");
        view.update(cx, |v, cx| {
            let mut rows = demo::issues();
            rows.last_mut().unwrap().due_date = day();
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(rows), w, cx);
        });
        w.render_frame(cx);
        assert_eq!(w.find("detail-due").label().unwrap(), "2026. 12. 24.(목)");
        assert_eq!(view.read(cx).calendar.selected, Some(day()));
        w.click("next", cx);
        assert!(view.read(cx).grid.panel.is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn source_failure_retry_and_mismatch(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, _| {
            v.grid.opener = Some(|url| {
                assert_eq!(url, "https://linear.app/demo/issue/APP-1");
                false
            })
        });
        w.click("issue-APP-1", cx);
        assert_eq!(w.find("issue-detail").label().unwrap(), "APP-1");
        w.click("panel-source", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("panel-source").label().unwrap(), "다시 시도");
        view.update(cx, |v, cx| {
            let mut rows = demo::issues();
            rows[0].url = rows[1].url.clone();
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(rows), w, cx);
            v.grid.opener = Some(|_| panic!("mismatch"));
        });
        w.click("panel-source", cx);
        let panel = view.read(cx).grid.panel.as_ref().unwrap();
        assert!(panel.failed && panel.opening.is_none());
        w.click("panel-close", cx);
        w.click("issue-APP-3", cx);
        w.click("mine", cx);
        assert!(view.read(cx).grid.panel.is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn team_status_is_readable_in_grid_list_and_detail(cx: &mut TestAppContext) {
    use crate::Mode;
    use gpui_kit::rgb;

    let (handle, view) = open(cx);
    let custom = "출시 검토 · Ship review";
    for (mode, scale) in [(Mode::Light, 1.), (Mode::Dark, 2.)] {
        cx.simulate_window_scale_factor_change(handle, scale);
        cx.update_window(handle, |_, w, cx| {
            view.update(cx, |v, cx| {
                v.mode = mode;
                let mut issues = demo::issues();
                for (index, id, color) in [
                    (0, "app-review", Some(0x8056c7)),
                    (3, "server-review", Some(0xffffff)),
                    (1, "app-missing", None),
                    (2, "app-invalid", Some(0x1000000)),
                ] {
                    issues[index].state_id = Some(id.into());
                    issues[index].state = custom.into();
                    issues[index].state_color = color;
                }
                let request = v.board.request(v.calendar.month.range()).unwrap();
                v.receive(request, Ok(issues), w, cx);
                let index = v
                    .calendar
                    .month
                    .visible_dates()
                    .position(|d| d == day())
                    .unwrap();
                w.focus(&v.day_focus[index], cx);
            });
            w.render_frame(cx);
            let colors = mode.resolve(w.appearance(), view.read(cx).accent);
            let check_dot =
                |w: &gpui_kit::Window, key: &'static str, fill: gpui_kit::Rgba| {
                    let row = w.find(key).bounds().scale(scale);
                    let quads = w.painted_quads();
                    let dot = quads
                        .iter()
                        .find(|q| {
                            row.contains(&q.bounds.center())
                                && q.bounds.size == size(px(8.), px(8.)).scale(scale)
                                && q.background.as_solid() == Some(fill.into())
                        })
                        .expect(key);
                    if super::theme::contrast(fill, colors.surface) < 3. {
                        assert!(quads.iter().any(
                            |q| q.bounds == dot.bounds && q.border_color == colors.muted.into()
                        ));
                    }
                };
            for (key, color) in [
                ("issue-API-1", rgb(0xffffff)),
                ("issue-APP-1", rgb(0x8056c7)),
                ("issue-APP-2", colors.muted),
                ("issue-APP-3", colors.muted),
            ] {
                assert!(w.find(key).label().unwrap().ends_with(custom));
                check_dot(w, key, color);
                let bounds = w.find(key).bounds().scale(scale);
                assert!(w.painted_quads().iter().any(|q| q.bounds == bounds
                    && q.background.as_solid() == Some(colors.card.into())
                    && q.corner_radii.top_left == px(6.).scale(scale)));
            }
            w.press("tab", cx);
            assert_eq!(w.find("issue-API-1").focused(), Some(true));
            assert_eq!(w.find("focused-status").label(), Some(custom));
            w.press("enter", cx);
            assert_eq!(w.find("detail-state").label(), Some(custom));
            assert_eq!(w.find("detail-team").label(), Some("Server"));
            check_dot(w, "detail-state", rgb(0xffffff));
            w.press("escape", cx);
            w.click_at(day().num_days_from_ce(), point(px(16.), px(16.)), cx);
            assert!(w.find("list-APP-1").label().unwrap().contains(custom));
            check_dot(w, "list-APP-1", rgb(0x8056c7));
            w.press("down", cx);
            w.press("enter", cx);
            assert_eq!(w.find("detail-team").label(), Some("앱"));
            check_dot(w, "detail-state", rgb(0x8056c7));
            w.click("panel-close", cx);
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn dense_day_keeps_scroll_and_falls_back_to_date(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(1400.), px(520.)));
    let offset = cx
        .update_window(handle, |_, w, cx| {
            view.update(cx, |v, cx| {
                let mut issues = demo::issues();
                for n in 10..34 {
                    let mut row = issues[0].clone();
                    row.id = format!("LONGPLATFORM-{n}");
                    row.identifier = row.id.clone();
                    row.title = "한글 English ".repeat(8);
                    issues.push(row);
                }
                let key = v.board.request(v.calendar.month.range()).unwrap();
                v.receive(key, Ok(issues), w, cx);
            });
            w.render_frame(cx);
            assert!(w.find(day().num_days_from_ce()).bounds().size.width > px(132.));
            w.click("more-2026-12-24", cx);
            w.scroll("day-list", ScrollDelta::Lines(point(0., -3.)), cx);
            let panel = view.read(cx).grid.panel.as_ref().unwrap();
            assert!(panel.list_scroll.offset().y < px(0.));
            assert!(view.read(cx).calendar.month.contains(day()));
            for _ in 0..8 {
                w.press("down", cx);
            }
            let key = "list-LONGPLATFORM-14";
            assert_eq!(w.find(key).focused(), Some(true));
            let offset = view
                .read(cx)
                .grid
                .panel
                .as_ref()
                .unwrap()
                .list_scroll
                .offset();
            assert!(offset.y < px(0.));
            w.press("enter", cx);
            w.press("tab", cx);
            assert_eq!(w.find("panel-source").focused(), Some(true));
            assert!(
                w.find("issue-detail")
                    .bounds()
                    .contains(&w.find("panel-source").bounds().center())
            );
            w.press("escape", cx);
            assert_eq!(w.find(key).focused(), Some(true));
            assert_eq!(
                view.read(cx)
                    .grid
                    .panel
                    .as_ref()
                    .unwrap()
                    .list_scroll
                    .offset(),
                offset
            );
            offset
        })
        .unwrap();
    cx.simulate_window_resize(handle, size(px(1400.), px(1100.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(
            view.read(cx)
                .grid
                .panel
                .as_ref()
                .unwrap()
                .list_scroll
                .offset(),
            offset
        );
        view.update(cx, |v, cx| v.refresh(w, cx));
        w.render_frame(cx);
        w.press("escape", cx);
        assert_eq!(w.find(day().num_days_from_ce()).focused(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn compact_four_and_six_week_months_scroll_to_keyboard_target(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(540.), px(380.)));
    for (year, month, weeks) in [(2026, 2, 4), (2027, 1, 6)] {
        cx.update_window(handle, |_, w, cx| {
            view.update(cx, |v, cx| {
                v.calendar =
                    mogu_core::Calendar::new(Date::from_ymd_opt(year, month, 1).unwrap()).unwrap();
                v.refresh(w, cx);
                w.focus(&v.day_focus[0], cx);
            });
            w.render_frame(cx);
            let dates: Vec<_> = view.read(cx).calendar.month.visible_dates().collect();
            assert_eq!(dates.len(), weeks * 7);
            for _ in 1..weeks {
                w.press("down", cx);
            }
            for _ in 0..6 {
                w.press("right", cx);
            }
            let last = w.find(dates.last().unwrap().num_days_from_ce());
            assert_eq!(last.focused(), Some(true));
            assert!(last.bounds().size.height >= px(68.));
            assert!(
                w.find("calendar-scroll")
                    .bounds()
                    .contains(&last.bounds().center())
            );
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn reopening_same_issue_discards_old_launch_failure(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, _| v.grid.opener = Some(|_| false));
        w.click("issue-API-1", cx);
        w.click("panel-source", cx);
        w.click("panel-close", cx);
        w.click("issue-API-1", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("panel-source").label().unwrap(), "Linear에서 열기");
        view.update(cx, |v, cx| {
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(Vec::new()), w, cx);
        });
        w.render_frame(cx);
        assert!(view.read(cx).grid.panel.is_none());
        assert_eq!(w.find(day().num_days_from_ce()).focused(), Some(true));
    })
    .unwrap();
}

#[test]
fn localized_overflow_counts() {
    assert_eq!(super::more(2, true), "+2 more");
    assert_eq!(super::more(2, false), "+2개 더 보기");
}

fn assert_visible(
    w: &gpui_kit::Window,
    viewport: &'static str,
    key: impl Into<gpui_kit::ElementId>,
) {
    let target = w.find(key);
    assert_eq!(target.focused(), Some(true));
    let bounds = w.find(viewport).bounds();
    let center = target.bounds().center();
    assert!(
        bounds.contains(&center),
        "{viewport} {bounds:?} does not contain {center:?}"
    );
}

#[gpui_kit::test]
fn resize_reveals_last_saturday_once(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    let last = cx
        .update_window(handle, |_, w, cx| {
            let v = view.read(cx);
            let days: Vec<_> = v.calendar.month.visible_dates().collect();
            let index = days.len() - 1;
            let id = days.last().unwrap().num_days_from_ce();
            w.focus(&v.day_focus[index].clone(), cx);
            w.render_frame(cx);
            assert_visible(w, "calendar-scroll", id);
            id
        })
        .unwrap();
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_visible(w, "calendar-scroll", last);
        let scroll = view.read(cx).grid.scroll.clone();
        scroll.set_offset(point(px(0.), px(0.)));
        w.render_frame(cx);
        assert_eq!(scroll.offset(), point(px(0.), px(0.)));
    })
    .unwrap();
}

#[gpui_kit::test]
fn resize_reveals_focused_list_item_once(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, cx| {
            let mut rows = demo::issues();
            for n in 10..24 {
                let mut issue = rows[0].clone();
                issue.id = format!("APP-{n}");
                issue.identifier = issue.id.clone();
                rows.push(issue);
            }
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(rows), w, cx);
        });
        w.render_frame(cx);
        w.click("more-2026-12-24", cx);
        for _ in 0..12 {
            w.press("down", cx);
        }
        assert_visible(w, "day-list", "list-APP-18");
    })
    .unwrap();
    cx.simulate_window_resize(handle, size(px(1400.), px(440.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_visible(w, "day-list", "list-APP-18");
        let scroll = view
            .read(cx)
            .grid
            .panel
            .as_ref()
            .unwrap()
            .list_scroll
            .clone();
        scroll.set_offset(point(px(0.), px(0.)));
        w.render_frame(cx);
        assert_eq!(scroll.offset().y, px(0.));
    })
    .unwrap();
}

#[gpui_kit::test]
fn resize_reveals_source_and_failure_reveals_retry(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, _| v.grid.opener = Some(|_| false));
        w.click("issue-APP-1", cx);
        w.press("tab", cx);
        assert_visible(w, "issue-detail", "panel-source");
    })
    .unwrap();
    cx.simulate_window_resize(handle, size(px(1400.), px(440.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_visible(w, "issue-detail", "panel-source");
        w.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        assert_eq!(w.find("panel-source").label().unwrap(), "다시 시도");
        assert_visible(w, "issue-detail", "panel-source");
        assert!(
            w.find("panel-source").bounds().bottom() <= w.find("issue-detail").bounds().bottom()
        );
        let scroll = view
            .read(cx)
            .grid
            .panel
            .as_ref()
            .unwrap()
            .detail_scroll
            .clone();
        let before = scroll.offset().y;
        w.press("up", cx);
        w.render_frame(cx);
        assert!(scroll.offset().y > before);
    })
    .unwrap();
}

fn trackpad(w: &mut Window, cx: &mut App, phase: TouchPhase, y: f32) {
    w.hover("calendar-scroll", cx);
    w.dispatch_event(
        ScrollEvent {
            position: w.find("calendar-scroll").bounds().center(),
            delta: ScrollDelta::Pixels(point(px(0.), px(y))),
            touch_phase: phase,
            ..Default::default()
        }
        .to_platform_input(),
        cx,
    );
    w.render_frame(cx);
}

#[gpui_kit::test]
fn wheel_round_trip_rejects_old_results_and_restores_keyboard_focus(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        let december = view.read(cx).calendar.month;
        let january = december.next().unwrap();
        let old = view.update(cx, |v, _| v.board.request(december.range()).unwrap());
        w.click("issue-API-1", cx);
        for _ in 0..4 {
            w.scroll("calendar-scroll", ScrollDelta::Lines(point(0., -0.75)), cx);
        }
        let v = view.read(cx);
        assert_eq!(v.calendar.month, january);
        assert!(v.calendar.selected.is_none() && v.grid.panel.is_none());
        assert!(v.board.filters().is_all());
        assert_eq!(
            w.find(january.first().num_days_from_ce()).focused(),
            Some(true)
        );
        // Exactly one January request between the two test requests.
        let probe = view.update(cx, |v, _| v.board.request(january.range()).unwrap());
        assert_eq!(probe.generation, old.generation + 2);
        w.scroll("calendar-scroll", ScrollDelta::Lines(point(0., 1.)), cx);
        view.update(cx, |v, cx| {
            v.receive(probe, Ok(vec![]), w, cx);
            v.receive(old, Ok(vec![]), w, cx);
        });
        assert_eq!(view.read(cx).calendar.month, december);
        assert_eq!(view.read(cx).board.count(december), 5);
        w.click("next", cx);
        w.press("enter", cx);
        assert_eq!(view.read(cx).calendar.month, january.next().unwrap());
    })
    .unwrap();
}

fn precision_wheel(w: &mut Window, cx: &mut App, view: &Entity<MonthView>, x: f32, y: f32) {
    view.update(cx, |v, _| v.grid.unphased_wheel = true);
    w.scroll(
        "calendar-scroll",
        ScrollDelta::Pixels(point(px(x), px(y))),
        cx,
    );
    view.update(cx, |v, _| v.grid.unphased_wheel = false);
}

#[gpui_kit::test]
fn unphased_precision_wheel_turns_months_without_a_trackpad_start(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        let december = view.read(cx).calendar.month;
        let january = december.next().unwrap();
        precision_wheel(w, cx, &view, 40., -2.);
        assert_eq!(view.read(cx).calendar.month, december);
        for y in [-10., 0., -10., -10., -10.] {
            precision_wheel(w, cx, &view, 0., y);
        }
        assert_eq!(view.read(cx).calendar.month, january);
        precision_wheel(w, cx, &view, 0., 40.);
        assert_eq!(view.read(cx).calendar.month, december);
        trackpad(w, cx, TouchPhase::Moved, -80.);
        assert_eq!(view.read(cx).calendar.month, december);
    })
    .unwrap();
}

#[gpui_kit::test]
fn precision_wheel_scrolls_the_grid_in_pixels_before_turning_months(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(800.), px(400.)));
    let december = cx
        .update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            let december = view.read(cx).calendar.month;
            let scroll = view.read(cx).grid.scroll.clone();
            precision_wheel(w, cx, &view, 0., -10.);
            assert_eq!(scroll.offset().y, px(-10.));
            precision_wheel(w, cx, &view, 0., -500.);
            assert_eq!(scroll.offset().y, -scroll.max_offset().y);
            precision_wheel(w, cx, &view, 0., -40.);
            assert_eq!(view.read(cx).calendar.month, december);
            december
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.update_window(handle, |_, w, cx| {
        precision_wheel(w, cx, &view, 0., -40.);
        assert_eq!(view.read(cx).calendar.month, december.next().unwrap());
    })
    .unwrap();
}

#[gpui_kit::test]
fn trackpad_scrolls_to_edge_then_changes_month_once(cx: &mut TestAppContext) {
    use TouchPhase::*;
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(800.), px(400.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        let december = view.read(cx).calendar.month;
        let scroll = view.read(cx).grid.scroll.clone();
        assert!(scroll.max_offset().y > px(0.));
        trackpad(w, cx, Started, -500.);
        assert_eq!(scroll.offset().y, -scroll.max_offset().y);
        trackpad(w, cx, Moved, -100.);
        trackpad(w, cx, Ended, 0.);
        trackpad(w, cx, Moved, -60.);
        assert_eq!(view.read(cx).calendar.month, december);
        trackpad(w, cx, Started, -5.);
        trackpad(w, cx, Moved, -30.);
        trackpad(w, cx, Moved, -500.);
        trackpad(w, cx, Ended, 0.);
        trackpad(w, cx, Moved, -500.);
        assert_eq!(view.read(cx).calendar.month, december.next().unwrap());
        assert_eq!(view.read(cx).grid.scroll.offset().y, px(0.));
        trackpad(w, cx, Started, 40.);
        assert_eq!(view.read(cx).calendar.month, december);
    })
    .unwrap();
}

#[gpui_kit::test]
fn popup_and_panel_consume_scroll_without_navigating(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(850.), px(960.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        let down = ScrollDelta::Lines(point(0., -1.));
        w.click("filter-toggle", cx);
        w.click("filter-project", cx);
        w.scroll("filter-done", down, cx);
        assert!(view.read(cx).calendar.month.contains(day()));
        w.press("escape", cx);
        w.click("issue-API-1", cx);
        assert_eq!(
            w.find("calendar-scroll").bounds().right(),
            w.find("day-panel").bounds().left()
        );
        w.scroll("day-panel", down, cx);
        assert!(view.read(cx).grid.panel.is_some());
        assert!(view.read(cx).calendar.month.contains(day()));
    })
    .unwrap();
}

#[gpui_kit::test]
fn wheel_burst_stays_inside_grid_until_a_pause(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(800.), px(400.)));
    let wheel = |cx: &mut TestAppContext, lines| {
        cx.update_window(handle, |_, w, cx| {
            w.scroll("calendar-scroll", ScrollDelta::Lines(point(0., lines)), cx);
            view.read(cx).calendar.month
        })
        .unwrap()
    };
    let december = mogu_calendar::Month::new(2026, 12).unwrap();
    assert_eq!(wheel(cx, -100.), december);
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_millis(60));
        assert_eq!(wheel(cx, -0.75), december);
    }
    cx.executor().advance_clock(Duration::from_millis(200));
    assert_eq!(wheel(cx, -0.75), december.next().unwrap());
    assert_eq!(wheel(cx, -0.75), december.next().unwrap());
    cx.update_window(handle, |_, _, cx| {
        assert_eq!(view.read(cx).grid.scroll.offset().y, px(0.));
    })
    .unwrap();
    assert_eq!(wheel(cx, 0.75), december);
}

#[gpui_kit::test]
fn slide_connects_shared_weeks_and_reverses_in_place(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    let shared = day().iter_days().nth(3).unwrap().num_days_from_ce();
    let first = day().num_days_from_ce() - 25;
    let step = |cx: &mut TestAppContext, ms, wheel: f32| {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.update_window(handle, |_, w, cx| {
            w.simulate_next_frame(cx);
            w.render_frame(cx);
            if wheel != 0. {
                w.scroll("calendar-scroll", ScrollDelta::Lines(point(0., wheel)), cx);
            }
            let current = view.read(cx);
            let y = w.find(shared).bounds().top();
            if current.grid.slide.is_some() {
                if current.calendar.month.contains(day()) {
                    let last = w.find(shared + 6).bounds();
                    let leaving = w.find(("leaving", (shared + 7) as u32)).bounds();
                    assert!((leaving.top() - last.bottom()).abs() < px(1.1));
                } else {
                    assert!(w.try_find("issue-API-1").is_none());
                    let before = w.find(("leaving", (shared - 7) as u32)).bounds();
                    assert!((y - before.bottom()).abs() < px(2.));
                }
            }
            y
        })
        .unwrap()
    };
    let start = step(cx, 0, 0.);
    let entered = step(cx, 0, -1.);
    assert!((entered - start).abs() <= px(1.));
    let during = step(cx, 55, 0.);
    assert!(during < entered);
    let reverse = step(cx, 0, 1.);
    assert!((reverse - during).abs() <= px(1.));
    let back = step(cx, 50, 0.);
    assert!(back > reverse && back < start);
    assert_eq!(step(cx, 250, 0.), start);
    cx.update_window(handle, |_, w, cx| {
        assert!(view.read(cx).grid.slide.is_none());
        assert!(w.try_find(("leaving", (shared + 7) as u32)).is_none());
        assert!(w.find(first).bounds().top() < start);
    })
    .unwrap();
}

#[gpui_kit::test]
fn reduced_motion_filters_and_session_change_end_the_slide(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.update_window(handle, |_, w, cx| {
        let scroll = |w: &mut Window, cx: &mut App, amount| {
            w.scroll("calendar-scroll", ScrollDelta::Lines(point(0., amount)), cx);
            view.read(cx).grid.slide.is_some()
        };
        cx.set_reduce_motion(true);
        assert!(!scroll(w, cx, -1.));
        assert!(!view.read(cx).calendar.month.contains(day()));
        cx.set_reduce_motion(false);
        assert!(scroll(w, cx, 1.));
        w.click("mine", cx);
        assert!(view.read(cx).grid.slide.is_none());
        assert!(scroll(w, cx, -1.));
        view.update(cx, |v, cx| {
            v.start_demo(w, cx);
            assert!(v.grid.slide.is_none());
        });
        assert!(scroll(w, cx, 1.));
        cx.set_reduce_motion(true);
        w.render_frame(cx);
        assert!(view.read(cx).grid.slide.is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn sustained_wheel_can_continue_without_a_dead_pause(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    let month = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, w, cx| {
            w.scroll("calendar-scroll", ScrollDelta::Lines(point(0., -0.75)), cx);
            view.read(cx).calendar.month
        })
        .unwrap()
    };
    let january = month(cx);
    for _ in 0..3 {
        cx.executor().advance_clock(Duration::from_millis(60));
        assert_eq!(month(cx), january);
    }
    cx.executor().advance_clock(Duration::from_millis(60));
    assert_eq!(month(cx), january.next().unwrap());
}

#[gpui_kit::test]
fn long_identifiers_never_force_horizontal_scroll_or_cover_saturday(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    let long_id = "VERY-LONG-PLATFORM-IDENTIFIER-123456789";
    let saturday = day().iter_days().nth(2).unwrap();
    let key = saturday.num_days_from_ce();
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, cx| {
            let mut rows = demo::issues();
            rows[4].identifier = long_id.into();
            rows[4].due_date = saturday;
            let request = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(request, Ok(rows), w, cx);
        });
        w.render_frame(cx);
        w.click_at(key, point(px(12.), px(12.)), cx);
    })
    .unwrap();

    for (width, height, scale) in [
        (1050., 730., 1.),
        (640., 440., 2.),
        (768., 620., 1.25),
        (1680., 980., 1.5),
    ] {
        cx.simulate_window_scale_factor_change(handle, scale);
        cx.simulate_window_resize(handle, size(px(width), px(height)));
        cx.update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            for detail in [false, true] {
                let calendar = w.find("calendar-scroll").bounds();
                let panel = w.find("day-panel").bounds();
                assert!((calendar.right() - panel.left()).abs() < px(0.01));
                assert_eq!(view.read(cx).grid.scroll.max_offset().x, px(0.));
                for day in view.read(cx).calendar.month.visible_dates() {
                    let cell = w.find(day.num_days_from_ce()).bounds();
                    assert!(
                        cell.left() >= calendar.left()
                            && cell.right() <= calendar.right() + px(0.01)
                    );
                    assert!(cell.size.width >= px(46.));
                }
                let issue = w.find("issue-API-2");
                assert!(issue.label().unwrap().contains(long_id));
                let bounds = issue.bounds();
                assert!(
                    bounds.left() >= w.find(key).bounds().left()
                        && bounds.right() <= w.find(key).bounds().right()
                );
                if !detail {
                    if width == 640. {
                        assert_eq!(w.find("more-2026-12-24").label(), Some("+4개 더 보기"));
                    }
                    w.press("enter", cx);
                    assert_eq!(w.find("issue-detail").label(), Some(long_id));
                } else {
                    w.press("escape", cx);
                    assert_eq!(w.find("list-API-2").focused(), Some(true));
                }
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn compact_count_returns_focus_to_its_date_when_full_rows_reappear(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    cx.simulate_window_resize(handle, size(px(640.), px(960.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click(day().pred_opt().unwrap().num_days_from_ce(), cx);
        w.click("more-2026-12-24", cx);
        assert_eq!(w.find("list-API-1").focused(), Some(true));
        w.press("escape", cx);
        assert!(view.read(cx).grid.panel.is_none());
        assert!(w.try_find("more-2026-12-24").is_none());
        assert_eq!(w.find(day().num_days_from_ce()).focused(), Some(true));
    })
    .unwrap();
}

#[test]
fn saturday_is_blue_except_on_holidays_and_independent_of_the_accent() {
    use crate::{Accent, Mode, theme::contrast};
    use gpui_kit::WindowAppearance;
    let saturday = Date::from_ymd_opt(2026, 12, 19).unwrap();
    let sunday = saturday.succ_opt().unwrap();
    for mode in [Mode::Dark, Mode::Light] {
        for accent in [Accent::Custom(0x4263eb), Accent::Monochrome] {
            let p = mode.resolve(WindowAppearance::Light, accent);
            assert_eq!(super::date_ink(saturday, true, false, p), p.saturday);
            assert_eq!(
                super::date_ink(saturday, false, false, p),
                p.adjacent_saturday
            );
            assert_eq!(super::date_ink(saturday, true, true, p), p.holiday);
            assert_eq!(
                super::date_ink(saturday, false, true, p),
                p.adjacent_holiday
            );
            assert_eq!(super::date_ink(sunday, true, false, p), p.holiday);
            for ink in [p.text, p.muted, p.adjacent_text] {
                assert!(contrast(ink, p.card) >= 4.5);
            }
        }
    }
}
