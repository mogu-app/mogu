//! A single strip of Sunday-first weeks. The toolbar and weekday headings
//! stay put and the week shared by adjacent grids appears exactly once.
use super::*;
use mogu_calendar::Month;
use std::time::{Duration, Instant};

pub(super) const DURATION: Duration = Duration::from_millis(230);

pub(super) struct Slide {
    start: Instant,
    offset: f32,
    pitch: Pixels,
    filters: mogu_core::Filters,
    // Only the rows that were visible can move out of the viewport. These
    // inert cells have no focus handles, tooltips or event handlers.
    outgoing: HashMap<Date, FrozenDay>,
}

struct FrozenDay {
    current: bool,
    issues: Vec<Issue>,
    hidden: usize,
}

impl Slide {
    pub(super) fn matches(&self, board: &mogu_core::Board) -> bool {
        &self.filters == board.filters()
    }

    fn position(&self, now: Instant, target: Pixels) -> (f32, Pixels) {
        let t = (now.duration_since(self.start).as_secs_f32() / DURATION.as_secs_f32()).min(1.);
        // Ease out without overshooting or stopping on a partial week.
        let remaining = (1. - t).powi(3) * (1. + 1.5 * t);
        (
            self.offset * remaining,
            target + (self.pitch - target) * remaining,
        )
    }

    pub(super) fn capture(view: &mut MonthView, target: Month, cx: &mut App) -> Option<Self> {
        gpui_kit::base::apply_system_reduce_motion(cx);
        let grid = &mut view.grid;
        if cx.reduce_motion() || grid.epoch != view.board.epoch() || view.board.identity().is_none()
        {
            return None;
        }
        let now = cx.background_executor().now();
        let month = view.calendar.month;
        let pitch = week_height(
            grid.scroll.bounds().size.height,
            month.visible_dates().count(),
        );
        let mut offset = (target.range().first - month.range().first).num_weeks() as f32;
        let mut slide = Self {
            start: now,
            offset,
            pitch,
            filters: view.board.filters().clone(),
            outgoing: HashMap::new(),
        };
        // Retarget from the current sub-week position, including reversals.
        if let Some(previous) = grid.slide.take()
            && previous.filters == slide.filters
        {
            let (remaining, pitch) = previous.position(now, pitch);
            slide.pitch = pitch;
            offset += remaining;
            slide.outgoing = previous.outgoing;
        }
        slide.offset = offset + f32::from(grid.scroll.offset().y) / f32::from(slide.pitch);
        if slide.offset.abs() < 0.001 {
            return None;
        }
        // Bound work and storage even for a burst of many gestures.
        slide.offset = slide.offset.clamp(-10., 10.);
        let first = target.range().first;
        slide.outgoing.retain(|&date, _| {
            !target.range().contains(date) && (date - first).num_days().abs() <= 112
        });
        let height = f32::from(pitch - px(1.)) as u32;
        for date in month
            .visible_dates()
            .filter(|&d| !target.range().contains(d))
        {
            let issues = view.board.on_day(date);
            let (shown, hidden) = grid.column.rows(height, issues.len());
            slide.outgoing.insert(
                date,
                FrozenDay {
                    current: month.contains(date),
                    issues: issues.into_iter().take(shown).cloned().collect(),
                    hidden,
                },
            );
        }
        Some(slide)
    }
}

pub(super) fn week_height(height: Pixels, days: usize) -> Pixels {
    ((height - px(34.)) / (days / 7) as f32).max(px(69.))
}

impl Grid {
    pub(super) fn moving_weeks(
        &mut self,
        live: Div,
        height: Pixels,
        colors: Palette,
        window: &mut Window,
        cx: &App,
    ) -> Div {
        let (Some(slide), Some(month)) = (&self.slide, self.month) else {
            return live;
        };
        let (offset, pitch) = slide.position(cx.background_executor().now(), height);
        if offset == 0. || cx.reduce_motion() || self.panel.is_some() {
            self.slide = None;
            return live;
        }
        window.request_animation_frame();
        let first = month.range().first.num_days_from_ce();
        let weeks = (month.visible_dates().count() / 7) as i32;
        let language = locale();
        let local_date = today();
        let week = |row: i32| {
            let week = div()
                .absolute()
                .w_full()
                .h(pitch)
                .top(pitch * (offset + row as f32))
                .pt(px(1.))
                .flex()
                .gap(px(1.))
                .children((0..7).filter_map(|column| {
                    let date = Date::from_num_days_from_ce_opt(first + row * 7 + column)?;
                    let day = slide.outgoing.get(&date)?;
                    Some(day.render(date, local_date, &language, colors, self.column))
                }));
            #[cfg(test)]
            let week = week
                .id(("leaving", (first + row * 7) as u32))
                .test_support();
            week
        };
        let before = offset.ceil().max(0.) as i32;
        let viewport_rows = f32::from(height * weeks as f32) / f32::from(pitch);
        let after = (viewport_rows - offset - weeks as f32).ceil().max(0.) as i32;
        div()
            .relative()
            .flex_1()
            .overflow_hidden()
            .bg(colors.divider)
            .children((-before..0).map(week))
            .children((weeks..weeks + after).map(week))
            .child(
                live.absolute()
                    .w_full()
                    .top(pitch * offset)
                    .h(pitch * weeks as f32),
            )
    }
}

impl FrozenDay {
    fn render(
        &self,
        date: Date,
        local_date: Date,
        language: &str,
        colors: Palette,
        column: Column,
    ) -> Div {
        let current = self.current;
        let holiday = holiday_label(date, language);
        let ink = date_ink(date, current, holiday.is_some(), colors);
        let items = self.issues.iter().map(|issue| {
            issue_contents(
                Type::Caption
                    .apply(div())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(if column.identifiers() { 6. } else { 4. }))
                    .h(px(24.))
                    .px(px(if column.identifiers() { 6. } else { 4. }))
                    .text_color(if current {
                        colors.text
                    } else {
                        colors.adjacent_text
                    }),
                issue,
                colors,
                current,
                column,
            )
        });
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .bg(if current {
                colors.surface
            } else {
                colors.adjacent
            })
            .child(
                Type::Date
                    .apply(div())
                    .flex()
                    .items_center()
                    .justify_between()
                    .p(px(theme::DAY_PADDING + INSET + 4.))
                    .gap(px(4.))
                    .text_color(ink)
                    .child(day_number(
                        date,
                        current,
                        date == local_date,
                        colors,
                        column,
                    ))
                    .when_some(holiday, |row, label| {
                        row.child(Type::Caption.apply(div()).min_w_0().truncate().child(label))
                    }),
            )
            .when(!self.issues.is_empty() || self.hidden > 0, |cell| {
                cell.child(item_stack().children(items).when(self.hidden > 0, |list| {
                    list.child(
                        Type::Caption
                            .apply(div())
                            .flex()
                            .items_center()
                            .h(px(24.))
                            .pl(px(if column.identifiers() { 20. } else { 6. }))
                            .text_color(if current {
                                colors.muted
                            } else {
                                colors.adjacent_text
                            })
                            .child(column.overflow(self.hidden, is_english(language))),
                    )
                }))
            })
    }
}
