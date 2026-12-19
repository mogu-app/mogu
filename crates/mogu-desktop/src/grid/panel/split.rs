use super::*;
use gpui_kit::{base::InteractiveElementExt, component::resizable::resize_handle};
use std::rc::Rc;

const STEP: Pixels = px(16.);
const COLLAPSED: Pixels = px(44.);

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub height: Pixels,
    pub compact: bool,
    min: Pixels,
    max: Pixels,
}

impl Split {
    pub(super) fn layout(&self, available: Pixels) -> Layout {
        // Leave one dated row below the header, and space for search and a result.
        // A short window only limits the rendered height, never the preference.
        let compact = available < px(400.);
        let top = if compact { px(104.) } else { px(156.) };
        let max = (available - top).max(available * 0.55).min(available);
        let min = px(160.).min(max);
        let height = if self.collapsed {
            COLLAPSED.min(available)
        } else {
            self.preferred
                .unwrap_or(available * (2. / 3.))
                .clamp(min, max)
        };
        Layout {
            height,
            compact,
            min,
            max,
        }
    }
}

struct ResizeLists;

impl Render for ResizeLists {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl Layout {
    fn set(self, height: Pixels, view: &mut MonthView, cx: &mut Context<MonthView>) {
        let height = height.clamp(self.min, self.max);
        if height != self.height {
            view.grid.split.preferred = Some(height);
            cx.notify();
        }
    }

    pub(super) fn handle(
        self,
        focus: FocusHandle,
        colors: Palette,
        cx: &mut Context<MonthView>,
    ) -> impl IntoElement + use<> {
        let hint = tr(
            "↑ 넓게 · ↓ 좁게 · 두 번 클릭 또는 Enter로 초기화",
            "↑ Taller · ↓ Shorter · Double-click or Enter to reset",
        );
        let owner = cx.entity();
        resize_handle("panel-split", Axis::Vertical)
            .with_appearance(Rc::new(move |handle, _, _| {
                let grip = if handle.is_active() {
                    colors.focus
                } else {
                    colors.muted.alpha(0.4)
                };
                Some(
                    div()
                        .flex_none()
                        .w_full()
                        .h(px(1.))
                        .bg(colors.divider)
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .flex_none()
                                .w(px(43.))
                                .h(px(3.))
                                .mt(px(-1.))
                                .rounded_full()
                                .bg(grip)
                                .group_hover("handle", |s| s.bg(colors.muted)),
                        )
                        .into_any_element(),
                )
            }))
            .role(Role::Splitter)
            .aria_orientation(Orientation::Horizontal)
            .aria_label(tr("마감일 미지정 목록 높이", "Undated list height"))
            .aria_description(hint)
            .aria_numeric_value(f32::from(self.height) as f64)
            .aria_min_numeric_value(f32::from(self.min) as f64)
            .aria_max_numeric_value(f32::from(self.max) as f64)
            .aria_numeric_value_step(f32::from(STEP) as f64)
            .track_focus(&focus)
            .focus_visible(|s| s.bg(colors.focus))
            .tooltip(move |window, cx| Tooltip::new(hint).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, e: &MouseDownEvent, _, _| {
                    view.grid.split.drag_origin = self.height + e.position.y;
                }),
            )
            .on_drag(ResizeLists, move |_, _, window, cx| {
                owner.update(cx, |view, cx| {
                    self.set(
                        view.grid.split.drag_origin - window.mouse_position().y,
                        view,
                        cx,
                    )
                });
                cx.new(|_| ResizeLists)
            })
            .on_drag_move(
                cx.listener(move |view, e: &DragMoveEvent<ResizeLists>, _, cx| {
                    self.set(view.grid.split.drag_origin - e.event.position.y, view, cx);
                }),
            )
            .on_double_click(cx.listener(|view, _, _, cx| {
                view.grid.split.preferred = None;
                cx.notify();
            }))
            .on_key_down(cx.listener(move |view, e: &KeyDownEvent, _, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "up" => self.set(self.height + STEP, view, cx),
                    "down" => self.set(self.height - STEP, view, cx),
                    "enter" => {
                        view.grid.split.preferred = None;
                        cx.notify();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
    }
}
