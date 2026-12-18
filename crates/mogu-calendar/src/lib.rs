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
}
