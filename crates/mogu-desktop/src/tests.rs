use super::{
    Accent, BUTTON, DAY, Date, Datelike, Mode, MonthView, date_label, month_heading, today,
};
use gpui_kit::StatefulInteractiveElement;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, Quad, TestAppContext, WindowOptions, px, size,
};

#[test]
fn display_dates_keep_their_year_and_calendar_day() {
    let date = Date::from_ymd_opt(2026, 12, 23).unwrap();
    assert_eq!(date_label(date, "ko-KR"), "2026. 12. 23.(수)");
    assert_eq!(date_label(date, "en-US"), "Wed, Dec 23, 2026");
    let next = Date::from_ymd_opt(2027, 1, 1).unwrap();
    assert_eq!(date_label(next, "ko"), "2027. 01. 01.(금)");
    assert_eq!(date_label(next, "en"), "Fri, Jan 1, 2027");
}

const ACCENTS: [Accent; 12] = [
    Accent::ButterYellow,
    Accent::TangerineOrange,
    Accent::CoralPink,
    Accent::Lime,
    Accent::Lavender,
    Accent::Monochrome,
    Accent::Custom(0x4263eb),
    Accent::Custom(0x000000),
    Accent::Custom(0xffffff),
    Accent::Custom(0x909090),
    Accent::Custom(0x676767),
    Accent::Custom(0x00ff00),
];

fn open(cx: &mut TestAppContext, date: Date) -> (AnyWindowHandle, Entity<MonthView>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        super::set_locale("ko");
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let mut view = MonthView::new(date, window, cx);
                view.access.show_test_calendar();
                view
            })
        })
        .unwrap()
    })
}

#[gpui_kit::test]
fn select_day_and_navigate_with_month_buttons(cx: &mut TestAppContext) {
    let date = Date::from_ymd_opt(2026, 12, 24).unwrap();
    let (handle, view) = open(cx, date);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(date.num_days_from_ce(), cx);
        assert_eq!(view.read(cx).calendar.selected, Some(date));
        window.click("next", cx);
        assert_eq!(
            view.read(cx).calendar.month.first().to_string(),
            "2027-01-01"
        );
        assert_eq!(view.read(cx).calendar.selected, None);
        window.click("previous", cx);
        assert!(view.read(cx).calendar.month.contains(date));
        window.click("today", cx);
        assert!(view.read(cx).calendar.month.contains(today()));
    })
    .unwrap();
}

#[test]
fn month_heading_has_one_visual_format_and_localized_accessible_names() {
    for (year, month, title, ko, en) in [
        (2026, 9, "2026. 09", "2026년 9월", "September 2026"),
        (2026, 10, "2026. 10", "2026년 10월", "October 2026"),
        (2026, 12, "2026. 12", "2026년 12월", "December 2026"),
        (2027, 1, "2027. 01", "2027년 1월", "January 2027"),
    ] {
        let date = Date::from_ymd_opt(year, month, 1).unwrap();
        for (language, label) in [("ko", ko), ("en", en), ("ko-KR", ko), ("en-US", en)] {
            let (text, spoken) = month_heading(date, language);
            assert_eq!(text, title);
            assert_eq!(spoken, label);
        }
    }
}

#[gpui_kit::test]
fn month_buttons_stay_in_place_across_month_and_year_changes(cx: &mut TestAppContext) {
    let (handle, view) = open(cx, Date::from_ymd_opt(2026, 1, 1).unwrap());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let buttons = ["month-heading", "previous", "today", "next"];
        let initial = buttons.map(|id| window.find(id).bounds());
        for _ in 0..12 {
            window.click("next", cx);
            window.render_frame(cx);
            let month = view.read(cx).calendar.month.first();
            assert_eq!(
                buttons.map(|id| window.find(id).bounds()),
                initial,
                "{month}"
            );
        }
        assert_eq!(view.read(cx).calendar.month.first().year(), 2027);
    })
    .unwrap();
}

#[gpui_kit::test]
fn adjacent_dates_keep_their_own_holidays_and_background_across_navigation(
    cx: &mut TestAppContext,
) {
    let christmas = Date::from_ymd_opt(2026, 12, 25).unwrap();
    let new_year = Date::from_ymd_opt(2027, 1, 1).unwrap();
    let (handle, view) = open(cx, christmas);
    cx.update_window(handle, |_, window, cx| {
        for mode in [Mode::Light, Mode::Dark] {
            view.update(cx, |view, cx| {
                view.mode = mode;
                cx.notify();
            });
            window.render_frame(cx);
            let palette = mode.resolve(window.appearance(), Accent::default());
            for (date, suffix, adjacent) in [
                (
                    Date::from_ymd_opt(2026, 11, 29).unwrap(),
                    "2026-11-29",
                    true,
                ),
                (christmas, "2026-12-25, 성탄절", false),
                (new_year, "2027-01-01, 신정", true),
            ] {
                let cell = window.find(date.num_days_from_ce());
                assert!(cell.label().unwrap().ends_with(suffix));
                let center = cell.bounds().scale(window.scale_factor()).center();
                assert_eq!(
                    window
                        .painted_quads()
                        .iter()
                        .any(|q| q.background.as_solid() == Some(palette.adjacent.into())
                            && q.bounds.contains(&center)),
                    adjacent
                );
            }
        }
        window.click(new_year.num_days_from_ce(), cx);
        assert_eq!(view.read(cx).calendar.selected, Some(new_year));
        assert!(view.read(cx).calendar.month.contains(christmas));
        window.click("next", cx);
        window.render_frame(cx);
        let jan = window.find(new_year.num_days_from_ce());
        assert!(jan.label().unwrap().ends_with("2027-01-01, 신정"));
        let center = jan.bounds().scale(window.scale_factor()).center();
        let dark = Mode::Dark.resolve(window.appearance(), Accent::default());
        assert!(
            !window
                .painted_quads()
                .iter()
                .any(|q| q.background.as_solid() == Some(dark.adjacent.into())
                    && q.bounds.contains(&center))
        );
    })
    .unwrap();
}

#[test]
fn holiday_names_follow_the_language_without_changing_the_country() {
    use super::holiday_label;
    let overlap = Date::from_ymd_opt(2025, 5, 5).unwrap();
    assert_eq!(
        holiday_label(overlap, "ko-KR").as_deref(),
        Some("어린이날 · 부처님오신날")
    );
    assert_eq!(
        holiday_label(overlap, "en-US").as_deref(),
        Some("Children's Day · Buddha's Birthday")
    );
    assert_eq!(
        holiday_label(overlap.succ_opt().unwrap(), "ko").as_deref(),
        Some("대체공휴일")
    );
    assert!(holiday_label(Date::from_ymd_opt(2026, 12, 6).unwrap(), "ko").is_none());
}

#[gpui_kit::test]
fn keyboard_navigation_and_adjacent_day(cx: &mut TestAppContext) {
    let date = Date::from_ymd_opt(2026, 12, 1).unwrap();
    let (handle, view) = open(cx, date);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("tab", cx);
        assert_eq!(window.find("account").focused(), Some(true));
        window.press("enter", cx);
        assert_eq!(window.find("settings-close").focused(), Some(true));
        for id in [
            "system",
            "light",
            "dark",
            "custom-accent",
            "butter-yellow",
            "tangerine-orange",
            "coral-pink",
            "lime",
            "lavender",
            "monochrome",
            "ko",
            "en",
            "disconnect",
        ] {
            window.press("tab", cx);
            assert_eq!(window.find(id).focused(), Some(true), "{id}");
        }
        window.press("space", cx);
        assert_eq!(window.find("cancel").focused(), Some(true));
        window.press("escape", cx);
        assert_eq!(window.find("disconnect").focused(), Some(true));
        window.press("escape", cx);
        assert_eq!(window.find("account").focused(), Some(true));
        window.press("tab", cx);
        assert_eq!(window.find("previous").focused(), Some(true));
        window.press("enter", cx);
        assert_eq!(view.read(cx).calendar.month.first().month(), 11);
        window.press("tab", cx);
        window.press("tab", cx);
        assert_eq!(window.find("next").focused(), Some(true));
        window.press("space", cx);
        assert_eq!(view.read(cx).calendar.month.first(), date);
        window.press("tab", cx);
        assert_eq!(window.find("panel-sidebar").focused(), Some(true));
        window.press("tab", cx);
        let first = view.read(cx).calendar.month.visible_dates().next().unwrap();
        assert_eq!(window.find(first.num_days_from_ce()).focused(), Some(true));
        window.press("space", cx);
        assert_eq!(view.read(cx).calendar.selected, Some(first));
        assert_eq!(view.read(cx).calendar.month.first(), date);
        assert!(window.try_find("day-empty").is_some());
        window.press("escape", cx);
        for key in ["right", "right", "down", "up"] {
            window.press(key, cx);
        }
        assert_eq!(window.find(date.num_days_from_ce()).focused(), Some(true));
        assert_eq!(view.read(cx).calendar.selected, Some(first));
        window.press("enter", cx);
        assert_eq!(view.read(cx).calendar.selected, Some(date));
        window.press("escape", cx);
        window.press("shift-tab", cx);
        assert_eq!(
            window
                .find(date.pred_opt().unwrap().num_days_from_ce())
                .focused(),
            Some(true)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn today_selection_and_keyboard_ring_survive_theme_changes(cx: &mut TestAppContext) {
    let date = today();
    let (handle, view) = open(cx, date);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let id = date.num_days_from_ce();
        window.click(id, cx);
        window.press("enter", cx);
        for mode in [Mode::Light, Mode::Dark] {
            for accent in ACCENTS {
                view.update(cx, |view, cx| {
                    view.mode = mode;
                    view.accent = accent;
                    cx.notify();
                });
                window.render_frame(cx);
                let colors = mode.resolve(window.appearance(), accent);
                let day = window.find(id);
                assert_eq!(day.focused(), Some(true));
                assert_eq!(day.selected(), Some(true));
                assert!(day.label().unwrap().contains("오늘"));
                let scale = window.scale_factor();
                let cell = day.bounds().scale(scale);
                let button = window.find("today").bounds().scale(scale);
                let quads = window.painted_quads();
                let filled = |q: &Quad| q.background.as_solid() == Some(colors.accent.fill.into());
                assert!(
                    !quads
                        .iter()
                        .any(|q| filled(q) && button.contains(&q.bounds.center()))
                );
                let circle = quads
                    .iter()
                    .find(|q| {
                        filled(q)
                            && cell.contains(&q.bounds.center())
                            && q.corner_radii.top_left >= px(DAY / 2.).scale(scale)
                    })
                    .expect("today's circle must be visible inside the selected day");
                assert_eq!(circle.bounds.size, size(px(DAY), px(DAY)).scale(scale));
                // Leave a visible gap after the focus outline, gap and selection border.
                let inside = cell.inset(px(8.).scale(scale));
                assert!(inside.contains(&circle.bounds.origin));
                assert!(inside.contains(&circle.bounds.bottom_right()));
                assert!(
                    quads
                        .iter()
                        .any(|q| q.border_color == colors.accent.stroke.into()
                            && q.bounds == cell.inset(px(4.).scale(scale))
                            && q.content_mask.bounds.size.height == px(2.).scale(scale))
                );
                assert!(quads.iter().any(|q| q.border_color == colors.focus.into()
                    && q.bounds == cell
                    && q.content_mask.bounds.size.height == px(2.).scale(scale)));
            }
        }
    })
    .unwrap();
}

#[test]
fn system_follows_os_while_explicit_modes_and_accents_stay_fixed() {
    use gpui_kit::WindowAppearance::*;
    assert_eq!(
        Mode::default()
            .resolve(Light, Accent::default())
            .accent
            .fill,
        gpui_kit::rgb(0xffd84d)
    );
    for accent in ACCENTS {
        let light = Mode::Light.resolve(Dark, accent);
        let dark = Mode::Dark.resolve(Light, accent);
        assert_ne!(light.surface, dark.surface);
        assert_eq!(Mode::Light.resolve(Light, accent), light);
        assert_eq!(Mode::Dark.resolve(Dark, accent), dark);
        for appearance in [Light, VibrantLight] {
            assert_eq!(Mode::System.resolve(appearance, accent), light);
        }
        for appearance in [Dark, VibrantDark] {
            assert_eq!(Mode::System.resolve(appearance, accent), dark);
        }
    }
}

#[test]
fn contrast_and_non_accent_roles_are_preserved() {
    use super::theme::contrast;
    use gpui_kit::WindowAppearance;
    for system in [WindowAppearance::Light, WindowAppearance::Dark] {
        let base = Mode::System.resolve(system, Accent::default());
        for accent in ACCENTS {
            let p = Mode::System.resolve(system, accent);
            assert_eq!(
                super::Palette {
                    accent: base.accent,
                    ..p
                },
                base
            );
            assert!(contrast(p.accent.fill, p.accent.foreground) >= 4.5);
            for bg in [p.surface, p.subtle, p.adjacent] {
                assert!(contrast(p.accent.stroke, bg) >= 3.);
                assert!(contrast(p.focus, bg) >= 3.);
                for fg in [
                    p.text,
                    p.muted,
                    p.warning,
                    p.error,
                    p.holiday,
                    p.saturday,
                    p.adjacent_saturday,
                    p.adjacent_text,
                    p.adjacent_holiday,
                ] {
                    assert!(contrast(fg, bg) >= 4.5);
                }
            }
        }
    }
}

#[gpui_kit::test]
fn long_labels_fit_the_shared_button(cx: &mut TestAppContext) {
    use gpui_kit::{
        Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, TestSupportExt,
        Window, div,
    };
    const LABELS: [&str; 2] = [
        "다음 달에 마감되는 모든 프로젝트의 작업 확인하기",
        "Show all tasks due next month across every project",
    ];
    struct Samples(Mode);
    impl Render for Samples {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let colors = self.0.resolve(window.appearance(), Accent::default());
            div()
                .font(super::theme::system_font())
                .bg(colors.surface)
                .w(px(640.))
                .flex()
                .flex_col()
                .items_start()
                .children(LABELS.map(|label| {
                    super::button_face(label, None, colors)
                        .id(label)
                        .test_support()
                        .aria_label(label)
                }))
        }
    }
    let (handle, samples) = cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Samples(Mode::Light))
        })
        .unwrap()
    });
    cx.update_window(handle, |_, window, cx| {
        for mode in [Mode::Light, Mode::Dark] {
            samples.update(cx, |samples, cx| {
                samples.0 = mode;
                cx.notify();
            });
            window.render_frame(cx);
            for label in LABELS {
                let button = window.find(label);
                assert_eq!(button.label(), Some(label));
                let size = button.bounds().size;
                assert_eq!(size.height, px(BUTTON));
                assert!(size.width > px(200.) && size.width < px(640.));
            }
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn holiday_and_issue_contrast_on_painted_day_backgrounds(cx: &mut TestAppContext) {
    use super::theme::contrast;

    fn background(
        window: &gpui_kit::Window,
        date: Date,
        selected: bool,
        p: super::Palette,
    ) -> gpui_kit::Rgba {
        let cell = window.find(date.num_days_from_ce());
        assert_eq!(cell.selected(), Some(selected));
        let scale = window.scale_factor();
        let bounds = cell.bounds().scale(scale);
        let quads = window.painted_quads();
        if selected {
            assert!(quads.iter().any(|q| {
                q.bounds == bounds.inset(px(4.).scale(scale))
                    && q.border_color == p.accent.stroke.into()
            }));
        }

        // Composite every painted layer inside the cell, away from the borders.
        let center = bounds.center();
        quads
            .iter()
            .filter(|q| q.bounds.contains(&center) && q.content_mask.bounds.contains(&center))
            .filter_map(|q| q.background.as_solid())
            .fold(p.surface, |bg, layer| bg.blend(layer.into()))
    }

    let christmas = Date::from_ymd_opt(2026, 12, 25).unwrap();
    let new_year = Date::from_ymd_opt(2027, 1, 1).unwrap();
    let (handle, view) = open(cx, christmas);
    cx.simulate_window_resize(handle, size(px(1100.), px(740.)));
    cx.update_window(handle, |_, window, cx| {
        for mode in [Mode::Light, Mode::Dark] {
            for accent in ACCENTS {
                let p = mode.resolve(window.appearance(), accent);
                for (date, inks) in [
                    (new_year, [p.adjacent_text, p.adjacent_holiday].as_slice()),
                    (
                        christmas,
                        [p.text, p.muted, p.holiday, p.saturday].as_slice(),
                    ),
                ] {
                    let id = date.num_days_from_ce();
                    view.update(cx, |view, cx| {
                        view.mode = mode;
                        view.accent = accent;
                        view.calendar.selected = None;
                        cx.notify();
                    });
                    for selected in [false, true] {
                        if selected {
                            window.click(id, cx);
                        }
                        for hovered in [false, true] {
                            if hovered {
                                window.hover(id, cx);
                            } else {
                                window.hover("previous", cx);
                            }
                            let bg = background(window, date, selected, p);
                            let expected = match (date == new_year, hovered, selected) {
                                (true, false, _) => p.adjacent,
                                (false, true, _) => p.subtle,
                                (false, false, true) => {
                                    let opacity = if mode == Mode::Dark { 0.17 } else { 0.06 };
                                    p.surface.blend(p.accent.fill.alpha(opacity))
                                }
                                _ => p.surface,
                            };
                            let case = format!(
                                "{date} {mode:?} {accent:?} selected={selected} hovered={hovered}"
                            );
                            assert!(
                                contrast(bg, expected) < 1.001,
                                "{case}: {bg:?} vs {expected:?}"
                            );
                            for &ink in inks {
                                let ratio = contrast(ink, bg);
                                assert!(ratio >= 4.5, "{case}: {ink:?} on {bg:?}: {ratio}");
                            }
                        }
                        if selected {
                            window.press("escape", cx);
                        }
                    }
                }
            }
        }
    })
    .unwrap();
}

#[test]
fn custom_accents_keep_the_exact_fill_and_legible_edges_and_filter_text() {
    use super::theme::contrast;
    use gpui_kit::{WindowAppearance, rgb};
    let samples = (0..=255).map(|v| v * 0x010101).chain([
        0x4263eb, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff,
    ]);
    for value in samples {
        for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
            let p = Mode::System.resolve(appearance, Accent::Custom(value));
            let a = p.accent;
            assert_eq!(a.fill, rgb(value));
            assert!(contrast(a.fill, a.foreground) >= 4.5);
            for bg in [
                p.surface,
                p.adjacent,
                p.subtle,
                p.card,
                p.day_tint(true),
                p.day_tint(false),
            ] {
                assert!(contrast(a.stroke, bg) >= 3., "{value:06X} {appearance:?}");
            }
            let (tint, ink) = p.active_filter();
            assert!(contrast(tint, ink) >= 4.5);
            assert!(contrast(p.divider, ink) >= 4.5);
            for fg in [p.text, p.holiday, p.saturday] {
                assert!(contrast(fg, p.day_tint(true)) >= 4.5);
            }
            for fg in [p.adjacent_text, p.adjacent_holiday, p.adjacent_saturday] {
                assert!(contrast(fg, p.day_tint(false)) >= 4.5);
            }
        }
    }
}
