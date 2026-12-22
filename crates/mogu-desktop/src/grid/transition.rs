use super::*;
use mogu_core::{LoadError, WorkflowState};
use mogu_linear::EditError;
use std::sync::Arc;

mod render;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Transition {
    picker: Option<Picker>,
    saving: Option<Arc<WorkflowState>>,
    feedback: Option<Feedback>,
}

struct Picker {
    token: Arc<()>,
    expected: Issue,
    rows: Vec<(WorkflowState, FocusHandle)>,
    scroll: ScrollHandle,
}

#[derive(Clone)]
struct Change {
    expected: Issue,
    target: WorkflowState,
}

enum Feedback {
    LoadingFailed(LoadError),
    MissingCurrent,
    Failed(LoadError, Box<Change>),
    Reconcile(EditError),
}

fn same_state(a: &Issue, b: &Issue) -> bool {
    a.id == b.id && a.team.id == b.team.id && a.state_id == b.state_id
}

impl MonthView {
    pub(super) fn sync_picker_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &self.grid.panel else {
            return;
        };
        let Some(issue) = panel
            .detail
            .as_deref()
            .and_then(|id| self.board.visible_issue(id))
        else {
            return;
        };
        let trigger = self
            .grid
            .focus
            .get("panel-state")
            .is_some_and(|h| h.is_focused(window));
        let action = self
            .grid
            .focus
            .get("panel-action")
            .is_some_and(|h| h.is_focused(window));
        let missing = issue
            .state_id
            .as_deref()
            .is_none_or(|id| id.trim().is_empty());
        if let Some(menu) = &panel.transition.picker {
            let focused = if menu.rows.is_empty() {
                trigger
            } else {
                menu.rows.iter().any(|(_, h)| h.is_focused(window))
            };
            if !same_state(issue, &menu.expected) || !focused {
                self.close_picker(window, cx);
                if missing {
                    self.focus_panel(window, cx)
                }
            }
        } else if missing && (trigger || action) {
            self.focus_panel(window, cx);
        }
    }

    pub(crate) fn dismiss_state_menu(&mut self) {
        if let Some(panel) = &mut self.grid.panel {
            panel.transition.picker = None;
        }
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid.panel.is_some() {
            self.dismiss_state_menu();
            window.focus(&self.grid.handle("panel-state", cx), cx);
            cx.notify();
        }
    }

    pub(super) fn state_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self
            .grid
            .panel
            .as_ref()
            .and_then(|p| p.transition.picker.as_ref())
        else {
            return;
        };
        let stroke = &event.keystroke;
        if event.prefer_character_input || stroke.modifiers.modified() {
            cx.stop_propagation();
            return;
        }
        let n = menu.rows.len();
        let current = menu
            .rows
            .iter()
            .position(|(_, h)| h.is_focused(window))
            .unwrap_or(0);
        let next = match stroke.key.as_str() {
            "escape" | "tab" => {
                self.close_picker(window, cx);
                cx.stop_propagation();
                return;
            }
            _ if n == 0 => {
                cx.stop_propagation();
                return;
            }
            "up" => (current + n - 1) % n,
            "down" => (current + 1) % n,
            "home" => 0,
            "end" => n - 1,
            _ => return,
        };
        menu.scroll.scroll_to_item(next);
        window.focus(&menu.rows[next].1, cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn open_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.access.client.clone().filter(|c| c.can_edit()) else {
            self.request_edit_access(window, cx);
            return;
        };
        let Some(panel) = &mut self.grid.panel else {
            return;
        };
        if panel.transition.picker.is_some() {
            self.close_picker(window, cx);
            return;
        }
        let Some(issue) = panel
            .detail
            .as_deref()
            .and_then(|id| self.board.visible_issue(id))
        else {
            return;
        };
        if self.schedule.saving_date(&issue.id)
            || self.grid.pending_states.contains_key(&issue.id)
            || issue
                .state_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
        {
            return;
        }
        let epoch = self.board.epoch();
        let token = Arc::new(());
        let team = issue.team.id.clone();
        panel.transition.picker = Some(Picker {
            expected: issue.clone(),
            token: token.clone(),
            rows: vec![],
            scroll: ScrollHandle::new(),
        });
        window.focus(&self.grid.handle("panel-state", cx), cx);
        cx.notify();
        let pending = cx.background_spawn(async move { client.states(&team) });
        cx.spawn_in(window, async move |view, cx| {
            let result = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                let Some(panel) = &mut view.grid.panel else {
                    return;
                };
                let Some(menu) = &mut panel.transition.picker else {
                    return;
                };
                if epoch != view.board.epoch()
                    || !Arc::ptr_eq(&token, &menu.token)
                    || panel.detail.as_ref() != Some(&menu.expected.id)
                {
                    return;
                }
                match result {
                    Ok(states) => {
                        let Some(index) = states
                            .iter()
                            .position(|s| Some(&s.id) == menu.expected.state_id.as_ref())
                        else {
                            panel.transition.feedback = Some(Feedback::MissingCurrent);
                            view.close_picker(window, cx);
                            return;
                        };
                        if matches!(
                            panel.transition.feedback,
                            Some(Feedback::MissingCurrent | Feedback::LoadingFailed(_))
                        ) {
                            panel.transition.feedback = None;
                        }
                        menu.rows = states.into_iter().map(|s| (s, cx.focus_handle())).collect();
                        menu.scroll.scroll_to_item(index);
                        window.focus(&menu.rows[index].1, cx);
                    }
                    Err(error) => {
                        panel.transition.feedback = Some(Feedback::LoadingFailed(error));
                        view.close_picker(window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_state(&mut self, change: Change, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.access.client.clone().filter(|c| c.can_edit()) else {
            self.request_edit_access(window, cx);
            return;
        };
        let Some(panel) = &mut self.grid.panel else {
            return;
        };
        if self.schedule.saving_date(&change.expected.id)
            || self.grid.pending_states.contains_key(&change.expected.id)
            || panel.detail.as_ref() != Some(&change.expected.id)
        {
            return;
        }
        let Some(current) = self.board.visible_issue(&change.expected.id) else {
            return;
        };
        if !same_state(current, &change.expected) {
            panel.transition.feedback = Some(Feedback::Reconcile(EditError::Conflict));
            self.refresh(window, cx);
            return;
        }
        let Some(previous) = current.state_id.as_ref().filter(|id| !id.trim().is_empty()) else {
            return;
        };
        if previous == &change.target.id {
            return;
        }
        let epoch = self.board.epoch();
        let token = Arc::new(change.target.clone());
        self.grid
            .pending_states
            .insert(change.expected.id.clone(), token.clone());
        panel.transition.feedback = None;
        panel.transition.saving = Some(token.clone());
        window.focus(&self.grid.handle("panel-state", cx), cx);
        cx.notify();
        let pending = cx.background_spawn(async move {
            (
                client.change_state(&change.expected, &change.target.id),
                change,
            )
        });
        let hold = self.updates.defer_restart();
        cx.spawn_in(window, async move |view, cx| {
            let (result, change) = pending.await;
            drop(hold);
            let _ = view.update_in(cx, |view, window, cx| {
                cx.notify();
                if epoch != view.board.epoch()
                    || !view
                        .grid
                        .pending_states
                        .get(&change.expected.id)
                        .is_some_and(|active| Arc::ptr_eq(active, &token))
                {
                    return;
                }
                view.grid.pending_states.remove(&change.expected.id);
                // A submitted write can finish after navigation. Re-read the current
                // range, but attach feedback only to the initiating panel.
                let refresh = !matches!(result, Err(EditError::Rejected(_)));
                if let Some(panel) = &mut view.grid.panel
                    && panel.detail.as_ref() == Some(&change.expected.id)
                    && panel
                        .transition
                        .saving
                        .as_ref()
                        .is_some_and(|active| Arc::ptr_eq(active, &token))
                {
                    panel.transition.saving = None;
                    panel.transition.feedback = match &result {
                        Ok(_) => None,
                        Err(EditError::Rejected(error)) => {
                            Some(Feedback::Failed(*error, Box::new(change)))
                        }
                        Err(error) => Some(Feedback::Reconcile(*error)),
                    };
                }
                if let Ok(issue) = result {
                    view.board.reconcile_state(issue);
                    view.grid_changed(window, cx);
                }
                if refresh {
                    view.refresh(window, cx);
                }
            });
        })
        .detach();
    }
}
