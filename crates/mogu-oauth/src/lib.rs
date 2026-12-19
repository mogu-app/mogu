//! Blocking Linear user OAuth. Run calls on background workers and share one
//! Session across them. The host must ensure one process owns the store.
//! Only pass authorization URLs to the browser and access tokens to Linear.
//! Never log either value or enable wire tracing.
//!
//! ```no_run
//! use mogu_oauth::{Access, Result, SecureStore, Session};
//! use std::sync::Arc;
//! fn connect(id: &str, store: impl SecureStore + 'static, launch: impl Fn(&str) -> Result<()>)
//!     -> Result<(Arc<Session>, Access)> {
//!     let session = Arc::new(Session::open(id, store)?);
//!     let access = if session.has_credentials()? {
//!         session.access()?
//!     } else {
//!         let attempt = session.begin_read(None)?;
//!         // Give attempt.cancellation() to the UI before waiting.
//!         launch(attempt.url())?;
//!         attempt.finish()?
//!     };
//!     Ok((session, access))
//! }
//! ```

mod browser;
mod protocol;
#[cfg(test)]
mod tests;

pub use browser::{Authorization, Cancellation, REDIRECT_URI};
use protocol::Http;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

type Secret = Zeroizing<String>;
// Serialize refreshes per connection. A replacement issued while disconnecting
// belongs only to the revocation worker, never to a subsequent session.
type Connection = Arc<Mutex<Option<Secret>>>;
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    ClientId,
    Random,
    Loopback,
    Cancelled,
    Timeout,
    Denied,
    InvalidResponse,
    Network,
    RateLimited,
    Reauthorize,
    AccountMismatch,
    Storage,
    Clock,
    AlreadyConnected,
}

/// One OS-protected entry. Replace atomically, preserving the previous entry
/// on failure. Missing entries are Ok(None) and deleting them succeeds.
/// Never fall back to plaintext. Implementations must not reenter Session.
pub trait SecureStore: Send + Sync {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>>;
    fn replace(&self, bytes: &[u8]) -> Result<()>;
    fn delete(&self) -> Result<()>;
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub user_id: String,
    pub workspace_id: String,
}

impl Account {
    fn valid(&self) -> bool {
        !self.user_id.trim().is_empty() && !self.workspace_id.trim().is_empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    Read,
    Edit,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    version: u8,
    client_id: String,
    account: Account,
    scope: Scope,
    issued: u64,
    expires: u64,
    access: Secret,
    refresh: Secret,
}

const REFRESH_LIFETIME: u64 = 30 * 86400;

fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| Error::Clock)
}

fn valid_token(value: &str) -> bool {
    (1..=8192).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_graphic())
}

impl Credentials {
    fn valid(&self, client_id: &str) -> bool {
        self.version == 1
            && self.client_id == client_id
            && self.account.valid()
            && self.issued < self.expires
            && self.expires - self.issued <= REFRESH_LIFETIME
            && valid_token(&self.access)
            && valid_token(&self.refresh)
    }
}

/// Short-lived snapshot for one request. Discard delayed results when
/// Session::is_current returns false.
pub struct Access {
    token: Secret,
    revision: Arc<()>,
    connection: std::sync::Weak<Mutex<Option<Secret>>>,
    account: Account,
    scope: Scope,
}

impl Access {
    /// Raw token without the Bearer prefix.
    pub fn token(&self) -> &str {
        &self.token
    }
    pub fn account(&self) -> &Account {
        &self.account
    }
    pub fn scope(&self) -> Scope {
        self.scope
    }
}

#[derive(Default, PartialEq)]
enum Health {
    #[default]
    Ready,
    Rejected,
    Reauthorize,
    RetrySave,
}

#[derive(Default)]
struct State {
    health: Health,
    pending_revocation: Option<Revocation>,
    credentials: Option<Credentials>,
    revision: Arc<()>,
    // Changes on disconnect, but survives a routine refresh during consent.
    connection: Connection,
}

impl State {
    fn access(&self) -> Result<Access> {
        let c = self.credentials.as_ref().ok_or(Error::Reauthorize)?;
        Ok(Access {
            token: c.access.clone(),
            revision: self.revision.clone(),
            connection: Arc::downgrade(&self.connection),
            account: c.account.clone(),
            scope: c.scope,
        })
    }
}

pub struct Session {
    client_id: String,
    store: Box<dyn SecureStore>,
    http: Http,
    state: Mutex<State>,
}

impl Session {
    pub fn open(client_id: &str, store: impl SecureStore + 'static) -> Result<Self> {
        if !valid_token(client_id) {
            return Err(Error::ClientId);
        }
        let credentials = store
            .load()?
            .map(|bytes| {
                let c: Credentials = serde_json::from_slice(&bytes).map_err(|_| Error::Storage)?;
                c.valid(client_id).then_some(c).ok_or(Error::Storage)
            })
            .transpose()?;
        Ok(Self {
            client_id: client_id.to_owned(),
            store: Box::new(store),
            http: protocol::https(),
            state: Mutex::new(State {
                credentials,
                ..State::default()
            }),
        })
    }

    fn state(&self) -> Result<MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| Error::Storage)
    }

    /// Presence only. Call access() to check expiry before using the session.
    pub fn has_credentials(&self) -> Result<bool> {
        Ok(self.state()?.credentials.is_some())
    }

    fn persist(&self, credentials: &Credentials) -> Result<()> {
        let bytes = Zeroizing::new(serde_json::to_vec(credentials).map_err(|_| Error::Storage)?);
        self.store.replace(&bytes).map_err(|_| Error::Storage)
    }

    fn install(&self, state: &mut State, credentials: Credentials) -> Result<Access> {
        if !credentials.valid(&self.client_id) || credentials.expires <= now()? {
            return Err(Error::InvalidResponse);
        }
        self.persist(&credentials)?;
        state.health = Health::Ready;
        state.credentials = Some(credentials);
        state.revision = Arc::new(());
        state.access()
    }

    pub fn is_current(&self, access: &Access) -> bool {
        self.state()
            .is_ok_and(|s| s.health == Health::Ready && Arc::ptr_eq(&s.revision, &access.revision))
    }

    /// Refresh up to a minute early. No automatic retries on transport errors.
    pub fn access(&self) -> Result<Access> {
        self.renew(None)
    }

    /// Call once after an authentication failure. Never replay a mutation
    /// automatically. A concurrent refresh can satisfy the same failure.
    pub fn refresh_after_unauthorized(&self, access: &Access) -> Result<Access> {
        self.renew(Some(access))
    }

    fn renew(&self, rejected: Option<&Access>) -> Result<Access> {
        let connection = self.state()?.connection.clone();
        let mut late_refresh = connection.lock().map_err(|_| Error::Storage)?;
        let (revision, account, scope, refresh) = {
            let mut state = self.state()?;
            if !Arc::ptr_eq(&state.connection, &connection) {
                return Err(Error::Cancelled);
            }
            if rejected.is_some_and(|old| !old.connection.ptr_eq(&Arc::downgrade(&connection))) {
                return Err(Error::Cancelled);
            }
            match state.health {
                Health::Reauthorize => return Err(Error::Reauthorize),
                Health::RetrySave => {
                    self.persist(state.credentials.as_ref().ok_or(Error::Storage)?)?;
                    state.health = Health::Ready;
                }
                _ => {}
            }
            if rejected.is_some_and(|old| Arc::ptr_eq(&old.revision, &state.revision)) {
                state.health = Health::Rejected;
            }
            let c = state.credentials.as_ref().ok_or(Error::Reauthorize)?;
            let time = now()?;
            if time < c.issued {
                return Err(Error::Clock);
            }
            if time - c.issued >= REFRESH_LIFETIME {
                return Err(Error::Reauthorize);
            }
            if state.health == Health::Ready
                && time + 60.min((c.expires - c.issued) / 2) < c.expires
            {
                return state.access();
            }
            (
                state.revision.clone(),
                c.account.clone(),
                c.scope,
                c.refresh.clone(),
            )
        };
        // Never hold the state lock across HTTP. Disconnect wins over late results.
        let result = self.exchange(
            &[("grant_type", "refresh_token"), ("refresh_token", &refresh)],
            scope,
            Some(&account),
        );
        let mut state = self.state()?;
        if !Arc::ptr_eq(&connection, &state.connection) {
            *late_refresh = result.ok().map(|c| c.refresh);
            return Err(Error::Cancelled);
        }
        if !Arc::ptr_eq(&revision, &state.revision) {
            return Err(Error::Cancelled);
        }
        let rotated = match result {
            Ok(c) => c,
            Err(Error::Reauthorize) => {
                state.health = Health::Reauthorize;
                return Err(Error::Reauthorize);
            }
            Err(e) => return Err(e),
        };
        // Rotation consumes the previous refresh token. Retain the replacement
        // on OS failure, but never hand it out until persistence succeeds.
        state.revision = Arc::new(());
        state.health = Health::RetrySave;
        state.credentials = Some(rotated);
        let c = state.credentials.as_ref().ok_or(Error::Storage)?;
        self.persist(c)?;
        if c.expires <= now()? {
            return Err(Error::InvalidResponse);
        }
        state.health = Health::Ready;
        state.access()
    }

    /// Immediately invalidate local work and delete the OS entry. On storage
    /// error retry disconnect on this same Session. It retains the revocation
    /// handle, including any refresh in flight, and blocks new authorization
    /// until the OS entry is removed. Do not reopen from the stale entry.
    /// Run the returned remote revocation on a worker before reconnecting.
    pub fn disconnect(&self) -> Result<Option<Revocation>> {
        let mut state = self.state()?;
        if state.pending_revocation.is_none() {
            let old = std::mem::take(&mut *state);
            state.pending_revocation = old.credentials.map(|c| Revocation {
                http: self.http.clone(),
                refresh: c.refresh,
                connection: old.connection,
            });
        }
        self.store.delete()?;
        Ok(state.pending_revocation.take())
    }
}

pub struct Revocation {
    connection: Connection,
    http: Http,
    refresh: Secret,
}

impl Revocation {
    pub fn revoke(&self) -> Result<()> {
        let late = self.connection.lock().map_err(|_| Error::Storage)?;
        protocol::revoke(&self.http, late.as_ref().unwrap_or(&self.refresh))
    }
}
