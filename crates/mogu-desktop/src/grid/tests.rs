use crate::{Date, Datelike, MonthView, demo};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, TestAppContext, WindowOptions, point, px, size,
};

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
fn resize_and_follow_refresh(cx: &mut TestAppContext) {
    let (handle, view) = open(cx);
    let boundary = cx
        .update_window(handle, |_, w, cx| {
            w.click("issue-API-2", cx);
            for key in ["detail-assignee", "detail-project"] {
                assert_eq!(w.find(key).label().unwrap(), "미지정");
            }
            let board = &view.read(cx).board;
            let days: Vec<_> = view
                .read(cx)
                .calendar
                .month
                .visible_dates()
                .map(|d| board.on_day(d))
                .collect();
            (super::min_width(&days, w) * 7 + 324) as f32
        })
        .unwrap();
    for (scale, width) in [
        (1.25, boundary),
        (1.5, boundary - 1.),
        (2., 540.),
        (1., boundary + 1.),
    ] {
        cx.simulate_window_scale_factor_change(handle, scale);
        cx.simulate_window_resize(handle, size(px(width), px(960.)));
        cx.update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            let expected = if width < boundary {
                width
            } else {
                width - 324.
            };
            // Bounds snap to whole device pixels.
            assert!(
                (f32::from(w.find("calendar-scroll").bounds().size.width) - expected).abs()
                    <= 1. / scale
            );
            assert_eq!(w.find("day-panel").bounds().size.width, px(324.));
            assert_eq!(w.find("panel-close").focused(), Some(true));
            assert_eq!(w.find("panel-date").label().unwrap(), "2026-12-31");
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
        assert_eq!(w.find("panel-date").label().unwrap(), "2027-01-01");
        view.update(cx, |v, cx| {
            let mut rows = demo::issues();
            rows.last_mut().unwrap().due_date = day();
            let key = v.board.request(v.calendar.month.range()).unwrap();
            v.receive(key, Ok(rows), w, cx);
        });
        w.render_frame(cx);
        assert_eq!(w.find("panel-date").label().unwrap(), "2026-12-24");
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
                assert!(
                    !w.painted_quads().iter().any(|q| q.bounds == bounds
                        && q.background.as_solid().is_some_and(|bg| bg.a > 0.))
                );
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
