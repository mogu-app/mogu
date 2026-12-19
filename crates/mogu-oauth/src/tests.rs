use super::*;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::{
        Barrier,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};
use ureq::{
    Body,
    http::{Request, Response},
};

#[derive(Default, Clone)]
struct Store {
    entry: Arc<Mutex<Option<Zeroizing<Vec<u8>>>>>,
    fail: Arc<AtomicBool>,
}

impl SecureStore for Store {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(self.entry.lock().unwrap().clone())
    }
    fn replace(&self, bytes: &[u8]) -> Result<()> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(Error::Storage);
        }
        *self.entry.lock().unwrap() = Some(Zeroizing::new(bytes.to_vec()));
        Ok(())
    }
    fn delete(&self) -> Result<()> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(Error::Storage);
        }
        *self.entry.lock().unwrap() = None;
        Ok(())
    }
}

fn response(status: u16, value: serde_json::Value) -> Result<Response<Body>> {
    Ok(Response::builder()
        .status(status)
        .body(Body::builder().data(value.to_string()))
        .unwrap())
}

fn tokens(scope: &str) -> serde_json::Value {
    json!({"access_token":"new","refresh_token":"rotated","expires_in":86400,"scope":scope,"token_type":"Bearer"})
}

fn identity(user: &str, workspace: &str) -> Result<Response<Body>> {
    response(
        200,
        json!({"data":{"viewer":{"id":user},"organization":{"id":workspace}}}),
    )
}

fn mock(
    store: &Store,
    http: impl Fn(Request<&[u8]>) -> Result<Response<Body>> + Send + Sync + 'static,
) -> Arc<Session> {
    let mut session = Session::open("public", store.clone()).unwrap();
    session.http = Arc::new(http);
    Arc::new(session)
}

fn seed(session: &Session) -> Access {
    let t = now().unwrap();
    session
        .install(
            &mut session.state().unwrap(),
            Credentials {
                version: 1,
                client_id: "public".into(),
                account: Account {
                    user_id: "me".into(),
                    workspace_id: "team".into(),
                },
                scope: Scope::Read,
                issued: t - 100,
                expires: t + 3600,
                access: Zeroizing::new("old".into()),
                refresh: Zeroizing::new("first".into()),
            },
        )
        .unwrap()
}

fn field(body: &[u8], name: &str) -> String {
    url::form_urlencoded::parse(body)
        .find(|(k, _)| k == name)
        .unwrap()
        .1
        .into_owned()
}

fn visit(path: &str, status: &str) {
    let mut stream = TcpStream::connect("127.0.0.1:47821").unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:47821\r\n\r\n"
    )
    .unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with(status));
}

// Keep all fixed-port cases serialized, including on Windows.
static PORT: Mutex<()> = Mutex::new(());

fn complete(auth: Authorization, query: &str) -> Result<Access> {
    let path = format!("/oauth/callback?state={}&{query}", auth.state.as_str());
    let job = thread::spawn(move || auth.finish());
    visit(&path, "HTTP/1.1 200");
    job.join().unwrap()
}

#[test]
fn initial_edit_uses_one_pkce_exchange_and_restores_the_grant() {
    let _port = PORT.lock().unwrap();
    let store = Store::default();
    let calls = Arc::new(AtomicUsize::default());
    let count = calls.clone();
    let session = mock(&store, move |req| {
        match (count.fetch_add(1, Ordering::SeqCst), req.uri().path()) {
            (0, "/oauth/token") => {
                assert!(field(req.body(), "grant_type") == "authorization_code");
                assert!(field(req.body(), "code_verifier").len() == 43);
                response(200, tokens("read issues:create"))
            }
            (1, "/graphql") => {
                let body: serde_json::Value = serde_json::from_slice(req.body()).unwrap();
                assert!(
                    body["query"]
                        .as_str()
                        .unwrap()
                        .starts_with("query Identity ")
                );
                identity("me", "team")
            }
            _ => panic!("unexpected API request"),
        }
    });
    let auth = session.begin_initial_edit_after_consent(None).unwrap();
    let params = auth.url().split_once('?').unwrap().1.as_bytes();
    assert_eq!(field(params, "scope"), "read,issues:create");
    assert_eq!(field(params, "actor"), "user");
    assert_eq!(field(params, "prompt"), "consent");
    assert_eq!(field(params, "code_challenge_method"), "S256");
    let access = complete(auth, "code=sample").unwrap();
    assert!(access.scope() == Scope::Edit);
    assert!(matches!(
        session.begin_initial_edit_after_consent(None),
        Err(Error::AlreadyConnected)
    ));
    let restored = mock(&store, |_| panic!("unexpected request on restore"));
    let access = restored.access().unwrap();
    assert!(access.scope() == Scope::Edit);
    assert!(access.account().user_id == "me" && access.account().workspace_id == "team");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn initial_edit_denial_or_cancellation_leaves_first_read_available() {
    let _port = PORT.lock().unwrap();
    let store = Store::default();
    let session = mock(&store, |_| panic!("unexpected token request"));
    let denied = session.begin_initial_edit_after_consent(None).unwrap();
    assert!(matches!(
        complete(denied, "error=access_denied"),
        Err(Error::Denied)
    ));
    let cancelled = session.begin_initial_edit_after_consent(None).unwrap();
    assert!(cancelled.cancellation().cancel());
    assert!(matches!(cancelled.finish(), Err(Error::Cancelled)));
    assert!(!session.has_credentials().unwrap() && store.load().unwrap().is_none());
    let read = session.begin_read(None).unwrap();
    assert_eq!(
        field(read.url().split_once('?').unwrap().1.as_bytes(), "scope"),
        "read"
    );
}

#[test]
fn initial_edit_rejects_scope_or_account_mismatch() {
    let _port = PORT.lock().unwrap();
    for (scope, user, team, error) in [
        ("read", "me", "team", Error::InvalidResponse),
        ("read write", "me", "team", Error::InvalidResponse),
        (
            "read issues:create",
            "other",
            "team",
            Error::AccountMismatch,
        ),
        ("read issues:create", "me", "other", Error::AccountMismatch),
    ] {
        let store = Store::default();
        let session = mock(&store, move |req| match req.uri().path() {
            "/oauth/token" => response(200, tokens(scope)),
            "/graphql" => identity(user, team),
            _ => panic!("unexpected API request"),
        });
        let expected = Account {
            user_id: "me".into(),
            workspace_id: "team".into(),
        };
        let auth = session
            .begin_initial_edit_after_consent(Some(expected))
            .unwrap();
        assert_eq!(complete(auth, "code=sample").err(), Some(error));
        assert!(!session.has_credentials().unwrap() && store.load().unwrap().is_none());
    }
}

#[test]
fn browser_read_then_deny_cancel_timeout_and_upgrade() {
    let _port = PORT.lock().unwrap();
    let store = Store::default();
    let challenge = Arc::new(Mutex::new(String::new()));
    let expected = challenge.clone();
    let count = Arc::new(AtomicUsize::default());
    let calls = count.clone();
    let session = mock(&store, move |req| {
        assert_eq!(req.method(), "POST");
        match req.uri().to_string().as_str() {
            "https://api.linear.app/oauth/token" => {
                use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
                use sha2::{Digest, Sha256};
                assert!(req.headers()["content-type"] == "application/x-www-form-urlencoded");
                let body = req.body();
                assert!(field(body, "client_id") == "public");
                assert!(field(body, "grant_type") == "authorization_code");
                assert!(field(body, "redirect_uri") == REDIRECT_URI);
                assert!(field(body, "code") == "sample+code");
                assert!(!url::form_urlencoded::parse(body).any(|(k, _)| k == "client_secret"));
                let verifier = field(body, "code_verifier");
                assert!(
                    verifier.len() == 43
                        && URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
                            == *expected.lock().unwrap()
                );
                let scope = if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    "read"
                } else {
                    "read issues:create"
                };
                response(200, tokens(scope))
            }
            "https://api.linear.app/graphql" => {
                assert!(req.headers()["authorization"].is_sensitive());
                assert!(req.headers()["authorization"] == "Bearer new");
                identity("me", "team")
            }
            _ => panic!(),
        }
    });
    assert!(matches!(
        session.begin_edit_after_consent(),
        Err(Error::Reauthorize)
    ));
    let read = session.begin_read(None).unwrap();
    assert!(matches!(session.begin_read(None), Err(Error::Loopback)));
    let params = read.url().split_once('?').unwrap().1.as_bytes();
    assert!(
        read.url()
            .starts_with("https://linear.app/oauth/authorize?")
    );
    assert!(
        field(params, "scope") == "read"
            && field(params, "actor") == "user"
            && field(params, "code_challenge_method") == "S256"
    );
    *challenge.lock().unwrap() = field(params, "code_challenge");
    let state = field(params, "state");
    let job = thread::spawn(move || read.finish());
    for invalid in [
        format!("/other?state={state}&code=x"),
        "/oauth/callback?state=wrong&code=x".to_owned(),
        format!("/oauth/callback?state={state}&state={state}&code=x"),
        format!("/oauth/callback?state={state}&code=x&error=access_denied"),
    ] {
        visit(&invalid, "HTTP/1.1 400");
    }
    visit(
        &format!("/oauth/callback?state={state}&code=sample%2Bcode"),
        "HTTP/1.1 200",
    );
    let access = job.join().unwrap().unwrap();
    assert!(access.scope() == Scope::Read);
    assert!(matches!(
        session.begin_initial_edit_after_consent(None),
        Err(Error::AlreadyConnected)
    ));

    let denied = session.begin_edit_after_consent().unwrap();
    let path = format!(
        "/oauth/callback?state={}&error=access_denied",
        denied.state.as_str()
    );
    assert!(denied.state.as_str() != state);
    let job = thread::spawn(move || denied.finish());
    visit(&path, "HTTP/1.1 200");
    assert!(matches!(job.join().unwrap(), Err(Error::Denied)));
    let cancelled = session.begin_edit_after_consent().unwrap();
    let stop = cancelled.cancellation();
    let job = thread::spawn(move || cancelled.finish());
    assert!(stop.cancel());
    assert!(matches!(job.join().unwrap(), Err(Error::Cancelled)));
    let mut timeout = session.begin_edit_after_consent().unwrap();
    timeout.deadline = std::time::Instant::now();
    assert!(matches!(timeout.finish(), Err(Error::Timeout)));
    assert!(session.is_current(&access) && count.load(Ordering::SeqCst) == 1);
    let edit = session.begin_edit_after_consent().unwrap();
    let params = edit.url().split_once('?').unwrap().1.as_bytes();
    assert!(field(params, "scope") == "read,issues:create" && field(params, "prompt") == "consent");
    *challenge.lock().unwrap() = field(params, "code_challenge");
    let path = format!(
        "/oauth/callback?state={}&code=sample%2Bcode",
        edit.state.as_str()
    );
    let job = thread::spawn(move || edit.finish());
    visit(&path, "HTTP/1.1 200");
    assert!(job.join().unwrap().unwrap().scope() == Scope::Edit);
    assert!(!session.is_current(&access));
    assert!(
        Session::open("public", store)
            .unwrap()
            .access()
            .unwrap()
            .scope()
            == Scope::Edit
    );
}

#[test]
fn expired_access_rotates_once_and_survives_restart() {
    let store = Store::default();
    let count = Arc::new(AtomicUsize::default());
    let calls = count.clone();
    let session = mock(&store, move |req| match req.uri().path() {
        "/oauth/token" => {
            calls.fetch_add(1, Ordering::SeqCst);
            assert!(field(req.body(), "grant_type") == "refresh_token");
            assert!(field(req.body(), "refresh_token") == "first");
            assert!(field(req.body(), "client_id") == "public");
            response(200, tokens("read"))
        }
        "/graphql" => identity("me", "team"),
        _ => panic!(),
    });
    let old = seed(&session);
    session
        .state()
        .unwrap()
        .credentials
        .as_mut()
        .unwrap()
        .expires = now().unwrap() - 1;
    let start = Barrier::new(8);
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                start.wait();
                assert!(session.access().unwrap().token() == "new");
            });
        }
    });
    assert!(session.refresh_after_unauthorized(&old).unwrap().token() == "new");
    assert_eq!(count.load(Ordering::SeqCst), 1);
    let reopened = Session::open("public", store.clone()).unwrap();
    assert!(reopened.access().unwrap().token() == "new");
    let mut state = reopened.state().unwrap();
    let c = state.credentials.as_mut().unwrap();
    assert!(c.refresh.as_str() == "rotated");
    c.issued = now().unwrap() - REFRESH_LIFETIME;
    drop(state);
    assert!(matches!(reopened.access(), Err(Error::Reauthorize)));
    assert!(matches!(
        Session::open("different", store.clone()),
        Err(Error::Storage)
    ));
    store.replace(b"{}").unwrap();
    assert!(matches!(
        Session::open("public", store),
        Err(Error::Storage)
    ));
}

#[test]
fn disconnect_invalidates_inflight_refresh_and_revokes_rotated_pair() {
    let store = Store::default();
    let gate = Arc::new(Barrier::new(2));
    let pause = gate.clone();
    let session = mock(&store, move |req| match req.uri().path() {
        "/oauth/token" => {
            pause.wait();
            pause.wait();
            response(200, tokens("read"))
        }
        "/graphql" => identity("me", "team"),
        "/oauth/revoke" => {
            assert!(field(req.body(), "token") == "rotated");
            assert!(field(req.body(), "token_type_hint") == "refresh_token");
            response(200, json!({}))
        }
        _ => panic!(),
    });
    let old = seed(&session);
    thread::scope(|scope| {
        let job = scope.spawn(|| session.refresh_after_unauthorized(&old));
        gate.wait();
        let revoke = session.disconnect().unwrap().unwrap();
        assert!(!session.is_current(&old));
        gate.wait();
        revoke.revoke().unwrap();
        assert!(matches!(job.join().unwrap(), Err(Error::Cancelled)));
    });
    assert!(store.load().unwrap().is_none());
    assert!(matches!(session.access(), Err(Error::Reauthorize)));
    seed(&session);
    assert!(matches!(
        session.refresh_after_unauthorized(&old),
        Err(Error::Cancelled)
    ));
}

#[test]
fn delete_retry_preserves_revocation_and_blocks_reconnection() {
    let store = Store::default();
    let session = mock(&store, |req| {
        assert_eq!(req.uri().path(), "/oauth/revoke");
        assert!(field(req.body(), "token") == "first");
        response(200, json!({}))
    });
    let old = seed(&session);
    store.fail.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        assert!(matches!(session.disconnect(), Err(Error::Storage)));
        assert!(!session.is_current(&old));
        assert!(!session.has_credentials().unwrap());
        assert!(matches!(session.access(), Err(Error::Reauthorize)));
        assert!(matches!(session.begin_read(None), Err(Error::Storage)));
        assert!(matches!(
            session.begin_initial_edit_after_consent(None),
            Err(Error::Storage)
        ));
        assert!(matches!(
            session.begin_edit_after_consent(),
            Err(Error::Storage)
        ));
        assert!(store.load().unwrap().is_some());
    }
    store.fail.store(false, Ordering::SeqCst);
    session.disconnect().unwrap().unwrap().revoke().unwrap();
    assert!(store.load().unwrap().is_none());
    assert!(session.disconnect().unwrap().is_none());
}

#[test]
fn refresh_finishing_between_failed_delete_and_retry_is_revoked() {
    let store = Store::default();
    let gate = Arc::new(Barrier::new(2));
    let pause = gate.clone();
    let session = mock(&store, move |req| match req.uri().path() {
        "/oauth/token" => {
            pause.wait();
            pause.wait();
            response(200, tokens("read"))
        }
        "/graphql" => identity("me", "team"),
        "/oauth/revoke" => {
            assert!(field(req.body(), "token") == "rotated");
            response(200, json!({}))
        }
        _ => panic!(),
    });
    let old = seed(&session);
    thread::scope(|scope| {
        let job = scope.spawn(|| session.refresh_after_unauthorized(&old));
        gate.wait();
        store.fail.store(true, Ordering::SeqCst);
        let result = session.disconnect();
        gate.wait();
        assert!(matches!(result, Err(Error::Storage)));
        assert!(matches!(job.join().unwrap(), Err(Error::Cancelled)));
    });
    assert!(!session.is_current(&old));
    assert!(matches!(session.access(), Err(Error::Reauthorize)));
    store.fail.store(false, Ordering::SeqCst);
    session.disconnect().unwrap().unwrap().revoke().unwrap();
    assert!(store.load().unwrap().is_none());
}

#[test]
fn wrong_user_workspace_or_storage_failure_preserves_read_session() {
    let _port = PORT.lock().unwrap();
    for (user, team, error) in [
        ("other", "team", Error::AccountMismatch),
        ("me", "other", Error::AccountMismatch),
        ("me", "team", Error::Storage),
    ] {
        let store = Store::default();
        let revoked = Arc::new(AtomicBool::default());
        let called = revoked.clone();
        let session = mock(&store, move |req| match req.uri().path() {
            "/oauth/token" => response(200, tokens("read issues:create")),
            "/graphql" => identity(user, team),
            "/oauth/revoke" => {
                assert!(field(req.body(), "token") == "rotated");
                assert!(!called.swap(true, Ordering::SeqCst));
                Err(Error::Network)
            }
            _ => panic!(),
        });
        let old = seed(&session);
        store.fail.store(true, Ordering::SeqCst);
        let auth = session.begin_edit_after_consent().unwrap();
        let path = format!("/oauth/callback?state={}&code=sample", auth.state.as_str());
        let job = thread::spawn(move || auth.finish());
        visit(&path, "HTTP/1.1 200");
        assert_eq!(job.join().unwrap().err(), Some(error));
        assert_eq!(revoked.load(Ordering::SeqCst), error == Error::Storage);
        assert!(session.is_current(&old));
        assert!(
            Session::open("public", store)
                .unwrap()
                .access()
                .unwrap()
                .token()
                == "old"
        );
    }
}

#[test]
fn fails_closed_without_retrying_or_persisting_bad_responses() {
    for (status, key, value, error) in [
        (200, "scope", json!("read write"), Error::InvalidResponse),
        (
            200,
            "scope",
            json!("read issues:create"),
            Error::InvalidResponse,
        ),
        (200, "scope", json!(""), Error::InvalidResponse),
        (200, "token_type", json!("Basic"), Error::InvalidResponse),
        (200, "expires_in", json!(0), Error::InvalidResponse),
        (200, "access_token", json!("x\r\n"), Error::InvalidResponse),
        (200, "refresh_token", json!(""), Error::InvalidResponse),
        (307, "scope", json!("read"), Error::InvalidResponse),
        (400, "scope", json!("read"), Error::Reauthorize),
        (429, "scope", json!("read"), Error::RateLimited),
        (503, "scope", json!("read"), Error::Network),
    ] {
        let store = Store::default();
        let count = Arc::new(AtomicUsize::default());
        let calls = count.clone();
        let session = mock(&store, move |_| {
            calls.fetch_add(1, Ordering::SeqCst);
            let mut body = tokens("read");
            body[key] = value.clone();
            response(status, body)
        });
        let old = seed(&session);
        assert_eq!(session.refresh_after_unauthorized(&old).err(), Some(error));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(!session.is_current(&old));
        if error == Error::Reauthorize {
            assert!(matches!(session.access(), Err(Error::Reauthorize)));
            assert_eq!(count.load(Ordering::SeqCst), 1);
        }
    }
}

#[test]
fn failed_rotation_save_retries_storage_before_exposing_token() {
    let store = Store::default();
    let count = Arc::new(AtomicUsize::default());
    let calls = count.clone();
    let session = mock(&store, move |req| match req.uri().path() {
        "/oauth/token" => {
            calls.fetch_add(1, Ordering::SeqCst);
            response(200, tokens("read"))
        }
        "/graphql" => identity("me", "team"),
        _ => panic!(),
    });
    let old = seed(&session);
    store.fail.store(true, Ordering::SeqCst);
    assert!(matches!(
        session.refresh_after_unauthorized(&old),
        Err(Error::Storage)
    ));
    assert!(matches!(session.access(), Err(Error::Storage)));
    assert!(!session.is_current(&old));
    store.fail.store(false, Ordering::SeqCst);
    assert!(session.access().unwrap().token() == "new");
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert!(
        Session::open("public", store)
            .unwrap()
            .access()
            .unwrap()
            .token()
            == "new"
    );
}

#[test]
fn cancellation_during_exchange_discards_late_approval() {
    let _port = PORT.lock().unwrap();
    let store = Store::default();
    let gate = Arc::new(Barrier::new(2));
    let pause = gate.clone();
    let revoked = Arc::new(AtomicBool::default());
    let called = revoked.clone();
    let session = mock(&store, move |req| match req.uri().path() {
        "/oauth/token" => {
            pause.wait();
            pause.wait();
            response(200, tokens("read issues:create"))
        }
        "/graphql" => identity("me", "team"),
        "/oauth/revoke" => {
            assert!(field(req.body(), "token") == "rotated");
            assert!(field(req.body(), "token_type_hint") == "refresh_token");
            assert!(!called.swap(true, Ordering::SeqCst));
            response(200, json!({}))
        }
        _ => panic!(),
    });
    let old = seed(&session);
    let auth = session.begin_edit_after_consent().unwrap();
    let stop = auth.cancellation();
    let path = format!("/oauth/callback?state={}&code=sample", auth.state.as_str());
    let job = thread::spawn(move || auth.finish());
    visit(&path, "HTTP/1.1 200");
    gate.wait();
    assert!(stop.cancel());
    gate.wait();
    assert!(matches!(job.join().unwrap(), Err(Error::Cancelled)));
    assert!(revoked.load(Ordering::SeqCst));
    assert!(session.is_current(&old));
}

#[test]
fn expired_approval_revokes_only_a_distinct_new_grant() {
    let _port = PORT.lock().unwrap();
    for (access, refresh, should_revoke) in [
        ("new", "rotated", true),
        ("new", "first", false),
        ("old", "rotated", false),
    ] {
        let store = Store::default();
        let revoked = Arc::new(AtomicBool::default());
        let called = revoked.clone();
        let session = mock(&store, move |req| match req.uri().path() {
            "/oauth/token" => {
                let mut data = tokens("read issues:create");
                data["access_token"] = json!(access);
                data["refresh_token"] = json!(refresh);
                response(200, data)
            }
            "/graphql" => identity("me", "team"),
            "/oauth/revoke" => {
                assert!(field(req.body(), "token") == "rotated");
                assert!(!called.swap(true, Ordering::SeqCst));
                response(200, json!({}))
            }
            _ => panic!(),
        });
        let old = seed(&session);
        let mut auth = session.begin_edit_after_consent().unwrap();
        let issued = session.exchange(
            &[("grant_type", "authorization_code")],
            Scope::Edit,
            Some(old.account()),
        );
        // Expire precisely after exchange without relying on thread timing.
        auth.deadline = std::time::Instant::now();
        assert!(matches!(auth.adopt(issued), Err(Error::Timeout)));
        assert_eq!(revoked.load(Ordering::SeqCst), should_revoke);
        assert!(session.is_current(&old));
        assert!(session.access().unwrap().token() == "old");
    }
}
