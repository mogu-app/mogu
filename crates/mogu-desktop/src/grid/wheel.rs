use super::*;
use std::time::{Duration, Instant};

const WHEEL_PAUSE: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(super) enum Wheel {
    #[default]
    Idle,
    Lines {
        down: bool,
        start: Instant,
        last: Instant,
        distance: f32,
        navigated: bool,
    },
    Tracking(Point<Pixels>),
    Consumed,
}

fn can_scroll(scroll: &ScrollHandle, down: bool) -> bool {
    if down {
        scroll.offset().y > -scroll.max_offset().y
    } else {
        scroll.offset().y < px(0.)
    }
}

impl Wheel {
    fn input(
        &mut self,
        event: &ScrollEvent,
        scroll: &ScrollHandle,
        now: Instant,
    ) -> Option<Navigation> {
        if event.modifiers.modified() || event.touch_phase == TouchPhase::Cancelled {
            *self = Self::Idle;
            return None;
        }

        let down = match event.delta {
            ScrollDelta::Lines(delta) => {
                // An empty sample between fractional deltas does not end a burst.
                if delta.x == 0. && delta.y == 0. {
                    return None;
                }
                if delta.y == 0. || delta.x.abs() > delta.y.abs() {
                    *self = Self::Idle;
                    return None;
                }
                let down = delta.y < 0.;
                // A wheel notch may arrive as several fractional line events.
                // A sustained wheel roll can continue after the current slide.
                // A burst used by the inner grid stays there until a pause.
                if let Self::Lines {
                    down: previous,
                    start,
                    last,
                    distance,
                    navigated,
                } = self
                    && *previous == down
                    && now.duration_since(*last) < WHEEL_PAUSE
                {
                    *last = now;
                    *distance += delta.y.abs();
                    if !*navigated
                        || *distance < 3.
                        || now.duration_since(*start) < super::motion::DURATION
                    {
                        return None;
                    }
                }
                let navigated = !can_scroll(scroll, down);
                *self = Self::Lines {
                    down,
                    start: now,
                    last: now,
                    distance: 0.,
                    navigated,
                };
                if !navigated {
                    return None;
                }
                down
            }
            ScrollDelta::Pixels(delta) => {
                if event.touch_phase == TouchPhase::Started {
                    *self = Self::Tracking(Point::default());
                } else if matches!(self, Self::Lines { .. }) {
                    *self = Self::Idle;
                }
                // macOS reports momentum after Ended as ordinary Moved events.
                let Self::Tracking(distance) = self else {
                    return None;
                };
                if event.touch_phase == TouchPhase::Ended
                    || (delta.y != px(0.)
                        && delta.y.abs() >= delta.x.abs()
                        && can_scroll(scroll, delta.y < px(0.)))
                {
                    // A gesture that scrolled the grid stays there even at the edge.
                    *self = Self::Idle;
                    return None;
                }
                *distance += delta;
                if distance.x.abs().max(distance.y.abs()) < px(24.) {
                    return None;
                }
                let down = distance.y < px(0.);
                if distance.x.abs() > distance.y.abs() || can_scroll(scroll, down) {
                    *self = Self::Idle;
                    return None;
                }
                *self = Self::Consumed;
                down
            }
        };
        Some(if down {
            Navigation::Next
        } else {
            Navigation::Previous
        })
    }
}

impl MonthView {
    pub(super) fn scroll_calendar(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Beyond the panel's width limit, the drag can continue over the calendar.
        if cx.has_active_drag() {
            self.grid.wheel = Wheel::Idle;
            cx.stop_propagation();
            return;
        }
        // Normalize only for month navigation. The scrollable parent still
        // needs the original pixel delta when the calendar exceeds the window.
        #[cfg(test)]
        let is_wheel = || self.grid.unphased_wheel;
        #[cfg(not(test))]
        let is_wheel = mogu_platform::is_unphased_wheel;
        let mut input = event.clone();
        if let ScrollDelta::Pixels(delta) = event.delta
            && event.touch_phase == TouchPhase::Moved
            && event.source == ScrollSource::Pointer
            && is_wheel()
        {
            let line = window.line_height().max(px(1.));
            input.delta = ScrollDelta::Lines(delta.map(|amount| amount / line));
        }
        let action =
            self.grid
                .wheel
                .input(&input, &self.grid.scroll, cx.background_executor().now());
        if matches!(
            self.grid.wheel,
            Wheel::Consumed
                | Wheel::Lines {
                    navigated: true,
                    ..
                }
        ) {
            cx.stop_propagation();
        }
        if let Some(action) = action {
            let month = self.calendar.month;
            let grid_focus = self
                .grid
                .focus
                .values()
                .chain(&self.day_focus)
                .any(|f| f.is_focused(window))
                || self.schedule.has_focus(window, cx);
            let target = match action {
                Navigation::Previous => month.previous(),
                Navigation::Next => month.next(),
                Navigation::Today => None,
            };
            let slide = target.and_then(|target| super::motion::Slide::capture(self, target, cx));
            self.navigate(action, window, cx);
            if self.calendar.month != month {
                self.grid.slide = slide;
            }
            if grid_focus && self.calendar.month != month {
                let first = self.calendar.month.first().weekday().num_days_from_sunday();
                window.focus(&self.day_focus[first as usize], cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Instant, Wheel};
    use gpui_kit::{Modifiers, ScrollDelta, ScrollEvent, ScrollHandle, TouchPhase, point, px};
    use mogu_calendar::{Date, Datelike, Month};
    use mogu_core::Calendar;

    #[test]
    fn horizontal_zoom_and_cancelled_gestures_do_not_navigate() {
        let mut wheel = Wheel::default();
        let scroll = ScrollHandle::default();
        for mut event in [
            ScrollEvent {
                delta: ScrollDelta::Pixels(point(px(60.), px(-35.))),
                ..Default::default()
            },
            ScrollEvent {
                delta: ScrollDelta::Pixels(point(px(0.), px(50.))),
                modifiers: Modifiers {
                    control: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            ScrollEvent {
                delta: ScrollDelta::Pixels(point(px(0.), px(2.))),
                ..Default::default()
            },
        ] {
            event.touch_phase = TouchPhase::Started;
            assert!(wheel.input(&event, &scroll, Instant::now()).is_none());
            event.touch_phase = TouchPhase::Cancelled;
            assert!(wheel.input(&event, &scroll, Instant::now()).is_none());
            event = ScrollEvent {
                delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                ..Default::default()
            };
            assert!(wheel.input(&event, &scroll, Instant::now()).is_none());
        }
    }

    #[test]
    fn trackpad_uses_cumulative_direction_after_initial_jitter() {
        let mut wheel = Wheel::default();
        let scroll = ScrollHandle::default();
        let now = Instant::now();
        let mut send = |phase, x, y| {
            wheel.input(
                &ScrollEvent {
                    delta: ScrollDelta::Pixels(point(px(x), px(y))),
                    touch_phase: phase,
                    ..Default::default()
                },
                &scroll,
                now,
            )
        };
        assert!(send(TouchPhase::Started, 2., 0.).is_none());
        assert!(send(TouchPhase::Moved, 1., -12.).is_none());
        assert!(matches!(
            send(TouchPhase::Moved, 0., -12.),
            Some(mogu_core::Navigation::Next)
        ));
        assert!(send(TouchPhase::Started, 15., -2.).is_none());
        assert!(send(TouchPhase::Moved, 11., -12.).is_none());
        assert!(send(TouchPhase::Moved, 0., -50.).is_none());
    }

    #[test]
    fn outward_wheel_at_calendar_limits_preserves_selection() {
        let first = (1..=12)
            .find_map(|m| Month::new(Date::MIN.year(), m))
            .unwrap();
        let last = (1..=12)
            .rev()
            .find_map(|m| Month::new(Date::MAX.year(), m))
            .unwrap();
        for (month, y) in [(first, 1.), (last, -1.)] {
            let selected = Some(month.first());
            let mut calendar = Calendar { month, selected };
            let event = ScrollEvent {
                delta: ScrollDelta::Lines(point(0., y)),
                ..Default::default()
            };
            let action = Wheel::default()
                .input(&event, &ScrollHandle::default(), Instant::now())
                .unwrap();
            calendar.navigate(action, month.first());
            assert_eq!(calendar.month, month);
            assert_eq!(calendar.selected, selected);
        }
    }
}
