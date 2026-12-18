use super::*;

pub(super) struct FilterBar {
    scope: [FocusHandle; 2],
}

impl FilterBar {
    pub fn new(cx: &mut Context<MonthView>) -> Self {
        Self {
            scope: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        }
    }
}

impl MonthView {
    pub(super) fn filter_bar(
        &self,
        _window: &mut Window,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(account) = self.board.identity() else {
            return div();
        };
        let filters = self.board.filters();
        let options = [
            (
                "mine",
                tr("내 이슈", "My issues"),
                filters.is_mine(&account.viewer.id),
            ),
            ("all", tr("전체 이슈", "All issues"), filters.is_all()),
        ];
        div()
            .flex()
            .px(px(20.))
            .pb(px(GAP))
            .items_center()
            .children(
                options
                    .into_iter()
                    .enumerate()
                    .map(|(i, (id, label, selected))| {
                        control(id, label, &self.filters.scope[i], colors)
                            .aria_selected(selected)
                            .rounded(px(12.))
                            .hover(|s| s.bg(colors.subtle))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                let Some(identity) = view.board.identity() else {
                                    return;
                                };
                                let mut filters = view.board.filters().clone();
                                if i == 0 {
                                    filters.set_mine(&identity.viewer.id);
                                } else {
                                    filters.set_all();
                                }
                                view.apply_filters(filters, window, cx);
                            }))
                            .child(
                                Type::Button
                                    .apply(div())
                                    .flex()
                                    .h(px(BUTTON))
                                    .items_center()
                                    .gap(px(6.))
                                    .px(px(12.))
                                    .rounded(px(GAP))
                                    .border_1()
                                    .border_color(colors.divider)
                                    .when(selected, |s| {
                                        s.border_color(colors.accent.stroke)
                                            .bg(colors.accent.fill)
                                            .text_color(colors.accent.foreground)
                                    })
                                    .child(div().size(px(14.)).when(selected, |s| {
                                        s.child(Icon::new(IconName::Check).size(px(14.)))
                                    }))
                                    .child(label),
                            )
                    }),
            )
    }
}
