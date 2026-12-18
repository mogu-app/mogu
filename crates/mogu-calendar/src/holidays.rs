//! South Korean public holidays, evaluated on the cell's Gregorian date.
//! Sources, scope and update instructions are in docs/specs/SCREENS.md.

use crate::{Date, Datelike};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KoreanHoliday {
    NewYear,
    Seollal,
    SeollalBreak,
    IndependenceMovement,
    Labor,
    Children,
    Buddha,
    Memorial,
    Constitution,
    Liberation,
    Chuseok,
    ChuseokBreak,
    NationalFoundation,
    Hangul,
    Christmas,
    Substitute,
    Temporary,
    PresidentialElection,
    AssemblyElection,
    LocalElection,
}

/// A single day can have both a solar and a lunar holiday. Ordinary Sundays
/// are styled by the view and do not receive a holiday name.
pub fn korean_holidays(date: Date) -> impl Iterator<Item = KoreanHoliday> {
    use KoreanHoliday::*;
    let year = date.year();
    let fixed = match (date.month(), date.day()) {
        (1, 1) => Some(NewYear),
        (3, 1) => Some(IndependenceMovement),
        (5, 1) if year >= 2026 => Some(Labor),
        (5, 5) => Some(Children),
        (6, 6) => Some(Memorial),
        (7, 17) if year >= 2026 => Some(Constitution),
        (8, 15) => Some(Liberation),
        (10, 3) => Some(NationalFoundation),
        (10, 9) => Some(Hangul),
        (12, 25) => Some(Christmas),
        _ => None,
    };
    let special = match (year, date.month(), date.day()) {
        (2014, 6, 4) | (2018, 6, 13) | (2022, 6, 1) | (2026, 6, 3) => Some(LocalElection),
        (2016, 4, 13) | (2020, 4, 15) | (2024, 4, 10) | (2028, 4, 12) => Some(AssemblyElection),
        (2017, 5, 9) | (2022, 3, 9) | (2025, 6, 3) => Some(PresidentialElection),
        (2015, 8, 14)
        | (2016, 5, 6)
        | (2017, 10, 2)
        | (2020, 8, 17)
        | (2023, 10, 2)
        | (2024, 10, 1)
        | (2025, 1, 27) => Some(Temporary),
        _ => None,
    };
    [fixed, movable(date), special].into_iter().flatten()
}

type MonthDay = (u32, u32);

fn movable(date: Date) -> Option<KoreanHoliday> {
    use KoreanHoliday::*;
    // Regular lunar months 1/1, 4/8, 8/15 converted to Korean civil dates,
    // followed by substitute days. From 2028 onward these are projections.
    #[rustfmt::skip]
    let (seollal, buddha, chuseok, substitutes): (MonthDay, MonthDay, MonthDay, &[MonthDay]) = match date.year() {
        2014 => ((1, 31), (5, 6), (9, 8), &[(9, 10)]),
        2015 => ((2, 19), (5, 25), (9, 27), &[(9, 29)]),
        2016 => ((2, 8), (5, 14), (9, 15), &[(2, 10)]),
        2017 => ((1, 28), (5, 3), (10, 4), &[(1, 30), (10, 6)]),
        2018 => ((2, 16), (5, 22), (9, 24), &[(5, 7), (9, 26)]),
        2019 => ((2, 5), (5, 12), (9, 13), &[(5, 6)]),
        2020 => ((1, 25), (4, 30), (10, 1), &[(1, 27)]),
        2021 => ((2, 12), (5, 19), (9, 21), &[(8, 16), (10, 4), (10, 11)]),
        2022 => ((2, 1), (5, 8), (9, 10), &[(9, 12), (10, 10)]),
        2023 => ((1, 22), (5, 27), (9, 29), &[(1, 24), (5, 29)]),
        2024 => ((2, 10), (5, 15), (9, 17), &[(2, 12), (5, 6)]),
        2025 => ((1, 29), (5, 5), (10, 6), &[(3, 3), (5, 6), (10, 8)]),
        2026 => ((2, 17), (5, 24), (9, 25), &[(3, 2), (5, 25), (8, 17), (10, 5)]),
        2027 => ((2, 7), (5, 13), (9, 15), &[(2, 9), (5, 3), (7, 19), (8, 16), (10, 4), (10, 11), (12, 27)]),
        2028 => ((1, 27), (5, 2), (10, 3), &[(10, 5)]),
        2029 => ((2, 13), (5, 20), (9, 22), &[(5, 7), (5, 21), (9, 24)]),
        2030 => ((2, 3), (5, 9), (9, 12), &[(2, 5), (5, 6)]),
        2031 => ((1, 23), (5, 28), (10, 1), &[(3, 3)]),
        2032 => ((2, 11), (5, 16), (9, 19), &[(5, 3), (5, 17), (7, 19), (8, 16), (9, 21), (10, 4), (10, 11), (12, 27)]),
        2033 => ((1, 31), (5, 6), (9, 8), &[(2, 2), (5, 2), (7, 18), (10, 10), (12, 26)]),
        2034 => ((2, 19), (5, 25), (9, 27), &[(2, 21)]),
        2035 => ((2, 8), (5, 15), (9, 16), &[(5, 7), (9, 18)]),
        2036 => ((1, 28), (5, 3), (10, 4), &[(1, 30), (3, 3), (5, 6), (10, 6), (10, 7)]),
        2037 => ((2, 15), (5, 22), (9, 24), &[(2, 17), (3, 2), (8, 17), (10, 5)]),
        2038 => ((2, 4), (5, 11), (9, 13), &[(5, 3), (7, 19), (8, 16), (9, 15), (10, 4), (10, 11), (12, 27)]),
        2039 => ((1, 24), (4, 30), (10, 2), &[(1, 26), (5, 2), (5, 3), (7, 18), (10, 4), (10, 5), (10, 10), (12, 26)]),
        2040 => ((2, 12), (5, 18), (9, 21), &[(2, 14), (5, 7)]),
        2041 => ((2, 1), (5, 7), (9, 10), &[(5, 6)]),
        2042 => ((1, 22), (5, 26), (9, 28), &[(3, 3), (9, 30)]),
        2043 => ((2, 10), (5, 16), (9, 17), &[(3, 2), (5, 18), (8, 17), (10, 5)]),
        2044 => ((1, 30), (5, 5), (10, 5), &[(2, 1), (5, 2), (5, 6), (7, 18), (10, 10), (12, 26)]),
        2045 => ((2, 17), (5, 24), (9, 25), &[(9, 27)]),
        2046 => ((2, 6), (5, 13), (9, 15), &[(5, 7), (5, 14), (9, 17)]),
        2047 => ((1, 26), (5, 2), (10, 4), &[(1, 28), (5, 6), (10, 7)]),
        2048 => ((2, 14), (5, 20), (9, 22), &[(3, 2), (8, 17), (10, 5)]),
        2049 => ((2, 2), (5, 9), (9, 11), &[(5, 3), (5, 10), (7, 19), (8, 16), (9, 13), (10, 4), (10, 11), (12, 27)]),
        2050 => ((1, 23), (5, 28), (9, 30), &[(1, 25), (5, 2), (5, 30), (7, 18), (10, 10), (12, 26)]),
        _ => return None,
    };

    let day = (date.month(), date.day());
    let adjacent = |(m, d)| {
        Date::from_ymd_opt(date.year(), m, d)
            .is_some_and(|holiday| (date - holiday).num_days().abs() == 1)
    };
    match day {
        d if d == seollal => Some(Seollal),
        d if d == buddha => Some(Buddha),
        d if d == chuseok => Some(Chuseok),
        d if substitutes.contains(&d) => Some(Substitute),
        _ if adjacent(seollal) => Some(SeollalBreak),
        _ if adjacent(chuseok) => Some(ChuseokBreak),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{KoreanHoliday::*, *};

    fn holidays(year: i32, month: u32, day: u32) -> Vec<KoreanHoliday> {
        korean_holidays(Date::from_ymd_opt(year, month, day).unwrap()).collect()
    }

    #[test]
    fn every_supported_year_has_two_complete_breaks_and_one_buddha_day() {
        for year in 2014..=2050 {
            let mut lunar = Vec::new();
            for date in Date::from_ymd_opt(year, 1, 1)
                .unwrap()
                .iter_days()
                .take_while(|d| d.year() == year)
            {
                for holiday in korean_holidays(date) {
                    match holiday {
                        Seollal | SeollalBreak | Buddha | Chuseok | ChuseokBreak => {
                            lunar.push(holiday)
                        }
                        Substitute => assert!(date.weekday().number_from_monday() <= 5, "{date}"),
                        _ => {}
                    }
                }
            }
            assert_eq!(
                lunar,
                [
                    SeollalBreak,
                    Seollal,
                    SeollalBreak,
                    Buddha,
                    ChuseokBreak,
                    Chuseok,
                    ChuseokBreak
                ],
                "{year}"
            );
        }
    }

    #[test]
    fn changes_and_exceptions_are_specific_to_the_year() {
        assert_eq!(holidays(2025, 1, 27), [Temporary]);
        assert_eq!(holidays(2025, 6, 3), [PresidentialElection]);
        assert_eq!(holidays(2026, 6, 3), [LocalElection]);
        assert!(holidays(2027, 6, 3).is_empty());
        assert!(holidays(2025, 5, 1).is_empty());
        assert!(holidays(2025, 7, 17).is_empty());
        assert_eq!(holidays(2026, 5, 1), [Labor]);
        assert_eq!(holidays(2026, 7, 17), [Constitution]);
        assert_eq!(holidays(2026, 12, 25), [Christmas]);
        assert_eq!(holidays(2027, 1, 1), [NewYear]);
    }

    #[test]
    fn lunar_breaks_span_months_and_preserve_both_names_on_overlap() {
        assert_eq!(holidays(2022, 1, 31), [SeollalBreak]);
        assert_eq!(holidays(2022, 2, 1), [Seollal]);
        assert_eq!(holidays(2022, 2, 2), [SeollalBreak]);
        assert_eq!(holidays(2025, 5, 5), [Children, Buddha]);
        assert_eq!(holidays(2025, 5, 6), [Substitute]);
        assert_eq!(holidays(2026, 9, 24), [ChuseokBreak]);
        assert_eq!(holidays(2026, 9, 25), [Chuseok]);
        assert_eq!(holidays(2026, 9, 26), [ChuseokBreak]);
        assert!(holidays(2026, 9, 28).is_empty());
        assert_eq!(holidays(2028, 10, 3), [NationalFoundation, Chuseok]);
        assert_eq!(holidays(2028, 10, 5), [Substitute]);
    }

    #[test]
    fn substitute_dates_match_the_published_calendar() {
        let first = Date::from_ymd_opt(2027, 1, 1).unwrap();
        let dates: Vec<_> = first
            .iter_days()
            .take(365)
            .filter(|&date| korean_holidays(date).any(|h| h == Substitute))
            .map(|d| (d.month(), d.day()))
            .collect();
        assert_eq!(
            dates,
            [
                (2, 9),
                (5, 3),
                (7, 19),
                (8, 16),
                (10, 4),
                (10, 11),
                (12, 27)
            ]
        );
        assert!(holidays(2027, 6, 7).is_empty());
    }
}
