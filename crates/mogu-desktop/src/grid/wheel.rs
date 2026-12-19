use super::*;

#[derive(Default)]
pub(super) enum Wheel {
    #[default]
    Idle,
    Tracking(f32),
    Consumed,
}

impl Wheel {
    fn input(&mut self, event: &ScrollEvent, scroll: &ScrollHandle) -> Option<Navigation> {
        match (event.delta, event.touch_phase) {
            (_, TouchPhase::Ended) if matches!(self, Self::Consumed) => return None,
            (_, TouchPhase::Cancelled | TouchPhase::Ended) => {
                *self = Self::Idle;
                return None;
            }
            (ScrollDelta::Lines(_), _) => *self = Self::Idle,
            (ScrollDelta::Pixels(_), TouchPhase::Started) => *self = Self::Tracking(0.),
            (ScrollDelta::Pixels(_), TouchPhase::Moved) if matches!(self, Self::Tracking(_)) => {}
            // macOS reports momentum after Ended as ordinary Moved events.
            _ => return None,
        }
        let delta = event.delta.pixel_delta(px(1.));
        if event.modifiers.modified() || delta.x.abs() > delta.y.abs() {
            *self = Self::Idle;
            return None;
        }
        if delta.y == px(0.) {
            return None;
        }

        let down = delta.y < px(0.);
        let offset = scroll.offset().y;
        if (down && offset > -scroll.max_offset().y) || (!down && offset < px(0.)) {
            // The entire gesture belongs to the grid, even after reaching an edge.
            *self = Self::Idle;
            return None;
        }
        if let Self::Tracking(distance) = self {
            *distance += f32::from(delta.y);
            // Ignore small movements while the fingers settle.
            if distance.abs() < 24. {
                return None;
            }
            *self = Self::Consumed;
        }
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
        let action = self.grid.wheel.input(event, &self.grid.scroll);
        if matches!(self.grid.wheel, Wheel::Consumed) || action.is_some() {
            cx.stop_propagation();
        }
        if let Some(action) = action {
            let month = self.calendar.month;
            let grid_focus = self
                .grid
                .focus
                .values()
                .chain(&self.day_focus)
                .any(|f| f.is_focused(window));
            self.navigate(action, window, cx);
            if grid_focus && self.calendar.month != month {
                let first = self.calendar.month.first().weekday().num_days_from_sunday();
                window.focus(&self.day_focus[first as usize], cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Wheel;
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
            assert!(wheel.input(&event, &scroll).is_none());
            event.touch_phase = TouchPhase::Cancelled;
            assert!(wheel.input(&event, &scroll).is_none());
            event = ScrollEvent {
                delta: ScrollDelta::Pixels(point(px(0.), px(-80.))),
                ..Default::default()
            };
            assert!(wheel.input(&event, &scroll).is_none());
        }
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
                .input(&event, &ScrollHandle::default())
                .unwrap();
            calendar.navigate(action, month.first());
            assert_eq!(calendar.month, month);
            assert_eq!(calendar.selected, selected);
        }
    }
}
