use super::{MonthView, today};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, EntityInputHandler, TestAppContext, WindowOptions, px, size};

#[gpui_kit::test]
fn masked_input_preserves_korean_composition_across_scale_changes(cx: &mut TestAppContext) {
    let (handle, view) = cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| MonthView::new(today(), window, cx))
        })
        .unwrap()
    });
    cx.simulate_window_resize(handle, size(px(640.), px(440.)));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("advanced", cx);
        window.click("personal", cx);
        let input = view.read(cx).access.key.clone();
        input.update(cx, |field, cx| field.focus(window, cx));
        window.render_frame(cx);
    })
    .unwrap();

    // Use the same UTF-16 preedit/commit interface GPUI exposes to the platform IME.
    for (scale, text) in [(1.25, "ㅎ"), (1.5, "하"), (1.75, "한"), (2., "한글")] {
        cx.simulate_window_scale_factor_change(handle, scale);
        cx.update_window(handle, |_, window, cx| {
            let input = view.read(cx).access.key.clone();
            input.update(cx, |field, cx| {
                assert!(field.accepts_text_input(window, cx));
                let end = text.encode_utf16().count();
                field.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
                assert!(field.is_composing());
                assert_eq!(field.value().as_ref(), text);
                let masked = field.text_for_range(0..end, &mut None, window, cx).unwrap();
                assert_eq!(masked.encode_utf16().count(), end);
                assert!(!masked.chars().any(|ch| text.contains(ch)));
            });
            window.render_frame(cx);
            assert_eq!(window.scale_factor(), scale);
            assert!(view.read(cx).board.identity().is_none());
        })
        .unwrap();
    }
    cx.update_window(handle, |_, window, cx| {
        let input = view.read(cx).access.key.clone();
        input.update(cx, |field, cx| {
            field.replace_text_in_range(None, "한글", window, cx);
            assert!(!field.is_composing());
            field.replace_text_in_range(None, " Abc", window, cx);
            assert_eq!(field.value().as_ref(), "한글 Abc");
            field.replace_and_mark_text_in_range(None, "ㅁ", None, window, cx);
            field.replace_and_mark_text_in_range(None, "", None, window, cx);
            assert_eq!(field.value().as_ref(), "한글 Abc");
            assert!(!field.is_composing());
            field.set_value("", window, cx);
        });
        window.render_frame(cx);
        assert!(view.read(cx).access.client.is_none());
        assert!(view.read(cx).board.identity().is_none());
    })
    .unwrap();
}
