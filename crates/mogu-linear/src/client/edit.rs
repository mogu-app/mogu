//! Team-specific choices and explicit writes. No mutation is replayed here.
use super::*;
use mogu_core::{CreateIssue, TeamOptions, WorkflowState, workflow_color};

const TEAMS: &str = r#"query Teams($after: String) {
  viewer { id } organization { id }
  teams(first: 50, after: $after, includeArchived: false) {
    nodes { id name } pageInfo { hasNextPage endCursor }
  }
}"#;
const STATES: &str = r#"query States($team: String!, $after: String) {
  viewer { id } organization { id }
  team(id: $team) { id name
    states(first: 50, after: $after, includeArchived: false) {
      nodes { id name color type position } pageInfo { hasNextPage endCursor }
    }
  }
}"#;
const MEMBERS: &str = r#"query Members($team: String!, $after: String) {
  viewer { id } organization { id }
  team(id: $team) { id name
    members(first: 50, after: $after, includeDisabled: false) {
      nodes { id name } pageInfo { hasNextPage endCursor }
    }
  }
}"#;
const PROJECTS: &str = r#"query Projects($team: String!, $after: String) {
  viewer { id } organization { id }
  team(id: $team) { id name
    projects(first: 50, after: $after, includeArchived: false) {
      nodes { id name } pageInfo { hasNextPage endCursor }
    }
  }
}"#;
const CURRENT: &str = r#"query CurrentState($id: String!) {
  viewer { id } organization { id }
  issue(id: $id) { id state { id } team { id } }
}"#;
const CURRENT_DUE_DATE: &str = r#"query CurrentDueDate($id: String!) {
  viewer { id } organization { id }
  issue(id: $id) { id team { id } dueDate }
}"#;
const CHANGE_DUE_DATE: &str = issue_operation!(
    r#"mutation ChangeDueDate($id: String!, $input: IssueUpdateInput!) {
  issueUpdate(id: $id, input: $input) {
    success
    issue { ...IssueFields }
  }
}"#
);
const CREATE: &str = issue_operation!(
    r#"mutation CreateIssue($input: IssueCreateInput!) {
  issueCreate(input: $input) {
    success
    issue { ...IssueFields }
  }
}"#
);
const UPDATE: &str = issue_operation!(
    r#"mutation ChangeState($id: String!, $state: String!) {
  issueUpdate(id: $id, input: { stateId: $state }) {
    success
    issue { ...IssueFields }
  }
}"#
);

/// Only a failure before submission or an explicit rejection is safe to retry.
/// An uncertain result must be reconciled with a fresh read first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    Rejected(LoadError),
    Conflict,
    Unconfirmed,
}

impl From<LoadError> for EditError {
    fn from(error: LoadError) -> Self {
        Self::Rejected(error)
    }
}

impl LinearClient {
    fn edit_account(&self) -> Result<&Identity, LoadError> {
        if !self.can_edit() {
            return Err(LoadError::Forbidden);
        }
        self.account.get().ok_or(Unauthorized)
    }

    /// Fetch each connection independently. Cursors must never be shared
    /// between teams or between lists with different page lengths.
    fn choices<T>(
        &self,
        query: &'static str,
        field: &str,
        team: Option<&str>,
        mut parse: impl FnMut(&Value) -> Result<T, LoadError>,
    ) -> Result<Vec<T>, LoadError> {
        let account = self.edit_account()?;
        let mut after: Option<String> = None;
        let mut cursors = HashSet::new();
        let mut rows = BTreeMap::new();
        loop {
            let mut variables = json!({"after":after});
            if let Some(team) = team {
                variables["team"] = json!(team);
            }
            let data = self.execute(query, variables)?;
            check_account(&data, account)?;
            let owner = if let Some(team) = team {
                if required(&data["team"], "id")? != team {
                    return Err(InvalidResponse);
                }
                &data["team"]
            } else {
                &data
            };
            let list = &owner[field];
            let nodes = list["nodes"].as_array().ok_or(InvalidResponse)?;
            for node in nodes {
                rows.insert(required(node, "id")?.to_owned(), parse(node)?);
            }
            let info = &list["pageInfo"];
            if !info["hasNextPage"].as_bool().ok_or(InvalidResponse)? {
                return Ok(rows.into_values().collect());
            }
            let next = required(info, "endCursor")?.to_owned();
            if nodes.is_empty() || !cursors.insert(next.clone()) {
                return Err(InvalidResponse);
            }
            after = Some(next);
        }
    }

    fn named_choices(
        &self,
        query: &'static str,
        field: &str,
        team: Option<&str>,
    ) -> Result<Vec<Named>, LoadError> {
        let mut items = self.choices(query, field, team, named)?;
        items.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(items)
    }

    /// Call identity() after authentication and before requesting edit options.
    pub fn teams(&self) -> Result<Vec<Named>, LoadError> {
        self.named_choices(TEAMS, "teams", None)
    }

    pub fn states(&self, team_id: &str) -> Result<Vec<WorkflowState>, LoadError> {
        if team_id.trim().is_empty() {
            return Err(InvalidResponse);
        }
        let items = self.choices(STATES, "states", Some(team_id), |row| {
            let state = named(row)?;
            // Linear's position is local to a type, not the whole workflow.
            let group = match required(row, "type")? {
                "triage" => 0,
                "backlog" => 1,
                "unstarted" => 2,
                "started" => 3,
                "completed" => 4,
                "canceled" => 5,
                // This reserved type requires an existing duplicate relation.
                "duplicate" => return Ok(None),
                _ => 7,
            };
            let position = row["position"].as_f64().ok_or(InvalidResponse)?;
            Ok(Some((
                group,
                position,
                WorkflowState {
                    id: state.id,
                    name: state.name,
                    color: row["color"].as_str().and_then(workflow_color),
                },
            )))
        })?;
        let mut items: Vec<_> = items.into_iter().flatten().collect();
        items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        Ok(items.into_iter().map(|(_, _, state)| state).collect())
    }

    pub fn team_options(&self, team: &Named) -> Result<TeamOptions, LoadError> {
        Ok(TeamOptions {
            team: team.clone(),
            states: self.states(&team.id)?,
            members: self.named_choices(MEMBERS, "members", Some(&team.id))?,
            projects: self.named_choices(PROJECTS, "projects", Some(&team.id))?,
        })
    }

    fn current_issue<D>(
        &self,
        query: &'static str,
        expected: &Issue<D>,
    ) -> Result<Value, EditError> {
        let account = self.edit_account()?;
        if expected.id.trim().is_empty() || expected.team.id.trim().is_empty() {
            return Err(InvalidResponse.into());
        }
        let mut data = self.execute(query, json!({"id":expected.id}))?;
        check_account(&data, account)?;
        let current = data["issue"].take();
        if required(&current, "id")? != expected.id
            || required(&current["team"], "id")? != expected.team.id
        {
            return Err(EditError::Conflict);
        }
        Ok(current)
    }

    fn submit<D>(
        &self,
        query: &'static str,
        variables: Value,
        field: &str,
        parse: impl FnOnce(&Value) -> Result<Option<Issue<D>>, LoadError>,
    ) -> Result<Issue<D>, EditError> {
        self.edit_account()?;
        let data = self.execute(query, variables).map_err(|err| match err {
            LoadError::Network | InvalidResponse => EditError::Unconfirmed,
            other => EditError::Rejected(other),
        })?;
        let result = &data[field];
        if result["success"] != true {
            return Err(EditError::Unconfirmed);
        }
        parse(&result["issue"])
            .ok()
            .flatten()
            .ok_or(EditError::Unconfirmed)
    }

    pub fn create_issue(
        &self,
        draft: &CreateIssue,
        options: &TeamOptions,
    ) -> Result<Issue, EditError> {
        self.edit_account()?;
        let title = draft.title.trim();
        let due = draft.due_date.to_string();
        if title.is_empty()
            || draft.team_id.trim().is_empty()
            || due.len() != 10
            || draft.team_id != options.team.id
            || draft
                .state_id
                .as_ref()
                .is_some_and(|id| !options.states.iter().any(|s| &s.id == id))
            || draft
                .assignee_id
                .as_ref()
                .is_some_and(|id| !options.members.iter().any(|m| &m.id == id))
            || draft
                .project_id
                .as_ref()
                .is_some_and(|id| !options.projects.iter().any(|p| &p.id == id))
        {
            return Err(InvalidResponse.into());
        }
        let mut input = json!({
            "title":title, "teamId":draft.team_id, "dueDate":due,
            "assigneeId":draft.assignee_id, "projectId":draft.project_id
        });
        if let Some(id) = &draft.state_id {
            input["stateId"] = json!(id);
        }
        if let Some(text) = &draft.description {
            input["description"] = json!(text);
        }
        let created = self.submit(CREATE, json!({"input":input}), "issueCreate", dated)?;
        if created.team.id != draft.team_id || created.due_date != draft.due_date {
            return Err(EditError::Unconfirmed);
        }
        Ok(created)
    }

    /// Use the returned issue as the expected version when undoing a change.
    /// The API does not offer an atomic compare-and-swap on stateId.
    pub fn change_state(&self, expected: &Issue, target: &str) -> Result<Issue, EditError> {
        self.edit_account()?;
        let previous = expected.state_id.as_deref().ok_or(InvalidResponse)?;
        if target.trim().is_empty() || previous.trim().is_empty() || expected.id.trim().is_empty() {
            return Err(InvalidResponse.into());
        }
        if previous == target {
            return Ok(expected.clone());
        }
        if !self
            .states(&expected.team.id)?
            .iter()
            .any(|state| state.id == target)
        {
            return Err(EditError::Conflict);
        }
        let current = self.current_issue(CURRENT, expected)?;
        if required(&current["state"], "id")? != previous {
            return Err(EditError::Conflict);
        }
        let changed = self.submit(
            UPDATE,
            json!({"id":expected.id,"state":target}),
            "issueUpdate",
            dated,
        )?;
        if changed.id != expected.id
            || changed.team.id != expected.team.id
            || changed.state_id.as_deref() != Some(target)
        {
            return Err(EditError::Unconfirmed);
        }
        Ok(changed)
    }

    /// Assign an unscheduled issue only while the server still reports null.
    pub fn assign_due_date(&self, expected: &UndatedIssue, date: Date) -> Result<Issue, EditError> {
        self.set_due_date(expected, None, date)
    }

    /// Move a deadline in one write. To undo, pass the returned issue and the old date.
    pub fn move_due_date(&self, expected: &Issue, date: Date) -> Result<Issue, EditError> {
        if expected.due_date == date {
            self.edit_account()?;
            return Ok(expected.clone());
        }
        self.set_due_date(expected, Some(expected.due_date), date)
    }

    fn set_due_date<D>(
        &self,
        expected: &Issue<D>,
        previous: Option<Date>,
        date: Date,
    ) -> Result<Issue, EditError> {
        self.edit_account()?;
        let value = date.to_string();
        if value.len() != 10 {
            return Err(InvalidResponse.into());
        }
        let current = self.current_issue(CURRENT_DUE_DATE, expected)?;
        if due_date(&current)? != previous {
            return Err(EditError::Conflict);
        }
        let changed = self.submit(
            CHANGE_DUE_DATE,
            json!({"id":expected.id, "input":{"dueDate":value}}),
            "issueUpdate",
            dated,
        )?;
        if changed.id != expected.id
            || changed.team.id != expected.team.id
            || changed.due_date != date
        {
            return Err(EditError::Unconfirmed);
        }
        Ok(changed)
    }

    /// Undo only the date returned by the assignment. As with state changes,
    /// the server cannot atomically compare the old value and write the new one.
    pub fn clear_due_date(&self, expected: &Issue) -> Result<UndatedIssue, EditError> {
        let current = self.current_issue(CURRENT_DUE_DATE, expected)?;
        if due_date(&current)? != Some(expected.due_date) {
            return Err(EditError::Conflict);
        }
        let changed = self.submit(
            CHANGE_DUE_DATE,
            json!({"id":expected.id, "input":{"dueDate":null}}),
            "issueUpdate",
            undated,
        )?;
        if changed.id != expected.id || changed.team.id != expected.team.id {
            return Err(EditError::Unconfirmed);
        }
        Ok(changed)
    }
}
