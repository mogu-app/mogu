use crate::{Date, Datelike, Mode, MonthView, set_locale};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext, Window, WindowOptions, point, px, size};

#[gpui_kit::test]
fn split_survives_empty_day_navigation_detail_and_resize(cx: &mut TestAppContext) {
    // Kit's locale is process-global. Switch languages in an isolated process.
    if std::env::var_os("MOGU_SPLIT_TEST").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env("MOGU_SPLIT_TEST", "1")
            .arg("split_survives_empty_day_navigation_detail_and_resize")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let date = Date::from_ymd_opt(2026, 12, 24).unwrap();
    let empty = date.pred_opt().unwrap().num_days_from_ce();
    let (handle, view) = cx.update(|cx| {
        gpui_kit::init(cx);
        set_locale("ko");
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let mut view = MonthView::new(date, window, cx);
                view.start_demo(window, cx);
                view
            })
        })
        .unwrap()
    });
    let height = |w: &Window| w.find("panel-undated").bounds().size.height;
    cx.simulate_window_resize(handle, size(px(1440.), px(960.)));
    let preferred = cx
        .update_window(handle, |_, w, cx| {
            w.render_frame(cx);
            w.click("all", cx);
            w.click(empty, cx);
            assert_eq!(w.find("panel-date").label(), Some("2026. 12. 23.(수)"));
            assert!(w.try_find("day-empty").is_some());
            assert_eq!(w.find("panel-close").focused(), Some(true));
            let default = height(w);
            assert!(
                (default - w.find("day-panel").bounds().size.height * (2. / 3.)).abs() <= px(1.)
            );
            w.press("tab", cx);
            assert!(view.read(cx).grid.focus["panel-split"].is_focused(w));
            w.press("up", cx);
            assert_eq!(height(w), default + px(16.));
            w.press("down", cx);
            w.press("down", cx);
            assert_eq!(height(w), default - px(16.));
            w.press("enter", cx);
            assert_eq!(height(w), default);
            let start = w.find("panel-split").bounds().center() - point(px(0.), px(3.));
            w.drag(start, start + point(px(40.), px(96.)), cx);
            assert_eq!(height(w), default - px(96.));
            w.click("panel-next-day", cx);
            assert_eq!(view.read(cx).calendar.selected, Some(date));
            assert!(w.try_find("day-empty").is_none());
            assert!(w.find("list-API-1").label().unwrap().contains("유나"));
            w.click("list-API-1", cx);
            assert_eq!(w.find("panel-back").label(), Some("목록"));
            assert!(w.try_find("panel-date").is_none());
            assert_eq!(w.find("detail-due").label(), Some("2026. 12. 24.(목)"));
            assert!(w.try_find("panel-undated").is_none());
            assert!(w.try_find("panel-split").is_none());
            w.press("escape", cx);
            assert_eq!(w.find("list-API-1").focused(), Some(true));
            assert_eq!(height(w), default - px(96.));
            w.click("panel-previous-day", cx);
            assert_eq!(height(w), default - px(96.));
            assert!(w.try_find("day-empty").is_some());
            height(w)
        })
        .unwrap();

    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.update_window(handle, |_, w, cx| {
        set_locale("en");
        view.update(cx, |v, cx| {
            v.mode = Mode::Dark;
            v.grid.panel_width = Some(px(280.));
            cx.notify();
        });
        w.render_frame(cx);
        assert_eq!(
            w.find("calendar-scroll").bounds().right(),
            w.find("day-panel").bounds().left()
        );
        assert_eq!(w.find("panel-date").label(), Some("Wed, Dec 23, 2026"));
        assert_eq!(w.find("day-panel").bounds().size.width, px(280.));
        assert!(w.find("panel-close").bounds().right() <= w.find("day-panel").bounds().right());
        assert_eq!(w.find("panel-split").label(), Some("Undated list height"));
        assert!(height(w) < preferred);
        assert!(
            w.find("day-list")
                .bounds()
                .contains(&w.find("day-empty").bounds().center())
        );
        w.render_frame(cx);
        w.click("undated-toggle", cx);
        assert_eq!(height(w), px(44.));
        assert!(w.try_find("panel-split").is_none());
    })
    .unwrap();

    cx.simulate_window_resize(handle, size(px(1440.), px(960.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("undated-toggle", cx);
        assert_eq!(height(w), preferred);
        w.double_click("panel-split", cx);
        assert_eq!(height(w), preferred + px(96.));
        w.press("escape", cx);
        assert_eq!(w.find(empty).focused(), Some(true));
        let first = view.read(cx).calendar.month.visible_dates().next().unwrap();
        w.click(first.num_days_from_ce(), cx);
        w.click("panel-previous-day", cx);
        assert_eq!(w.find("panel-close").focused(), Some(true));
        assert_eq!(view.read(cx).calendar.selected, Some(first));
        w.click("panel-close", cx);
        w.click("mine", cx);
        w.click_at(date.num_days_from_ce(), point(px(11.), px(11.)), cx);
        assert!(!w.find("list-API-1").label().unwrap().contains("유나"));
        w.click("list-API-1", cx);
        assert_eq!(w.find("panel-back").label(), Some("List"));
        w.click("panel-back", cx);
        assert_eq!(w.find("list-API-1").focused(), Some(true));
        w.click("panel-close", cx);
        w.click("issue-API-1", cx);
        assert!(w.try_find("panel-back").is_none());
        assert!(w.try_find("panel-date").is_none());
        assert_eq!(w.find("detail-due").label(), Some("Thu, Dec 24, 2026"));
    })
    .unwrap();
}

#[test]
fn day_heading_abbreviates_weekdays_and_names_adjacent_years() {
    use super::header::list_date;

    let day = Date::from_ymd_opt(2026, 12, 23).unwrap();
    assert_eq!(list_date(day, 2026, false, "ko"), "12월 23일 수요일");
    assert_eq!(list_date(day, 2026, false, "en"), "Wednesday, Dec 23");
    assert_eq!(list_date(day, 2026, true, "ko"), "12월 23일(수)");
    assert_eq!(list_date(day, 2026, true, "en"), "Wed, Dec 23");
    let first = Date::from_ymd_opt(2027, 1, 1).unwrap();
    assert_eq!(list_date(first, 2026, true, "ko"), "2027년 1월 1일(금)");
    assert_eq!(list_date(first, 2026, true, "en"), "Fri, Jan 1, 2027");
}
