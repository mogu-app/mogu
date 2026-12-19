use super::*;
use mogu_oauth::{Access, Error, Scope, Session};
use std::sync::Arc;

trait Source: Send + Sync {
    fn access(&self) -> mogu_oauth::Result<Access>;
    fn refresh(&self, rejected: &Access) -> mogu_oauth::Result<Access>;
    fn current(&self, access: &Access) -> bool;
}

impl Source for Session {
    fn access(&self) -> mogu_oauth::Result<Access> {
        Session::access(self)
    }

    fn refresh(&self, rejected: &Access) -> mogu_oauth::Result<Access> {
        self.refresh_after_unauthorized(rejected)
    }

    fn current(&self, access: &Access) -> bool {
        self.is_current(access)
    }
}

pub(super) struct Binding {
    source: Arc<dyn Source>,
    initial: Access,
}

fn failure(error: Error) -> LoadError {
    match error {
        Error::RateLimited => LoadError::RateLimited {
            retry_after_seconds: None,
        },
        Error::Network | Error::Timeout => LoadError::Network,
        Error::Storage | Error::Clock | Error::InvalidResponse => InvalidResponse,
        _ => Unauthorized,
    }
}

impl LinearClient {
    /// Blocking. Verify the stored grant against Linear before publishing the client.
    pub fn from_session(session: Arc<Session>) -> Result<Self, LoadError> {
        Self::connect(session, http())
    }

    fn connect(source: Arc<dyn Source>, send: Transport) -> Result<Self, LoadError> {
        let initial = source.access().map_err(failure)?;
        let grant = match initial.scope() {
            Scope::Read => OAuthAccess::ReadOnly,
            Scope::Edit => OAuthAccess::Issues,
        };
        let client = Self {
            key: Zeroizing::default(),
            session: Some(Binding { source, initial }),
            grant: Some(grant),
            disconnected: AtomicBool::new(false),
            account: OnceLock::new(),
            send,
        };
        client.identity()?;
        Ok(client)
    }
}

impl Binding {
    fn validate(&self, client: &LinearClient, access: &Access) -> Result<(), LoadError> {
        if access.account() != self.initial.account() || access.scope() != self.initial.scope() {
            client.disconnect();
            return Err(Unauthorized);
        }
        if client.disconnected.load(Ordering::Acquire) {
            return Err(Unauthorized);
        }
        Ok(())
    }

    pub(super) fn execute(
        &self,
        client: &LinearClient,
        payload: Value,
        read: bool,
    ) -> Result<Value, LoadError> {
        let on_failure = |error| {
            if matches!(
                error,
                Error::Cancelled | Error::AccountMismatch | Error::Reauthorize
            ) {
                client.disconnect();
            }
            failure(error)
        };
        let mut access = self.source.access().map_err(on_failure)?;
        self.validate(client, &access)?;
        if !self.source.current(&self.initial) {
            // The initial revision is stale. Session checks the connection
            // generation before returning an already rotated token. This
            // rejects even a reconnect with identical account IDs and scope.
            access = self.source.refresh(&self.initial).map_err(on_failure)?;
        }
        for attempt in 0..=1 {
            self.validate(client, &access)?;
            // A stale revision can mean another request rotated this token.
            // Verify the connection via refresh before reusing any replacement.
            // Preflight and response races share one retry with HTTP 401.
            if !self.source.current(&access) {
                if read && attempt == 0 {
                    access = self.source.refresh(&access).map_err(on_failure)?;
                    continue;
                }
                return Err(InvalidResponse);
            }
            let result =
                crate::transport::execute(&client.send, access.token(), true, payload.clone());
            if client.disconnected.load(Ordering::Acquire) {
                return Err(if read { Unauthorized } else { InvalidResponse });
            }
            let stale = !self.source.current(&access);
            if !read {
                // A submitted write may already have committed.
                return if stale { Err(InvalidResponse) } else { result };
            }
            if attempt == 0 && (matches!(result, Err(Unauthorized)) || (stale && result.is_ok())) {
                access = self.source.refresh(&access).map_err(on_failure)?;
                continue;
            }
            if stale {
                // Repeated rotation is not evidence that the user signed out.
                return Err(InvalidResponse);
            }
            let data = result?;
            let account = access.account();
            if required(&data["viewer"], "id")? != account.user_id
                || required(&data["organization"], "id")? != account.workspace_id
            {
                client.disconnect();
                return Err(Unauthorized);
            }
            return Ok(data);
        }
        Err(InvalidResponse)
    }
}

#[cfg(test)]
mod tests;
