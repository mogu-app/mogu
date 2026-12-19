//! View state independent of the desktop renderer and system clock.
#![forbid(unsafe_code)]

use mogu_calendar::{Date, Datelike, Month};

pub mod board;
pub use board::{Board, UNASSIGNED};

mod model;
pub use model::{
    CreateIssue, Filters, Identity, Issue, LoadError, Named, RequestKey, TeamOptions, UndatedIssue,
    WorkflowState, workflow_color,
};

pub struct Calendar {
    pub month: Month,
    pub selected: Option<Date>,
}

#[derive(Clone, Copy)]
pub enum Navigation {
    Previous,
    Today,
    Next,
}

impl Calendar {
    pub fn new(today: Date) -> Option<Self> {
        Some(Self {
            month: Month::new(today.year(), today.month())?,
            selected: None,
        })
    }

    pub fn navigate(&mut self, action: Navigation, today: Date) {
        let target = match action {
            Navigation::Previous => self.month.previous(),
            Navigation::Today => Month::new(today.year(), today.month()),
            Navigation::Next => self.month.next(),
        };
        if let Some(month) = target {
            self.month = month;
            self.selected = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_swatches_are_opaque_rgb_only() {
        assert_eq!(workflow_color("#Aabb01"), Some(0xaabb01));
        assert_eq!(workflow_color("#000000"), Some(0));
        for invalid in [
            "",
            "ABCDEF",
            "#fff",
            "#+12345",
            "#ffee00ff",
            "#ffxxff",
            "#한글",
        ] {
            assert_eq!(workflow_color(invalid), None);
        }
    }

    #[test]
    fn navigation_clears_selection_and_today_uses_the_current_local_date() {
        let initial = Date::from_ymd_opt(2026, 12, 31).unwrap();
        let mut calendar = Calendar::new(initial).unwrap();
        calendar.selected = Some(initial);
        calendar.navigate(Navigation::Next, initial);
        assert_eq!(calendar.selected, None);
        assert_eq!(calendar.month.first().month(), 1);
        calendar.navigate(Navigation::Previous, initial);
        assert!(calendar.month.contains(initial));
        let now = initial.succ_opt().unwrap();
        calendar.navigate(Navigation::Today, now);
        assert!(calendar.month.contains(now));
    }
}
