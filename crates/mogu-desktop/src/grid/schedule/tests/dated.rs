use super::*;

impl Fixture {
    fn dated(cx: &mut TestAppContext, access: OAuthAccess, due: Date) -> Self {
        let f = Self::new(cx, access);
        f.server.lock().unwrap().due = Some(due.to_string());
        f.run(cx, |w, cx| w.click("refresh", cx));
        f
    }

    fn assert_due(&self, w: &Window, cx: &App, due: Date) {
        let view = self.view.read(cx);
        assert_eq!(view.calendar.selected, Some(day(21)));
        assert!(view.board.filters().is_mine("viewer"));
        assert_eq!(view.board.issues().len(), 1);
        let rows = view.board.on_day(due);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "APP-18");
        let card = w.find("issue-APP-18").bounds().center();
        assert!(w.find(due.num_days_from_ce()).bounds().contains(&card));
        assert!(w.try_find("day-list").is_some());
        assert_eq!(w.try_find("list-APP-18").is_some(), due == day(21));
        assert!(w.try_find("undated-APP-18").is_none());
    }

    fn move_and_undo(&self, cx: &mut TestAppContext, source: &'static str, from: Date, to: Date) {
        self.run(cx, |w, cx| {
            self.assert_due(w, cx, from);
            w.drag_to(source, to.num_days_from_ce(), cx);
        });
        self.run(cx, |w, cx| {
            assert_eq!(
                self.server.lock().unwrap().writes,
                vec![json!(to.to_string())]
            );
            self.assert_due(w, cx, to);
            assert!(self.view.read(cx).board.on_day(from).is_empty());
            w.click("schedule-undo", cx);
        });
        self.run(cx, |w, cx| {
            assert_eq!(
                self.server.lock().unwrap().writes,
                vec![json!(to.to_string()), json!(from.to_string())]
            );
            self.assert_due(w, cx, from);
            assert!(self.view.read(cx).board.on_day(to).is_empty());
            assert!(w.try_find("schedule-undo").is_none());
        });
    }
}

#[gpui_kit::test]
fn grid_move_into_next_month_and_undo_keep_another_day_selected(cx: &mut TestAppContext) {
    let f = Fixture::dated(cx, OAuthAccess::Issues, day(23));
    cx.simulate_window_resize(f.handle, size(px(1050.), px(730.)));
    let january = Date::from_ymd_opt(2027, 1, 1).unwrap();
    f.move_and_undo(cx, "issue-APP-18", day(23), january);
}

#[gpui_kit::test]
fn day_list_move_in_small_window_and_undo_restore_the_row(cx: &mut TestAppContext) {
    let f = Fixture::dated(cx, OAuthAccess::Issues, day(21));
    cx.simulate_window_resize(f.handle, size(px(640.), px(440.)));
    f.move_and_undo(cx, "list-APP-18", day(21), day(12));
}

#[gpui_kit::test]
fn card_move_and_undo_work_before_opening_any_day(cx: &mut TestAppContext) {
    let f = Fixture::calendar(cx, OAuthAccess::Issues);
    f.server.lock().unwrap().due = Some(day(21).to_string());
    f.run(cx, |w, cx| w.click("refresh", cx));
    f.run(cx, |w, cx| {
        w.drag_to("issue-APP-18", day(23).num_days_from_ce(), cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(f.server.lock().unwrap().writes, vec![json!("2026-12-23")]);
        assert!(w.try_find("day-panel").is_none());
        assert_eq!(f.view.read(cx).calendar.selected, None);
        w.click("schedule-undo", cx);
    });
    assert_eq!(
        f.server.lock().unwrap().writes,
        vec![json!("2026-12-23"), json!("2026-12-21")]
    );
}

#[gpui_kit::test]
fn read_only_drop_requests_consent_without_moving_the_issue(cx: &mut TestAppContext) {
    let f = Fixture::dated(cx, OAuthAccess::ReadOnly, day(21));
    f.run(cx, |w, cx| {
        w.drag_to("issue-APP-18", day(23).num_days_from_ce(), cx);
        assert!(!f.view.read(cx).access.connected());
        w.click("cancel", cx);
    });
    assert!(f.server.lock().unwrap().writes.is_empty());
}

#[gpui_kit::test]
fn same_day_outside_and_escape_preserve_previous_undo(cx: &mut TestAppContext) {
    let f = Fixture::new(cx, OAuthAccess::Issues);
    f.run(cx, |w, cx| w.click("assign-APP-18", cx));
    f.run(cx, |w, cx| {
        w.drag_to("list-APP-18", day(21).num_days_from_ce(), cx)
    });
    f.run(cx, |w, cx| w.drag_to("issue-APP-18", "month-heading", cx));
    escape_then_release(&f, "list-APP-18", cx);
    f.run(cx, |w, cx| {
        assert_eq!(f.server.lock().unwrap().writes, vec![json!("2026-12-21")]);
        f.assert_due(w, cx, day(21));
        w.click("schedule-undo", cx);
    });
    assert_eq!(
        f.server.lock().unwrap().writes,
        vec![json!("2026-12-21"), Value::Null]
    );
}

#[gpui_kit::test]
fn move_conflict_reads_the_new_date_without_overwriting_it(cx: &mut TestAppContext) {
    let f = Fixture::dated(cx, OAuthAccess::Issues, day(21));
    f.server.lock().unwrap().due = Some(day(28).to_string());
    f.run(cx, |w, cx| {
        w.drag_to("issue-APP-18", day(23).num_days_from_ce(), cx)
    });
    f.run(cx, |w, cx| {
        assert!(f.server.lock().unwrap().writes.is_empty());
        assert_eq!(
            f.view.read(cx).schedule.feedback,
            Some(Err(EditError::Conflict))
        );
        f.assert_due(w, cx, day(28));
        assert!(w.try_find("schedule-undo").is_none());
    });
}

#[gpui_kit::test]
fn clicks_still_open_detail_from_either_drag_source(cx: &mut TestAppContext) {
    for source in ["issue-APP-18", "list-APP-18"] {
        let f = Fixture::dated(cx, OAuthAccess::Issues, day(21));
        f.run(cx, |w, cx| {
            w.click(source, cx);
            assert_eq!(w.find("issue-detail").label(), Some("APP-18"));
            assert_eq!(w.find("detail-due").label(), Some("2026. 12. 21.(월)"));
        });
        assert!(f.server.lock().unwrap().writes.is_empty());
    }
}

#[gpui_kit::test]
fn moving_open_detail_returns_to_original_day_list(cx: &mut TestAppContext) {
    let f = Fixture::dated(cx, OAuthAccess::Issues, day(21));
    f.run(cx, |w, cx| {
        w.click("issue-APP-18", cx);
        assert!(w.try_find("issue-detail").is_some());
        w.drag_to("issue-APP-18", day(22).num_days_from_ce(), cx);
    });
    f.run(cx, |w, cx| {
        f.assert_due(w, cx, day(22));
        assert!(w.try_find("issue-detail").is_none());
        w.click("schedule-undo", cx);
    });
    f.run(cx, |w, cx| f.assert_due(w, cx, day(21)));
}

#[gpui_kit::test]
fn next_move_can_drop_on_a_day_under_the_previous_undo_notice(cx: &mut TestAppContext) {
    let f = Fixture::dated(cx, OAuthAccess::Issues, day(21));
    f.run(cx, |w, cx| {
        w.click("panel-close", cx);
        w.drag_to("issue-APP-18", day(23).num_days_from_ce(), cx);
    });
    f.run(cx, |w, cx| {
        let target = w.find("schedule-notice").bounds().center();
        let last = Date::from_ymd_opt(2027, 1, 2).unwrap();
        assert!(w.find(last.num_days_from_ce()).bounds().contains(&target));
        w.drag(w.find("issue-APP-18").bounds().center(), target, cx);
    });
    f.run(cx, |w, cx| {
        assert_eq!(
            f.server.lock().unwrap().writes,
            vec![json!("2026-12-23"), json!("2027-01-02")]
        );
        w.click("schedule-undo", cx);
    });
    assert_eq!(f.server.lock().unwrap().due.as_deref(), Some("2026-12-23"));
}

#[gpui_kit::test]
fn changing_connections_removes_an_active_card_preview(cx: &mut TestAppContext) {
    let f = Fixture::dated(cx, OAuthAccess::Issues, day(21));
    f.run(cx, |w, cx| {
        let from = w.find("issue-APP-18").bounds().center();
        let position = w.find(day(23).num_days_from_ce()).bounds().center();
        let button = MouseButton::Left;
        w.dispatch_event(
            MouseDownEvent {
                button,
                position: from,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: Some(button),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.render_frame(cx);
        assert!(cx.has_active_drag());
        assert!(w.try_find("schedule-preview").is_some());
        f.view.update(cx, |v, cx| {
            v.access.client = None;
            v.start_demo(w, cx);
        });
        w.render_frame(cx);
        assert!(!cx.has_active_drag());
        assert!(w.try_find("schedule-preview").is_none());
        w.dispatch_event(
            MouseUpEvent {
                button,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
    });
    assert!(f.server.lock().unwrap().writes.is_empty());
}
