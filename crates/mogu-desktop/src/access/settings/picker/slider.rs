use super::*;
use std::{cell::Cell, rc::Rc};

// Preserve hue on the gray edge, and both axes along the black edge, even
// though the current HEX cannot encode them.
#[derive(Clone, Copy)]
pub(in super::super) struct Hsv {
    pub(super) hue: f32,
    saturation: f32,
    value: f32,
}

impl Hsv {
    pub(super) fn from_rgb(color: Rgba, last_hue: f32) -> Self {
        let value = color.r.max(color.g).max(color.b);
        let min = color.r.min(color.g).min(color.b);
        Self {
            hue: if value == min {
                last_hue
            } else {
                Hsla::from(color).h
            },
            saturation: if value == 0. { 0. } else { 1. - min / value },
            value,
        }
    }

    fn hue_color(self) -> Hsla {
        hsla(self.hue, 1., 0.5, 1.)
    }

    pub(super) fn rgb(self) -> u32 {
        let c = self.hue_color().to_rgb();
        let channel =
            |v: f32| ((1. - self.saturation * (1. - v)) * self.value * 255.).round() as u32;
        channel(c.r) << 16 | channel(c.g) << 8 | channel(c.b)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Slider {
    Plane,
    Hue,
}

impl Render for Slider {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

fn gradient(degrees: f32, start: Hsla, end: Hsla) -> Background {
    linear_gradient(
        degrees,
        linear_color_stop(start, 0.),
        linear_color_stop(end, 1.),
    )
}

impl Slider {
    fn face(self, color: Hsv) -> Div {
        let (track, x, y, size, fill) = match self {
            Self::Plane => (
                div()
                    .size_full()
                    .rounded(px(GAP))
                    .bg(gradient(90., white(), color.hue_color()))
                    .child(div().size_full().rounded(px(GAP)).bg(gradient(
                        180.,
                        transparent_black(),
                        black(),
                    ))),
                color.saturation,
                1. - color.value,
                16.,
                Hsla::from(rgb(color.rgb())),
            ),
            Self::Hue => (
                div().flex().w_full().h(px(11.)).children((0..6).map(|i| {
                    let hue = |n: i32| hsla(n as f32 / 6., 1., 0.5, 1.);
                    div()
                        .flex_1()
                        .h_full()
                        .when(i == 0, |s| s.rounded_l(px(6.)))
                        .when(i == 5, |s| s.rounded_r(px(6.)))
                        .bg(gradient(90., hue(i), hue(i + 1)))
                })),
                color.hue,
                0.5,
                20.,
                color.hue_color(),
            ),
        };
        div().size_full().flex().items_center().child(track).child(
            div()
                .id(match self {
                    Self::Plane => "accent-sv-marker",
                    Self::Hue => "accent-hue-marker",
                })
                .test_support()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .ml(px(-size / 2.))
                .mt(px(-size / 2.))
                .size(px(size))
                .rounded_full()
                .border_2()
                .border_color(white())
                .bg(fill)
                .shadow_sm(),
        )
    }

    fn at(self, mut color: Hsv, bounds: Bounds<Pixels>, point: Point<Pixels>) -> Hsv {
        let x = ((point.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
        match self {
            Self::Plane => {
                color.saturation = x;
                color.value = (1. - (point.y - bounds.top()) / bounds.size.height).clamp(0., 1.);
            }
            Self::Hue => color.hue = x,
        }
        color
    }

    pub(super) fn render_control(
        self,
        color: Hsv,
        focus: &FocusHandle,
        colors: Palette,
        cx: &Context<MonthView>,
    ) -> impl IntoElement + use<> {
        let (id, label, hint, height, value) = match self {
            Self::Plane => (
                "accent-sv",
                tr("채도와 밝기", "Saturation and brightness"),
                tr("← → 채도 · ↑ ↓ 밝기", "← → Saturation · ↑ ↓ Brightness"),
                134.,
                format!(
                    "{:.0}% · {:.0}%",
                    color.saturation * 100.,
                    color.value * 100.
                ),
            ),
            Self::Hue => (
                "accent-hue",
                tr("색상", "Hue"),
                tr("방향키로 조절", "Use the arrow keys"),
                36.,
                format!("{:.0}°", color.hue * 360.),
            ),
        };
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let measured = bounds.clone();
        let origin = bounds.clone();
        let current = bounds.clone();
        let owner = cx.entity();
        div()
            .on_children_prepainted(move |children, _, _| measured.set(children[0]))
            .id(id)
            .test_support()
            .role(Role::Slider)
            .aria_label(label)
            .aria_value(value)
            .aria_description(hint)
            .track_focus(focus)
            .w_full()
            .h(px(height))
            .flex_none()
            .cursor(CursorStyle::Crosshair)
            .rounded(px(12.))
            .border_2()
            .border_color(transparent_black())
            .p(px(2.))
            .focus_visible(|s| s.border_color(colors.focus))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, e: &MouseDownEvent, w, cx| {
                    view.update_slider(self.at(color, bounds.get(), e.position), w, cx);
                }),
            )
            .on_drag(self, move |_, _, w, cx| {
                owner.update(cx, |view, cx| {
                    view.update_slider(self.at(color, origin.get(), w.mouse_position()), w, cx)
                });
                cx.new(|_| self)
            })
            .on_drag_move(cx.listener(move |view, e: &DragMoveEvent<Self>, w, cx| {
                if *e.drag(cx) == self {
                    view.update_slider(self.at(color, current.get(), e.event.position), w, cx);
                }
            }))
            .on_key_down(cx.listener(move |view, e: &KeyDownEvent, w, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                let mut next = color;
                let step = match e.keystroke.key.as_str() {
                    "left" | "down" => -1.,
                    "right" | "up" => 1.,
                    "enter" => {
                        view.apply_custom(w, cx);
                        cx.stop_propagation();
                        return;
                    }
                    _ => return,
                };
                match self {
                    Self::Plane if matches!(e.keystroke.key.as_str(), "left" | "right") => {
                        next.saturation = (color.saturation + step / 100.).clamp(0., 1.);
                    }
                    Self::Plane => next.value = (color.value + step / 100.).clamp(0., 1.),
                    Self::Hue => next.hue = (color.hue + step / 360.).clamp(0., 1.),
                }
                view.update_slider(next, w, cx);
                cx.stop_propagation();
            }))
            .child(self.face(color))
    }
}

impl MonthView {
    fn update_slider(&mut self, color: Hsv, w: &mut Window, cx: &mut Context<Self>) {
        let picker = &mut self.access.settings.picker;
        if picker.draft.is_some() {
            picker.set_draft(color, w, cx);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Hsv, rgb};

    #[test]
    fn rgb_round_trip_preserves_each_channel() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in 0..=255 {
                    let rgb24 = (r << 16) | (g << 8) | b;
                    assert_eq!(Hsv::from_rgb(rgb(rgb24), 0.).rgb(), rgb24);
                }
            }
        }
    }
}
