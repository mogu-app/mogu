use super::*;
use mogu_oauth::SecureStore;
use std::{
    sync::atomic::AtomicUsize,
    time::{SystemTime, UNIX_EPOCH},
};
use ureq::{Body, http::Response};

struct Fixture(Value);
impl SecureStore for Fixture {
    fn load(&self) -> mogu_oauth::Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(Some(Zeroizing::new(serde_json::to_vec(&self.0).unwrap())))
    }
    fn replace(&self, _: &[u8]) -> mogu_oauth::Result<()> {
        panic!()
    }
    fn delete(&self) -> mogu_oauth::Result<()> {
        Ok(())
    }
}

fn session(scope: &str, token: &str) -> Arc<Session> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let fixture = Fixture(json!({
        "version":1, "client_id":"test", "account":{"user_id":"u","workspace_id":"w"},
        "scope":scope, "issued":now, "expires":now+3600, "access":token, "refresh":"fixture"
    }));
    Arc::new(Session::open("test", fixture).unwrap())
}

fn identity() -> Value {
    json!({"viewer":{"id":"u","name":"Viewer"},"organization":{"id":"w","name":"Workspace"}})
}

fn reply(status: u16, data: Value) -> Result<Response<Body>, LoadError> {
    Ok(Response::builder()
        .status(status)
        .body(Body::builder().data(json!({"data":data}).to_string()))
        .unwrap())
}

struct Rotation {
    before: Arc<Session>,
    after: Arc<Session>,
    rotate_after_access: AtomicBool,
    rotated: AtomicBool,
    reconnected: AtomicBool,
}

impl Rotation {
    fn new(scope: &str) -> Arc<Self> {
        Arc::new(Self {
            before: session("Edit", "first"),
            after: session(scope, "second"),
            rotate_after_access: AtomicBool::new(false),
            rotated: AtomicBool::new(false),
            reconnected: AtomicBool::new(false),
        })
    }
    fn active(&self) -> &Session {
        if self.rotated.load(Ordering::Acquire) {
            &self.after
        } else {
            &self.before
        }
    }
}

impl Source for Rotation {
    fn access(&self) -> mogu_oauth::Result<Access> {
        let access = self.active().access()?;
        if self.rotate_after_access.swap(false, Ordering::AcqRel) {
            self.rotated.store(true, Ordering::Release);
        }
        Ok(access)
    }
    fn current(&self, access: &Access) -> bool {
        self.active().is_current(access)
    }
    fn refresh(&self, rejected: &Access) -> mogu_oauth::Result<Access> {
        if self.reconnected.load(Ordering::Acquire) {
            // Different Session, same account. The real API rejects this before HTTP.
            return self.after.refresh_after_unauthorized(rejected);
        }
        assert!(self.before.is_current(rejected));
        self.rotated.store(true, Ordering::Release);
        self.access()
    }
}

#[test]
fn query_rotates_once_then_uses_latest_bearer() {
    let source = Rotation::new("Edit");
    let calls = AtomicUsize::default();
    let client = LinearClient::connect(
        source.clone(),
        Box::new(move |request| {
            let n = calls.fetch_add(1, Ordering::Relaxed);
            let auth = &request.headers()["authorization"];
            assert!(auth.is_sensitive());
            assert!(
                auth == if n == 0 {
                    "Bearer first"
                } else {
                    "Bearer second"
                }
            );
            reply(if n == 0 { 401 } else { 200 }, identity())
        }),
    )
    .unwrap();
    assert!(client.can_edit());
    client.identity().unwrap();
    client.disconnect();
    assert!(!client.can_edit());
    assert!(matches!(client.identity(), Err(Unauthorized)));
    assert!(source.after.has_credentials().unwrap());
}

#[test]
fn second_rejection_ends_retry_and_writes_are_never_replayed() {
    let calls = Arc::new(AtomicUsize::default());
    let count = calls.clone();
    let result = LinearClient::connect(
        Rotation::new("Edit"),
        Box::new(move |_| {
            assert!(count.fetch_add(1, Ordering::Relaxed) < 2);
            reply(401, Value::Null)
        }),
    );
    assert!(matches!(result, Err(Unauthorized)));
    assert_eq!(calls.load(Ordering::Relaxed), 2);

    let source = Rotation::new("Edit");
    let calls = AtomicUsize::default();
    let client = LinearClient::connect(
        source.clone(),
        Box::new(move |_| match calls.fetch_add(1, Ordering::Relaxed) {
            0 => reply(200, identity()),
            1 => reply(401, Value::Null),
            _ => panic!(),
        }),
    )
    .unwrap();
    assert_eq!(
        client.execute("mutation Test", json!({})),
        Err(Unauthorized)
    );
    assert!(!source.rotated.load(Ordering::Acquire));
}

#[test]
fn changed_grant_or_generation_cannot_cross_a_connection() {
    for scope in ["Read", "Edit"] {
        let source = Rotation::new(scope);
        let called = AtomicBool::default();
        let client = LinearClient::connect(
            source.clone(),
            Box::new(move |_| {
                assert!(!called.swap(true, Ordering::Relaxed));
                reply(200, identity())
            }),
        )
        .unwrap();
        source.rotated.store(true, Ordering::Release);
        source.reconnected.store(scope == "Edit", Ordering::Release);
        assert!(matches!(client.identity(), Err(Unauthorized)));
        assert!(!client.can_edit());
    }
}

#[test]
fn mismatched_account_or_workspace_rejects_login() {
    for field in ["viewer", "organization"] {
        let result = LinearClient::connect(
            session("Read", "fixture"),
            Box::new(move |_| {
                let mut data = identity();
                data[field]["id"] = json!("other");
                reply(200, data)
            }),
        );
        assert!(matches!(result, Err(Unauthorized)));
    }
}

#[test]
fn late_response_after_session_disconnect_is_discarded() {
    let source = session("Read", "fixture");
    let during = source.clone();
    let called = AtomicBool::default();
    let client = LinearClient::connect(
        source,
        Box::new(move |_| {
            if called.swap(true, Ordering::Relaxed) {
                during.disconnect().unwrap();
            }
            reply(200, identity())
        }),
    )
    .unwrap();
    assert!(!client.can_edit());
    assert_eq!(
        client.execute("mutation Test", json!({})),
        Err(LoadError::Forbidden)
    );
    assert!(matches!(client.identity(), Err(Unauthorized)));
}

#[test]
fn concurrent_rotation_discards_the_first_calendar_page_and_retries_once() {
    let source = Rotation::new("Edit");
    let during = source.clone();
    let calls = Arc::new(AtomicUsize::default());
    let count = calls.clone();
    let client = LinearClient::connect(
        source,
        Box::new(move |request| {
            let mut data = identity();
            match count.fetch_add(1, Ordering::Relaxed) {
                0 => (),
                1 => {
                    assert!(request.headers()["authorization"] == "Bearer first");
                    during.rotated.store(true, Ordering::Release);
                    // An invalid page would fail parsing if this response leaked through.
                    data["issues"] = Value::Null;
                }
                2 => {
                    assert!(request.headers()["authorization"] == "Bearer second");
                    data["issues"] =
                        json!({"nodes":[], "pageInfo":{"hasNextPage":false,"endCursor":null}});
                }
                _ => panic!("extra replay"),
            }
            reply(200, data)
        }),
    )
    .unwrap();
    let range = mogu_calendar::Month::new(2026, 12).unwrap().range();
    assert!(client.issues(range).unwrap().is_empty());
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    assert!(client.can_edit());
}

#[test]
fn concurrent_rotation_leaves_a_submitted_write_unconfirmed() {
    let source = Rotation::new("Edit");
    let during = source.clone();
    let calls = AtomicUsize::default();
    let client = LinearClient::connect(
        source,
        Box::new(move |_| match calls.fetch_add(1, Ordering::Relaxed) {
            0 => reply(200, identity()),
            1 => {
                during.rotated.store(true, Ordering::Release);
                reply(200, json!({"success":true}))
            }
            _ => panic!("unexpected write replay"),
        }),
    )
    .unwrap();
    assert_eq!(
        client.execute("mutation Test", json!({})),
        Err(InvalidResponse)
    );
    assert!(client.can_edit());
}

#[test]
fn reconnect_or_scope_change_while_reading_never_replays() {
    for scope in ["Read", "Edit"] {
        let source = Rotation::new(scope);
        let during = source.clone();
        let calls = AtomicUsize::default();
        let client = LinearClient::connect(
            source,
            Box::new(move |_| {
                match calls.fetch_add(1, Ordering::Relaxed) {
                    0 => (),
                    1 => {
                        during.reconnected.store(scope == "Edit", Ordering::Release);
                        during.rotated.store(true, Ordering::Release);
                    }
                    _ => panic!("unexpected request after session change"),
                }
                reply(200, identity())
            }),
        )
        .unwrap();
        assert!(matches!(client.identity(), Err(Unauthorized)));
        assert!(!client.can_edit());
    }
}

#[test]
fn rotation_before_send_uses_only_the_replacement() {
    let source = Rotation::new("Edit");
    let calls = AtomicUsize::default();
    let client = LinearClient::connect(
        source.clone(),
        Box::new(move |request| {
            match calls.fetch_add(1, Ordering::Relaxed) {
                0 => (),
                1 => assert!(request.headers()["authorization"] == "Bearer second"),
                _ => panic!("unexpected replay"),
            }
            reply(200, identity())
        }),
    )
    .unwrap();
    source.rotate_after_access.store(true, Ordering::Release);
    client.identity().unwrap();
    assert!(client.can_edit());
}

#[test]
fn stale_retry_after_401_does_not_sign_out_or_retry_again() {
    let source = Rotation::new("Edit");
    let during = source.clone();
    let calls = AtomicUsize::default();
    let client = LinearClient::connect(
        source,
        Box::new(move |_| {
            match calls.fetch_add(1, Ordering::Relaxed) {
                0 => (),
                1 => return reply(401, Value::Null),
                2 => during.rotated.store(false, Ordering::Release),
                _ => panic!("retry budget exceeded"),
            }
            reply(200, identity())
        }),
    )
    .unwrap();
    assert!(matches!(client.identity(), Err(InvalidResponse)));
    assert!(client.can_edit());
}
