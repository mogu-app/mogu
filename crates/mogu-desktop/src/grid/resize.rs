use super::*;
use gpui_kit::{base::InteractiveElementExt, component::resizable::resize_handle};

const STEP: Pixels = px(16.);

#[derive(Clone, Copy)]
pub(super) struct PanelLayout {
    pub width: Pixels,
    pub overlay: bool,
    min: Pixels,
    max: Pixels,
}

// GPUI owns drag capture and the resize cursor. The panel itself follows the pointer.
struct ResizePanel;

impl Render for ResizePanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl PanelLayout {
    pub(super) fn new(available: Pixels, cell: u32, preferred: Option<Pixels>) -> Self {
        // The layout breakpoint must not move under the pointer while dragging.
        // Limit only the rendered width when the window shrinks.
        let default = px(PANEL_WIDTH as f32);
        let overlay = !panel_fits(f32::from(available) as u32, cell);
        let max = if overlay {
            (available - px(48.)).max(default).min(available)
        } else {
            available - px(cell as f32 * 7.)
        };
        let min = px(280.).min(max);
        Self {
            width: preferred.unwrap_or(default).clamp(min, max),
            overlay,
            min,
            max,
        }
    }

    fn set(self, width: Pixels, view: &mut MonthView, cx: &mut Context<MonthView>) {
        let width = width.clamp(self.min, self.max);
        if self.width != width {
            view.grid.panel_width = Some(width);
            cx.notify();
        }
    }

    fn drag(self, x: Pixels, view: &mut MonthView, cx: &mut Context<MonthView>) {
        if let Some(panel) = &view.grid.panel {
            self.set(panel.drag_origin - x, view, cx);
        }
    }

    pub(super) fn handle(
        self,
        focus: FocusHandle,
        colors: Palette,
        cx: &mut Context<MonthView>,
    ) -> impl IntoElement + use<> {
        let hint = tr(
            "← 넓게 · → 좁게 · 두 번 클릭 또는 Enter로 초기화",
            "← Wider · → Narrower · Double-click or Enter to reset",
        );
        let owner = cx.entity();
        resize_handle("panel-resize", Axis::Horizontal)
            .role(Role::Splitter)
            .aria_orientation(Orientation::Vertical)
            .aria_label(tr("패널 너비", "Panel width"))
            .aria_description(hint)
            .aria_numeric_value(f32::from(self.width) as f64)
            .aria_min_numeric_value(f32::from(self.min) as f64)
            .aria_max_numeric_value(f32::from(self.max) as f64)
            .aria_numeric_value_step(f32::from(STEP) as f64)
            .track_focus(&focus)
            .focus_visible(|s| s.bg(colors.muted))
            .tooltip(move |window, cx| Tooltip::new(hint).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, e: &MouseDownEvent, _, _| {
                    if let Some(panel) = &mut view.grid.panel {
                        panel.drag_origin = self.width + e.position.x;
                    }
                }),
            )
            .on_drag(ResizePanel, move |_, _, window, cx| {
                owner.update(cx, |view, cx| {
                    self.drag(window.mouse_position().x, view, cx)
                });
                cx.new(|_| ResizePanel)
            })
            .on_drag_move(
                cx.listener(move |view, e: &DragMoveEvent<ResizePanel>, _, cx| {
                    self.drag(e.event.position.x, view, cx);
                }),
            )
            .on_double_click(cx.listener(|view, _, _, cx| {
                view.grid.panel_width = None;
                cx.notify();
            }))
            .on_key_down(cx.listener(move |view, e: &KeyDownEvent, _, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "left" => self.set(self.width + STEP, view, cx),
                    "right" => self.set(self.width - STEP, view, cx),
                    "enter" => {
                        view.grid.panel_width = None;
                        cx.notify();
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
    }
}
