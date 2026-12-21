use super::*;
use mogu_core::{CreateIssue, TeamOptions, WorkflowState};
use std::sync::Arc;

mod scheduling;

type Requests = Arc<Mutex<Vec<Value>>>;

fn editor(replies: Vec<Reply>) -> (LinearClient, Requests) {
    let requests = Requests::default();
    let captured = requests.clone();
    let replies = Mutex::new(std::iter::once(login()).chain(replies));
    let mut client = LinearClient::oauth(Zeroizing::new("fixture".into()), OAuthAccess::Issues);
    client.send = Box::new(move |request| {
        let auth = &request.headers()["authorization"];
        assert!(auth.is_sensitive() && auth == "Bearer fixture");
        captured
            .lock()
            .unwrap()
            .push(serde_json::from_slice(request.body()).unwrap());
        replies
            .lock()
            .unwrap()
            .next()
            .expect("unexpected request or automatic retry")
    });
    client.identity().unwrap();
    (client, requests)
}

fn draft() -> (CreateIssue, TeamOptions) {
    let values = CreateIssue {
        title: "  하나의 제목  ".into(),
        team_id: "t".into(),
        due_date: range().last,
        state_id: None,
        project_id: None,
        assignee_id: None,
        description: None,
    };
    let options = TeamOptions {
        team: Named {
            id: "t".into(),
            name: "팀".into(),
        },
        members: vec![],
        projects: vec![],
        states: vec![WorkflowState {
            id: "review".into(),
            name: "In Review".into(),
            color: None,
        }],
    };
    (values, options)
}

fn task(state: &str) -> Value {
    let mut item = node("item", "2027-01-02");
    item["state"] = json!({"name":"In Review","id":state,"color":"#9271ef"});
    item
}

fn account() -> Value {
    json!({"viewer":{"id":"me"},"organization":{"id":"org"}})
}

fn choices(field: &str, nodes: Value, cursor: Option<&str>) -> Reply {
    let mut data = account();
    let connection =
        json!({"nodes":nodes,"pageInfo":{"hasNextPage":cursor.is_some(),"endCursor":cursor}});
    if field == "teams" {
        data["teams"] = connection;
    } else {
        data["team"] = json!({"id":"t","name":"팀",field:connection});
    }
    response(200, json!({"data":data}))
}

fn states() -> Reply {
    choices(
        "states",
        json!([
            {"id":"review","name":"In Review","type":"started","color":"#9271ef","position":2.0},
            {"id":"start","name":"Todo","type":"unstarted","color":"bad","position":4.0},
            {"id":"testing","name":"QA","type":"started","color":"#1271ef","position":3.0},
            {"id":"dup","name":"Duplicate","type":"duplicate","color":"#aaaaaa","position":1.0},
            {"id":"custom","name":"Duplicate","type":"canceled","color":"#cccccc","position":0.0}
        ]),
        None,
    )
}

fn current(state: &str) -> Reply {
    let mut data = account();
    data["issue"] = task(state);
    response(200, json!({"data":data}))
}

#[test]
fn personal_keys_and_read_grants_never_submit_even_with_valid_input() {
    let (draft, options) = draft();
    let item = dated(&task("start")).unwrap().unwrap();
    for mut client in [
        LinearClient::new(Zeroizing::new("fixture".into())),
        LinearClient::oauth(Zeroizing::new("fixture".into()), OAuthAccess::ReadOnly),
    ] {
        client.send = Box::new(|_| panic!("must not send anything"));
        assert!(!client.can_edit());
        assert_eq!(client.teams().err(), Some(Forbidden));
        assert_eq!(
            client.create_issue(&draft, &options).err(),
            Some(EditError::Rejected(Forbidden))
        );
        assert_eq!(
            client.change_state(&item, "review").err(),
            Some(EditError::Rejected(Forbidden))
        );
        let mut unscheduled = task("start");
        unscheduled["dueDate"] = Value::Null;
        let unscheduled = undated(&unscheduled).unwrap().unwrap();
        assert_eq!(
            client.assign_due_date(&unscheduled, item.due_date).err(),
            Some(EditError::Rejected(Forbidden))
        );
        assert_eq!(
            client.move_due_date(&item, range().first).err(),
            Some(EditError::Rejected(Forbidden))
        );
        assert_eq!(
            client.clear_due_date(&item).err(),
            Some(EditError::Rejected(Forbidden))
        );
        assert_eq!(
            client.execute("  mutation Unauthorized", json!({})).err(),
            Some(Forbidden)
        );
    }
}

#[test]
fn teams_and_options_respect_pages_team_boundaries_and_workflow_order() {
    let (client, requests) = editor(vec![
        choices("teams", json!([{"id":"t","name":"팀"}]), None),
        states(),
        choices("members", json!([{"id":"m","name":"Alex"}]), Some("more")),
        choices("members", json!([{"id":"n","name":"Bea"}]), None),
        choices("projects", json!([{"id":"p","name":"Demo"}]), None),
    ]);
    let options = client.team_options(&client.teams().unwrap()[0]).unwrap();
    assert_eq!(options.states[0].name, "Todo");
    assert_eq!(options.states[0].color, None);
    assert_eq!(options.states[1].color, Some(0x9271ef));
    assert_eq!(options.states[2].name, "QA");
    assert_eq!(options.states.len(), 4);
    assert_eq!(options.states[3].id, "custom");
    assert_eq!(options.members.len(), 2);
    assert_eq!(options.projects[0].id, "p");
    let sent = requests.lock().unwrap();
    assert_eq!(sent[4]["variables"], json!({"team":"t","after":"more"}));
    assert!(sent[5]["variables"]["after"].is_null());
}

#[test]
fn wrong_team_changed_workspace_and_repeated_cursor_stop_the_read() {
    let mut other = account();
    other["team"] = json!({"id":"other"});
    let mut changed = account();
    changed["organization"]["id"] = json!("other");
    let page = || choices("teams", json!([{"id":"t","name":"팀"}]), Some("loop"));
    let (client, _) = editor(vec![
        response(200, json!({"data":other})),
        response(200, json!({"data":changed})),
        page(),
        page(),
    ]);
    assert_eq!(client.states("t").err(), Some(InvalidResponse));
    assert_eq!(client.teams().err(), Some(Unauthorized));
    assert_eq!(client.teams().err(), Some(InvalidResponse));
}

#[test]
fn create_validates_team_and_only_sends_explicit_fields_once() {
    let (client, requests) = editor(vec![
        response(
            200,
            json!({"data":{"issueCreate":{"success":true,"issue":task("start")}}}),
        ),
        Err(Network),
    ]);
    let (mut draft, options) = draft();
    for bad in [
        CreateIssue {
            team_id: "other".into(),
            ..draft.clone()
        },
        CreateIssue {
            state_id: Some("other".into()),
            ..draft.clone()
        },
        CreateIssue {
            title: " ".into(),
            ..draft.clone()
        },
        CreateIssue {
            project_id: Some("other".into()),
            ..draft.clone()
        },
        CreateIssue {
            assignee_id: Some("other".into()),
            ..draft.clone()
        },
    ] {
        assert_eq!(
            client.create_issue(&bad, &options).err(),
            Some(EditError::Rejected(InvalidResponse))
        );
    }
    assert_eq!(client.create_issue(&draft, &options).unwrap().id, "item");
    draft.state_id = Some("review".into());
    draft.description = Some("상세 내용".into());
    assert_eq!(
        client.create_issue(&draft, &options).err(),
        Some(EditError::Unconfirmed)
    );
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    assert_eq!(
        sent[1]["variables"]["input"],
        json!({"teamId":"t","title":"하나의 제목","dueDate":"2027-01-02","assigneeId":null,"projectId":null})
    );
    assert_eq!(sent[2]["variables"]["input"]["stateId"], "review");
    assert_eq!(sent[2]["variables"]["input"]["description"], "상세 내용");
}

#[test]
fn state_change_and_undo_compare_the_latest_server_value() {
    let (client, requests) = editor(vec![
        states(),
        current("start"),
        response(
            200,
            json!({"data":{"issueUpdate":{"success":true,"issue":task("review")}}}),
        ),
        states(),
        current("elsewhere"),
        states(),
    ]);
    let item = dated(&task("start")).unwrap().unwrap();
    client.change_state(&item, "start").unwrap();
    let changed = client.change_state(&item, "review").unwrap();
    assert_eq!(changed.state_id.as_deref(), Some("review"));
    assert_eq!(
        client.change_state(&changed, "start").err(),
        Some(EditError::Conflict)
    );
    assert_eq!(
        client.change_state(&changed, "unknown").err(),
        Some(EditError::Conflict)
    );
    let mut missing_id = changed;
    missing_id.state_id = None;
    assert_eq!(
        client.change_state(&missing_id, "start").err(),
        Some(EditError::Rejected(InvalidResponse))
    );
    let sent = requests.lock().unwrap();
    assert_eq!(sent[3]["variables"], json!({"id":"item","state":"review"}));
    assert_eq!(
        sent.iter()
            .filter(|x| x["query"].as_str().unwrap().starts_with("mutation"))
            .count(),
        1
    );
}

#[test]
fn disconnect_during_preflight_prevents_the_mutation() {
    let (mut client, requests) = editor(vec![states(), current("start")]);
    let client = Arc::new_cyclic(move |weak: &std::sync::Weak<LinearClient>| {
        let send = client.send;
        let weak = weak.clone();
        client.send = Box::new(move |request| {
            let query: Value = serde_json::from_slice(request.body()).unwrap();
            if query["query"]
                .as_str()
                .unwrap()
                .starts_with("query CurrentState")
            {
                weak.upgrade().unwrap().disconnect();
            }
            send(request)
        });
        client
    });
    let item = dated(&task("start")).unwrap().unwrap();
    assert_eq!(
        client.change_state(&item, "review").err(),
        Some(EditError::Rejected(Forbidden))
    );
    assert_eq!(requests.lock().unwrap().len(), 3);
    assert!(!client.can_edit());
}

#[test]
fn mutations_do_not_retry_on_denial_or_ambiguous_results() {
    let (draft, options) = draft();
    for (reply, expected) in [
        (
            response(
                200,
                json!({
                    "data":{"issueCreate":{"success":true,"issue":task("start")}},
                    "errors":[{"path":["issueCreate","issue","assignee"],"extensions":{"code":"FORBIDDEN"}}]
                }),
            ),
            EditError::Unconfirmed,
        ),
        (
            response(
                200,
                json!({
                    "data":null,
                    "errors":[{"path":["issueCreate","issue","title"],"extensions":{"code":"UNAUTHENTICATED"}}]
                }),
            ),
            EditError::Unconfirmed,
        ),
        (response(403, Value::Null), EditError::Rejected(Forbidden)),
        (
            response(429, Value::Null),
            EditError::Rejected(RateLimited {
                retry_after_seconds: None,
            }),
        ),
        (response(500, Value::Null), EditError::Unconfirmed),
        (
            response(
                200,
                json!({"data":{"issueCreate":{"success":true,"issue":null}}}),
            ),
            EditError::Unconfirmed,
        ),
        (
            response(200, json!({"data":{"issueCreate":{"success":false}}})),
            EditError::Unconfirmed,
        ),
    ] {
        let (client, requests) = editor(vec![reply]);
        assert_eq!(client.create_issue(&draft, &options).err(), Some(expected));
        assert_eq!(requests.lock().unwrap().len(), 2);
    }
}
