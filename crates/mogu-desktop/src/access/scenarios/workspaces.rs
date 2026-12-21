use super::{
    Fixture, InitialEdit, Named, Session, TestAppContext, TestWindowExt, day, demo, px, size, start,
};

fn connected(cx: &mut TestAppContext) -> (Fixture, Session, Fixture) {
    let (device, app) = super::legacy_read(cx);
    let second = device.slot(1);
    second.0.lock().unwrap().workspace = Some(Named {
        id: "orchard".into(),
        name: "Orchard".into(),
    });
    (device, app, second)
}

fn begin(app: &Session, cx: &mut TestAppContext) {
    app.click(cx, "workspace-switch");
    app.click(cx, "workspace-add");
    app.run(cx, |_, w, _| {
        assert!(w.try_find("scope-read").is_none() && w.try_find("scope-edit").is_none());
        assert!(super::collapsed_scope_summary(w).contains("편집"));
    });
    app.click(cx, "workspace-connect");
}

fn switch(app: &Session, cx: &mut TestAppContext, slot: usize) {
    app.click(cx, "workspace-switch");
    app.run(cx, |_, w, cx| w.click(("workspace-option", slot), cx));
}

#[gpui_kit::test]
fn unreadable_preferences_block_sign_in_and_saving_until_retry(cx: &mut TestAppContext) {
    // Locale is process-wide. Keep the language switch out of parallel tests.
    if std::env::var_os("MOGU_PREFERENCES_RETRY_TEST").is_none() {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .env("MOGU_PREFERENCES_RETRY_TEST", "1")
                .arg("unreadable_preferences_block_sign_in_and_saving_until_retry")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let device = Fixture::default();
    let second = device.slot(1);
    let mut who = demo::identity();
    who.workspace = Named {
        id: "orchard".into(),
        name: "Orchard".into(),
    };
    {
        let mut state = second.0.lock().unwrap();
        state.workspace = Some(who.workspace.clone());
        state.grant = Some(mogu_linear::OAuthAccess::ReadOnly);
    }
    {
        let mut state = device.0.lock().unwrap();
        state.key = crate::credentials::parse_key("fixture");
        state.prefs_unreadable = true;
        state.prefs.set_oauth_client_id("Example123");
        for (slot, identity) in [(0, demo::identity()), (1, who.clone())] {
            state
                .prefs
                .workspace_slots
                .insert(slot, (identity.workspace.id, identity.viewer.id));
        }
        state.prefs.active_slot = 1;
        state.prefs.set_filters(&who, mogu_core::Filters::default());
    }
    let (device, app) = super::with_device(cx, device);
    cx.simulate_window_resize(app.handle, size(px(640.), px(440.)));
    app.run(cx, |_, w, _| w.activate_window());
    app.run(cx, |view, w, cx| {
        assert!(view.read(cx).board.identity().is_none());
        assert!(w.try_find("advanced").is_none() && w.try_find("workspace-switch").is_none());
        assert_eq!(w.find("continue").label(), Some("다시 시도"));
        assert!(w.find("access-heading").label().unwrap().contains("설정"));
        w.click("language", cx);
        assert_eq!(w.find("continue").label(), Some("Retry"));
        assert!(w.find("access-copy").label().unwrap().contains("settings"));
        w.click("continue", cx);
    });
    app.run(cx, |view, w, cx| {
        assert_eq!(w.find("continue").focused(), Some(true));
        assert!(w.find("continue").bounds().bottom() <= px(440.));
        assert!(view.update(cx, |v, _| v.enqueue_save().is_none()));
        let mut state = device.0.lock().unwrap();
        assert_eq!((state.prefs_reads, state.prefs_writes), (2, 0));
        assert_eq!((state.oauth_opens, state.reads), (0, 0));
        assert_eq!(second.0.lock().unwrap().oauth_opens, 0);
        assert_eq!(state.prefs.active_slot, 1);
        state.prefs_unreadable = false;
        drop(state);
        w.press("enter", cx);
    });
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        assert!(v.board.identity() == Some(&who) && v.board.filters().is_all());
        assert!(!v.access.client.as_ref().unwrap().can_edit());
        assert_eq!(second.0.lock().unwrap().oauth_opens, 1);
        w.click("mine", cx);
    });
    let state = device.0.lock().unwrap();
    assert_eq!((state.prefs_reads, state.prefs_writes), (3, 1));
    assert_eq!((state.oauth_opens, state.reads), (0, 0));
    assert_eq!(state.prefs.workspace_slots.len(), 2);
    assert!(state.prefs.filters(&who).unwrap().is_mine(&who.viewer.id));
}

#[gpui_kit::test]
fn disconnect_requires_a_separate_action_in_the_connection_row(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    begin(&app, cx);
    second.answer(cx, Ok(()));
    app.run(cx, |_, w, _| w.activate_window());
    app.click(cx, "account");
    app.run(cx, |view, w, cx| {
        let target = w.find("settings-identity").label().unwrap().to_owned();
        assert!(target.contains("Orchard"));
        assert_eq!(w.find("settings-permission").label(), Some("조회 및 편집"));
        assert!(w.try_find("enable-edit").is_none());
        let position = w.find("disconnect").bounds().center();
        w.double_click("disconnect", cx);
        assert!(view.read(cx).access.step == super::Step::Confirm);
        assert!(w.find("continue").bounds().contains(&position));
        assert_eq!(w.find("cancel").focused(), Some(true));
        assert_eq!(w.find("disconnect-target").label(), Some(target.as_str()));
        w.press("enter", cx);
        assert!(view.read(cx).access.step == super::Step::Settings);
        assert_eq!(w.find("disconnect").focused(), Some(true));
        w.press("enter", cx);
        w.click("settings-close", cx);
        assert!(view.read(cx).access.connected());
        w.click("account", cx);
        assert_eq!(w.find("settings-identity").label(), Some(target.as_str()));
        assert!(w.try_find("continue").is_none());
    });
    assert!(device.0.lock().unwrap().grant.is_some());
    assert!(second.0.lock().unwrap().grant.is_some());
}

#[gpui_kit::test]
fn disconnect_identifies_a_long_workspace_at_minimum_size(cx: &mut TestAppContext) {
    let (_device, app, second) = connected(cx);
    let name = "Studio · 달력과 접근성 디자인을 담당하는 팀 · Workspace 2";
    second.0.lock().unwrap().workspace.as_mut().unwrap().name = name.into();
    begin(&app, cx);
    second.answer(cx, Ok(()));
    app.run(cx, |_, w, _| w.activate_window());
    cx.simulate_window_resize(app.handle, size(px(640.), px(440.)));
    cx.simulate_window_scale_factor_change(app.handle, 2.);
    app.click(cx, "account");
    app.run(cx, |v, w, cx| {
        w.focus(&v.read(cx).access.settings.disconnect.clone(), cx)
    });
    app.click(cx, "disconnect");
    app.run(cx, |view, w, cx| {
        let target = w.find("disconnect-target");
        assert!(target.label().unwrap().contains(name));
        assert!(target.bounds().left() >= px(0.) && target.bounds().right() <= px(640.));
        assert!(target.bounds().top() >= px(0.));
        assert!(w.find("cancel").bounds().bottom() <= px(440.));
        assert_eq!(w.find("cancel").focused(), Some(true));
        w.press("escape", cx);
        assert_eq!(view.read(cx).board.identity().unwrap().workspace.name, name);
        assert_eq!(w.find("disconnect").focused(), Some(true));
    });
}

#[gpui_kit::test]
fn identical_display_names_have_the_same_disambiguator_in_the_picker_and_confirm(
    cx: &mut TestAppContext,
) {
    let (_, app, second) = connected(cx);
    second.0.lock().unwrap().workspace.as_mut().unwrap().name = demo::identity().workspace.name;
    begin(&app, cx);
    second.answer(cx, Ok(()));
    app.click(cx, "workspace-switch");
    let target = app.run(cx, |_, w, cx| {
        let first = w
            .find(("workspace-option", 0usize))
            .label()
            .unwrap()
            .to_owned();
        let second = w
            .find(("workspace-option", 1usize))
            .label()
            .unwrap()
            .to_owned();
        assert_ne!(first, second);
        w.press("escape", cx);
        second
    });
    app.click(cx, "account");
    app.click(cx, "disconnect");
    app.run(cx, |_, w, cx| {
        assert_eq!(w.find("disconnect-target").label(), Some(target.as_str()));
        w.click("cancel", cx);
        assert_eq!(w.find("disconnect").focused(), Some(true));
    });
    assert!(second.0.lock().unwrap().grant.is_some());
}

#[gpui_kit::test]
fn workspace_switch_restores_only_its_filters_and_access(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    app.december(cx);
    app.click(cx, "all");
    app.run(cx, |_, w, cx| w.click(day(12).num_days_from_ce(), cx));
    let epoch = app.run(cx, |view, _, cx| view.read(cx).board.epoch());
    begin(&app, cx);
    assert_eq!(second.0.lock().unwrap().authorizations, [InitialEdit]);
    second.answer(cx, Ok(()));
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        let who = v.board.identity().unwrap();
        assert_eq!(who.workspace.id, "orchard");
        assert!(v.board.epoch() > epoch);
        assert!(v.calendar.selected.is_none() && w.try_find("day-panel").is_none());
        assert_eq!(v.calendar.month.first(), day(1));
        assert!(v.board.filters().is_mine(&who.viewer.id));
        assert!(v.access.client.as_ref().unwrap().can_edit());
    });
    switch(&app, cx, 0);
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.board.identity() == Some(&demo::identity()));
        assert!(v.board.filters().is_all());
        assert!(!v.access.client.as_ref().unwrap().can_edit());
    });
    switch(&app, cx, 1);
    let restored = Session::open(cx, &device);
    restored.run(cx, |view, _, cx| {
        assert_eq!(
            view.read(cx).board.identity().unwrap().workspace.id,
            "orchard"
        )
    });
    switch(&restored, cx, 0);
    switch(&restored, cx, 1);
    restored.click(cx, "account");
    restored.click(cx, "disconnect");
    restored.run(cx, |view, w, cx| {
        let v = view.read(cx);
        let who = v.board.identity().unwrap();
        let target = w.find("disconnect-target");
        let target = target.label().unwrap();
        assert!(target.contains("Orchard") && target.contains(&who.viewer.name));
        assert!(!target.contains("Mogu Demo"));
        w.press("escape", cx);
        assert_eq!(w.find("disconnect").focused(), Some(true));
        assert_eq!(
            view.read(cx).board.identity().unwrap().workspace.id,
            "orchard"
        );
    });
    restored.click(cx, "disconnect");
    restored.click(cx, "continue");
    assert!(second.0.lock().unwrap().grant.is_none());
    assert!(device.0.lock().unwrap().grant.is_some());
    restored.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.board.identity() == Some(&demo::identity()));
        assert!(v.board.filters().is_all());
        assert_eq!(v.local.prefs.workspace_slots.len(), 1);
    });
}

#[gpui_kit::test]
fn workspace_cancel_duplicate_and_denial_preserve_calendar(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    let epoch = app.run(cx, |view, _, cx| view.read(cx).board.epoch());
    begin(&app, cx);
    assert_eq!(second.0.lock().unwrap().authorizations, [InitialEdit]);
    app.click(cx, "workspace-close");
    begin(&app, cx);
    second.answer(cx, Err(mogu_oauth::Error::Denied));
    assert_eq!(second.0.lock().unwrap().authorizations, [InitialEdit; 2]);
    app.click(cx, "workspace-close");
    second.0.lock().unwrap().workspace = None;
    begin(&app, cx);
    second.answer(cx, Ok(()));
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        assert!(w.try_find("workspace-error").is_some());
        assert!(v.board.identity() == Some(&demo::identity()));
        assert_eq!(v.board.epoch(), epoch);
        assert_eq!(v.local.prefs.workspace_slots.len(), 1);
        assert!(v.local.prefs.pending_slot.is_none());
        assert!(device.0.lock().unwrap().grant.is_some());
        assert!(second.0.lock().unwrap().grant.is_none());
        w.press("escape", cx);
        assert!(w.try_find("workspace-menu").is_none());
    });
}

#[gpui_kit::test]
fn workspace_pending_recovery_only_after_verification(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    second.0.lock().unwrap().identity_failed = true;
    begin(&app, cx);
    second.answer(cx, Ok(()));
    assert_eq!(device.0.lock().unwrap().prefs.pending_slot, Some(1));
    let restored = Session::open(cx, &device);
    restored.run(cx, |view, _, cx| {
        assert!(view.read(cx).board.identity() == Some(&demo::identity()))
    });
    second.0.lock().unwrap().identity_failed = false;
    restored.click(cx, "workspace-switch");
    restored.click(cx, "workspace-add");
    restored.run(cx, |view, _, cx| {
        assert_eq!(
            view.read(cx).board.identity().unwrap().workspace.id,
            "orchard"
        )
    });
    assert_eq!(second.0.lock().unwrap().authorizations, [InitialEdit]);
    assert!(device.0.lock().unwrap().prefs.pending_slot.is_none());
    switch(&restored, cx, 0);
    second.0.lock().unwrap().workspace = None;
    switch(&restored, cx, 1);
    restored.run(cx, |view, w, cx| {
        assert!(view.read(cx).board.identity() == Some(&demo::identity()));
        assert!(w.try_find("workspace-error").is_some());
    });
}

#[gpui_kit::test]
fn workspace_toolbar_and_connection_button_fit_small_window(cx: &mut TestAppContext) {
    let (_, app, second) = connected(cx);
    cx.simulate_window_resize(app.handle, size(px(640.), px(440.)));
    second.0.lock().unwrap().workspace.as_mut().unwrap().name = "A long workspace name ".repeat(10);
    begin(&app, cx);
    second.answer(cx, Ok(()));
    app.run(cx, |_, w, cx| {
        for id in ["workspace-switch", "account", "refresh", "panel-sidebar"] {
            let bounds = w.find(id).bounds();
            assert!(bounds.right() <= px(640.) && bounds.left() >= px(0.));
        }
        w.click("workspace-switch", cx);
        w.press("escape", cx);
        assert!(w.try_find("workspace-menu").is_none());
    });
}
use mogu_calendar::Datelike;

#[gpui_kit::test]
fn workspace_personal_key_survives_adding_and_removing_oauth(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.enter(cx, "fixture");
    let second = device.slot(1);
    second.0.lock().unwrap().workspace = Some(Named {
        id: "orchard".into(),
        name: "Orchard".into(),
    });
    app.click(cx, "workspace-switch");
    app.click(cx, "workspace-add");
    app.run(cx, |view, w, cx| {
        view.read(cx)
            .access
            .id
            .clone()
            .update(cx, |input, cx| input.set_value("Example123", w, cx));
        w.click("workspace-connect", cx);
    });
    second.answer(cx, Ok(()));
    switch(&app, cx, 0);
    app.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.board.identity() == Some(&demo::identity()));
        assert!(v.access.saved_key && !v.access.browser_session());
    });
    switch(&app, cx, 1);
    app.click(cx, "account");
    app.click(cx, "disconnect");
    app.click(cx, "continue");
    app.run(cx, |view, _, cx| {
        assert!(view.read(cx).board.identity() == Some(&demo::identity()))
    });
    assert!(device.0.lock().unwrap().key.is_some());
    assert!(second.0.lock().unwrap().grant.is_none());
}

#[gpui_kit::test]
fn workspace_failed_active_login_still_allows_return_to_original(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    begin(&app, cx);
    second.answer(cx, Ok(()));
    second.0.lock().unwrap().verify_failed = true;
    let restored = Session::open(cx, &device);
    restored.run(cx, |view, _, cx| {
        assert!(view.read(cx).board.identity().is_none())
    });
    switch(&restored, cx, 0);
    restored.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.board.identity() == Some(&demo::identity()));
        assert_eq!(v.local.prefs.active_slot, 0);
        assert!(v.access.connected());
    });
    assert!(second.0.lock().unwrap().grant.is_some());
}

#[gpui_kit::test]
fn workspace_deletion_marker_and_retry_target_only_the_active_slot(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    begin(&app, cx);
    second.answer(cx, Ok(()));
    second.0.lock().unwrap().oauth_delete_failed = true;
    app.click(cx, "account");
    app.click(cx, "disconnect");
    app.click(cx, "continue");
    assert!(!device.marker().pending().unwrap());
    assert!(device.marker_for(1).pending().unwrap());
    assert_eq!(device.0.lock().unwrap().prefs.active_slot, 1);
    let restored = Session::open(cx, &device);
    restored.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.board.identity().is_none() && v.access.step == super::Step::DeleteFailed);
    });
    second.0.lock().unwrap().oauth_delete_failed = false;
    restored.click(cx, "continue");
    assert!(!device.marker_for(1).pending().unwrap());
    restored.run(cx, |view, _, cx| {
        assert!(view.read(cx).board.identity() == Some(&demo::identity()))
    });
    assert!(device.0.lock().unwrap().grant.is_some());
    assert!(second.0.lock().unwrap().grant.is_none());
}

#[gpui_kit::test]
fn workspace_stored_personal_key_must_still_match_its_owner(cx: &mut TestAppContext) {
    let (device, app) = start(cx);
    app.enter(cx, "fixture");
    device.0.lock().unwrap().key = crate::credentials::parse_key("other");
    let restored = Session::open(cx, &device);
    restored.run(cx, |view, _, cx| {
        let v = view.read(cx);
        assert!(v.board.identity().is_none() && v.board.issues().is_empty());
        assert_eq!(
            v.local.prefs.workspace_slots[&0].1,
            demo::identity().viewer.id
        );
    });
}

#[gpui_kit::test]
fn workspace_pending_can_be_cancelled_and_forgotten_without_touching_active(
    cx: &mut TestAppContext,
) {
    let (device, app, second) = connected(cx);
    second.0.lock().unwrap().identity_failed = true;
    begin(&app, cx);
    second.answer(cx, Ok(()));
    second.0.lock().unwrap().identity_failed = false;
    app.run(cx, |_, w, cx| {
        w.click("workspace-add", cx);
        w.click("workspace-close", cx);
    });
    app.run(cx, |view, w, cx| {
        assert!(view.read(cx).board.identity() == Some(&demo::identity()));
        assert!(w.try_find("workspace-menu").is_none());
    });
    second.0.lock().unwrap().verify_failed = true;
    app.click(cx, "workspace-switch");
    app.click(cx, "workspace-forget-pending");
    assert!(device.0.lock().unwrap().prefs.pending_slot.is_none());
    assert!(device.0.lock().unwrap().grant.is_some());
    assert!(second.0.lock().unwrap().grant.is_none());
    second.0.lock().unwrap().verify_failed = false;
    app.click(cx, "workspace-close");
    begin(&app, cx);
    second.answer(cx, Ok(()));
    app.run(cx, |view, _, cx| {
        assert_eq!(
            view.read(cx).board.identity().unwrap().workspace.id,
            "orchard"
        )
    });
}

#[gpui_kit::test]
fn workspace_manage_expired_inactive_connection_without_removing_current(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    app.click(cx, "all");
    begin(&app, cx);
    second.answer(cx, Ok(()));
    switch(&app, cx, 0);
    second.0.lock().unwrap().verify_failed = true;
    switch(&app, cx, 1);
    app.click(cx, "workspace-manage");
    second.0.lock().unwrap().revoke_failed = true;
    app.click(cx, "remove-key");
    app.click(cx, "continue");
    app.run(cx, |view, w, cx| {
        let v = view.read(cx);
        assert!(v.board.identity() == Some(&demo::identity()) && v.board.filters().is_all());
        assert!(w.try_find("disconnect-warning").is_some());
    });
    assert!(device.0.lock().unwrap().grant.is_some());
    assert!(second.0.lock().unwrap().grant.is_none());
}

#[gpui_kit::test]
fn workspace_failed_registry_save_leaves_marker_for_retry(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    begin(&app, cx);
    second.answer(cx, Ok(()));
    app.run(cx, |view, w, cx| {
        view.update(cx, |v, cx| {
            v.local
                .use_test_writer(cx, |p| p.workspace_slots.contains_key(&1))
        });
        w.click("account", cx);
        w.click("disconnect", cx);
        w.click("continue", cx);
    });
    assert!(second.0.lock().unwrap().grant.is_none());
    assert!(device.marker_for(1).pending().unwrap());
    let retry = Session::open(cx, &device);
    retry.click(cx, "continue");
    assert!(!device.marker_for(1).pending().unwrap());
    assert_eq!(device.0.lock().unwrap().prefs.active_slot, 0);
    assert_eq!(device.0.lock().unwrap().prefs.workspace_slots.len(), 1);
}

#[gpui_kit::test]
fn workspace_can_reuse_marker_only_after_confirming_the_os_entry_is_empty(cx: &mut TestAppContext) {
    let (device, app, second) = connected(cx);
    device.marker_for(1).begin().unwrap();
    begin(&app, cx);
    assert!(!device.marker_for(1).pending().unwrap());
    second.answer(cx, Ok(()));
    switch(&app, cx, 0);
    device.marker_for(2).begin().unwrap();
    let unknown = device.slot(2);
    unknown.0.lock().unwrap().grant = Some(mogu_linear::OAuthAccess::ReadOnly);
    begin(&app, cx);
    assert!(device.marker_for(2).pending().unwrap());
    assert!(unknown.0.lock().unwrap().authorizations.is_empty());
    app.run(cx, |view, w, cx| {
        assert!(w.try_find("workspace-error").is_some());
        assert!(view.read(cx).board.identity() == Some(&demo::identity()));
    });
    app.click(cx, "workspace-close");
    begin(&app, cx);
    assert_eq!(
        device.slot(3).0.lock().unwrap().authorizations,
        [InitialEdit]
    );
    app.click(cx, "workspace-close");
}

#[gpui_kit::test]
fn workspace_unreadable_entry_does_not_prevent_adding_another(cx: &mut TestAppContext) {
    let (device, app, unreadable) = connected(cx);
    unreadable.0.lock().unwrap().oauth_open_failed = true;
    begin(&app, cx);
    assert!(unreadable.0.lock().unwrap().authorizations.is_empty());
    app.click(cx, "workspace-close");
    begin(&app, cx);
    assert_eq!(
        device.slot(2).0.lock().unwrap().authorizations,
        [InitialEdit]
    );
    app.click(cx, "workspace-close");
}
