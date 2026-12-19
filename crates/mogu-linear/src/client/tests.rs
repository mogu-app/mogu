use super::*;
use mogu_core::LoadError::{Forbidden, Network, RateLimited};
use std::sync::Mutex;
use ureq::{Body, http::Response};

mod edits;

type Reply = Result<Response<Body>, LoadError>;

fn response(status: u16, body: Value) -> Reply {
    Ok(Response::builder()
        .status(status)
        .body(Body::builder().data(body.to_string()))
        .unwrap())
}

fn login() -> Reply {
    response(
        200,
        json!({"data":{
            "viewer":{"id":"me","name":"Viewer"},
            "organization":{"id":"org","name":"Workspace"}
        }}),
    )
}

fn node(id: &str, date: &str) -> Value {
    json!({
        "id":id,"identifier":format!("TEST-{id}"),"title":"제목",
        "state":{"name":"완료"},"dueDate":date,"team":{"id":"t","name":"팀"},
        "assignee":null,"project":null,"url":format!("https://linear.app/test/issue/TEST-{id}")
    })
}

fn page(nodes: Vec<Value>, more: bool, cursor: Option<&str>) -> Value {
    json!({"data":{"viewer":{"id":"me"},"organization":{"id":"org"},
        "issues":{"nodes":nodes,"pageInfo":{"hasNextPage":more,"endCursor":cursor}}}})
}

fn range() -> DateRange {
    mogu_calendar::Month::new(2026, 12).unwrap().range()
}

fn mock(replies: Vec<Reply>) -> LinearClient {
    let replies = Mutex::new(replies.into_iter().enumerate());
    let mut client = LinearClient::new(Zeroizing::new("synthetic".into()));
    client.send = Box::new(move |request| {
        let (index, reply) = replies.lock().unwrap().next().expect("unexpected request");
        assert_eq!(request.method(), "POST");
        assert_eq!(request.uri(), "https://api.linear.app/graphql");
        let auth = &request.headers()["authorization"];
        assert!(auth.is_sensitive() && auth == "synthetic");
        assert_eq!(request.headers()["content-type"], "application/json");
        let payload: Value = serde_json::from_slice(request.body()).unwrap();
        let query = payload["query"].as_str().unwrap();
        assert!(query.starts_with("query ") && !query.contains("mutation"));
        if index == 0 {
            assert_eq!(query, IDENTITY);
        } else {
            assert_eq!(query, ISSUES);
            assert!(query.contains("state { id name color }"));
            assert!(query.contains("includeArchived: false"));
            assert!(query.contains("filter: { dueDate: { gte: $first, lte: $last } }"));
            let after = if index == 1 {
                None
            } else {
                Some(format!("c{}", index - 1))
            };
            assert_eq!(
                payload["variables"],
                json!({"first":"2026-11-29","last":"2027-01-02","after":after})
            );
        }
        reply
    });
    client
}

#[test]
fn complete_read_preserves_names_and_dates_and_deduplicates() {
    fn shareable<T: Send + Sync>() {}
    shareable::<LinearClient>();
    let mut first = node("1", "2026-11-29");
    first["state"]["id"] = json!("custom");
    first["state"]["color"] = json!("#009aF0");
    first["assignee"] = json!({"id":"me","name":"가상 사용자"});
    first["project"] = json!({"id":"p","name":" Project "});
    let mut last = node("2", "2027-01-02");
    last["state"]["name"] = json!("Canceled");
    last["state"]["color"] = json!("invalid");
    let mut undated = node("3", "2026-12-10");
    undated["dueDate"] = Value::Null;
    let client = mock(vec![
        login(),
        response(200, page(vec![first.clone(), undated], true, Some("c1"))),
        response(200, page(vec![first, last], false, Some("c2"))),
    ]);
    let identity = client.identity().unwrap();
    assert!(identity.viewer.id == "me" && identity.workspace.name == "Workspace");
    let issues = client.issues(range()).unwrap();
    assert_eq!(issues.len(), 2);
    let a = &issues[0];
    assert_eq!(a.state_id.as_deref(), Some("custom"));
    assert_eq!(a.state_color, Some(0x009af0));
    assert_eq!(a.due_date, range().first);
    assert!(a.state == "완료" && a.identifier == "TEST-1" && a.title == "제목");
    assert!(a.team.id == "t" && a.team.name == "팀");
    assert_eq!(a.assignee.as_ref().unwrap().name, "가상 사용자");
    assert_eq!(a.project.as_ref().unwrap().name, " Project ");
    let b = &issues[1];
    assert_eq!((b.state_id.as_deref(), b.state_color), (None, None));
    assert_eq!(b.due_date, range().last);
    assert!(b.state == "Canceled" && b.assignee.is_none() && b.project.is_none());
}

#[test]
fn cancellation_drops_partial_results_and_skips_the_next_page() {
    let client = mock(vec![
        login(),
        response(200, page(vec![node("A", "2026-12-24")], true, Some("c1"))),
    ]);
    client.identity().unwrap();
    let active = std::cell::Cell::new(true);
    assert!(
        client
            .issues_while(range(), || active.replace(false))
            .unwrap()
            .is_none()
    );
}

#[test]
fn later_page_replaces_the_entire_issue_when_the_deadline_moves() {
    let first = vec![node("B", "2026-12-26"), node("A", "2026-12-24")];
    let mut moved = node("A", "2026-12-25");
    moved["title"] = json!("변경된 제목");
    let client = mock(vec![
        login(),
        response(200, page(first, true, Some("c1"))),
        response(200, page(vec![moved], false, Some("c2"))),
    ]);
    let issues = client.issues(range()).unwrap();
    assert_eq!(issues.len(), 2);
    let updated = issues.iter().find(|issue| issue.id == "A").unwrap();
    assert_eq!(updated.due_date.to_string(), "2026-12-25");
    assert_eq!(updated.title, "변경된 제목");
    assert_eq!(issues[0].id, "A");
    assert_eq!(issues[1].id, "B");
}

#[test]
fn later_page_removes_only_the_issue_with_a_cleared_deadline() {
    let a = node("A", "2026-12-24");
    let mut cleared = a.clone();
    cleared["dueDate"] = Value::Null;
    let first = vec![a, node("B", "2026-12-26")];
    let client = mock(vec![
        login(),
        response(200, page(first, true, Some("c1"))),
        response(200, page(vec![cleared], false, Some("c2"))),
    ]);
    let issues = client.issues(range()).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].id, "B");
}

#[test]
fn empty_calendar_is_a_success() {
    assert!(
        mock(vec![login(), response(200, page(vec![], false, None))])
            .issues(range())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn rejects_invalid_key_locally() {
    for key in ["", "x\r\ny", "Bearer synthetic"] {
        let mut client = mock(vec![]);
        client.key = Zeroizing::new(key.into());
        assert_eq!(client.identity().err(), Some(Unauthorized));
    }
}

#[test]
fn categorizes_failures_without_returning_payloads() {
    let mut limited = response(429, Value::Null).unwrap();
    limited
        .headers_mut()
        .insert("retry-after", "17".parse().unwrap());
    for (reply, expected) in [
        (Err(Network), Network),
        (response(503, Value::Null), Network),
        (response(302, Value::Null), InvalidResponse),
        (response(401, Value::Null), Unauthorized),
        (response(403, Value::Null), Forbidden),
        (
            Ok(limited),
            RateLimited {
                retry_after_seconds: Some(17),
            },
        ),
        (
            response(200, json!({"data":{"viewer":{}}})),
            InvalidResponse,
        ),
        (
            response(
                400,
                json!({"errors":[{"extensions":{"code":"RATELIMITED"}}]}),
            ),
            RateLimited {
                retry_after_seconds: None,
            },
        ),
        (
            response(
                200,
                json!({"errors":[{"extensions":{"type":"authentication error"}}]}),
            ),
            Unauthorized,
        ),
        (
            response(200, json!({"errors":[{"extensions":{"code":"FORBIDDEN"}}]})),
            Forbidden,
        ),
        (
            Ok(Response::new(Body::builder().data("{"))),
            InvalidResponse,
        ),
        (
            Ok(Response::new(
                Body::builder().data(vec![b' '; 4 * 1024 * 1024 + 1]),
            )),
            InvalidResponse,
        ),
    ] {
        assert_eq!(mock(vec![reply]).identity().err(), Some(expected));
    }
}

#[test]
fn invalid_nodes_fail_the_complete_page() {
    let assert_invalid = |item| {
        assert_eq!(
            mock(vec![login(), response(200, page(vec![item], false, None))])
                .issues(range())
                .err(),
            Some(InvalidResponse)
        );
    };
    for (key, bad) in [
        ("state", json!({"name":" "})),
        ("team", json!({"name":"team"})),
        ("dueDate", json!("2026-12-1")),
        ("dueDate", json!("2026-12-32")),
        ("dueDate", json!("2027-01-03")),
        ("dueDate", json!("2026-12-01T00:00:00Z")),
        ("project", json!({})),
        ("url", json!("http://linear.app/test")),
    ] {
        let mut item = node("1", "2026-12-01");
        item[key] = bad;
        assert_invalid(item);
    }
    let valid = node("1", "2026-12-01");
    for key in valid.as_object().unwrap().keys() {
        let mut item = valid.clone();
        item.as_object_mut().unwrap().remove(key);
        assert_invalid(item);
    }
}

#[test]
fn discards_prior_pages_on_error_or_account_change() {
    let next = || page(vec![node("1", "2026-12-01")], true, Some("c1"));
    let mut partial = next();
    partial["errors"] = json!([{"message":"synthetic"}]);
    let mut missing = next();
    missing["data"]["issues"]["pageInfo"]
        .as_object_mut()
        .unwrap()
        .remove("endCursor");
    for (reply, expected) in [
        (Err(Network), Network),
        (response(200, partial), InvalidResponse),
        (response(200, missing), InvalidResponse),
        (response(200, next()), InvalidResponse),
        (
            response(200, page(vec![node("2", "2026-12-02")], true, None)),
            InvalidResponse,
        ),
    ] {
        assert_eq!(
            mock(vec![login(), response(200, next()), reply])
                .issues(range())
                .err(),
            Some(expected)
        );
    }
    for field in ["viewer", "organization"] {
        let mut changed = page(vec![], false, None);
        changed["data"][field]["id"] = json!("different");
        assert_eq!(
            mock(vec![login(), response(200, next()), response(200, changed)])
                .issues(range())
                .err(),
            Some(Unauthorized)
        );
    }
}
