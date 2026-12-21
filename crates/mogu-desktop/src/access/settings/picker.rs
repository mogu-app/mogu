use super::*;

mod slider;
use slider::{Hsv, Slider};

pub(super) struct Picker {
    pub(super) draft: Option<Hsv>,
    toggle: FocusHandle,
    plane: FocusHandle,
    hue: FocusHandle,
    hex: Entity<InputState>,
    done: FocusHandle,
}

impl Picker {
    pub(super) fn new(window: &mut Window, cx: &mut Context<MonthView>) -> Self {
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#RRGGBB"));
        cx.subscribe_in(&hex, window, |view, _, event, w, cx| {
            let picker = &mut view.access.settings.picker;
            let Some(draft) = picker.draft else { return };
            match event {
                InputEvent::Change => {
                    if let Some(value) = picker.value(cx) {
                        picker.draft = Some(Hsv::from_rgb(rgb(value), draft.hue));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => view.apply_custom(w, cx),
                _ => {}
            }
        })
        .detach();
        let picker = Self {
            draft: None,
            toggle: cx.focus_handle().tab_stop(true),
            plane: cx.focus_handle().tab_stop(true),
            hue: cx.focus_handle().tab_stop(true),
            hex,
            done: cx.focus_handle().tab_stop(true),
        };
        for (handle, index) in [
            (&picker.toggle, 1),
            (&picker.plane, 2),
            (&picker.hue, 2),
            (&picker.hex.focus_handle(cx), 2),
            (&picker.done, 2),
        ] {
            cx.on_focus(handle, window, move |view, w, cx| {
                if w.last_input_was_keyboard() {
                    view.access.settings.scroll.scroll_to_item(index);
                    cx.notify();
                }
            })
            .detach();
        }
        picker
    }

    // Only the two picker controls use this palette. The global theme and
    // saved preference stay on the committed color until Done.
    pub(super) fn preview(&self, mut colors: Palette, appearance: WindowAppearance) -> Palette {
        if let Some(draft) = self.draft {
            colors.accent = Mode::System
                .resolve(appearance, Accent::Custom(draft.rgb()))
                .accent;
        }
        colors
    }

    fn value(&self, cx: &App) -> Option<u32> {
        let input = self.hex.read(cx);
        if input.is_composing() {
            return None;
        }
        let text = input.value();
        if text.len() == 6 {
            mogu_platform::parse_accent_hex(&format!("#{text}"))
        } else {
            mogu_platform::parse_accent_hex(&text)
        }
    }

    fn set_draft(&mut self, draft: Hsv, window: &mut Window, cx: &mut App) {
        self.draft = Some(draft);
        self.hex.update(cx, |input, cx| {
            input.set_value(format!("#{:06X}", draft.rgb()), window, cx);
        });
    }
}

impl MonthView {
    pub(super) fn dismiss_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let settings = &mut self.access.settings;
        settings.reset_picker();
        w.focus(&settings.picker.toggle, cx);
        // The collapsed theme and accent rows fit together even at minimum height.
        settings.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn apply_custom(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let picker = &self.access.settings.picker;
        if picker.draft.is_none() || !self.access.in_settings() {
            return;
        }
        let Some(value) = picker.value(cx) else {
            return;
        };
        self.local.prefs.accent = format!("#{value:06X}");
        self.apply_preferences(w, cx);
        self.persist(cx);
        self.dismiss_picker(w, cx);
    }

    pub(super) fn custom_toggle(
        &self,
        colors: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let picker = &self.access.settings.picker;
        let open = picker.draft.is_some();
        let selected = open || matches!(self.accent, Accent::Custom(_));
        let label = tr("사용자 지정", "Custom");
        let icon = if open {
            IconName::ChevronUp
        } else if selected {
            IconName::ChevronDown
        } else {
            IconName::Plus
        };
        control("custom-accent", label, &picker.toggle, colors)
            .aria_expanded(open)
            .aria_selected(selected)
            .aria_toggled(if selected {
                Toggled::True
            } else {
                Toggled::False
            })
            .rounded(px(12.))
            .hover(|s| s.bg(colors.subtle))
            .on_click(cx.listener(move |view, _, w, cx| {
                if open {
                    view.dismiss_picker(w, cx);
                } else {
                    let settings = &mut view.access.settings;
                    settings
                        .picker
                        .set_draft(Hsv::from_rgb(colors.accent.fill, 0.), w, cx);
                    settings.scroll.scroll_to_item(2);
                    w.focus(&settings.picker.plane, cx);
                    cx.notify();
                }
            }))
            .child(
                choice_face(label, selected, selected.then_some(colors.accent), colors)
                    .h(px(34.))
                    .when(!selected, |s| s.text_color(colors.muted).px(px(GAP)))
                    .child(Icon::new(icon).size(px(14.))),
            )
    }

    pub(super) fn custom_editor(
        &self,
        draft: Hsv,
        colors: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let picker = &self.access.settings.picker;
        let color = colors.accent;
        let valid = picker.value(cx).is_some();
        let label = tr("완료", "Done");
        let error = tr("HEX 6자리를 입력하세요.", "Enter 6 hex digits.");
        let prefix = Type::Caption
            .apply(div())
            .flex()
            .items_center()
            .gap(px(12.))
            .text_color(colors.muted)
            .child(
                div()
                    .pr(px(12.))
                    .border_r_1()
                    .border_color(colors.divider)
                    .child("HEX"),
            )
            .child(
                div()
                    .size(px(20.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(color.stroke)
                    .bg(color.fill),
            );
        div()
            .id("accent-picker")
            .test_support()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(14.))
            .my(px(6.))
            .border_1()
            .border_color(colors.divider)
            .rounded(px(14.))
            .child(Slider::Plane.render_control(draft, &picker.plane, colors, cx))
            .child(Slider::Hue.render_control(draft, &picker.hue, colors, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(GAP))
                    .justify_between()
                    .child(
                        div()
                            .id("accent-hex")
                            .test_support()
                            .w(px(194.))
                            .flex_none()
                            .child(
                                Input::new(&picker.hex)
                                    .aria_label(tr("강조색 HEX", "Accent HEX"))
                                    .min_h(px(44.))
                                    .prefix(prefix),
                            ),
                    )
                    .when(!valid, |row| {
                        row.child(
                            Type::Caption
                                .apply(div())
                                .id("accent-error")
                                .test_support()
                                .role(Role::Alert)
                                .aria_label(error)
                                .text_color(colors.error)
                                .child(error),
                        )
                    })
                    .child(
                        control("accent-done", label, &picker.done, colors)
                            .rounded(px(12.))
                            .flex_none()
                            .when(valid, |s| {
                                s.on_click(cx.listener(|view, _, w, cx| view.apply_custom(w, cx)))
                            })
                            .when(!valid, |s| {
                                s.cursor_default().aria_description(format!(
                                    "{} · {error}",
                                    tr("사용할 수 없음", "Disabled")
                                ))
                            })
                            .child(button_face(label, None, colors).w(px(80.)).h(px(44.)).when(
                                !valid,
                                |s| {
                                    s.bg(colors.subtle)
                                        .border_color(colors.divider)
                                        .text_color(colors.muted)
                                },
                            )),
                    ),
            )
    }
}
