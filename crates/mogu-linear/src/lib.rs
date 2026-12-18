//! Read-only Linear data conversion. No credentials or transport are needed here.
#![forbid(unsafe_code)]

use chrono::{NaiveDate, ParseError};

/// A missing deadline is different from an invalid API response.
pub fn parse_due_date(raw: Option<&str>) -> Result<Option<NaiveDate>, ParseError> {
    raw.map(str::parse).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_dates_are_calendar_dates_not_instants() {
        assert_eq!(
            parse_due_date(Some("2026-12-24")).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 24)
        );
        assert_eq!(parse_due_date(None), Ok(None));
        assert!(parse_due_date(Some("2026-02-29")).is_err());
        assert!(parse_due_date(Some("2026-12-24T00:00:00Z")).is_err());
    }
}
