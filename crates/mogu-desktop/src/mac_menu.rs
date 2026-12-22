//! Native menu items share their actions with the keyboard, including before sign-in.
use crate::tr;
use gpui_kit::component::input;
use gpui_kit::{Action, App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window};

gpui_kit::actions!(
    mogu,
    [
        Quit,
        OpenSettings,
        Hide,
        HideOthers,
        ShowAll,
        CloseWindow,
        Minimize,
        Zoom,
        ToggleFullScreen
    ]
);

pub(super) fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| {
        if !crate::updates::defer_close(cx) {
            cx.quit();
        }
    })
    .on_action(|_: &Hide, cx| cx.hide())
    .on_action(|_: &HideOthers, cx| cx.hide_other_apps())
    .on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    on_window::<CloseWindow>(cx, |window, cx| {
        if !crate::updates::defer_close(cx) {
            window.remove_window();
        }
    });
    on_window::<Minimize>(cx, |window, _| window.minimize_window());
    on_window::<Zoom>(cx, |window, _| window.zoom_window());
    on_window::<ToggleFullScreen>(cx, |window, _| window.toggle_fullscreen());

    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
    ]);
    set_menus(cx);
}

fn on_window<A: Action>(cx: &mut App, run: fn(&mut Window, &mut App)) {
    cx.on_action(move |_: &A, cx| {
        if let Some(handle) = cx.active_window() {
            // Key dispatch still borrows this window. Act on that same window
            // once GPUI returns it, even if the focused element has changed.
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| run(window, cx));
            });
        }
    });
}

pub(super) fn set_menus(cx: &App) {
    cx.set_menus([
        Menu::new("Mogu").items([
            MenuItem::action(tr("환경설정…", "Settings…"), OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu(tr("서비스", "Services"), SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(tr("Mogu 가리기", "Hide Mogu"), Hide),
            MenuItem::action(tr("기타 가리기", "Hide Others"), HideOthers),
            MenuItem::action(tr("모두 보기", "Show All"), ShowAll),
            MenuItem::separator(),
            MenuItem::action(tr("Mogu 종료", "Quit Mogu"), Quit),
        ]),
        Menu::new(tr("파일", "File")).items([MenuItem::action(
            tr("윈도우 닫기", "Close Window"),
            CloseWindow,
        )]),
        Menu::new(tr("편집", "Edit")).items([
            MenuItem::os_action(tr("실행 취소", "Undo"), input::Undo, OsAction::Undo),
            MenuItem::os_action(tr("실행 복귀", "Redo"), input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action(tr("오려두기", "Cut"), input::Cut, OsAction::Cut),
            MenuItem::os_action(tr("복사하기", "Copy"), input::Copy, OsAction::Copy),
            MenuItem::os_action(tr("붙여넣기", "Paste"), input::Paste, OsAction::Paste),
            MenuItem::os_action(
                tr("전체 선택", "Select All"),
                input::SelectAll,
                OsAction::SelectAll,
            ),
        ]),
        Menu::new(tr("보기", "View")).items([MenuItem::action(
            tr("전체 화면 전환", "Toggle Full Screen"),
            ToggleFullScreen,
        )]),
        Menu::new(tr("윈도우", "Window")).items([
            MenuItem::action(tr("최소화", "Minimize"), Minimize),
            MenuItem::action(tr("확대/축소", "Zoom"), Zoom),
        ]),
    ]);
}

#[cfg(test)]
mod tests {
    use super::{CloseWindow, Hide, HideOthers, Minimize, Quit, ToggleFullScreen, init};
    use crate::{Date, MonthView, set_locale};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        Action, AnyWindowHandle, AppContext, Entity, Keystroke, TestAppContext, WindowOptions,
    };

    fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<MonthView>) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            set_locale("ko");
            init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |w, cx| {
                cx.new(|cx| MonthView::new(Date::from_ymd_opt(2026, 12, 24).unwrap(), w, cx))
            })
            .unwrap()
        })
    }

    #[gpui_kit::test]
    fn menu_shortcuts_are_global_and_distinct(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            set_locale("ko");
            init(cx);
            let commands: [(&str, &dyn Action); 6] = [
                ("cmd-q", &Quit),
                ("cmd-w", &CloseWindow),
                ("cmd-h", &Hide),
                ("alt-cmd-h", &HideOthers),
                ("cmd-m", &Minimize),
                ("ctrl-cmd-f", &ToggleFullScreen),
            ];
            for (shortcut, action) in commands {
                let bindings = cx.all_bindings_for_input(&[Keystroke::parse(shortcut).unwrap()]);
                assert!(
                    bindings
                        .iter()
                        .any(|b| b.predicate().is_none() && b.action().partial_eq(action)),
                    "{shortcut}"
                );
                assert!(cx.is_action_available(action));
            }
            assert!(cx.get_menus().unwrap().iter().any(|m| m.name == "보기"));
        })
    }

    #[gpui_kit::test]
    fn keyboard_and_menu_share_the_active_window_even_in_a_text_field(cx: &mut TestAppContext) {
        let (handle, _) = open(cx);
        cx.update_window(handle, |_, w, cx| {
            w.activate_window();
            w.render_frame(cx);
            assert!(!w.is_fullscreen());
            w.press("ctrl-cmd-f", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let focus = cx
            .update_window(handle, |_, w, cx| {
                w.render_frame(cx);
                assert!(w.is_fullscreen());
                w.click("advanced", cx);
                w.click("personal", cx);
                w.input("fixture", cx);
                let focus = w.focused(cx).unwrap();
                assert!(w.is_action_available(&super::input::SelectAll, cx));
                w.press("cmd-a", cx);
                w.press("ctrl-cmd-f", cx);
                focus
            })
            .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, w, _| {
            assert!(!w.is_fullscreen());
            assert!(focus.is_focused(w));
        })
        .unwrap();
        cx.update(|cx| cx.dispatch_action(&ToggleFullScreen));
        cx.run_until_parked();
        cx.update_window(handle, |_, w, cx| {
            assert!(w.is_fullscreen());
            w.press("cmd-w", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn settings_shortcut_only_opens_on_the_calendar(cx: &mut TestAppContext) {
        let (handle, view) = open(cx);
        cx.update_window(handle, |_, w, cx| {
            w.activate_window();
            w.render_frame(cx);
            assert!(!w.is_action_available(&super::OpenSettings, cx));
            view.update(cx, |app, cx| {
                app.start_demo(w, cx);
                cx.notify();
            });
            w.render_frame(cx);
            w.click("all", cx);
            assert!(w.is_action_available(&super::OpenSettings, cx));
            w.press("cmd-,", cx);
            assert_eq!(w.find("settings-close").focused(), Some(true));
            w.click("settings-close", cx);
            assert_eq!(w.find("account").focused(), Some(true));
        })
        .unwrap();
    }
}
