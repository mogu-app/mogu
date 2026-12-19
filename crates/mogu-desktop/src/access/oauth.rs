//! Blocking platform calls live behind the same boundary as the offline fixtures.
use super::*;
use mogu_core::Identity;
use mogu_oauth::{Account, Error, Result};
use mogu_platform::Preferences;

mod switch;
pub(super) use switch::Workspaces;

#[cfg(not(test))]
type Session = Arc<mogu_oauth::Session>;
#[cfg(test)]
type Session = scenarios::Fixture;

#[cfg(not(test))]
#[derive(Clone, Default)]
struct Device(u64);
#[cfg(test)]
use scenarios::Fixture as Device;

pub(super) struct Pending {
    pub cancel: Box<dyn FnOnce() + Send>,
    pub finish: futures::future::BoxFuture<'static, Result<()>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GrantRequest {
    InitialEdit,
    Upgrade,
}

#[cfg(not(test))]
impl Device {
    fn open(&self, id: &str) -> Result<(Session, bool)> {
        let session = mogu_platform::open_oauth_slot(id, self.0)?;
        let exists = session.has_credentials()?;
        Ok((session, exists))
    }

    fn authorize(
        &self,
        session: Session,
        expected: Option<Account>,
        request: GrantRequest,
    ) -> Result<Pending> {
        let auth = match request {
            GrantRequest::InitialEdit => session.begin_initial_edit_after_consent(expected)?,
            GrantRequest::Upgrade => session.begin_edit_after_consent()?,
        };
        mogu_platform::open_authorization(auth.url())?;
        let cancel = auth.cancellation();
        Ok(Pending {
            cancel: Box::new(move || {
                cancel.cancel();
            }),
            finish: Box::pin(async move { auth.finish().map(|_| ()) }),
        })
    }

    fn verify(&self, session: Session) -> std::result::Result<LinearClient, Failure> {
        session.access().map_err(Failure::OAuth)?;
        LinearClient::from_session(session).map_err(Failure::Linear)
    }

    fn remove_session(&self, session: Option<Session>) -> Result<bool> {
        if let Some(session) = session {
            return Ok(session.disconnect()?.is_none_or(|job| job.revoke().is_ok()));
        }
        mogu_platform::remove_oauth_slot(self.0)?;
        Ok(false)
    }
}

#[derive(Default)]
pub(super) struct Browser {
    // Keep the account boundary across verification retries, never the old client.
    pending_account: Option<Account>,
    session: Option<Session>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
    pub advanced: bool,
    pub(super) scope_details: bool,
    pub personal: bool,
    pub blocked: bool,
    recovering_store: bool,
    pub remote_warning: bool,
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

impl Access {
    fn device(&self) -> Device {
        self.device_for(self.workspaces.slot)
    }

    fn device_for(&self, slot: u64) -> Device {
        #[cfg(not(test))]
        return Device(slot);
        #[cfg(test)]
        self.fixture.slot(slot)
    }

    pub(super) fn browser_session(&self) -> bool {
        self.browser.session.is_some()
    }

    pub(super) fn remove_browser(&self, id: Option<String>, cx: &App) -> Task<Result<bool>> {
        let device = self.device();
        let session = self.browser.session.clone();
        cx.background_spawn(async move {
            // Even a personal-key connection can coexist with an orphaned OS
            // entry. Fall back to local deletion if it cannot be opened.
            let session = session.or_else(|| {
                open_store(&device, id.as_deref())
                    .ok()
                    .map(|(session, _)| session)
            });
            device.remove_session(session)
        })
    }

    pub(super) fn cancel_browser(&mut self) {
        if let Some(cancel) = self.browser.cancel.take() {
            cancel();
        }
    }
}

// Session::open accepts printable IDs but rejects an entry bound to a
// different ID. Without configuration, use an ID outside the public ID
// alphabet only to check for an empty vault. Never authenticate with it.
fn open_store(device: &Device, id: Option<&str>) -> Result<(Session, bool)> {
    let (session, exists) = device.open(id.unwrap_or("missing-client-id"))?;
    if exists && id.is_none() {
        return Err(Error::Storage);
    }
    Ok((session, exists))
}

fn account(identity: &Identity) -> Account {
    Account {
        user_id: identity.viewer.id.clone(),
        workspace_id: identity.workspace.id.clone(),
    }
}

impl MonthView {
    pub(super) fn client_id(&self) -> Option<String> {
        let saved = self.local.prefs.oauth_client_id().map(str::to_owned);
        #[cfg(not(test))]
        let saved = saved
            .or_else(|| std::env::var("MOGU_LINEAR_CLIENT_ID").ok())
            .or_else(|| option_env!("MOGU_LINEAR_CLIENT_ID").map(str::to_owned));
        saved.filter(|id| Preferences::public_client_id(id))
    }

    pub(crate) fn restore_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.access.error = None;
        self.access.checking();
        self.access.workspaces.slot = self.local.prefs.active_slot;
        let slot = self.access.workspaces.slot;
        let cached = self.access.workspaces.sessions.remove(&slot);
        let marker = self.access.marker();
        let id = self.client_id();
        let device = self.access.device();
        let pending = cx.background_spawn(async move {
            if marker
                .and_then(|m| m.pending())
                .map_err(|_| StorageError::Read)?
            {
                return Err(Failure::Credentials(StorageError::Delete));
            }
            if let Some(session) = cached {
                return Ok(Some(session));
            }
            let (session, exists) = open_store(&device, id.as_deref()).map_err(Failure::OAuth)?;
            Ok(exists.then_some(session))
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.access.form();
                match result {
                    Ok(None) => view.resume_empty_store(window, cx),
                    Ok(Some(session)) => view.verify_session(session, window, cx),
                    Err(error) => {
                        match error {
                            Failure::Credentials(StorageError::Delete) => {
                                view.access.browser.blocked = true;
                                view.access.step = Step::DeleteFailed;
                            }
                            Failure::Credentials(_) => view.access.step = Step::RestoreFailed,
                            _ => {
                                view.access.browser.blocked = true;
                                view.access.browser.recovering_store = true;
                            }
                        }
                        view.access.error = Some(error);
                        window.focus(&view.access.submit, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn resume_empty_store(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.access.form();
        self.access.browser.advanced = false;
        if self.access.workspaces.slot == 0 {
            self.authenticate(true, window, cx);
        } else {
            self.access.error = Some(Failure::OAuth(Error::Reauthorize));
            window.focus(&self.access.submit, cx);
        }
        cx.notify();
    }

    pub(super) fn show_advanced(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.access.scroll.set_offset(point(px(0.), px(0.)));
        self.access.browser.scope_details = false;
        self.access.browser.advanced = true;
        self.access.browser.personal = false;
        let id = self.client_id().unwrap_or_default();
        self.access.id.update(cx, |input, cx| {
            input.set_value(id, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn start_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.access.step, Step::Form | Step::Consent) || self.demo {
            return;
        }
        if let Some(session) = self.access.browser.session.clone()
            && (self.access.step == Step::Form || self.access.browser.blocked)
        {
            self.verify_session(session, window, cx);
            return;
        }
        let id = if self.access.browser.advanced {
            let raw = self.access.id.read(cx).value();
            let id = raw.trim();
            if !Preferences::public_client_id(id) {
                self.access
                    .id
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.access.error = Some(Failure::OAuth(Error::ClientId));
                cx.notify();
                return;
            }
            id.to_owned()
        } else if let Some(id) = self.client_id() {
            id
        } else {
            self.show_advanced(window, cx);
            return;
        };

        if (self.local.prefs.workspace_slots.len() > 1 || self.local.prefs.pending_slot.is_some())
            && self.client_id().is_some_and(|old| old != id)
        {
            self.access.error = Some(Failure::OAuth(Error::ClientId));
            cx.notify();
            return;
        }
        self.access.browser.scope_details = false;
        // An accepted scope change invalidates the in-flight read binding.
        // Replace this read after the outcome, including on cancellation.
        self.request_lifetime = None;
        let expected = self
            .board
            .identity()
            .map(account)
            .or_else(|| self.saved_account(self.access.workspaces.slot));
        let session = self.access.browser.session.clone();
        let request = if session.is_some() {
            GrantRequest::Upgrade
        } else {
            GrantRequest::InitialEdit
        };
        let device = self.access.device();
        let epoch = self.board.epoch();
        let executor = cx.background_executor().clone();
        let retry_store = self.access.step == Step::Form && self.access.browser.blocked;
        self.access.step = Step::Checking;
        self.access.error = None;
        let open = executor.spawn(async move {
            if let Some(session) = session {
                Ok((session, false, id))
            } else {
                device
                    .open(&id)
                    .map(|(session, exists)| (session, exists, id))
            }
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = open.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if epoch != view.board.epoch() {
                    return;
                }
                match result {
                    Err(e) => {
                        view.access.browser.blocked = true;
                        view.browser_failed(Failure::OAuth(e), window, cx);
                    }
                    // A different instance may have saved a grant while the
                    // connection form was open. Do not adopt that account.
                    Ok((_, true, _)) if !view.access.browser.recovering_store => {
                        view.browser_failed(Failure::OAuth(Error::AlreadyConnected), window, cx);
                    }
                    Ok((session, exists, id)) => {
                        view.access.browser.recovering_store = false;
                        view.access.browser.blocked = false;
                        view.local.prefs.set_oauth_client_id(&id);
                        // Retry checks the vault only. A new grant requires an
                        // explicit Connect action with the permission notice.
                        if retry_store && !exists {
                            drop(session);
                            view.resume_empty_store(window, cx);
                        } else {
                            view.launch_browser(session, expected, exists, request, window, cx);
                        }
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn launch_browser(
        &mut self,
        session: Session,
        expected: Option<Account>,
        exists: bool,
        request: GrantRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let save = self.enqueue_save();
        let device = self.access.device();
        let epoch = self.board.epoch();
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |view, cx| {
            let result = async {
                if !save.ok_or(Error::Storage)?.await.unwrap_or(false) {
                    return Err(Error::Storage);
                }
                if exists {
                    return Ok(());
                }
                let source = session.clone();
                let auth = executor
                    .spawn(async move { device.authorize(source, expected, request) })
                    .await?;
                let waiting = view
                    .update_in(cx, |view, window, cx| {
                        if epoch != view.board.epoch() {
                            return false;
                        }
                        view.access.step = Step::Waiting;
                        view.access.browser.cancel = Some(auth.cancel);
                        window.focus(&view.access.secondary, cx);
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !waiting {
                    return Err(Error::Cancelled);
                }
                executor.spawn(auth.finish).await?;
                Ok(())
            }
            .await;
            let _ = view.update_in(cx, |view, window, cx| {
                if epoch != view.board.epoch() {
                    return;
                }
                view.access.browser.cancel = None;
                match result {
                    Ok(()) => view.verify_session(session, window, cx),
                    Err(error) => view.browser_failed(Failure::OAuth(error), window, cx),
                }
            });
        })
        .detach();
    }

    fn verify_session(&mut self, session: Session, window: &mut Window, cx: &mut Context<Self>) {
        // Authorization has committed. The old read binding no longer
        // matches the grant, even if checking the new identity fails.
        if let Some(old) = self.access.client.take() {
            old.disconnect();
            self.request_lifetime = None;
            self.access.browser.pending_account = self.board.identity().map(account);
            self.board.begin_session();
            self.grid_changed(window, cx);
        }
        let epoch = self.board.epoch();
        let device = self.access.device();
        let expected = self
            .access
            .browser
            .pending_account
            .clone()
            .or_else(|| self.saved_account(self.access.workspaces.slot));
        self.access.browser.advanced = false;
        self.access.browser.personal = false;
        self.access.error = None;
        self.access.step = Step::Checking;
        self.access.browser.session = Some(session.clone());
        let pending = cx.background_spawn(async move {
            let client = device.verify(session)?;
            let identity = client.identity().map_err(Failure::Linear)?;
            if expected.is_some_and(|a| a != account(&identity)) {
                return Err(Failure::OAuth(Error::AccountMismatch));
            }
            Ok((Arc::new(client), identity))
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if epoch != view.board.epoch() {
                    return;
                }
                match result {
                    Err(error) => {
                        view.access.browser.blocked = true;
                        view.browser_failed(error, window, cx);
                    }
                    Ok((client, identity)) => {
                        let upgrading = view.access.browser.pending_account.take().is_some();
                        let consent = upgrading && !client.can_edit();
                        view.access.browser.blocked = false;
                        view.access.error = None;
                        view.access.clear(window, cx);
                        view.attach_client(client, identity, upgrading, window, cx);
                        if consent {
                            view.request_edit_access(window, cx);
                        }
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn browser_failed(&mut self, error: Failure, window: &mut Window, cx: &mut Context<Self>) {
        let connected = self.access.client.is_some();
        self.access.step = if connected { Step::Consent } else { Step::Form };
        if connected && self.board.loading() {
            self.refresh(window, cx);
        }
        if connected && matches!(error, Failure::OAuth(Error::Denied | Error::Cancelled)) {
            self.access_back(window, cx);
            return;
        }
        self.access.error = Some(match error {
            Failure::Linear(LoadError::Unauthorized | LoadError::Forbidden) => {
                Failure::OAuth(Error::Reauthorize)
            }
            other => other,
        });
        window.focus(&self.access.submit, cx);
        cx.notify();
    }

    pub(super) fn access_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.access.browser.scope_details
            && matches!(self.access.step, Step::Form | Step::Consent)
        {
            self.access.browser.scope_details = false;
            window.focus(&self.access.scope_info, cx);
            cx.notify();
            return;
        }
        match self.access.step {
            Step::Waiting => {
                self.access.cancel_browser();
                self.access.step = Step::Checking;
            }
            Step::Confirm => self.cancel_disconnect(window, cx),
            Step::Form if self.access.browser_session() => return,
            Step::Consent | Step::Form => {
                self.access.scroll.set_offset(point(px(0.), px(0.)));
                self.access.error = None;
                self.access.browser.advanced = false;
                self.access.browser.personal = false;
                self.access.clear(window, cx);
                self.access
                    .id
                    .update(cx, |input, cx| input.set_value("", window, cx));
                if self.access.client.is_some() {
                    self.access.step = Step::Connected;
                    window.focus(&self.access.secondary, cx);
                } else {
                    window.focus(&self.access.submit, cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }
}
