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
    undo: bool,
}

enum Feedback {
    LoadingFailed(LoadError),
    MissingCurrent,
    Saving(Arc<WorkflowState>),
    Saved(Box<Change>),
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

    fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.grid.panel {
            panel.transition.picker = None;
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
        if self.grid.pending_states.contains_key(&issue.id)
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
        if self.grid.pending_states.contains_key(&change.expected.id)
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
        let Some(previous) = current.state_id.clone().filter(|id| !id.trim().is_empty()) else {
            return;
        };
        if previous == change.target.id {
            return;
        }
        let epoch = self.board.epoch();
        let token = Arc::new(change.target.clone());
        self.grid
            .pending_states
            .insert(change.expected.id.clone(), token.clone());
        panel.transition.feedback = Some(Feedback::Saving(token.clone()));
        window.focus(&self.grid.handle("panel-state", cx), cx);
        cx.notify();
        let pending = cx.background_spawn(async move {
            (
                client.change_state(&change.expected, &change.target.id),
                change,
            )
        });
        cx.spawn_in(window, async move |view, cx| {
            let (result, change) = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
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
                cx.notify();
                // A submitted write can finish after navigation. Re-read the current
                // range, but attach feedback only to the initiating panel.
                let refresh = !matches!(result, Err(EditError::Rejected(_)));
                if let Some(panel) = &mut view.grid.panel
                    && panel.detail.as_ref() == Some(&change.expected.id)
                    && matches!(&panel.transition.feedback,
                        Some(Feedback::Saving(active)) if Arc::ptr_eq(active, &token))
                {
                    panel.transition.feedback = Some(match result {
                        Ok(issue) => Feedback::Saved(Box::new(Change {
                            expected: issue,
                            target: WorkflowState {
                                id: previous,
                                name: change.expected.state,
                                color: change.expected.state_color,
                            },
                            undo: !change.undo,
                        })),
                        Err(EditError::Rejected(error)) => {
                            Feedback::Failed(error, Box::new(change))
                        }
                        Err(error) => Feedback::Reconcile(error),
                    });
                }
                if refresh {
                    view.refresh(window, cx);
                }
            });
        })
        .detach();
    }
}
