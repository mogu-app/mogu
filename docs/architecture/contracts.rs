//! 앱과 분리된 설계 검증용 예제. 실행 절차는 README.md 참조.
use chrono::{Datelike, Days, Months, NaiveDate};
use std::collections::{BTreeMap, HashSet};

fn span(year: i32, month: u32) -> Option<(NaiveDate, NaiveDate)> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    let last = first.checked_add_months(Months::new(1))?.pred_opt()?;
    let start = first.checked_sub_days(Days::new(first.weekday().num_days_from_sunday() as u64))?;
    let end = last.checked_add_days(Days::new(6 - last.weekday().num_days_from_sunday() as u64))?;
    Some((start, end))
}

fn slots(height: u32, count: u32) -> (u32, u32) {
    // 세로 여백 12 + 날짜 28 + 간격 4, 행 24 + 간격 2
    let capacity = (height.saturating_sub(44) + 2) / 26;
    let shown = if count <= capacity {
        count
    } else {
        capacity.saturating_sub(1)
    };
    (shown, count - shown)
}

#[derive(Default)]
struct Snapshot {
    generation: u64,
    published: BTreeMap<u32, u32>,
    pending: BTreeMap<u32, u32>,
    cursors: HashSet<u32>,
    active: bool,
}
impl Snapshot {
    fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.pending.clear();
        self.cursors.clear();
        self.active = true;
        self.generation
    }
    // 한 범위에 대한 직렬 페이지 요청. 각 쌍은 가상 ID와 변경 버전이다.
    fn page(&mut self, generation: u64, rows: &[(u32, u32)], next: Result<Option<u32>, ()>) {
        if generation != self.generation || !self.active {
            return;
        }
        match next {
            Ok(Some(cursor)) if self.cursors.insert(cursor) => {
                self.pending.extend(rows.iter().copied())
            }
            Ok(None) => {
                self.pending.extend(rows.iter().copied());
                self.published = std::mem::take(&mut self.pending);
                self.active = false;
            }
            _ => {
                self.pending.clear();
                self.active = false
            }
        }
    }
}

#[test]
fn year_boundary() {
    let range = |y, m| {
        let (a, b) = span(y, m).unwrap();
        format!("{a}..{b}")
    };
    assert_eq!(range(2026, 12), "2026-11-29..2027-01-02");
    assert_eq!(range(2027, 1), "2026-12-27..2027-02-06");
    assert_eq!(range(2026, 2), "2026-02-01..2026-02-28");
    assert!(span(2026, 13).is_none());
}

#[test]
fn gregorian_cycle() {
    for y in 2000..2400 {
        for m in 1..=12 {
            let (a, b) = span(y, m).unwrap();
            assert_eq!(a.weekday(), chrono::Weekday::Sun);
            assert_eq!(b.weekday(), chrono::Weekday::Sat);
            assert!(matches!((b - a).num_days() + 1, 28 | 35 | 42));
            let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap();
            let last = first
                .checked_add_months(Months::new(1))
                .unwrap()
                .pred_opt()
                .unwrap();
            assert!((0..7).contains(&(first - a).num_days()));
            assert!((0..7).contains(&(b - last).num_days()));
        }
    }
}
#[test]
fn overflow() {
    assert_eq!(slots(68, 4), (0, 4));
    assert_eq!(slots(119, 3), (1, 2));
    assert_eq!(slots(120, 3), (3, 0));
    assert_eq!(slots(120, 4), (2, 2));
    assert_eq!(slots(146, 4), (4, 0));
    for h in 68..500 {
        for n in 0..100 {
            let (shown, hidden) = slots(h, n);
            assert_eq!(shown + hidden, n);
            assert!(44 + (shown + u32::from(hidden > 0)) * 26 - 2 <= h);
        }
    }
}
#[test]
fn panel_keeps_seven_columns() {
    // Mirror mogu_calendar::panel_max_width for supported widths.
    let max_width = |width: u32| (width / 2).min(width.saturating_sub(7 * 48).max(280));
    assert_eq!(max_width(640), 304);
    assert_eq!(max_width(1050), 525);
    for width in 640..=3840 {
        let max = max_width(width);
        assert!(max >= 280);
        assert!(max <= width / 2);
        assert!(width - max >= 7 * 48);
    }
    let displayed = |width, requested: u32| requested.clamp(280, max_width(width));
    assert_eq!(displayed(640, 324), 304);
    assert_eq!(displayed(1050, 324), 324);
}
#[test]
fn only_complete_latest_snapshot() {
    let mut s = Snapshot::default();
    let old = s.begin();
    s.page(old, &[(1, 0)], Ok(Some(3)));
    assert!(s.published.is_empty());
    let new = s.begin();
    s.page(old, &[(2, 0)], Ok(None));
    assert!(s.published.is_empty());
    s.page(new, &[(3, 0)], Ok(Some(4)));
    s.page(new, &[(3, 1), (4, 0)], Ok(None));
    assert_eq!(s.published, BTreeMap::from([(3, 1), (4, 0)]));
    s.page(old, &[], Ok(None));
    assert_eq!(s.published.len(), 2);
}
#[test]
fn failed_or_repeated_cursor() {
    let mut s = Snapshot::default();
    let initial = s.begin();
    s.page(initial, &[(1, 0)], Ok(None));
    for bad in [Err(()), Ok(Some(7))] {
        let g = s.begin();
        s.page(g, &[(2, 0)], Ok(Some(7)));
        s.page(g, &[(3, 0)], bad);
        s.page(g, &[], Ok(None));
        assert!(!s.active && s.pending.is_empty());
        assert_eq!(s.published, BTreeMap::from([(1, 0)]));
    }
}
