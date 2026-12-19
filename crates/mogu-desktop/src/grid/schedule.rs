//! The unscheduled queue belongs to the connection, not the selected day.
use super::*;
use crate::access::explanation;
use crate::connection::Failure;
use gpui_kit::component::input::{Input, InputEvent as FieldEvent, InputState};
use mogu_core::{Board, LoadError, UndatedIssue, board::identifier_key};
use mogu_linear::{EditError, LinearClient};
use std::sync::{Arc, Weak};

mod list;
pub(super) use list::DragIssue;
mod notice;
#[cfg(test)]
mod tests;

#[derive(Default)]
enum Load {
    #[default]
    Idle,
    Reading(Arc<()>),
    Ready,
    Error(LoadError),
}

#[derive(Default)]
pub(crate) struct Schedule {
    epoch: u64,
    client: Option<Weak<LinearClient>>,
    load: Load,
    rows: Vec<UndatedIssue>,
    matched: Option<list::Matches>,
    search: Option<Entity<InputState>>,
    english: bool,
    scroll: UniformListScrollHandle,
    buttons: HashMap<String, FocusHandle>,
    focused: Option<(usize, Pixels)>,
    saving: bool,
    undo: Option<Issue>,
    feedback: Option<Result<(), EditError>>,
    demo: Vec<Issue>,
}

enum Change {
    Assign(UndatedIssue, Date),
    Clear(Issue),
}

enum Saved {
    Assigned(Issue),
    Cleared(UndatedIssue),
}

impl Schedule {
    pub(crate) fn rows(&self) -> &[UndatedIssue] {
        &self.rows
    }

    pub(crate) fn demo_assigned(&self, board: &Board) -> &[Issue] {
        if self.epoch == board.epoch() {
            &self.demo
        } else {
            &[]
        }
    }

    pub(crate) fn invalidate(&mut self) {
        // Keep refresh requests made during a write. sync_schedule waits
        // until the server replies before starting the next read.
        self.load = Load::Idle;
    }

    fn matches(&self, epoch: u64, client: Option<&Arc<LinearClient>>) -> bool {
        self.epoch == epoch
            && match (&self.client, client) {
                (Some(saved), Some(current)) => std::ptr::eq(saved.as_ptr(), Arc::as_ptr(current)),
                (None, None) => true,
                _ => false,
            }
    }

    pub(in crate::grid) fn has_focus(&self, w: &Window, cx: &App) -> bool {
        self.search
            .as_ref()
            .is_some_and(|input| input.focus_handle(cx).is_focused(w))
            || self.buttons.values().any(|f| f.is_focused(w))
    }

    fn retain_buttons(&mut self) {
        let ids: HashSet<_> = self.rows.iter().map(|i| i.id.as_str()).collect();
        self.buttons.retain(|id, _| ids.contains(id.as_str()));
    }
}

impl MonthView {
    fn queue_visible(&self) -> bool {
        self.access.connected()
            && self.board.identity().is_some()
            && self.grid.panel.as_ref().is_some_and(|p| p.detail.is_none())
            && !self.grid.split.collapsed
    }

    pub(crate) fn sync_schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let epoch = self.board.epoch();
        if !self.schedule.matches(epoch, self.access.client.as_ref()) {
            self.schedule = Schedule {
                epoch,
                client: self.access.client.as_ref().map(Arc::downgrade),
                ..Default::default()
            };
        }
        // Reopen with a fresh read, but do not reload while switching dates or
        // inspecting an issue from the same panel.
        if self.grid.panel.is_none() {
            self.schedule.load = Load::Idle;
        }
        if !self.queue_visible() {
            return;
        }
        let english = is_english(&locale());
        let label = tr("이슈 검색", "Search issues");
        if let Some(input) = &self.schedule.search {
            if self.schedule.english != english {
                input.update(cx, |s, cx| s.set_placeholder(label, window, cx));
            }
        } else {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(label));
            cx.subscribe(&input, |view, _, event: &FieldEvent, cx| {
                if matches!(event, FieldEvent::Change) {
                    view.schedule.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
            })
            .detach();
            self.schedule.search = Some(input);
        }
        self.schedule.english = english;
        if !matches!(self.schedule.load, Load::Idle) || self.schedule.saving {
            return;
        }
        if self.demo {
            self.schedule.matched = None;
            self.schedule.rows = demo::undated()
                .into_iter()
                .filter(|i| !self.schedule.demo.iter().any(|d| d.id == i.id))
                .collect();
            self.schedule.load = Load::Ready;
            return;
        }
        let Some(client) = self.access.client.clone() else {
            return;
        };
        let request = Arc::new(());
        let active = Arc::downgrade(&request);
        self.schedule.load = Load::Reading(request);
        let pending = cx.background_spawn(async move {
            let result = client.undated_while(|| active.strong_count() > 0);
            (result, active)
        });
        cx.spawn_in(window, async move |view, cx| {
            let (result, active) = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                let Load::Reading(request) = &view.schedule.load else {
                    return;
                };
                if !std::ptr::eq(Arc::as_ptr(request), active.as_ptr())
                    || !view
                        .schedule
                        .matches(view.board.epoch(), view.access.client.as_ref())
                {
                    return;
                }
                if view.access.changing_grant() {
                    view.schedule.load = Load::Idle;
                    return;
                }
                if matches!(result, Err(LoadError::Unauthorized)) {
                    view.expire_connection(LoadError::Unauthorized, window, cx);
                    return;
                }
                view.schedule.matched = None;
                view.schedule.load = match result {
                    Ok(Some(rows)) => {
                        view.schedule.rows = rows;
                        Load::Ready
                    }
                    Ok(None) => Load::Idle,
                    Err(err) => {
                        view.schedule.rows.clear();
                        Load::Error(err)
                    }
                };
                view.schedule.retain_buttons();
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn searching_with_ime(&self, window: &Window, cx: &App) -> bool {
        self.schedule
            .search
            .as_ref()
            .is_some_and(|s| s.focus_handle(cx).is_focused(window) && s.read(cx).is_composing())
    }

    fn can_schedule(&self) -> bool {
        self.demo
            || self
                .access
                .client
                .as_ref()
                .is_some_and(|client| client.can_edit())
    }

    pub(super) fn assign(
        &mut self,
        id: &str,
        day: Date,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.queue_visible()
            || !self.calendar.month.range().contains(day)
            || !matches!(self.schedule.load, Load::Ready)
        {
            return;
        }
        let Some(row) = self
            .schedule
            .rows
            .iter()
            .find(|i| i.id == id && self.board.filters().matches(i))
        else {
            return;
        };
        self.save_due(Change::Assign(row.clone(), day), window, cx);
    }

    pub(super) fn undo_due(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.has_active_drag()
            && let Some(issue) = self.schedule.undo.clone()
        {
            window.focus(&self.refresh_focus, cx);
            self.save_due(Change::Clear(issue), window, cx);
        }
    }

    fn save_due(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        let epoch = self.board.epoch();
        if self.schedule.saving
            || !self.access.connected()
            || self.board.identity().is_none()
            || !self.schedule.matches(epoch, self.access.client.as_ref())
        {
            return;
        }
        if !self.can_schedule() {
            self.request_edit_access(window, cx);
            return;
        }
        self.schedule.saving = true;
        let undoing = matches!(change, Change::Clear(_));
        if self.demo {
            let result = match change {
                Change::Assign(row, date) => {
                    let item = demo::dated(row, date);
                    self.schedule.demo.push(item.clone());
                    Saved::Assigned(item)
                }
                Change::Clear(row) => {
                    self.schedule.demo.retain(|i| i.id != row.id);
                    Saved::Cleared(demo::dated(row, ()))
                }
            };
            self.saved_due(Ok(result), undoing, window, cx);
            return;
        }
        let client = self.access.client.clone().expect("editable connection");
        let owner = Arc::downgrade(&client);
        let pending = cx.background_spawn(async move {
            match change {
                Change::Assign(row, date) => {
                    client.assign_due_date(&row, date).map(Saved::Assigned)
                }
                Change::Clear(row) => client.clear_due_date(&row).map(Saved::Cleared),
            }
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if view.board.epoch() == epoch
                    && view.schedule.epoch == epoch
                    && view
                        .access
                        .client
                        .as_ref()
                        .is_some_and(|c| std::ptr::eq(Arc::as_ptr(c), owner.as_ptr()))
                    && view.schedule.matches(epoch, view.access.client.as_ref())
                    && view.schedule.saving
                {
                    view.saved_due(result, undoing, window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn saved_due(
        &mut self,
        result: Result<Saved, EditError>,
        undoing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.access.changing_grant() {
            self.schedule.saving = false;
            self.schedule.invalidate();
            return;
        }
        if matches!(result, Err(EditError::Rejected(LoadError::Unauthorized))) {
            self.expire_connection(LoadError::Unauthorized, window, cx);
            return;
        }
        let visible = self.queue_visible();
        let s = &mut self.schedule;
        s.saving = false;
        s.matched = None;
        // Invalidate a refresh that raced Undo. Its pages may predate the write.
        if matches!(s.load, Load::Reading(_)) {
            s.invalidate();
        }
        let refresh = !matches!(result, Err(EditError::Rejected(_)));
        s.feedback = Some(match result {
            Ok(Saved::Assigned(issue)) => {
                self.board
                    .reconcile_due_date(&issue.id, Some(issue.clone()));
                s.rows.retain(|i| i.id != issue.id);
                if s.buttons
                    .remove(&issue.id)
                    .is_some_and(|h| h.is_focused(window))
                    && visible
                    && let Some(search) = &s.search
                {
                    window.focus(&search.focus_handle(cx), cx);
                }
                s.undo = Some(issue);
                Ok(())
            }
            Ok(Saved::Cleared(item)) => {
                self.board.reconcile_due_date(&item.id, None);
                s.rows.retain(|i| i.id != item.id);
                s.rows.push(item);
                s.rows
                    .sort_unstable_by(|a, b| identifier_key(a).cmp(&identifier_key(b)));
                s.undo = None;
                Ok(())
            }
            Err(err) => {
                if refresh {
                    s.invalidate();
                    if undoing {
                        s.undo = None;
                    }
                }
                Err(err)
            }
        });
        if refresh {
            self.grid_changed(window, cx);
            self.refresh(window, cx);
        }
        cx.notify();
    }
}
