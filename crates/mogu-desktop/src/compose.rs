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

impl Composer {
    pub(super) fn has_draft(&self) -> bool {
        self.draft.is_some()
    }
}

struct Draft {
    anchor: Point<Pixels>,
    opener: FocusHandle,
    backdrop: FocusHandle,
    focus: [FocusHandle; 11],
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
    default_assignee: Option<String>,
    manual_assignee: bool,
    cleared: [bool; 4],
    resume_focus: Option<FocusHandle>,
    lookup: Lookup,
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

enum Lookup {
    Idle,
    Checking,
    Empty,
    Failed,
    Candidate(String),
}

impl Draft {
    fn changed(&self, cx: &App) -> bool {
        !self.title.read(cx).value().is_empty()
            || !self.description.read(cx).value().is_empty()
            || (self.teams.len() > 1 && self.team.is_some())
            || self.assignee != self.default_assignee
            || self.state.is_some()
            || self.project.is_some()
    }

    fn apply_options(&mut self, options: TeamOptions, default: Option<String>) {
        self.default_assignee = default;
        if self.manual_assignee
            && self
                .assignee
                .as_ref()
                .is_some_and(|id| !options.members.iter().any(|m| &m.id == id))
        {
            self.cleared[Field::Assignee as usize] = true;
            self.manual_assignee = false;
        }
        if !self.manual_assignee {
            self.assignee.clone_from(&self.default_assignee);
        }
        if self
            .state
            .as_ref()
            .is_some_and(|id| !options.states.iter().any(|s| &s.id == id))
        {
            self.state = None;
            self.cleared[Field::State as usize] = true;
        }
        if self
            .project
            .as_ref()
            .is_some_and(|id| !options.projects.iter().any(|p| &p.id == id))
        {
            self.project = None;
            self.cleared[Field::Project as usize] = true;
        }
        self.options = Some(Arc::new(options));
        self.phase = Phase::Ready;
    }

    fn composing(&self, cx: &App) -> bool {
        self.title.read(cx).is_composing() || self.description.read(cx).is_composing()
    }

    fn set_team(&mut self, team: Named) {
        self.team = Some(team);
        self.options = None;
        // Keep manual IDs until the new team's options can validate them.
        self.cleared.fill(false);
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
                default_assignee: None,
                manual_assignee: false,
                cleared: [false; 4],
                resume_focus: None,
                lookup: Lookup::Idle,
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
        let hold = self.updates.defer_restart();
        cx.spawn_in(window, async move |view, cx| {
            let result = pending.await;
            drop(hold);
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
                            let default = view
                                .board
                                .identity()
                                .map(|i| &i.viewer.id)
                                .filter(|id| {
                                    view.board.filters().is_mine(id)
                                        && options.members.iter().any(|m| &m.id == *id)
                                })
                                .cloned();
                            draft.apply_options(options, default);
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
        let Some(d) = &mut self.compose.draft else {
            return;
        };
        if d.phase == Phase::Sending || d.composing(cx) {
            return;
        }
        if d.menu.is_some() {
            self.choose(None, window, cx);
            return;
        }
        if let Some(focus) = d.resume_focus.take() {
            window.focus(&focus, cx);
            cx.notify();
            return;
        }
        if d.changed(cx) {
            d.resume_focus = Some(
                window
                    .focused(cx)
                    .unwrap_or_else(|| d.title.focus_handle(cx)),
            );
            window.focus(&d.focus[ui::KEEP], cx);
            cx.notify();
            return;
        }
        self.discard_composer(window, cx);
    }

    fn check_creation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_composer();
        let Some(d) = &mut self.compose.draft else {
            return;
        };
        if d.phase != Phase::Unconfirmed
            || matches!(d.lookup, Lookup::Checking)
            || d.resume_focus.is_some()
        {
            return;
        }
        let date = d.date;
        d.lookup = Lookup::Checking;
        self.compose_request(
            window,
            cx,
            move |client| {
                client.issues(mogu_calendar::DateRange {
                    first: date,
                    last: date,
                })
            },
            |view, result, _, cx| {
                let d = view.compose.draft.as_mut().unwrap();
                let title = d.title.read(cx).value();
                d.lookup = match result {
                    Err(_) => Lookup::Failed,
                    Ok(issues) => issues
                        .into_iter()
                        .find(|i| {
                            i.due_date == d.date
                                && i.title.trim() == title.trim()
                                && d.team.as_ref().is_some_and(|team| team.id == i.team.id)
                        })
                        .map_or(Lookup::Empty, |i| Lookup::Candidate(i.identifier)),
                };
            },
        );
    }

    fn discard_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = self.compose.draft.take() {
            window.focus(&draft.opener, cx);
            cx.notify();
        }
    }

    fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.editable_draft(cx) else {
            return;
        };
        if draft.composing(cx) || draft.menu.is_some() || draft.resume_focus.is_some() {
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
