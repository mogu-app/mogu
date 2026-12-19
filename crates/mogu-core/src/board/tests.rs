use super::*;
use std::time::{Duration, UNIX_EPOCH};

fn named(id: &str) -> Named {
    Named {
        id: id.into(),
        name: "Same display name".into(),
    }
}

fn identity(viewer: &str) -> Identity {
    Identity {
        workspace: named("workspace"),
        viewer: named(viewer),
    }
}

fn december() -> Month {
    Month::new(2026, 12).unwrap()
}

fn board(saved: Option<Filters>) -> Board {
    let mut board = Board::default();
    let epoch = board.begin_session();
    assert!(board.attach(epoch, identity("me"), saved));
    board
}

fn issue(id: &str, identifier: &str, assignee: Option<&str>, project: Option<&str>) -> Issue {
    Issue {
        id: id.into(),
        identifier: identifier.into(),
        title: "Example".into(),
        due_date: Date::from_ymd_opt(2026, 12, 24).unwrap(),
        team: named(identifier.split_once('-').unwrap().0),
        assignee: assignee.map(named),
        project: project.map(named),
        state: "Active".into(),
        state_id: Some("active".into()),
        state_color: None,
        url: "https://example.invalid".into(),
    }
}

fn sample() -> Vec<Issue> {
    let mut issues = vec![
        issue("a", "APP-10", Some("me"), Some("atlas")),
        issue("b", "APP-2", Some("me"), Some("boreal")),
        issue("c", "API-1", Some("me"), None),
        issue("d", "APP-3", Some("other"), Some("atlas")),
        issue("e", "APP-1", None, None),
    ];
    issues[2].state = "Canceled".into();
    issues[3].state = "Completed".into();
    issues
}

fn publish(board: &mut Board, issues: Vec<Issue>) {
    let key = board.request(december().range()).unwrap();
    assert!(board.finish(key, Ok(issues), UNIX_EPOCH));
}

#[test]
fn first_connection_and_saved_all_are_distinct() {
    let mut first = board(None);
    publish(&mut first, sample());
    assert!(first.filters().is_mine("me"));
    assert_eq!(first.count(december()), 3);
    assert_eq!(first.issues().len(), 5);
    assert!(first.visible_issue("d").is_none());
    let mut filters = first.filters().clone();
    filters.set_all();
    first.set_filters(filters.clone());
    assert_eq!(first.count(december()), 5);
    let mut restored = board(Some(filters));
    publish(&mut restored, sample());
    assert!(restored.filters().is_all());
    assert_eq!(restored.count(december()), 5);
    let day = restored.visible_issue("d").unwrap().due_date;
    assert_eq!(
        restored
            .on_day(day)
            .iter()
            .map(|i| i.identifier.as_str())
            .collect::<Vec<_>>(),
        ["API-1", "APP-1", "APP-2", "APP-3", "APP-10"]
    );
}

#[test]
fn shortcuts_preserve_other_dimensions_and_pending_load_uses_latest_filters() {
    let mut b = board(None);
    let key = b.request(december().range()).unwrap();
    let mut f = b.filters().clone();
    f.teams.insert("APP".into());
    b.set_filters(f.clone());
    assert!(b.finish(key, Ok(sample()), UNIX_EPOCH));
    assert_eq!(b.count(december()), 2);
    f.projects.insert("atlas".into());
    b.set_filters(f.clone());
    assert_eq!(b.count(december()), 1);
    f.projects.insert("boreal".into());
    b.set_filters(f.clone());
    assert_eq!(b.count(december()), 2);
    f.set_all();
    b.set_filters(f.clone());
    assert_eq!(b.count(december()), 3);
    f.set_mine("me");
    assert_eq!((f.teams.len(), f.projects.len()), (1, 2));
    f.assignees.insert(UNASSIGNED.into());
    assert!(!f.is_mine("me") && !f.is_all());
    f.projects = BTreeSet::from([UNASSIGNED.into()]);
    b.set_filters(f.clone());
    assert_eq!(b.count(december()), 1);
    assert!(b.visible_issue("e").is_some());
    f.teams.insert("API".into());
    b.set_filters(f.clone());
    assert_eq!(b.count(december()), 2);
    assert!(!f.matches(&issue("x", "APP-1", Some(UNASSIGNED), None)));
}

#[test]
fn adjacent_dates_are_visible_but_counts_respect_year_and_month() {
    let mut b = board(None);
    let dec = december();
    let jan = dec.next().unwrap();
    let mut issues = sample();
    issues.truncate(2);
    issues[0].due_date = jan.first().pred_opt().unwrap();
    issues[1].due_date = jan.first();
    for month in [dec, jan] {
        let key = b.request(month.range()).unwrap();
        assert!(b.finish(key, Ok(issues.clone()), UNIX_EPOCH));
        assert_eq!(b.count(month), 1);
        for issue in &issues {
            assert_eq!(b.on_day(issue.due_date).len(), 1);
        }
    }
}

#[test]
fn ties_use_identifier_then_id_and_duplicates_follow_last_due_date() {
    let mut b = board(Some(Filters::default()));
    let mut moved = issue("z", "APP-2", None, None);
    let day = moved.due_date;
    publish(
        &mut b,
        vec![
            moved.clone(),
            issue("a", "APP-2", None, None),
            issue("b", "APP-02", None, None),
        ],
    );
    assert_eq!(
        b.on_day(day)
            .iter()
            .map(|i| i.id.as_str())
            .collect::<Vec<_>>(),
        ["b", "a", "z"]
    );
    let old = moved.clone();
    moved.due_date = day.succ_opt().unwrap();
    publish(&mut b, vec![old, moved.clone()]);
    assert!(b.on_day(day).is_empty());
    assert_eq!(b.issues().len(), 1);
    assert_eq!(b.visible_issue("z").unwrap().due_date, moved.due_date);
    moved.due_date = december().range().last.succ_opt().unwrap();
    publish(&mut b, vec![moved]);
    assert!(b.visible_issue("z").is_none());
    publish(&mut b, sample());
    publish(&mut b, vec![]);
    assert!(b.visible_issue("a").is_none());
    assert_eq!(b.error(), None);
}

#[test]
fn retries_and_month_round_trips_accept_only_one_matching_completion() {
    let mut b = board(None);
    let dec = december().range();
    let jan = december().next().unwrap().range();
    publish(&mut b, sample());
    let first = b.request(dec).unwrap();
    let second = b.request(jan).unwrap();
    assert!(b.issues().is_empty());
    assert!(!b.finish(first, Ok(sample()), UNIX_EPOCH));
    assert!(b.finish(second, Err(LoadError::Network), UNIX_EPOCH));
    assert_eq!(b.last_success(), None);
    let third = b.request(dec).unwrap();
    let current = b.request(dec).unwrap();
    for stale in [
        first,
        second,
        third,
        RequestKey {
            range: jan,
            ..current
        },
    ] {
        assert!(!b.finish(stale, Err(LoadError::Forbidden), UNIX_EPOCH));
        assert!(!b.finish(stale, Ok(sample()), UNIX_EPOCH));
    }
    assert!(b.loading() && b.issues().is_empty());
    assert_eq!(b.error(), None);
    assert!(b.finish(current, Ok(sample()), UNIX_EPOCH));
    assert!(!b.finish(current, Err(LoadError::Unauthorized), UNIX_EPOCH));
    assert!(!b.loading());
    assert_eq!(b.count(december()), 3);
}

#[test]
fn refresh_failures_preserve_time_and_access_errors_remove_all_data() {
    for denied in [LoadError::Forbidden, LoadError::Unauthorized] {
        let mut b = board(None);
        publish(&mut b, sample());
        for error in [LoadError::Network, LoadError::InvalidResponse, denied] {
            let key = b.request(december().range()).unwrap();
            assert_eq!(b.count(december()), 3);
            assert_eq!(b.error(), None);
            assert!(b.finish(key, Err(error), UNIX_EPOCH + Duration::from_secs(1)));
            assert_eq!(b.error(), Some(error));
            assert_eq!(b.last_success(), Some(UNIX_EPOCH));
        }
        assert!(b.issues().is_empty());
        assert_eq!(b.count(december()), 0);
        assert!(b.visible_issue("a").is_none());
    }
}

#[test]
fn disconnect_invalidates_identity_filters_and_in_flight_work() {
    let mut b = board(Some(Filters::default()));
    publish(&mut b, sample());
    let old = b.request(december().range()).unwrap();
    let epoch = b.begin_session();
    assert!(b.identity().is_none() && !b.loading() && b.issues().is_empty());
    assert_eq!(b.last_success(), None);
    assert!(b.request(old.range).is_none());
    assert!(!b.attach(old.epoch, identity("me"), None));
    assert!(b.attach(epoch, identity("other"), None));
    assert!(!b.attach(epoch, identity("me"), None));
    assert!(b.filters().is_mine("other"));
    let current = b.request(old.range).unwrap();
    assert_eq!(current.epoch, b.epoch());
    assert!(!b.finish(old, Ok(sample()), UNIX_EPOCH));
    assert!(!b.finish(old, Err(LoadError::Forbidden), UNIX_EPOCH));
    assert!(b.finish(current, Ok(sample()), UNIX_EPOCH));
    assert_eq!(b.count(december()), 1);
}

#[test]
fn unfiltered_issues_sort_by_due_date_before_natural_identifier() {
    let mut b = board(None);
    let mut later = issue("a", "APP-1", None, None);
    later.due_date = later.due_date.succ_opt().unwrap();
    publish(
        &mut b,
        vec![
            later,
            issue("b", "APP-10", None, None),
            issue("c", "APP-2", None, None),
        ],
    );
    assert_eq!(
        b.issues()
            .iter()
            .map(|i| i.identifier.as_str())
            .collect::<Vec<_>>(),
        ["APP-2", "APP-10", "APP-1"]
    );
}

#[test]
fn epoch_isolates_first_requests_for_the_same_month_across_accounts() {
    let mut b = board(None);
    let old = b.request(december().range()).unwrap();
    let epoch = b.begin_session();
    assert!(b.attach(epoch, identity("other"), None));
    let current = b.request(old.range).unwrap();
    assert_ne!(old.epoch, current.epoch);
    assert_eq!(old.generation, current.generation);
    assert_eq!(old.range, current.range);

    assert!(!b.finish(old, Ok(sample()), UNIX_EPOCH));
    assert!(!b.finish(old, Err(LoadError::Unauthorized), UNIX_EPOCH));
    assert!(b.loading() && b.issues().is_empty());
    assert_eq!(b.last_success(), None);
    assert_eq!(b.error(), None);
    assert!(b.finish(current, Ok(sample()), UNIX_EPOCH));
    assert!(b.visible_issue("d").is_some());
}

#[test]
fn confirmed_schedule_supersedes_stale_reads_and_obeys_the_current_filters() {
    let mut b = board(None);
    publish(&mut b, sample());
    let stale = b.request(december().range()).unwrap();
    let new = issue("f", "APP-5", Some("me"), None);
    b.reconcile_due_date("f", Some(new.clone()));
    assert!(!b.finish(stale, Ok(sample()), UNIX_EPOCH));
    assert_eq!(
        b.on_day(new.due_date)
            .iter()
            .map(|i| i.id.as_str())
            .collect::<Vec<_>>(),
        ["c", "b", "f", "a"]
    );
    b.reconcile_due_date("f", None);
    assert!(b.visible_issue("f").is_none());
    b.reconcile_due_date("f", Some(issue("f", "APP-5", Some("other"), None)));
    assert!(b.visible_issue("f").is_none());
    b.request(december().next().unwrap().range());
    b.reconcile_due_date("f", Some(new));
    assert!(b.issues().is_empty());
}

#[test]
fn confirmed_state_survives_an_old_read_and_failed_refresh() {
    let mut board = board(None);
    publish(&mut board, sample());
    let old = board.request(december().range()).unwrap();
    let mut updated = issue("a", "APP-10", None, None);
    updated.state = "Review".into();
    updated.state_id = Some("qa".into());
    updated.state_color = Some(0x8056c7);
    let date = updated.due_date;
    board.reconcile_state(updated);
    assert!(!board.finish(old, Ok(sample()), UNIX_EPOCH));
    let next = board.request(december().range()).unwrap();
    assert!(board.finish(next, Err(LoadError::Network), UNIX_EPOCH));
    let current = board.visible_issue("a").unwrap();
    assert_eq!(current.state, "Review");
    assert_eq!(current.state_id.as_deref(), Some("qa"));
    assert_eq!(current.state_color, Some(0x8056c7));
    assert!(
        board
            .on_day(date)
            .iter()
            .any(|i| i.id == "a" && i.state == "Review")
    );
}
