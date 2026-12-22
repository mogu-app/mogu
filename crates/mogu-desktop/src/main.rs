#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod access;
mod compose;
mod connection;
mod credentials;
mod demo;
mod filters;
mod grid;
#[cfg(target_os = "macos")]
mod mac_menu;
mod sync;
mod theme;
mod updates;

use access::tr;
use gpui_kit::component::{Icon, IconName, Theme, locale, set_locale, tooltip::Tooltip};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use mogu_calendar::{Date, Datelike, KoreanHoliday, korean_holidays};
use mogu_core::{Calendar, Navigation};
use mogu_platform::today;
use theme::{Accent, BUTTON, DAY, GAP, INSET, Mode, Palette, Type};

struct MonthView {
    demo: bool,
    calendar: Calendar,
    board: mogu_core::Board,
    request_lifetime: Option<std::sync::Arc<()>>,
    access: access::Access,
    local: sync::LocalSettings,
    updates: updates::Updates,
    filters: filters::FilterBar,
    compose: compose::Composer,
    grid: grid::Grid,
    schedule: grid::Schedule,
    refresh_focus: FocusHandle,
    sidebar_focus: FocusHandle,
    recover_focus: FocusHandle,
    launch: Launch,
    mode: Mode,
    accent: Accent,
    navigation_focus: [FocusHandle; 3],
    day_focus: [FocusHandle; 42],
}

fn is_english(language: &str) -> bool {
    language.split(['-', '_']).next() == Some("en")
}

fn month_heading(date: Date, language: &str) -> (String, String) {
    let title = date.format("%Y. %m").to_string();
    let label = if is_english(language) {
        date.format("%B %Y").to_string()
    } else {
        format!("{}년 {}월", date.year(), date.month())
    };
    (title, label)
}

fn date_label(date: Date, language: &str) -> String {
    if is_english(language) {
        return date.format("%a, %b %-d, %Y").to_string();
    }
    let weekday =
        ["일", "월", "화", "수", "목", "금", "토"][date.weekday().num_days_from_sunday() as usize];
    format!("{}({weekday})", date.format("%Y. %m. %d."))
}

fn holiday_label(date: Date, language: &str) -> Option<SharedString> {
    use KoreanHoliday::*;
    korean_holidays(date)
        .map(|holiday| {
            let (ko, en) = match holiday {
                NewYear => ("신정", "New Year's Day"),
                Seollal => ("설날", "Seollal"),
                SeollalBreak => ("설날 연휴", "Seollal Holiday"),
                IndependenceMovement => ("삼일절", "Independence Movement Day"),
                Labor => ("노동절", "Labor Day"),
                Children => ("어린이날", "Children's Day"),
                Buddha => ("부처님오신날", "Buddha's Birthday"),
                Memorial => ("현충일", "Memorial Day"),
                Constitution => ("제헌절", "Constitution Day"),
                Liberation => ("광복절", "Liberation Day"),
                Chuseok => ("추석", "Chuseok"),
                ChuseokBreak => ("추석 연휴", "Chuseok Holiday"),
                NationalFoundation => ("개천절", "National Foundation Day"),
                Hangul => ("한글날", "Hangul Day"),
                Christmas => ("성탄절", "Christmas"),
                Substitute => ("대체공휴일", "Substitute Holiday"),
                Temporary => ("임시공휴일", "Temporary Holiday"),
                PresidentialElection => ("대통령선거일", "Presidential Election"),
                AssemblyElection => ("국회의원선거일", "National Assembly Election"),
                LocalElection => ("지방선거일", "Local Elections"),
            };
            SharedString::from(if is_english(language) { en } else { ko })
        })
        .reduce(|a, b| format!("{a} · {b}").into())
}

// Reserve the outline and its gap even when focus is hidden. The inner
// control keeps its own border, including when today is selected.
fn control<I: Into<ElementId>, N: Into<SharedString>>(
    id: I,
    name: N,
    focus: &FocusHandle,
    colors: Palette,
) -> impl StatefulInteractiveElement + Styled + ParentElement + IntoElement + use<I, N> {
    div()
        .id(id)
        .role(Role::Button)
        .test_support()
        .aria_label(name)
        .track_focus(focus)
        .cursor_pointer()
        .border_2()
        .border_color(transparent_black())
        .p(px(INSET))
        .focus_visible(|s| s.border_color(colors.focus))
        .active(|s| s.bg(colors.divider))
}

fn button_face(label: &'static str, icon: Option<IconName>, colors: Palette) -> Div {
    let face = Type::Button
        .apply(div())
        .flex()
        .items_center()
        .justify_center()
        .h(px(BUTTON))
        .min_w(px(BUTTON))
        .rounded(px(GAP));
    match icon {
        Some(icon) => face.child(Icon::new(icon).size(px(18.))),
        None => face
            .border_1()
            .bg(colors.accent.fill)
            .border_color(colors.accent.stroke)
            .text_color(colors.accent.foreground)
            .px(px(12.))
            .child(label),
    }
}

impl MonthView {
    fn new(date: Date, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |view, window, cx| {
            view.appearance_changed(window.appearance(), window, cx);
        })
        .detach();
        Self {
            demo: false,
            calendar: Calendar::new(date).expect("system date must fit a calendar grid"),
            board: mogu_core::Board::default(),
            request_lifetime: None,
            access: access::Access::new(window, cx),
            local: sync::LocalSettings::default(),
            updates: updates::Updates::new(cx),
            filters: filters::FilterBar::new(cx),
            compose: compose::Composer::default(),
            grid: grid::Grid::default(),
            schedule: grid::Schedule::default(),
            refresh_focus: cx.focus_handle().tab_stop(true),
            sidebar_focus: cx.focus_handle().tab_stop(true),
            recover_focus: cx.focus_handle().tab_stop(true),
            launch: Launch::Normal,
            mode: Mode::default(),
            accent: Accent::default(),
            navigation_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            day_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        }
    }

    fn navigate(&mut self, action: Navigation, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_at(action, today(), window, cx);
    }

    fn navigate_at(
        &mut self,
        action: Navigation,
        now: Date,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = self.calendar.month;
        self.calendar.navigate(action, now);
        self.grid_changed(window, cx);
        if self.calendar.month != old {
            self.refresh(window, cx);
        }
        cx.notify();
    }

    fn navigation(
        &self,
        action: Navigation,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (index, id, label, icon) = match action {
            Navigation::Previous => (
                0,
                "previous",
                tr("이전 달", "Previous month"),
                Some(IconName::ChevronLeft),
            ),
            Navigation::Today => (1, "today", tr("오늘", "Today"), None),
            Navigation::Next => (
                2,
                "next",
                tr("다음 달", "Next month"),
                Some(IconName::ChevronRight),
            ),
        };
        control(id, label, &self.navigation_focus[index], colors)
            .hover(|s| s.bg(colors.subtle))
            .rounded(px(12.))
            .flex_none()
            .on_click(cx.listener(move |view, _, window, cx| {
                view.navigate(action, window, cx);
            }))
            .child(match icon {
                Some(icon) => button_face(label, Some(icon), colors),
                None => Type::Button
                    .apply(div())
                    .px(px(8.))
                    .h(px(BUTTON))
                    .flex()
                    .items_center()
                    .child(label),
            })
    }
}

impl Render for MonthView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Launch::Smoke { probe } = std::mem::take(&mut self.launch) {
            self.demo = true;
            cx.on_next_frame(window, move |_, window, cx| {
                Self::check_calendar(window, cx, probe)
            });
        }
        let colors = self.mode.resolve(window.appearance(), self.accent);
        self.sync_composer();
        self.sync_schedule(window, cx);
        if !self.access.connected() {
            return self.access_screen(window, colors, cx);
        }
        let language = locale();
        let (title, label) = month_heading(self.calendar.month.first(), &language);
        let mut update = self.update_shortcut(colors, cx);
        let compact =
            window.viewport_size().width < px(if update.is_some() { 1180. } else { 980. });
        let second_row = compact && self.board.identity().is_some();
        let toolbar = div()
            .flex()
            .items_center()
            .pl(px(14.))
            .pr(px(24.))
            .py(px(8.))
            .flex_none()
            .child(self.account_control(colors, cx))
            .child(
                Type::Month
                    .apply(div())
                    .id("month-heading")
                    .role(Role::Heading)
                    .test_support()
                    .aria_label(label)
                    .flex_none()
                    .whitespace_nowrap()
                    .w(px(116.))
                    .ml(px(4.))
                    .mr(px(GAP))
                    .child(title),
            )
            .children(
                [Navigation::Previous, Navigation::Today, Navigation::Next]
                    .map(|action| self.navigation(action, colors, cx)),
            )
            .when(self.board.identity().is_none(), |s| s.child(div().flex_1()))
            .when(self.board.identity().is_some(), |row| {
                row.child(self.sync_bar(compact, colors, cx))
            })
            .when(!self.demo && self.board.identity().is_some(), |s| {
                s.child(self.workspace_control(colors, cx))
            })
            .when(!second_row, |s| s.children(update.take()))
            .child(self.sidebar_control(colors, cx));

        let calendar = Type::Body.apply(div().font(theme::system_font()));
        #[cfg(target_os = "macos")]
        let calendar = calendar.when(!self.compose.has_draft(), |s| {
            s.on_action(cx.listener(|view, _: &mac_menu::OpenSettings, w, cx| {
                view.open_settings(w, cx);
            }))
        });
        calendar
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.surface)
            .text_color(colors.text)
            .capture_key_down(|event, window, cx| {
                if cx.has_active_drag() {
                    match event.keystroke.key.as_str() {
                        "escape" => {
                            cx.stop_active_drag(window);
                        }
                        "enter" | "space" => {}
                        _ => return,
                    }
                    cx.stop_propagation();
                }
            })
            .child(toolbar)
            .when(self.board.identity().is_some(), |s| {
                s.when(compact, |s| {
                    s.child(
                        div()
                            .flex()
                            .px(px(20.))
                            .pb(px(6.))
                            .flex_none()
                            .items_center()
                            .justify_between()
                            .child(self.scope_bar(colors, cx))
                            .children(update),
                    )
                })
                .child(self.filter_bar(window, colors, cx))
                .child(div().flex_none().h(px(1.)).bg(colors.divider))
                .child(self.status(colors, cx))
            })
            .child(self.render_grid(window, colors, cx))
            .children(self.closed_schedule_notice(colors, cx))
            .children(self.compose_layer(window, colors, cx))
            .children(self.workspace_menu(window, colors, cx))
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Launch {
    #[default]
    Normal,
    Preview,
    Smoke {
        probe: bool,
    },
}

fn launch_mode(args: &[std::ffi::OsString], debug: bool) -> Option<Launch> {
    // Only the OS may add unrelated launch arguments. An invalid combination
    // containing any offline flag must never fall through to key restoration.
    match args {
        [a] if a == "--demo" && debug => Some(Launch::Preview),
        [a] if a == "--smoke-test" => Some(Launch::Smoke { probe: false }),
        [a, b] if a == "--smoke-test" && b == "--probe-credentials" && debug => {
            Some(Launch::Smoke { probe: true })
        }
        _ if args
            .iter()
            .any(|a| a == "--demo" || a == "--smoke-test" || a == "--probe-credentials") =>
        {
            None
        }
        _ => Some(Launch::Normal),
    }
}

fn main() {
    let Some(launch) = launch_mode(
        &std::env::args_os().skip(1).collect::<Vec<_>>(),
        cfg!(debug_assertions),
    ) else {
        eprintln!("Unsupported Mogu test or preview options.");
        std::process::exit(2);
    };
    // A second process may have a different active slot. Serialize the entire
    // read/modify/write lifetime, including the final preference queue drain.
    let _writer = if matches!(launch, Launch::Normal) {
        match mogu_platform::Preferences::acquire_writer() {
            Ok(lease) => Some(lease),
            Err(error) => {
                eprintln!(
                    "Could not open the Mogu settings. Close other Mogu windows and retry ({:?}).",
                    error.kind()
                );
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            gpui_kit::init(cx);
            // Match the current UI until the language preference is loaded.
            set_locale("ko");
            Theme::sync_system_appearance(None, cx);
            #[cfg(target_os = "macos")]
            mac_menu::init(cx);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Mogu".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1050.), px(730.)),
                    cx,
                ))),
                window_min_size: Some(size(px(640.), px(440.))),
                ..Default::default()
            };
            match gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| {
                    let mut view = MonthView::new(today(), window, cx);
                    match launch {
                        Launch::Normal => {
                            view.start_updates(window, cx);
                            view.restore(window, cx);
                        }
                        Launch::Preview => view.start_demo(window, cx),
                        Launch::Smoke { .. } => view.launch = launch,
                    }
                    view
                })
            }) {
                Ok(_) => cx.activate(true),
                Err(error) => {
                    eprintln!("Could not open Mogu: {error}");
                    cx.quit();
                }
            }
        });
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod acceptance;
