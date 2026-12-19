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
    rotated: AtomicBool,
    reconnected: AtomicBool,
}

impl Rotation {
    fn new(scope: &str) -> Arc<Self> {
        Arc::new(Self {
            before: session("Edit", "first"),
            after: session(scope, "second"),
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
        self.active().access()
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
