//! Calendar arithmetic, independent of GPUI and Linear.
#![forbid(unsafe_code)]

mod holidays;

pub use chrono::{Datelike, NaiveDate as Date};
use chrono::{Days, Months};
pub use holidays::{KoreanHoliday, korean_holidays};

/// A complete, Sunday-first grid, including visible dates outside the month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Month {
    first: Date,
    start: Date,
    end: Date,
}

/// Inclusive, timezone-free bounds for a single read of the whole grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateRange {
    pub first: Date,
    pub last: Date,
}

impl DateRange {
    pub fn contains(self, date: Date) -> bool {
        (self.first..=self.last).contains(&date)
    }
}

/// Return (visible issues, hidden issues), reserving the last row for overflow.
/// The renderer supplies at least 68 logical pixels per date.
pub fn day_rows(height: u32, count: usize) -> (usize, usize) {
    let capacity = (height.saturating_sub(42) / 26) as usize;
    if count <= capacity {
        return (count, 0);
    }
    let shown = capacity.saturating_sub(1);
    (shown, count - shown)
}

pub const PANEL_WIDTH: u32 = 324;
pub const MIN_PANEL_WIDTH: u32 = 280;
pub const MIN_CELL_WIDTH: u32 = 48;

/// Keep at least half the content area and seven compact date targets
/// available for the calendar. The supported window starts at 640px.
pub fn panel_max_width(width: u32) -> u32 {
    (width / 2).min(
        width
            .saturating_sub(7 * MIN_CELL_WIDTH)
            .max(MIN_PANEL_WIDTH),
    )
}

impl Month {
    /// Returns None if either adjacent week extends beyond chrono's date range.
    pub fn new(year: i32, month: u32) -> Option<Self> {
        let first = Date::from_ymd_opt(year, month, 1)?;
        let last = first.checked_add_months(Months::new(1))?.pred_opt()?;
        let start =
            first.checked_sub_days(Days::new(first.weekday().num_days_from_sunday().into()))?;
        let end = last.checked_add_days(Days::new(
            (6 - last.weekday().num_days_from_sunday()).into(),
        ))?;
        Some(Self { first, start, end })
    }

    pub fn first(self) -> Date {
        self.first
    }

    pub fn contains(self, date: Date) -> bool {
        date.year() == self.first.year() && date.month() == self.first.month()
    }

    pub fn range(self) -> DateRange {
        DateRange {
            first: self.start,
            last: self.end,
        }
    }

    pub fn visible_dates(self) -> impl Iterator<Item = Date> {
        self.start
            .iter_days()
            .take_while(move |date| *date <= self.end)
    }

    pub fn previous(self) -> Option<Self> {
        let date = self.first.pred_opt()?;
        Self::new(date.year(), date.month())
    }

    pub fn next(self) -> Option<Self> {
        let date = self.first.checked_add_months(Months::new(1))?;
        Self::new(date.year(), date.month())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn includes_only_whole_weeks_across_the_year_boundary() {
        let december = Month::new(2026, 12).unwrap();
        let dates: Vec<_> = december.visible_dates().collect();
        assert_eq!(dates.len(), 35);
        assert_eq!(dates[0].to_string(), "2026-11-29");
        assert_eq!(dates[34].to_string(), "2027-01-02");
        assert!(!december.contains(dates[34]));
        let january = december.next().unwrap();
        assert!(january.contains(dates[34]));
        assert_eq!(january.visible_dates().count(), 42);
        assert_eq!(january.previous(), Some(december));
    }

    #[test]
    fn leap_day_and_exact_four_week_month() {
        assert_eq!(Month::new(2026, 2).unwrap().visible_dates().count(), 28);
        let feb = Month::new(2028, 2).unwrap();
        assert_eq!(feb.visible_dates().filter(|d| feb.contains(*d)).count(), 29);
        assert!(Month::new(2026, 13).is_none());
    }

    #[test]
    fn query_and_render_use_the_same_days_across_the_gregorian_cycle() {
        for year in 2000..2400 {
            for number in 1..=12 {
                let month = Month::new(year, number).unwrap();
                let range = month.range();
                assert_eq!(month.visible_dates().next(), Some(range.first));
                assert_eq!(month.visible_dates().last(), Some(range.last));
                assert!(month.visible_dates().all(|date| range.contains(date)));
                assert!(!range.contains(range.first.pred_opt().unwrap()));
                assert!(!range.contains(range.last.succ_opt().unwrap()));
                assert!(matches!(month.visible_dates().count(), 28 | 35 | 42));
            }
        }
    }

    #[test]
    fn layout_reserves_space_for_overflow() {
        assert_eq!(day_rows(68, 4), (0, 4));
        assert_eq!(day_rows(119, 3), (1, 2));
        assert_eq!(day_rows(120, 3), (3, 0));
        assert_eq!(day_rows(120, 4), (2, 2));
        assert_eq!(day_rows(146, 4), (4, 0));
    }

    #[test]
    fn calendar_keeps_seven_columns_at_every_supported_panel_width() {
        assert_eq!(panel_max_width(640), 304);
        assert_eq!(panel_max_width(1050), 525);
        for width in 640..=3840 {
            let max = panel_max_width(width);
            assert!(max >= MIN_PANEL_WIDTH && max <= width / 2);
            assert!(width - max >= 7 * MIN_CELL_WIDTH);
        }
    }
}
