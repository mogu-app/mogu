//! Offline checks in the native GPUI window, including in installers.
use super::*;
use mogu_core::{Filters, LoadError};

const MODES: [(&str, &str); 4] = [
    ("ko", "light"),
    ("ko", "dark"),
    ("en", "light"),
    ("en", "dark"),
];
const SCENES: usize = 8;

impl MonthView {
    pub(crate) fn check_calendar(window: &mut Window, cx: &mut Context<Self>, probe: bool) {
        let _ = std::fs::File::create_new("mogu-window-ready");
        let view = cx.entity();
        window
            .spawn(cx, async move |cx| {
                // A covered or inactive window may not receive a second display-link tick.
                // Drive layout and paint explicitly and yield for presentation and input.
                for step in 0..=MODES.len() * SCENES {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(20))
                        .await;
                    if cx
                        .update(|window, cx| {
                            view.update(cx, |app, cx| app.check_frame(step, window, cx));
                            window.refresh();
                            window.draw(cx).clear(cx);
                            window.refresh();
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                let _ = cx.update(|window, cx| finish(window, cx, probe));
            })
            .detach();
    }

    fn check_frame(&mut self, step: usize, window: &mut Window, cx: &mut Context<Self>) {
        assert!(self.demo && self.access.client.is_none());
        let day = Date::from_ymd_opt(2026, 12, 24).unwrap();
        let count = self.board.count(self.calendar.month);
        if step > 0 && step.is_multiple_of(SCENES) {
            assert_eq!(self.calendar.month.first().month(), 2);
            assert_eq!(count, 0);
            assert!(self.board.error().is_none());
        }
        let Some(&(language, mode)) = MODES.get(step / SCENES) else {
            return;
        };
        let more = "more-2026-12-24";
        match step % SCENES {
            0 => {
                self.local.prefs.language = language.into();
                self.local.prefs.mode = mode.into();
                self.apply_preferences(window, cx);
                self.start_demo(window, cx);
                self.apply_filters(Filters::default(), window, cx);
            }
            1 => {
                assert_eq!(&*locale(), language);
                assert_eq!(Theme::global(cx).is_dark(), mode == "dark");
                assert_eq!(count, 5);
                // A tall display may fit all four rows. Both the date and
                // overflow button enter this same list.
                assert!(
                    self.grid.focus.contains_key(more)
                        || self.grid.focus.contains_key("issue-APP-3")
                );
                self.enter_day(day, PanelEntry::Item(more.into()), None, window, cx);
            }
            2 => {
                assert_eq!(self.board.on_day(day).len(), 4);
                assert!(self.grid.focus.contains_key("list-APP-3"));
                assert_eq!(self.schedule.rows().len(), 4);
                self.assign("APP-18", day, window, cx);
            }
            3 => {
                assert_eq!(self.board.on_day(day).len(), 5);
                assert_eq!(self.schedule.rows().len(), 3);
                self.undo_due(window, cx);
            }
            4 => {
                assert_eq!(self.board.on_day(day).len(), 4);
                assert_eq!(self.schedule.rows().len(), 4);
                self.enter_day(
                    day,
                    PanelEntry::Item(more.into()),
                    Some("APP-3".into()),
                    window,
                    cx,
                );
            }
            5 => {
                assert!(self.grid.focus.contains_key("panel-source"));
                assert_eq!(
                    self.grid.panel.as_ref().unwrap().detail.as_deref(),
                    Some("APP-3")
                );
                self.close_panel(window, cx);
                let request = self.board.request(self.calendar.month.range()).unwrap();
                self.receive(request, Err(LoadError::Network), window, cx);
            }
            6 => {
                assert_eq!(self.board.error(), Some(LoadError::Network));
                assert_eq!(count, 5);
                self.navigate(Navigation::Next, window, cx);
            }
            7 => {
                assert_eq!(self.calendar.month.first().month(), 1);
                assert_eq!(count, 1);
                self.navigate(Navigation::Next, window, cx);
            }
            _ => unreachable!(),
        }
        cx.notify();
    }
}

fn finish(window: &mut Window, cx: &mut App, _probe: bool) {
    window
        .spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(100))
                .await;
            #[cfg(debug_assertions)]
            if _probe && credentials::probe(cx).await {
                let _ = std::fs::File::create_new("mogu-vault-ready");
            }
            let _ = cx.update(|window, _| {
                let _ = std::fs::File::create_new("mogu-calendar-ready");
                window.remove_window();
            });
        })
        .detach();
}
