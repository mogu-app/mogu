use super::{ACCENTS, Accent, Date, Mode, MonthView, Theme, ThemeMode};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, Entity, TestAppContext, WindowOptions, px, size};
use mogu_platform::Preferences;
use std::sync::{Arc, Mutex};

fn open(
    cx: &mut TestAppContext,
    prefs: Preferences,
    demo: bool,
) -> (AnyWindowHandle, Entity<MonthView>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let mut view =
                    MonthView::new(Date::from_ymd_opt(2026, 12, 24).unwrap(), window, cx);
                view.local.prefs = prefs;
                view.apply_preferences(window, cx);
                if demo {
                    view.start_demo(window, cx);
                }
                view
            })
        })
        .unwrap()
    })
}

#[gpui_kit::test]
fn demo_choices_preserve_calendar_and_snapshot(cx: &mut TestAppContext) {
    let (handle, view) = open(cx, Preferences::default(), true);
    cx.simulate_window_resize(handle, size(px(900.), px(800.)));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("all", cx);
        let initial = view.read(cx).board.last_success();
        let date = Date::from_ymd_opt(2026, 12, 17).unwrap();
        view.update(cx, |view, _| view.calendar.selected = Some(date));
        window.click("account", cx);
        assert_eq!(window.find("butter-yellow").selected(), Some(true));
        assert_eq!(window.find("disconnect").label(), Some("데모 종료"));
        for (id, mode, kit) in [
            ("light", Mode::Light, ThemeMode::Light),
            ("dark", Mode::Dark, ThemeMode::Dark),
            ("system", Mode::System, window.appearance().into()),
        ] {
            window.click(id, cx);
            assert_eq!(view.read(cx).mode, mode);
            assert_eq!(Theme::global(cx).mode, kit);
            for (accent, key, ko, _) in ACCENTS {
                window.click(key, cx);
                assert_eq!(window.find(key).label(), Some(ko));
                assert_eq!(window.find(key).selected(), Some(true));
                assert_eq!(window.find(key).checked(), Some(true));
                assert_eq!(view.read(cx).accent, accent);
                assert_eq!(view.read(cx).local.prefs.accent, key);
                assert_eq!(
                    Theme::global(cx).primary,
                    mode.resolve(window.appearance(), accent).accent.fill.into()
                );
            }
        }
        window.click("lavender", cx);
        for (id, light, dark) in [
            ("light", false, false),
            ("dark", true, true),
            ("system", false, true),
        ] {
            window.click(id, cx);
            use gpui_kit::WindowAppearance::{Dark, Light};
            for (system, expected) in [(Dark, dark), (Light, light), (Dark, dark)] {
                view.update(cx, |app, cx| app.appearance_changed(system, window, cx));
                let kit = Theme::global(cx);
                assert_eq!(kit.is_dark(), expected);
                assert_eq!(
                    kit.primary,
                    view.read(cx)
                        .mode
                        .resolve(system, Accent::Lavender)
                        .accent
                        .fill
                        .into()
                );
            }
        }
        window.click("settings-close", cx);
        assert_eq!(window.find("account").focused(), Some(true));
        assert_eq!(view.read(cx).calendar.selected, Some(date));
        assert!(view.read(cx).board.filters().is_all());
        assert_eq!(view.read(cx).board.last_success(), initial);
    })
    .unwrap();
}

#[gpui_kit::test]
fn language_and_appearance_survive_restart(cx: &mut TestAppContext) {
    // Kit's locale is process-global. Keep English out of parallel Korean UI tests.
    if std::env::var_os("MOGU_LOCALE_TEST").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env("MOGU_LOCALE_TEST", "1")
            .arg("language_and_appearance_survive_restart")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let saved = Arc::new(Mutex::new(Preferences::default()));
    let output = saved.clone();
    let (handle, view) = open(cx, Preferences::default(), false);
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| {
            view.local.use_test_writer(cx, move |prefs| {
                *output.lock().unwrap() = prefs.clone();
                true
            });
            view.access.saved_key = true;
        });
        window.render_frame(cx);
        window.click("language", cx);
        #[cfg(target_os = "macos")]
        assert!(cx.get_menus().unwrap().iter().any(|m| m.name == "View"));
        assert_eq!(window.find("remove-key").label(), Some("Remove saved key"));
        window.click("remove-key", cx);
        assert_eq!(window.find("cancel").focused(), Some(true));
        window.click("cancel", cx);
        assert_eq!(window.find("remove-key").focused(), Some(true));
        view.update(cx, |view, cx| {
            view.access.show_test_calendar();
            cx.notify();
        });
        window.render_frame(cx);
        window.click("account", cx);
        for (_, key, _, en) in ACCENTS {
            assert_eq!(window.find(key).label(), Some(en));
        }
        for id in ["ko", "en", "dark", "lime"] {
            window.click(id, cx);
            assert_eq!(window.find(id).selected(), Some(true));
        }
    })
    .unwrap();
    cx.run_until_parked();
    let prefs = saved.lock().unwrap().clone();
    assert_eq!(prefs.language, "en");
    let (handle, view) = open(cx, prefs, false);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("advanced", cx);
        window.click("personal", cx);
        assert_eq!(window.find("continue").label(), Some("Connect"));
        assert_eq!(Theme::global(cx).mode, ThemeMode::Dark);
        assert_eq!(view.read(cx).accent, Accent::Lime);
        window.click("language", cx);
        assert_eq!(window.find("continue").label(), Some("연결"));
        #[cfg(target_os = "macos")]
        assert!(cx.get_menus().unwrap().iter().any(|m| m.name == "보기"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn failed_save_retains_choice_and_warns_in_small_window(cx: &mut TestAppContext) {
    let mut prefs = Preferences::default();
    prefs.mode = "dark".into();
    prefs.accent = "unknown".into();
    let (handle, view) = open(cx, prefs, false);
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.simulate_window_scale_factor_change(handle, 2.);
    cx.update_window(handle, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| {
            view.access.show_test_calendar();
            view.local.use_test_writer(cx, |_| false);
            cx.notify();
        });
        window.render_frame(cx);
        window.click("account", cx);
        assert_eq!(window.find("dark").selected(), Some(true));
        assert_eq!(window.find("butter-yellow").selected(), Some(true));
        window.click("lavender", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("lavender").selected(), Some(true));
        assert!(
            window
                .find("settings-warning")
                .label()
                .unwrap()
                .contains("저장")
        );
        window.press("shift-tab", cx);
        assert_eq!(window.find("lime").focused(), Some(true));
        for _ in 0..5 {
            window.press("tab", cx);
        }
        window.render_frame(cx);
        assert_eq!(window.find("disconnect").focused(), Some(true));
        assert!(window.find("disconnect").bounds().bottom() <= window.viewport_size().height);
        window.press("enter", cx);
        assert_eq!(window.find("cancel").focused(), Some(true));
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(window.find("disconnect").focused(), Some(true));
        assert!(window.find("disconnect").bounds().bottom() <= window.viewport_size().height);
    })
    .unwrap();
}
