use super::*;

fn no_date(id: &str) -> Value {
    let mut row = node(id, "");
    row["dueDate"] = Value::Null;
    row
}

fn preflight(item: Value) -> Reply {
    let mut data = account();
    data["issue"] = item;
    response(200, json!({"data":data}))
}

fn updated(item: Value) -> Reply {
    response(
        200,
        json!({"data":{"issueUpdate":{"success":true,"issue":item}}}),
    )
}

#[test]
fn undated_reads_all_pages_by_identifier_and_drops_newly_scheduled_issues() {
    let mut latest = no_date("2");
    latest["title"] = json!("두 번째");
    latest["project"] = json!({"id":"p","name":"프로젝트"});
    latest["state"] = json!({"id":"s","name":"대기","color":"#2468AC"});
    let first = vec![no_date("10"), no_date("2"), no_date("1")];
    let second = vec![latest, node("1", "2026-12-23")];
    let (mut client, requests) = editor(vec![
        response(200, page(first, true, Some("next"))),
        response(200, page(second, false, None)),
    ]);
    client.grant = Some(OAuthAccess::ReadOnly);
    let items = client.undated_while(|| true).unwrap().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].identifier, "TEST-2");
    assert_eq!(items[1].identifier, "TEST-10");
    assert_eq!(items[0].title, "두 번째");
    assert_eq!(items[0].project.as_ref().unwrap().name, "프로젝트");
    assert_eq!(items[0].state_color, Some(0x2468ac));
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    for request in &sent[1..] {
        let query = request["query"].as_str().unwrap();
        assert!(query.starts_with("query Undated("));
        assert!(query.contains("filter: { dueDate: { null: true } }"));
        assert!(query.contains("includeArchived: false"));
    }
    assert_eq!(sent[1]["variables"], json!({"after":null}));
    assert_eq!(sent[2]["variables"], json!({"after":"next"}));
}

#[test]
fn cancelled_or_invalid_pages_never_publish_a_partial_list() {
    let first = || response(200, page(vec![no_date("1")], true, Some("next")));
    for reply in [
        first(),
        response(200, page(vec![no_date("1")], false, None)),
    ] {
        let (client, _) = editor(vec![reply]);
        let active = std::cell::Cell::new(true);
        assert!(
            client
                .undated_while(|| active.replace(false))
                .unwrap()
                .is_none()
        );
    }
    let mut other = page(vec![], false, None);
    other["data"]["viewer"]["id"] = json!("other");
    let mut missing = no_date("2");
    missing.as_object_mut().unwrap().remove("dueDate");
    for (reply, expected) in [
        (response(200, other), Unauthorized),
        (
            response(200, page(vec![missing], false, None)),
            InvalidResponse,
        ),
        (
            response(200, page(vec![node("2", "2026-2-8")], false, None)),
            InvalidResponse,
        ),
        (first(), InvalidResponse),
        (Err(Network), Network),
    ] {
        let (client, _) = editor(vec![first(), reply]);
        assert_eq!(client.undated_while(|| true).err(), Some(expected));
    }
}

#[test]
fn assignment_and_undo_only_write_the_date_once_each() {
    let unscheduled = no_date("item");
    let scheduled = task("review");
    let mut restored = unscheduled.clone();
    restored["title"] = json!("새 제목");
    let (client, requests) = editor(vec![
        preflight(unscheduled.clone()),
        updated(scheduled.clone()),
        preflight(scheduled),
        updated(restored),
    ]);
    let expected = undated(&unscheduled).unwrap().unwrap();
    let assigned = client.assign_due_date(&expected, range().last).unwrap();
    assert_eq!(assigned.due_date, range().last);
    assert_eq!(assigned.state_id.as_deref(), Some("review"));
    assert_eq!(client.clear_due_date(&assigned).unwrap().title, "새 제목");
    assert_date_writes(&requests, json!("2027-01-02"), Value::Null);
}

#[test]
fn move_and_undo_compare_then_write_each_date_once_without_clearing() {
    let original = task("start");
    let mut moved = task("review");
    moved["dueDate"] = json!("2026-11-29");
    let (client, requests) = editor(vec![
        preflight(original.clone()),
        updated(moved.clone()),
        preflight(moved),
        updated(original.clone()),
    ]);
    let expected = dated(&original).unwrap().unwrap();
    let changed = client.move_due_date(&expected, range().first).unwrap();
    assert_eq!(changed.due_date, range().first);
    assert_eq!(changed.state_id.as_deref(), Some("review"));
    let restored = client.move_due_date(&changed, expected.due_date).unwrap();
    assert!(restored == expected);
    assert_date_writes(&requests, json!("2026-11-29"), json!("2027-01-02"));
}

fn assert_date_writes(requests: &Requests, forward: Value, undo: Value) {
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 5);
    for (i, target) in [(1, forward), (3, undo)] {
        let read = &sent[i];
        let write = &sent[i + 1];
        let query = read["query"].as_str().unwrap();
        assert!(query.starts_with("query CurrentDueDate("));
        assert!(query.contains("issue(id: $id) { id team { id } dueDate }"));
        assert_eq!(read["variables"], json!({"id":"item"}));
        let mutation = write["query"].as_str().unwrap();
        assert!(mutation.starts_with("mutation ChangeDueDate("));
        assert!(mutation.contains("issueUpdate(id: $id, input: $input)"));
        assert_eq!(
            write["variables"],
            json!({"id":"item","input":{"dueDate":target}})
        );
    }
}

#[test]
fn moving_to_the_same_day_skips_both_read_and_write() {
    let expected = dated(&task("start")).unwrap().unwrap();
    let (client, requests) = editor(vec![]);
    let result = client.move_due_date(&expected, expected.due_date).unwrap();
    assert!(result == expected);
    assert_eq!(requests.lock().unwrap().len(), 1); // Login only.
}

#[test]
fn moving_requires_the_same_issue_team_and_original_date() {
    let expected = dated(&task("start")).unwrap().unwrap();
    let mut other_team = task("start");
    other_team["team"]["id"] = json!("different");
    for current in [
        other_team,
        node("other", "2027-01-02"),
        node("item", "2027-01-01"),
        no_date("item"),
    ] {
        let (client, requests) = editor(vec![preflight(current)]);
        assert_eq!(
            client.move_due_date(&expected, range().first).err(),
            Some(EditError::Conflict)
        );
        assert_eq!(requests.lock().unwrap().len(), 2);
    }
}

#[test]
fn stale_or_missing_values_prevent_writes() {
    let expected = undated(&no_date("item")).unwrap().unwrap();
    let assigned = dated(&task("start")).unwrap().unwrap();
    let mut moved = no_date("item");
    moved["team"]["id"] = json!("different");
    let mut missing = no_date("item");
    missing.as_object_mut().unwrap().remove("dueDate");
    let mut changed = account();
    changed["organization"]["id"] = json!("other");
    changed["issue"] = no_date("item");
    let (client, requests) = editor(vec![
        preflight(task("start")),
        preflight(moved),
        preflight(no_date("other")),
        preflight(missing),
        response(200, json!({"data":changed})),
        preflight(node("item", "2027-01-01")),
        preflight(no_date("item")),
    ]);
    for error in [
        EditError::Conflict,
        EditError::Conflict,
        EditError::Conflict,
        EditError::Rejected(InvalidResponse),
        EditError::Rejected(Unauthorized),
    ] {
        assert_eq!(
            client.assign_due_date(&expected, range().last).err(),
            Some(error)
        );
    }
    for _ in 0..2 {
        assert_eq!(
            client.clear_due_date(&assigned).err(),
            Some(EditError::Conflict)
        );
    }
    assert!(
        requests
            .lock()
            .unwrap()
            .iter()
            .all(|r| r["query"].as_str().unwrap().starts_with("query "))
    );
}

#[test]
fn ambiguous_date_writes_and_mismatched_replies_are_never_replayed() {
    let expected = undated(&no_date("item")).unwrap().unwrap();
    let assigned = dated(&task("start")).unwrap().unwrap();
    let mut moved = task("start");
    moved["team"]["id"] = json!("other");
    for reply in [
        Err(Network),
        updated(moved),
        updated(node("other", "2027-01-02")),
        updated(node("item", "2026-12-31")),
        updated(no_date("item")),
    ] {
        let (client, requests) = editor(vec![preflight(no_date("item")), reply]);
        assert_eq!(
            client.assign_due_date(&expected, range().last).err(),
            Some(EditError::Unconfirmed)
        );
        assert_eq!(requests.lock().unwrap().len(), 3);
    }
    for reply in [
        Err(Network),
        updated(task("start")),
        updated(no_date("item")),
    ] {
        let (client, requests) = editor(vec![preflight(task("start")), reply]);
        assert_eq!(
            client.move_due_date(&assigned, range().first).err(),
            Some(EditError::Unconfirmed)
        );
        assert_eq!(requests.lock().unwrap().len(), 3);
    }
    let mut missing = no_date("item");
    missing.as_object_mut().unwrap().remove("dueDate");
    for reply in [
        Err(Network),
        updated(task("start")),
        updated(missing),
        updated(no_date("other")),
    ] {
        let (client, requests) = editor(vec![preflight(task("start")), reply]);
        assert_eq!(
            client.clear_due_date(&assigned).err(),
            Some(EditError::Unconfirmed)
        );
        assert_eq!(requests.lock().unwrap().len(), 3);
    }
}
