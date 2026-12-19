use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const HOST: &str = "127.0.0.1:47821";
pub const REDIRECT_URI: &str = "http://127.0.0.1:47821/oauth/callback";

fn random() -> Result<Secret> {
    let mut bytes = Zeroizing::new([0; 32]);
    getrandom::fill(&mut *bytes).map_err(|_| Error::Random)?;
    Ok(Zeroizing::new(URL_SAFE_NO_PAD.encode(bytes.as_slice())))
}

#[derive(Clone)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    /// False if the exchange already committed to saving or was cancelled.
    pub fn cancel(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }
}

pub struct Authorization {
    session: Arc<Session>,
    listener: TcpListener,
    pub(super) deadline: Instant,
    cancellation: Cancellation,
    connection: Connection,
    expected: Option<Account>,
    scope: Scope,
    url: Secret,
    pub(super) state: Secret,
    verifier: Secret,
}

enum Flow {
    Connect(Scope, Option<Account>),
    Upgrade,
}

impl Session {
    /// Pass the current account when moving from a personal key to OAuth.
    pub fn begin_read(self: &Arc<Self>, expected: Option<Account>) -> Result<Authorization> {
        self.begin(Flow::Connect(Scope::Read, expected))
    }

    /// First OAuth connection after disclosing that connecting requests read and edit.
    /// Pass the current account when moving from a personal key to OAuth.
    pub fn begin_initial_edit_after_consent(
        self: &Arc<Self>,
        expected: Option<Account>,
    ) -> Result<Authorization> {
        self.begin(Flow::Connect(Scope::Edit, expected))
    }

    /// Upgrade an existing read grant after consent to the full issues:create scope.
    /// Authorization never submits the pending edit.
    pub fn begin_edit_after_consent(self: &Arc<Self>) -> Result<Authorization> {
        self.begin(Flow::Upgrade)
    }

    fn begin(self: &Arc<Self>, flow: Flow) -> Result<Authorization> {
        let current = self.state()?;
        if current.pending_revocation.is_some() {
            return Err(Error::Storage);
        }
        let (scope, expected) = match (flow, &current.credentials) {
            (Flow::Connect(scope, expected), None) => (scope, expected),
            (Flow::Upgrade, Some(c)) if c.scope == Scope::Read => {
                (Scope::Edit, Some(c.account.clone()))
            }
            (Flow::Upgrade, None) => return Err(Error::Reauthorize),
            _ => return Err(Error::AlreadyConnected),
        };
        let connection = current.connection.clone();
        drop(current);
        let listener = TcpListener::bind(HOST).map_err(|_| Error::Loopback)?;
        listener
            .set_nonblocking(true)
            .map_err(|_| Error::Loopback)?;
        let state = random()?;
        let verifier = random()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = url::Url::parse("https://linear.app/oauth/authorize")
            .map_err(|_| Error::InvalidResponse)?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.client_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT_URI),
            ("actor", "user"),
            ("prompt", "consent"),
            (
                "scope",
                match scope {
                    Scope::Read => "read",
                    Scope::Edit => "read,issues:create",
                },
            ),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        Ok(Authorization {
            session: self.clone(),
            listener,
            deadline: Instant::now() + Duration::from_secs(300),
            cancellation: Cancellation(Arc::default()),
            connection,
            expected,
            scope,
            url: Zeroizing::new(url.into()),
            state,
            verifier,
        })
    }
}

impl Authorization {
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn cancellation(&self) -> Cancellation {
        self.cancellation.clone()
    }

    fn active(&self, state: &State) -> Result<()> {
        if self.cancellation.0.load(Ordering::Acquire)
            || !Arc::ptr_eq(&self.connection, &state.connection)
        {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(Error::Timeout);
        }
        Ok(())
    }

    /// One attempt only. Drop on browser launch failure. Cancellation during
    /// bounded HTTPS requests prevents saving. An unadopted, distinct grant
    /// gets one best-effort revocation attempt before returning the original error.
    pub fn finish(self) -> Result<Access> {
        let code = loop {
            self.active(&*self.session.state()?)?;
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let result = read_callback(&mut stream, &self.state);
                    let status = if result.is_some() {
                        "200 OK"
                    } else {
                        "400 Bad Request"
                    };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nReturn to Mogu. Mogu로 돌아가세요."
                    );
                    if let Some(code) = result {
                        break code?;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(25))
                }
                Err(_) => return Err(Error::Loopback),
            }
        };
        self.active(&*self.session.state()?)?;
        let result = self.session.exchange(
            &[
                ("grant_type", "authorization_code"),
                ("redirect_uri", REDIRECT_URI),
                ("code", &code),
                ("code_verifier", &self.verifier),
            ],
            self.scope,
            self.expected.as_ref(),
        );
        self.adopt(result)
    }

    pub(super) fn adopt(self, result: Result<Credentials>) -> Result<Access> {
        let mut state = self.session.state()?;
        // Never aim cleanup at a credential shared with the current session.
        // Only verified authorization-code grants enter this path, never rotations.
        let unused = result
            .as_ref()
            .ok()
            .filter(|new| {
                state
                    .credentials
                    .as_ref()
                    .is_none_or(|old| old.refresh != new.refresh && old.access != new.access)
            })
            .map(|new| new.refresh.clone());
        let adopted = self.active(&state).and_then(|()| {
            if !self.cancellation.cancel() {
                return Err(Error::Cancelled);
            }
            self.session.install(&mut state, result?)
        });
        drop(state);
        if adopted.is_err()
            && let Some(refresh) = unused
        {
            let _ = protocol::revoke(&self.session.http, &refresh);
        }
        adopted
    }
}

fn read_callback(stream: &mut TcpStream, state: &str) -> Option<Result<Secret>> {
    let limit = Duration::from_millis(400);
    let deadline = Instant::now() + limit;
    stream.set_nonblocking(false).ok()?;
    stream.set_write_timeout(Some(limit)).ok()?;
    let mut buf = Zeroizing::new([0; 8192]);
    let mut n = 0;
    loop {
        stream
            .set_read_timeout(Some(deadline.checked_duration_since(Instant::now())?))
            .ok()?;
        let len = stream.read(&mut buf[n..]).ok()?;
        if len == 0 {
            return None;
        }
        n += len;
        if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            return callback(std::str::from_utf8(&buf[..n]).ok()?, state);
        }
    }
}

fn callback(request: &str, state: &str) -> Option<Result<Secret>> {
    let mut lines = request.split("\r\n");
    let query = lines
        .next()?
        .strip_prefix("GET /oauth/callback?")?
        .strip_suffix(" HTTP/1.1")?;
    if query.contains('#') || !query.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let mut host = false;
    for line in lines.take_while(|s| !s.is_empty()) {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("host") {
            if host || value.trim() != HOST {
                return None;
            }
            host = true;
        }
    }
    let mut matched = false;
    let mut outcome = None;
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "state" if !matched && v == state => matched = true,
            "code" if outcome.is_none() && valid_token(&v) => {
                outcome = Some(Ok(Zeroizing::new(v.into_owned())))
            }
            "error" if outcome.is_none() && !v.is_empty() => outcome = Some(Err(Error::Denied)),
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    if host && matched { outcome } else { None }
}
