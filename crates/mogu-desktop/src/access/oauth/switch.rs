//! Switching never repurposes a grant or reuses an issue snapshot.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

mod menu;

pub(in crate::access) struct Workspaces {
    pub(in crate::access) slot: u64,
    pub(super) sessions: BTreeMap<u64, Session>,
    names: BTreeMap<u64, Identity>,
    loading: BTreeSet<u64>,
    occupied: BTreeSet<u64>,
    selecting: Option<u64>,
    failed: Option<u64>,
    manage: FocusHandle,
    trigger: FocusHandle,
    rows: BTreeMap<u64, FocusHandle>,
    add: FocusHandle,
    close: FocusHandle,
    forget: FocusHandle,
    open: bool,
    adding: bool,
    busy: bool,
    cancel: Option<Box<dyn FnOnce() + Send>>,
    error: Option<Failure>,
}

impl Workspaces {
    fn viewer_label(&self, slot: u64, who: &Identity) -> String {
        if self.names.iter().any(|(&other, id)| {
            other != slot
                && id.workspace.name == who.workspace.name
                && id.viewer.name == who.viewer.name
        }) {
            format!("#{} · {}", slot.saturating_add(1), who.viewer.name)
        } else {
            who.viewer.name.clone()
        }
    }

    pub(in crate::access) fn forget_active(&mut self, next: u64) {
        self.names.remove(&self.slot);
        self.sessions.remove(&self.slot);
        self.slot = next;
    }

    pub(in crate::access) fn changing(&self) -> bool {
        self.open || self.busy || self.selecting.is_some()
    }

    pub(in crate::access) fn showing(&self) -> bool {
        self.open
    }

    pub(in crate::access) fn dismiss(&mut self) {
        self.open = false;
        self.adding = false;
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }

    pub(in crate::access) fn new(cx: &App) -> Self {
        Self {
            slot: 0,
            sessions: BTreeMap::new(),
            names: BTreeMap::new(),
            loading: BTreeSet::new(),
            occupied: BTreeSet::new(),
            selecting: None,
            failed: None,
            manage: cx.focus_handle().tab_stop(true),
            rows: BTreeMap::new(),
            trigger: cx.focus_handle().tab_stop(true),
            add: cx.focus_handle().tab_stop(true),
            close: cx.focus_handle().tab_stop(true),
            forget: cx.focus_handle().tab_stop(true),
            open: false,
            adding: false,
            busy: false,
            cancel: None,
            error: None,
        }
    }
}

impl Drop for Workspaces {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

struct Connection {
    session: Option<Session>,
    client: Arc<LinearClient>,
    identity: Identity,
}

type Checked<T> = std::result::Result<T, Failure>;

fn verify(device: &Device, session: Session) -> Checked<Connection> {
    let client = device.verify(session.clone())?;
    let identity = client.identity().map_err(Failure::Linear)?;
    Ok(Connection {
        session: Some(session),
        client: Arc::new(client),
        identity,
    })
}

impl MonthView {
    pub(super) fn saved_account(&self, slot: u64) -> Option<Account> {
        self.local
            .prefs
            .workspace_slots
            .get(&slot)
            .map(|(w, u)| Account {
                workspace_id: w.clone(),
                user_id: u.clone(),
            })
    }

    pub(in crate::access) fn connection_names(&self) -> (String, Option<String>) {
        let spaces = &self.access.workspaces;
        let slot = spaces.slot;
        let known = self.board.identity().or_else(|| spaces.names.get(&slot));
        let Some(who) = known.filter(|id| {
            self.saved_account(slot)
                .is_none_or(|saved| saved == account(id))
        }) else {
            // An expired grant may not have a verified display name in this session.
            return (
                format!(
                    "{} {}",
                    tr("워크스페이스", "Workspace"),
                    slot.saturating_add(1)
                ),
                None,
            );
        };
        (
            who.workspace.name.clone(),
            Some(spaces.viewer_label(slot, who)),
        )
    }

    pub(in crate::access) fn disconnect_target(&self) -> String {
        let (workspace, viewer) = self.connection_names();
        match viewer {
            Some(name) => format!("{workspace} · {name}"),
            None => workspace,
        }
    }

    pub(in crate::access) fn remember_workspace(&mut self, who: &Identity) -> bool {
        let spaces = &mut self.access.workspaces;
        let slot = spaces.slot;
        spaces.names.insert(slot, who.clone());
        let prefs = &mut self.local.prefs;
        let key = (who.workspace.id.clone(), who.viewer.id.clone());
        let changed = prefs.active_slot != slot || prefs.workspace_slots.get(&slot) != Some(&key);
        prefs.active_slot = slot;
        prefs.workspace_slots.insert(slot, key);
        changed
    }

    // An expired inactive login cannot pass identity verification. Let the
    // user explicitly manage it with the existing reconnect/disconnect UI.
    fn manage_failed_workspace(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let spaces = &mut self.access.workspaces;
        let Some(slot) = spaces.failed.take() else {
            return;
        };
        if spaces.busy
            || slot == spaces.slot
            || !self.local.prefs.workspace_slots.contains_key(&slot)
        {
            return;
        }
        spaces.dismiss();
        if let Some(session) = self.access.browser.session.take() {
            spaces.sessions.insert(spaces.slot, session);
        }
        if let Some(client) = self.access.client.take() {
            client.disconnect();
        }
        self.access.browser = Browser::default();
        self.access.saved_key = false;
        self.access.retry_saved = false;
        self.access.from_form = false;
        self.access.clear(w, cx);
        self.request_lifetime = None;
        self.board.begin_session();
        self.calendar.selected = None;
        self.grid_changed(w, cx);
        self.filters = crate::filters::FilterBar::new(cx);
        self.local.prefs.active_slot = slot;
        self.persist(cx);
        self.restore_connection(w, cx);
        cx.notify();
    }

    fn activate_workspace(
        &mut self,
        slot: u64,
        connection: Connection,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spaces = &mut self.access.workspaces;
        if let Some(old) = self.access.browser.session.take() {
            spaces.sessions.insert(spaces.slot, old);
        }
        spaces.slot = slot;
        spaces.sessions.remove(&slot);
        spaces.open = false;
        spaces.adding = false;
        self.access.browser = Browser::default();
        self.access.saved_key = connection.session.is_none();
        self.access.browser.session = connection.session;
        self.access.error = None;
        self.access.retry_saved = false;
        self.access.from_form = false;
        self.access.clear(w, cx);
        self.calendar.selected = None;
        self.filters = crate::filters::FilterBar::new(cx);
        self.attach_client(connection.client, connection.identity, true, w, cx);
        cx.notify();
    }

    // Resolve inactive display names only when the user opens the picker.
    // Switching always verifies again, even for a previously visited workspace.
    fn load_workspace(
        &mut self,
        slot: u64,
        activate: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(expected) = self.saved_account(slot) else {
            return;
        };
        let device = self.access.device_for(slot);
        let marker = self.access.marker_for(slot);
        let id = self.client_id();
        let epoch = self.board.epoch();
        let spaces = &mut self.access.workspaces;
        if spaces.busy || slot == spaces.slot {
            return;
        }
        if activate {
            spaces.failed = None;
            spaces.selecting = Some(slot);
            spaces.busy = true;
            spaces.error = None;
            w.focus(&spaces.close, cx);
            cx.notify();
        }
        if !spaces.loading.insert(slot) {
            return;
        }
        let cached = spaces.sessions.get(&slot).cloned();
        let executor = cx.background_executor().clone();
        let pending = executor.spawn(async move {
            if marker
                .and_then(|m| m.pending())
                .map_err(|_| StorageError::Read)?
            {
                return Err(Failure::Credentials(StorageError::Delete));
            }
            let session = match cached {
                Some(s) => s,
                None => match open_store(&device, id.as_deref()).map_err(Failure::OAuth)? {
                    (session, true) => session,
                    (_, false) if slot == 0 => return Ok(None),
                    _ => return Err(Failure::OAuth(Error::Reauthorize)),
                },
            };
            verify(&device, session).map(Some)
        });
        #[cfg(test)]
        let fixture = self.access.fixture.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = async {
                let connection = if let Some(connection) = pending.await? {
                    connection
                } else {
                    // Only the original slot can contain a legacy personal key.
                    #[cfg(not(test))]
                    let vault = SystemVault::new(cx);
                    #[cfg(test)]
                    let vault = fixture.clone();
                    connect(&vault, None, async move |key| {
                        executor
                            .spawn(async move {
                                #[cfg(not(test))]
                                let client = Arc::new(LinearClient::new(key));
                                #[cfg(test)]
                                let client = Arc::new(fixture.client(key));
                                let identity = client.identity()?;
                                Ok(Connection {
                                    client,
                                    identity,
                                    session: None,
                                })
                            })
                            .await
                    })
                    .await?
                    .ok_or(Failure::OAuth(Error::Reauthorize))?
                };
                if account(&connection.identity) != expected {
                    return Err(Failure::OAuth(Error::AccountMismatch));
                }
                Ok(connection)
            }
            .await;
            let _ = view.update_in(cx, |v, w, cx| {
                let same = v.saved_account(slot).as_ref() == Some(&expected);
                let spaces = &mut v.access.workspaces;
                spaces.loading.remove(&slot);
                let activate = spaces.selecting == Some(slot);
                if activate {
                    spaces.selecting = None;
                    spaces.busy = false;
                }
                if !same || spaces.slot == slot {
                    return;
                }
                match result {
                    Ok(c) if activate && epoch == v.board.epoch() && spaces.open => {
                        v.activate_workspace(slot, c, w, cx)
                    }
                    Ok(c) => {
                        spaces.names.insert(slot, c.identity);
                        if let Some(s) = c.session {
                            spaces.sessions.insert(slot, s);
                        }
                    }
                    Err(e) if activate => {
                        spaces.failed = Some(slot);
                        spaces.error = Some(e);
                        w.focus(&spaces.manage, cx);
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

// Publish the provisional slot before opening the browser. A crash after
// Linear responds must not strand a credential in an unreferenced OS entry.
impl MonthView {
    // No remote revocation here. The pending slot has never been verified,
    // so it may share the current account's authorization.
    fn forget_pending_workspace(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(slot) = self.local.prefs.pending_slot else {
            return;
        };
        if slot == 0
            || self.local.prefs.workspace_slots.contains_key(&slot)
            || self.access.workspaces.busy
        {
            return;
        }
        self.access.workspaces.busy = true;
        self.access.workspaces.error = None;
        w.focus(&self.access.workspaces.close, cx);
        let device = self.access.device_for(slot);
        let task = cx.background_spawn(async move { device.remove_session(None) });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |v, w, cx| {
                let spaces = &mut v.access.workspaces;
                spaces.busy = false;
                if spaces.open {
                    w.focus(&spaces.add, cx);
                }
                if let Err(e) = result {
                    spaces.error = Some(Failure::OAuth(e));
                } else if v.local.prefs.pending_slot == Some(slot) {
                    v.local.prefs.pending_slot = None;
                    v.persist(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn add_workspace(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.access.workspaces.busy || !self.access.workspaces.open {
            return;
        }
        let Some(id) = self.client_id().or_else(|| {
            let raw = self.access.id.read(cx).value();
            let id = raw.trim();
            Preferences::public_client_id(id).then(|| id.to_owned())
        }) else {
            self.access
                .id
                .update(cx, |input, cx| input.set_value("", w, cx));
            self.access.workspaces.error = Some(Failure::OAuth(Error::ClientId));
            cx.notify();
            return;
        };
        let prefs = &mut self.local.prefs;
        let recovering = prefs.pending_slot.is_some();
        let slot = prefs.pending_slot.unwrap_or_else(|| {
            (1..)
                .find(|s| {
                    !prefs.workspace_slots.contains_key(s)
                        && !self.access.workspaces.occupied.contains(s)
                })
                .unwrap()
        });
        let known = prefs.workspace_slots.clone();
        prefs.pending_slot = Some(slot);
        prefs.set_oauth_client_id(&id);
        let save = self.enqueue_save();
        self.access
            .id
            .update(cx, |input, cx| input.set_value("", w, cx));
        let spaces = &mut self.access.workspaces;
        spaces.busy = true;
        spaces.error = None;
        w.focus(&spaces.close, cx);
        let device = self.access.device_for(slot);
        let marker = self.access.marker_for(slot);
        let epoch = self.board.epoch();
        let executor = cx.background_executor().clone();
        cx.spawn_in(w, async move |view, cx| {
            let mut keep = recovering;
            let mut occupied = false;
            let result: Checked<Connection> = async {
                if !save.ok_or(StorageError::Save)?.await.unwrap_or(false) {
                    return Err(StorageError::Save.into());
                }
                let opener = device.clone();
                let (session, exists, marked) = executor
                    .spawn(async move {
                        let marker = marker.map_err(|_| Error::Storage)?;
                        let pending = marker.pending().map_err(|_| Error::Storage)?;
                        let (session, exists) = opener.open(&id)?;
                        // The previous process can exit after it saves the new
                        // registry but before it removes its disconnect marker.
                        // Check for an empty entry under the slot lease first.
                        if pending && !exists {
                            marker.finish().map_err(|_| Error::Storage)?;
                        }
                        Ok((session, exists, pending))
                    })
                    .await
                    .map_err(|error| {
                        // An unreadable entry (for example another client ID)
                        // is not an empty slot. Never replace it on the next try.
                        occupied = !recovering;
                        Failure::OAuth(error)
                    })?;
                if exists && (marked || !recovering) {
                    occupied = true;
                    keep = false;
                    return Err(Failure::OAuth(Error::Storage));
                }
                if !exists {
                    keep = false;
                    if recovering {
                        return Err(Failure::OAuth(Error::Cancelled));
                    }
                    let active = view
                        .update(cx, |v, _| {
                            v.board.epoch() == epoch && v.access.workspaces.open
                        })
                        .unwrap_or(false);
                    if !active {
                        return Err(Failure::OAuth(Error::Cancelled));
                    }
                    let source = session.clone();
                    let authorizer = device.clone();
                    let auth = executor
                        .spawn(async move {
                            authorizer.authorize(source, None, GrantRequest::InitialEdit)
                        })
                        .await
                        .map_err(Failure::OAuth)?;
                    let waiting = view
                        .update_in(cx, |v, w, cx| {
                            if v.board.epoch() != epoch || !v.access.workspaces.open {
                                (auth.cancel)();
                                return false;
                            }
                            v.access.workspaces.cancel = Some(auth.cancel);
                            w.focus(&v.access.workspaces.close, cx);
                            cx.notify();
                            true
                        })
                        .unwrap_or(false);
                    if !waiting {
                        return Err(Failure::OAuth(Error::Cancelled));
                    }
                    executor.spawn(auth.finish).await.map_err(Failure::OAuth)?;
                }
                keep = true;
                let active = view
                    .update(cx, |v, cx| {
                        v.access.workspaces.cancel = None;
                        cx.notify();
                        v.board.epoch() == epoch && v.access.workspaces.open
                    })
                    .unwrap_or(false);
                if !active {
                    return Err(Failure::OAuth(Error::Cancelled));
                }
                let c = executor
                    .spawn(async move {
                        let c = verify(&device, session.clone())?;
                        let who = &c.identity;
                        if known
                            .values()
                            .any(|(org, user)| org == &who.workspace.id && user == &who.viewer.id)
                        {
                            // A duplicate may be backed by the same remote grant.
                            // Delete only this new local entry.
                            #[cfg(not(test))]
                            session.disconnect().map_err(Failure::OAuth)?;
                            #[cfg(test)]
                            device
                                .remove_session(Some(session))
                                .map_err(Failure::OAuth)?;
                            return Err(Failure::OAuth(Error::AlreadyConnected));
                        }
                        Ok(c)
                    })
                    .await;
                if matches!(c, Err(Failure::OAuth(Error::AlreadyConnected))) {
                    keep = false;
                }
                c
            }
            .await;
            let _ = view.update_in(cx, |v, w, cx| {
                let spaces = &mut v.access.workspaces;
                if occupied {
                    spaces.occupied.insert(slot);
                }
                spaces.busy = false;
                spaces.cancel = None;
                spaces.adding = false;
                v.access.browser.scope_details = false;
                match result {
                    Ok(c) if v.board.epoch() == epoch && spaces.open => {
                        v.local.prefs.pending_slot = None;
                        v.activate_workspace(slot, c, w, cx);
                    }
                    Ok(_) => {}
                    Err(e) => {
                        spaces.error = Some(e);
                        if spaces.open {
                            w.focus(&spaces.add, cx);
                        }
                        if !keep {
                            v.local.prefs.pending_slot = None;
                            v.persist(cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
