use super::*;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use mogu_core::{CreateIssue, LoadError, Named, TeamOptions};
use mogu_linear::{EditError, LinearClient};
use std::sync::{Arc, Weak};

#[cfg(test)]
mod tests;
mod ui;

#[derive(Default)]
pub(super) struct Composer {
    epoch: u64,
    client: Weak<LinearClient>,
    draft: Option<Draft>,
    notice: Option<String>,
}

#[cfg(target_os = "macos")]
impl Composer {
    pub(super) fn has_draft(&self) -> bool {
        self.draft.is_some()
    }
}

struct Draft {
    anchor: Point<Pixels>,
    opener: FocusHandle,
    backdrop: FocusHandle,
    focus: [FocusHandle; 8],
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    expanded: bool,
    date: Date,
    teams: Vec<Named>,
    team: Option<Named>,
    options: Option<Arc<TeamOptions>>,
    assignee: Option<String>,
    state: Option<String>,
    project: Option<String>,
    menu: Option<ui::Menu>,
    request: Arc<()>,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    LoadFailed(LoadError),
    Ready,
    MissingTitle,
    Sending,
    Rejected(LoadError),
    Unconfirmed,
    Expired,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Team,
    Assignee,
    State,
    Project,
}

impl Draft {
    fn composing(&self, cx: &App) -> bool {
        self.title.read(cx).is_composing() || self.description.read(cx).is_composing()
    }

    fn set_team(&mut self, team: Named) {
        self.team = Some(team);
        self.options = None;
        self.assignee = None;
        self.state = None;
        self.project = None;
    }

    fn locked(&self) -> bool {
        matches!(
            self.phase,
            Phase::Sending | Phase::Unconfirmed | Phase::Expired
        )
    }
}

impl MonthView {
    pub(super) fn sync_composer(&mut self) {
        // Losing a grant can invalidate this very client during a request.
        // A replacement client, even for the same account, owns a new draft.
        let client = self.access.client.as_ref();
        if self.compose.epoch != self.board.epoch()
            || !self.access.connected()
            || self.board.identity().is_none()
            || client.is_none_or(|c| !self.compose.client.ptr_eq(&Arc::downgrade(c)))
        {
            self.compose = Composer::default();
        } else if client.is_some_and(|c| !c.can_edit())
            && let Some(draft) = &mut self.compose.draft
        {
            draft.menu = None;
            draft.phase = Phase::Expired;
        }
    }

    fn editable_draft(&mut self, cx: &mut Context<Self>) -> Option<&mut Draft> {
        self.sync_composer();
        let draft = self.compose.draft.as_mut().filter(|d| !d.locked());
        if draft.is_none() {
            cx.notify();
        }
        draft
    }

    pub(super) fn open_composer(
        &mut self,
        date: Date,
        anchor: Point<Pixels>,
        opener: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.access.client.as_ref().map(Arc::downgrade) else {
            return;
        };
        let title =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("이슈 제목", "Issue title")));
        title.update(cx, |input, cx| input.focus(window, cx));
        self.compose = Composer {
            epoch: self.board.epoch(),
            client,
            notice: None,
            draft: Some(Draft {
                date,
                anchor,
                opener,
                title,
                description: cx.new(|cx| {
                    TextareaState::new(window, cx).placeholder(tr("설명 추가", "Add a description"))
                }),
                backdrop: cx.focus_handle(),
                focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
                expanded: false,
                teams: vec![],
                team: None,
                options: None,
                assignee: None,
                state: None,
                project: None,
                menu: None,
                request: Arc::new(()),
                phase: Phase::Loading,
            }),
        };
        self.load_choices(window, cx);
    }

    // Only the current draft's latest operation may update the form, even
    // when a team is selected again or a date is reopened in the same session.
    fn compose_request<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&LinearClient) -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(client) = self.access.client.clone() else {
            return;
        };
        let Some(draft) = &mut self.compose.draft else {
            return;
        };
        let epoch = self.compose.epoch;
        if self.board.epoch() != epoch || !client.can_edit() {
            self.sync_composer();
            cx.notify();
            return;
        }
        draft.request = Arc::new(());
        let request = draft.request.clone();
        let pending = cx.background_spawn(async move { work(&client) });
        cx.spawn_in(window, async move |view, cx| {
            let result = pending.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.sync_composer();
                if view.board.epoch() == epoch
                    && view.compose.draft.as_ref().is_some_and(|draft| {
                        Arc::ptr_eq(&request, &draft.request) && draft.phase != Phase::Expired
                    })
                {
                    finish(view, result, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn load_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.editable_draft(cx) else {
            return;
        };
        draft.phase = Phase::Loading;
        if let Some(team) = draft.team.clone() {
            self.compose_request(
                window,
                cx,
                move |client| client.team_options(&team),
                |view, result, _, _| {
                    let draft = view.compose.draft.as_mut().unwrap();
                    match result {
                        Ok(options) => {
                            if let Some(id) = view.board.identity().map(|i| &i.viewer.id)
                                && view.board.filters().is_mine(id)
                                && options.members.iter().any(|m| &m.id == id)
                            {
                                draft.assignee = Some(id.clone());
                            }
                            draft.options = Some(Arc::new(options));
                            draft.phase = Phase::Ready;
                        }
                        Err(e) => draft.phase = Phase::LoadFailed(e),
                    }
                },
            );
        } else {
            self.compose_request(window, cx, LinearClient::teams, |view, result, w, cx| {
                let draft = view.compose.draft.as_mut().unwrap();
                match result {
                    Ok(teams) => {
                        draft.teams = teams;
                        draft.phase = Phase::Ready;
                        if let [team] = draft.teams.as_slice() {
                            draft.set_team(team.clone());
                            view.load_choices(w, cx);
                        }
                    }
                    Err(e) => draft.phase = Phase::LoadFailed(e),
                }
            });
        }
    }

    fn close_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .compose
            .draft
            .as_ref()
            .is_some_and(|d| d.phase == Phase::Sending)
        {
            return;
        }
        if let Some(draft) = self.compose.draft.take() {
            window.focus(&draft.opener, cx);
            cx.notify();
        }
    }

    fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.editable_draft(cx) else {
            return;
        };
        if draft.composing(cx) || draft.menu.is_some() {
            return;
        }
        let Some(options) = draft.options.clone() else {
            return;
        };
        let title = draft.title.read(cx).value();
        if title.trim().is_empty() {
            draft.phase = Phase::MissingTitle;
            draft.title.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
            return;
        }
        let description = draft.description.read(cx).value();
        let input = CreateIssue {
            title: title.to_string(),
            team_id: options.team.id.clone(),
            due_date: draft.date,
            assignee_id: draft.assignee.clone(),
            state_id: draft.state.clone(),
            project_id: draft.project.clone(),
            description: (!description.trim().is_empty()).then(|| description.to_string()),
        };
        draft.phase = Phase::Sending;
        self.compose_request(
            window,
            cx,
            move |client| client.create_issue(&input, &options),
            |view, result, w, cx| match result {
                Ok(issue) => {
                    let message = if view.board.filters().matches(&issue) {
                        tr("이슈를 만들었습니다.", "Issue created.")
                    } else {
                        tr(
                            "이슈를 만들었습니다. 현재 필터에서는 보이지 않습니다.",
                            "Issue created. Hidden by current filters.",
                        )
                    };
                    view.compose.notice = Some(format!("{} · {message}", issue.identifier));
                    let draft = view.compose.draft.take().unwrap();
                    w.focus(&draft.opener, cx);
                    view.refresh(w, cx);
                }
                Err(error) => {
                    let draft = view.compose.draft.as_mut().unwrap();
                    draft.phase = match error {
                        EditError::Unconfirmed => Phase::Unconfirmed,
                        EditError::Rejected(e) => Phase::Rejected(e),
                        EditError::Conflict => Phase::Rejected(LoadError::InvalidResponse),
                    };
                }
            },
        );
    }
}
