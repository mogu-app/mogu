//! Cross-platform interaction checks using GPUI's test window.
use super::{Date, Datelike, MonthView, demo, set_locale};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext, WindowOptions, px, size};
use std::time::Instant;

#[test]
fn malformed_offline_invocations_never_restore_credentials() {
    use super::{Launch, launch_mode};
    let parse = |raw: &str, debug| {
        launch_mode(
            &raw.split_whitespace().map(Into::into).collect::<Vec<_>>(),
            debug,
        )
    };
    for debug in [false, true] {
        assert_eq!(parse("", debug), Some(Launch::Normal));
        assert_eq!(
            parse("--smoke-test", debug),
            Some(Launch::Smoke { probe: false })
        );
        assert_eq!(parse("--demo", debug), debug.then_some(Launch::Preview));
        assert_eq!(
            parse("--smoke-test --probe-credentials", debug),
            debug.then_some(Launch::Smoke { probe: true })
        );
        for args in [
            "--unknown --demo",
            "--smoke-test --demo",
            "--probe-credentials",
            "--probe-credentials --smoke-test",
            "--smoke-test --unknown",
        ] {
            assert_eq!(parse(args, debug), None);
        }
    }
}

#[gpui_kit::test]
fn dense_and_empty_months(cx: &mut TestAppContext) {
    // GPUI Kit's locale is process-global. Avoid changing other tests to English.
    let english = std::env::var_os("MOGU_ENGLISH_LAYOUT").is_some();
    if !english {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .env("MOGU_ENGLISH_LAYOUT", "1")
            .args([
                "acceptance::dense_and_empty_months",
                "--exact",
                "--nocapture",
            ])
            .status()
            .unwrap();
        assert!(result.success());
    }
    let lang = if english { "en" } else { "ko" };
    let start = Instant::now();
    let (handle, view) = cx.update(|cx| {
        gpui_kit::init(cx);
        set_locale(lang);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let mut app = MonthView::new(Date::from_ymd_opt(2026, 12, 24).unwrap(), window, cx);
                app.start_demo(window, cx);
                app
            })
        })
        .unwrap()
    });
    cx.simulate_window_resize(handle, size(px(1050.), px(730.)));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let first = start.elapsed();
        window.click("all", cx);
        let items = dense_sample();
        let load = Instant::now();
        view.update(cx, |app, cx| {
            let key = app.board.request(app.calendar.month.range()).unwrap();
            app.receive(key, Ok(items), window, cx);
        });
        window.render_frame(cx);
        let dense = load.elapsed();
        let app = view.read(cx);
        assert_eq!(app.board.count(app.calendar.month), 31 * 40);
        let grid_top = window.find("calendar-scroll").bounds().top();
        let switch = Instant::now();
        window.click("previous", cx);
        let empty = switch.elapsed();
        let app = view.read(cx);
        assert_eq!(app.calendar.month.first().month(), 11);
        assert_eq!(app.board.count(app.calendar.month), 0);
        assert!(window.try_find("notice").is_none());
        assert_eq!(window.find("calendar-scroll").bounds().top(), grid_top);
        let back = Instant::now();
        window.click("next", cx);
        let restored = back.elapsed();
        let app = view.read(cx);
        assert_eq!(app.board.count(app.calendar.month), 5);
        let os = std::env::consts::OS;
        println!(
            "{os} {lang} first {first:?}, 1240 issues {dense:?}, empty {empty:?}, back {restored:?}"
        );
    })
    .unwrap();

    for (s, width, height) in [
        (1.25, 1440., 900.),
        (1.5, 1050., 730.),
        (1.5, 960., 720.),
        (1.75, 800., 600.),
        (2., 640., 440.),
    ] {
        cx.simulate_window_scale_factor_change(handle, s);
        cx.simulate_window_resize(handle, size(px(width), px(height)));
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.scale_factor(), s);
            assert_eq!(
                window.find("summary").label(),
                Some(if english {
                    "5 due this month"
                } else {
                    "이번 달 마감 5건"
                })
            );
            let summary = window.find("summary").bounds();
            let updated = window.find("updated").bounds();
            assert!(summary.left() >= window.find("next").bounds().right());
            assert!(updated.right() <= window.find("refresh").bounds().left());
            if width < 980. {
                assert!(summary.bottom() <= updated.top());
            }
            let filter = window.find("filter-toggle");
            assert_eq!(
                filter.label(),
                Some(if english { "Filters" } else { "필터" })
            );
            assert!(filter.bounds().right() <= px(width));
            if width >= 980. {
                assert!(filter.bounds().right() <= window.find("refresh").bounds().left());
                assert!(updated.right() <= window.find("mine").bounds().left());
            } else {
                assert!(filter.bounds().top() >= window.find("next").bounds().bottom());
            }
            // Adjacent rectangles can differ by a floating point rounding unit
            // when converted back from physical pixels at fractional DPI.
            let physical = |p: gpui_kit::Pixels| (f32::from(p) * s).round();
            let mut x = px(0.);
            for id in [
                "month-heading",
                "previous",
                "today",
                "next",
                "refresh",
                "account",
            ] {
                let bounds = window.find(id).bounds();
                assert!(
                    physical(bounds.left()) >= physical(x),
                    "{id} overlaps its neighbor at {width}px, {bounds:?}, previous right {x:?}"
                );
                assert!(bounds.right() <= px(width), "{id} exceeds {width}px");
                assert!(bounds.size.width > px(0.));
                x = bounds.right();
            }
            window.click("previous", cx);
            assert!(window.try_find("notice").is_none());
            window.click("next", cx);
            assert!(window.try_find("notice").is_none());
            let app = view.read(cx);
            assert_eq!(app.board.count(app.calendar.month), 5);
            if width == 640. {
                let title = "긴 제목 Display all characters in this very long title ".repeat(10);
                view.update(cx, |app, cx| {
                    let mut items = demo::issues();
                    let first = &mut items[0];
                    first.title = title.clone();
                    first.identifier = "PLATFORM-123456".into();
                    first.due_date = app.calendar.month.first();
                    let key = app.board.request(app.calendar.month.range()).unwrap();
                    app.receive(key, Ok(items), window, cx);
                });
                window.render_frame(cx);
                window.click("issue-APP-1", cx);
                assert_eq!(window.find("detail-title").label(), Some(title.as_str()));
                window.press("escape", cx);
                assert_eq!(window.find("issue-APP-1").focused(), Some(true));
            }
        })
        .unwrap();
    }
}

fn dense_sample() -> Vec<mogu_core::Issue> {
    let template = demo::issues().remove(0);
    (0..1240)
        .map(|n| {
            let mut row = template.clone();
            row.identifier = format!("APP-{}", n + 1);
            row.id = row.identifier.clone();
            row.title =
                "제품 출시 전 확인 항목과 긴 제목의 접근성 Check typography and keyboard focus "
                    .repeat(5);
            row.due_date = Date::from_ymd_opt(2026, 12, n / 40 + 1).unwrap();
            row
        })
        .collect()
}
