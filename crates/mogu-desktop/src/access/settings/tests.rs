use super::{ACCENTS, Accent, Date, Mode, MonthView, Theme, ThemeMode};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, TestAppContext, Window, WindowOptions, px, size,
};
use mogu_calendar::Datelike;
use mogu_linear::{LinearClient, OAuthAccess};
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

// Kit's locale is process-global. Keep English out of parallel Korean UI tests.
fn isolated_locale(test: &str) -> bool {
    if std::env::var_os("MOGU_LOCALE_TEST").is_some() {
        return true;
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .env("MOGU_LOCALE_TEST", "1")
        .arg(test)
        .status()
        .unwrap();
    assert!(status.success());
    false
}

fn check_rows(window: &Window) {
    let rows: [&[&str]; 4] = [
        &["system", "light", "dark"],
        &["butter-yellow", "tangerine-orange", "coral-pink"],
        &["lime", "lavender", "monochrome"],
        &["ko", "en"],
    ];
    let area = window.find("settings-scroll").bounds();
    let mut previous = area.top();
    for row in rows {
        let first = window.find(row[0]).bounds();
        assert!(first.top() >= previous, "{row:?}");
        let mut left = area.left();
        for id in row {
            let cell = window.find(*id).bounds();
            assert_eq!(cell.top(), first.top(), "{id}");
            assert!((cell.size.width - first.size.width).abs() <= px(1.), "{id}");
            assert!(cell.size.height >= px(36.), "{id}");
            assert!(cell.left() >= left && cell.right() <= area.right(), "{id}");
            left = cell.right();
        }
        previous = first.bottom();
    }
}

#[gpui_kit::test]
fn long_connection_stays_beside_disconnect_in_small_window(cx: &mut TestAppContext) {
    let (handle, view) = open(cx, Preferences::default(), true);
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.update_window(handle, |_, w, _| w.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        let mut identity = crate::demo::identity();
        identity.workspace.name = "긴 워크스페이스 이름 ".repeat(15);
        identity.viewer.name = "VeryLongAccountName".repeat(15);
        view.update(cx, |view, _| {
            let epoch = view.board.begin_session();
            view.board.attach(epoch, identity.clone(), None);
        });
        w.render_frame(cx);
        w.click("account", cx);
        w.press("shift-tab", cx);
        w.render_frame(cx);
        let account = w.find("settings-identity");
        let label = account.label().unwrap();
        assert!(label.contains(&identity.workspace.name));
        assert!(label.contains(&identity.viewer.name));
        let leave = w.find("disconnect");
        assert_eq!(leave.focused(), Some(true));
        assert!(account.bounds().right() <= leave.bounds().left());
        assert!(account.bounds().top() < leave.bounds().bottom());
        assert!(account.bounds().bottom() > leave.bounds().top());
        let area = w.find("settings-scroll").bounds();
        assert!(
            leave.bounds().bottom() <= area.bottom(),
            "leave {:?} in {:?}",
            leave.bounds(),
            area
        );
        assert!(leave.bounds().right() <= area.right());
    })
    .unwrap();
}

#[gpui_kit::test]
fn english_read_only_actions_fit_and_receive_focus(cx: &mut TestAppContext) {
    if !isolated_locale("english_read_only_actions_fit_and_receive_focus") {
        return;
    }
    let mut prefs = Preferences::default();
    prefs.language = "en".into();
    let (handle, view) = open(cx, prefs, false);
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.update_window(handle, |_, w, _| w.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |view, cx| {
            let mut identity = crate::demo::identity();
            identity.workspace.name = "Long workspace name ".repeat(16);
            identity.viewer.name = "LongAccountName".repeat(16);
            let epoch = view.board.begin_session();
            view.board.attach(epoch, identity, None);
            view.access.client = Some(Arc::new(LinearClient::offline_oauth(
                OAuthAccess::ReadOnly,
                |_| panic!("navigating settings should not send requests"),
            )));
            view.access.show_test_calendar();
            cx.notify();
        });
        w.render_frame(cx);
        w.click("account", cx);
        for (key, id) in [
            ("shift-tab", "disconnect"),
            ("shift-tab", "enable-edit"),
            ("tab", "disconnect"),
        ] {
            w.press(key, cx);
            w.render_frame(cx);
            assert_eq!(w.find(id).focused(), Some(true));
            let area = w.find("settings-scroll").bounds();
            let account = w.find("settings-identity").bounds();
            let edit = w.find("enable-edit");
            let disconnect = w.find("disconnect");
            assert_eq!(edit.label(), Some("Enable editing"));
            assert_eq!(disconnect.label(), Some("Disconnect"));
            assert!(account.right() <= edit.bounds().left());
            assert!(edit.bounds().right() <= disconnect.bounds().left());
            assert_eq!(edit.bounds().top(), disconnect.bounds().top());
            for bounds in [account, edit.bounds(), disconnect.bounds()] {
                assert!(bounds.size.width > px(0.));
                assert!(bounds.left() >= area.left() && bounds.right() <= area.right());
                assert!(bounds.top() >= area.top() && bounds.bottom() <= area.bottom());
            }
        }
    })
    .unwrap();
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
        window.click(date.num_days_from_ce(), cx);
        assert!(window.try_find("day-panel").is_some());
        window.click("account", cx);
        assert_eq!(window.find("butter-yellow").selected(), Some(true));
        assert_eq!(window.find("disconnect").label(), Some("데모 종료"));
        check_rows(window);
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
        assert!(window.try_find("day-panel").is_some());
        assert!(view.read(cx).board.filters().is_all());
        assert_eq!(view.read(cx).board.last_success(), initial);
    })
    .unwrap();
}

#[gpui_kit::test]
fn language_and_appearance_survive_restart(cx: &mut TestAppContext) {
    if !isolated_locale("language_and_appearance_survive_restart") {
        return;
    }
    let saved = Arc::new(Mutex::new(Preferences::default()));
    let output = saved.clone();
    let (handle, view) = open(cx, Preferences::default(), false);
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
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
        check_rows(window);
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
        check_rows(window);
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

fn replace_hex(window: &mut Window, cx: &mut gpui_kit::App, text: &str) {
    window.press(
        if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        },
        cx,
    );
    window.input(text, cx);
    window.render_frame(cx);
}

#[gpui_kit::test]
fn custom_preview_is_cancellable_and_never_overwrites_a_preset(cx: &mut TestAppContext) {
    let (handle, view) = open(cx, Preferences::default(), true);
    cx.simulate_window_resize(handle, size(px(900.), px(920.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("account", cx);
        assert_eq!(w.find("custom-accent").label(), Some("사용자 지정"));
        assert!(w.try_find("accent-picker").is_none());
        w.click("custom-accent", cx);
        assert_eq!(w.find("custom-accent").selected(), Some(true));
        assert_eq!(w.find("butter-yellow").selected(), Some(false));
        w.click("accent-hex", cx);
        for bad in ["#abc", "#09FF0000", "12345g", "한글"] {
            replace_hex(w, cx, bad);
            assert!(w.try_find("accent-error").is_some(), "{bad}");
            w.press("enter", cx);
            w.click("accent-done", cx);
            assert!(w.try_find("accent-picker").is_some());
            assert_eq!(view.read(cx).accent, Accent::ButterYellow);
            w.click("accent-hex", cx);
        }
        replace_hex(w, cx, "#4263eB");
        assert!(w.try_find("accent-error").is_none());
        assert_eq!(view.read(cx).accent, Accent::ButterYellow);
        w.press("escape", cx);
        assert_eq!(w.find("custom-accent").focused(), Some(true));
        assert!(w.try_find("accent-picker").is_none());
        assert_eq!(w.find("butter-yellow").selected(), Some(true));
        w.click("custom-accent", cx);
        w.press("left", cx);
        w.click("custom-accent", cx);
        assert!(w.try_find("accent-picker").is_none());
        assert_eq!(view.read(cx).accent, Accent::ButterYellow);
        w.click("custom-accent", cx);
        w.click("lime", cx);
        assert!(w.try_find("accent-picker").is_none());
        assert_eq!(view.read(cx).accent, Accent::Lime);
        w.click("custom-accent", cx);
        w.press("down", cx);
        w.click("settings-close", cx);
        w.click("account", cx);
        assert_eq!(w.find("lime").selected(), Some(true));
        assert!(w.try_find("accent-picker").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn custom_color_pointer_drags_clamp_and_sync_both_controls(cx: &mut TestAppContext) {
    use gpui_kit::point;
    let (handle, view) = open(cx, Preferences::default(), true);
    cx.simulate_window_resize(handle, size(px(860.), px(920.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("account", cx);
        w.click("custom-accent", cx);
        let sv = w.find("accent-sv").bounds();
        let hue = w.find("accent-hue").bounds();
        assert!(sv.bottom() <= hue.top() && hue.bottom() <= w.find("accent-done").bounds().top());
        w.drag(
            sv.center(),
            point(sv.right() + px(20.), sv.top() - px(20.)),
            cx,
        );
        w.click("accent-hue", cx);
        w.click("accent-done", cx);
        assert_eq!(view.read(cx).accent, Accent::Custom(0x00ffff));
        w.click("custom-accent", cx);
        w.drag(hue.center(), point(hue.left() - px(20.), sv.top()), cx);
        w.press("enter", cx);
        assert_eq!(view.read(cx).accent, Accent::Custom(0xff0000));
        w.click("custom-accent", cx);
        w.click("accent-sv", cx);
        w.click("accent-done", cx);
        assert_eq!(view.read(cx).accent, Accent::Custom(0x804040));
    })
    .unwrap();
}

#[gpui_kit::test]
fn custom_accent_keyboard_in_short_english_window_and_restart(cx: &mut TestAppContext) {
    if !isolated_locale("custom_accent_keyboard_in_short_english_window_and_restart") {
        return;
    }
    let saved = Arc::new(Mutex::new(Preferences::default()));
    let output = saved.clone();
    let mut prefs = Preferences::default();
    prefs.language = "en".into();
    prefs.mode = "dark".into();
    let (handle, view) = open(cx, prefs, false);
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.simulate_window_scale_factor_change(handle, 2.);
    cx.update_window(handle, |_, w, _| w.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |view, cx| {
            view.local.use_test_writer(cx, move |prefs| {
                *output.lock().unwrap() = prefs.clone();
                true
            });
            view.access.show_test_calendar();
            cx.notify();
        });
        w.render_frame(cx);
        w.click("account", cx);
        assert_eq!(w.find("custom-accent").label(), Some("Custom"));
        w.click("custom-accent", cx);
        assert_eq!(w.find("accent-sv").focused(), Some(true));
        let area = w.find("settings-scroll").bounds();
        for id in ["accent-sv", "accent-hue", "accent-hex", "accent-done"] {
            let bounds = w.find(id).bounds();
            assert!(
                bounds.top() >= area.top() && bounds.bottom() <= area.bottom(),
                "{id} {bounds:?} {area:?}"
            );
        }
        w.press("left", cx);
        w.press("down", cx);
        w.press("tab", cx);
        assert_eq!(w.find("accent-hue").focused(), Some(true));
        w.press("right", cx);
        w.press("tab", cx);
        replace_hex(w, cx, "4263eB");
        assert!(w.try_find("accent-error").is_none());
        w.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        let area = w.find("settings-scroll").bounds();
        assert_eq!(view.read(cx).accent, Accent::Custom(0x4263eb));
        assert_eq!(w.find("custom-accent").focused(), Some(true));
        assert!(w.try_find("accent-picker").is_none());
        assert!(w.find("custom-accent").bounds().top() >= area.top());
        w.click("light", cx);
        assert_eq!(w.find("custom-accent").selected(), Some(true));
    })
    .unwrap();
    cx.run_until_parked();
    let prefs = saved.lock().unwrap().clone();
    assert_eq!(prefs.accent, "#4263EB");
    let (_, view) = open(cx, prefs, false);
    cx.update(|cx| assert_eq!(view.read(cx).accent, Accent::Custom(0x4263eb)));
}

#[gpui_kit::test]
fn custom_color_drag_keeps_hue_and_saturation_even_at_black(cx: &mut TestAppContext) {
    use gpui_kit::point;
    let (handle, view) = open(cx, Preferences::default(), true);
    cx.simulate_window_resize(handle, size(px(860.), px(920.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("account", cx);
        w.click("custom-accent", cx);
        let sv = w.find("accent-sv").bounds();
        w.drag(
            sv.center(),
            point(sv.right() + px(14.), sv.bottom() + px(8.)),
            cx,
        );
        let hue = w.find("accent-hue").bounds();
        w.drag(
            hue.center(),
            point(hue.right() + px(14.), hue.center().y),
            cx,
        );
    })
    .unwrap();
    // Flush InputEvent::Change before testing the two controls at the edges.
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        let sv = w.find("accent-sv").bounds();
        let marker = w.find("accent-sv-marker").bounds().center();
        assert!((sv.right() - marker.x - px(4.)).abs() <= px(1.));
        assert!((sv.bottom() - marker.y - px(4.)).abs() <= px(1.));
        let hue = w.find("accent-hue").bounds();
        let marker = w.find("accent-hue-marker").bounds().center();
        assert!((hue.right() - marker.x - px(4.)).abs() <= px(1.));
        w.press("shift-tab", cx);
        w.press("up", cx);
        w.press("enter", cx);
        assert_eq!(view.read(cx).accent, Accent::Custom(0x030000));
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_cancels_disconnect_before_an_unfinished_color_in_a_short_window(cx: &mut TestAppContext) {
    let (handle, view) = open(cx, Preferences::default(), false);
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.update_window(handle, |_, w, _| w.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, w, cx| {
        view.update(cx, |v, cx| {
            let epoch = v.board.begin_session();
            v.board.attach(epoch, crate::demo::identity(), None);
            v.access.client = Some(Arc::new(LinearClient::offline_oauth(
                OAuthAccess::ReadOnly,
                |_| panic!("settings must not send any requests"),
            )));
            v.access.show_test_calendar();
            cx.notify();
        });
        w.render_frame(cx);
        w.click("account", cx);
        w.click("custom-accent", cx);
        w.press("left", cx);
        let area = w.find("settings-scroll").bounds();
        let hex = w.find("accent-hex").bounds();
        assert!(hex.size.height >= px(44.));
        // Use the actual tab chain down to the connection row.
        for _ in 0..16 {
            if w.find("disconnect").focused() == Some(true) {
                break;
            }
            w.press("tab", cx);
        }
        assert_eq!(w.find("disconnect").focused(), Some(true));
        w.press("enter", cx);
        w.render_frame(cx);
        assert!(w.find("access-copy").bounds().bottom() <= area.bottom());
        assert_eq!(w.find("cancel").focused(), Some(true));
        w.press("escape", cx);
        assert_eq!(w.find("disconnect").focused(), Some(true));
        assert!(w.try_find("accent-picker").is_some());
        w.press("escape", cx);
        w.render_frame(cx);
        assert_eq!(w.find("custom-accent").focused(), Some(true));
        assert!(w.find("custom-accent").bounds().top() >= area.top());
        assert!(w.try_find("accent-picker").is_none());
        assert_eq!(view.read(cx).accent, Accent::ButterYellow);
        w.click("custom-accent", cx);
        view.update(cx, |v, cx| v.request_edit_access(w, cx));
        w.render_frame(cx);
        w.click("cancel", cx);
        w.click("account", cx);
        assert!(w.try_find("accent-picker").is_none());
        assert!(w.find("system").bounds().top() >= area.top());
        assert_eq!(view.read(cx).accent, Accent::ButterYellow);
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_during_a_color_drag_releases_the_pointer_without_committing(cx: &mut TestAppContext) {
    use gpui_kit::{InputEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, point};
    let (handle, view) = open(cx, Preferences::default(), true);
    cx.simulate_window_resize(handle, size(px(810.), px(930.)));
    cx.update_window(handle, |_, w, cx| {
        w.render_frame(cx);
        w.click("account", cx);
        w.click("custom-accent", cx);
        let from = w.find("accent-sv").bounds().center();
        let position = from + point(px(40.), px(10.));
        let button = MouseButton::Left;
        w.dispatch_event(
            MouseDownEvent {
                position: from,
                button,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.render_frame(cx);
        w.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: Some(button),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.render_frame(cx);
        assert!(cx.has_active_drag());
        w.press("escape", cx);
        assert!(!cx.has_active_drag());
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
        w.render_frame(cx);
        assert!(w.try_find("accent-picker").is_none());
        assert_eq!(view.read(cx).accent, Accent::ButterYellow);
    })
    .unwrap();
}
