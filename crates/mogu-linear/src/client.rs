use crate::parse_due_date;
use LoadError::{InvalidResponse, Unauthorized};
use mogu_calendar::{Date, DateRange};
use mogu_core::{Identity, Issue, LoadError, Named, UndatedIssue, board::identifier_key};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use zeroize::Zeroizing;

use crate::transport::{Transport, http};

// Calendar, unscheduled and mutation responses all use the same issue decoder.
macro_rules! issue_operation {
    ($operation:literal) => {
        concat!(
            $operation,
            r#"
fragment IssueFields on Issue {
  id identifier title dueDate url
  state { id name color }
  team { id name }
  assignee { id name }
  project { id name }
}"#
        )
    };
}

mod edit;
mod session;
pub use edit::EditError;

const IDENTITY: &str = "query Identity { viewer { id name } organization { id name } }";
const UNDATED: &str = issue_operation!(
    r#"query Undated($after: String) {
  viewer { id }
  organization { id }
  issues(first: 50, after: $after, includeArchived: false,
         filter: { dueDate: { null: true } }) {
    nodes { ...IssueFields }
    pageInfo { hasNextPage endCursor }
  }
}"#
);
const ISSUES: &str = issue_operation!(
    r#"query Calendar($first: TimelessDateOrDuration!, $last: TimelessDateOrDuration!, $after: String) {
  viewer { id }
  organization { id }
  issues(first: 50, after: $after, includeArchived: false,
         filter: { dueDate: { gte: $first, lte: $last } }) {
    nodes { ...IssueFields }
    pageInfo { hasNextPage endCursor }
  }
}"#
);

/// Use the actual grant returned by Linear, never the requested scope.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OAuthAccess {
    ReadOnly,
    Issues,
}

/// The account and grant are fixed even when a session rotates its tokens.
pub struct LinearClient {
    key: Zeroizing<String>,
    session: Option<session::Binding>,
    grant: Option<OAuthAccess>,
    disconnected: AtomicBool,
    account: OnceLock<Identity>,
    send: Transport,
}

impl LinearClient {
    /// Exercise serialization and response validation without exposing headers
    /// or constructing an HTTP agent in downstream integration tests.
    #[cfg(feature = "test-support")]
    pub fn offline(
        respond: impl Fn(Value) -> Result<Value, LoadError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            key: Zeroizing::new("fixture".into()),
            grant: None,
            session: None,
            disconnected: AtomicBool::new(false),
            account: OnceLock::new(),
            send: Box::new(move |request| {
                let payload =
                    serde_json::from_slice(request.body()).map_err(|_| InvalidResponse)?;
                let response = respond(payload)?;
                ureq::http::Response::builder()
                    .body(ureq::Body::builder().data(response.to_string()))
                    .map_err(|_| InvalidResponse)
            }),
        }
    }

    pub fn new(key: Zeroizing<String>) -> Self {
        Self {
            key,
            grant: None,
            session: None,
            disconnected: AtomicBool::new(false),
            account: OnceLock::new(),
            send: http(),
        }
    }

    pub fn oauth(token: Zeroizing<String>, access: OAuthAccess) -> Self {
        Self {
            grant: Some(access),
            ..Self::new(token)
        }
    }

    #[cfg(feature = "test-support")]
    pub fn offline_oauth(
        access: OAuthAccess,
        respond: impl Fn(Value) -> Result<Value, LoadError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            grant: Some(access),
            ..Self::offline(respond)
        }
    }

    pub fn can_edit(&self) -> bool {
        self.grant == Some(OAuthAccess::Issues) && !self.disconnected.load(Ordering::Acquire)
    }

    /// Invalidate every Arc to this session, including in-flight edit prechecks.
    /// Requests already submitted to the server cannot be recalled.
    pub fn disconnect(&self) {
        self.disconnected.store(true, Ordering::Release);
    }

    /// Verify the current account and pin its IDs for the life of this client.
    pub fn identity(&self) -> Result<Identity, LoadError> {
        let data = self.execute(IDENTITY, json!({}))?;
        let identity = Identity {
            viewer: named(&data["viewer"])?,
            workspace: named(&data["organization"])?,
        };
        let pinned = self.account.get_or_init(|| identity.clone());
        check_account(&data, pinned)?;
        Ok(identity)
    }

    /// Read all pages before returning any issues. Verifies identity on first use.
    /// The last record for each ID wins. Results are ordered by ID.
    pub fn issues(&self, range: DateRange) -> Result<Vec<Issue>, LoadError> {
        self.issues_while(range, || true)?.ok_or(InvalidResponse)
    }

    /// Return no snapshot and stop before the next request if superseded.
    pub fn issues_while(
        &self,
        range: DateRange,
        current: impl Fn() -> bool,
    ) -> Result<Option<Vec<Issue>>, LoadError> {
        let first = range.first.to_string();
        let last = range.last.to_string();
        if first.len() != 10 || last.len() != 10 || range.first > range.last {
            return Err(InvalidResponse);
        }
        self.issue_pages(
            ISSUES,
            json!({"first": first, "last": last}),
            current,
            |node| {
                let item = dated(node)?;
                if item.as_ref().is_some_and(|i| !range.contains(i.due_date)) {
                    return Err(InvalidResponse);
                }
                Ok(item)
            },
        )
    }

    /// Read the whole unscheduled list independently of the visible month.
    pub fn undated_while(
        &self,
        current: impl Fn() -> bool,
    ) -> Result<Option<Vec<UndatedIssue>>, LoadError> {
        let mut snapshot = self.issue_pages(UNDATED, json!({}), current, undated)?;
        if let Some(items) = &mut snapshot {
            items.sort_unstable_by(|a, b| identifier_key(a).cmp(&identifier_key(b)));
        }
        Ok(snapshot)
    }

    fn issue_pages<D>(
        &self,
        query: &'static str,
        mut variables: Value,
        current: impl Fn() -> bool,
        parse: impl Fn(&Value) -> Result<Option<Issue<D>>, LoadError>,
    ) -> Result<Option<Vec<Issue<D>>>, LoadError> {
        if self.account.get().is_none() {
            if !current() {
                return Ok(None);
            }
            self.identity()?;
        }
        let account = self.account.get().ok_or(Unauthorized)?;
        let mut cursors = HashSet::new();
        let mut issues = BTreeMap::new();
        variables["after"] = Value::Null;
        loop {
            if !current() {
                return Ok(None);
            }
            let data = self.execute(query, variables.clone())?;
            check_account(&data, account)?;
            let connection = &data["issues"];
            let nodes = connection["nodes"].as_array().ok_or(InvalidResponse)?;
            let page = &connection["pageInfo"];
            let more = page["hasNextPage"].as_bool().ok_or(InvalidResponse)?;
            let cursor = page.get("endCursor").ok_or(InvalidResponse)?;
            if !cursor.is_null() {
                let next = required(page, "endCursor")?;
                if !cursors.insert(next.to_owned()) {
                    return Err(InvalidResponse);
                }
                variables["after"] = json!(next);
            }
            if more && (cursor.is_null() || nodes.is_empty()) {
                return Err(InvalidResponse);
            }
            for node in nodes {
                if let Some(issue) = parse(node)? {
                    issues.insert(issue.id.clone(), issue);
                } else {
                    issues.remove(required(node, "id")?);
                }
            }
            if !more {
                return Ok(current().then(|| issues.into_values().collect()));
            }
        }
    }

    fn execute(&self, query: &'static str, variables: Value) -> Result<Value, LoadError> {
        if self.disconnected.load(Ordering::Acquire) {
            return Err(Unauthorized);
        }
        let read = query.trim_start().starts_with("query ");
        if !read && !self.can_edit() {
            return Err(LoadError::Forbidden);
        }
        let payload = json!({"query":query,"variables":variables});
        if let Some(binding) = &self.session {
            return binding.execute(self, payload, read);
        }
        let result =
            crate::transport::execute(&self.send, &self.key, self.grant.is_some(), payload);
        if self.disconnected.load(Ordering::Acquire) {
            return Err(if read {
                LoadError::Forbidden
            } else {
                InvalidResponse
            });
        }
        result
    }
}

fn required<'a>(object: &'a Value, key: &str) -> Result<&'a str, LoadError> {
    object[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or(InvalidResponse)
}

fn check_account(data: &Value, account: &Identity) -> Result<(), LoadError> {
    if required(&data["viewer"], "id")? != account.viewer.id
        || required(&data["organization"], "id")? != account.workspace.id
    {
        return Err(Unauthorized);
    }
    Ok(())
}

fn named(value: &Value) -> Result<Named, LoadError> {
    Ok(Named {
        id: required(value, "id")?.into(),
        name: required(value, "name")?.into(),
    })
}

// Nullable fields must still be present in a complete GraphQL response.
fn optional(node: &Value, key: &str) -> Result<Option<Named>, LoadError> {
    match node.get(key).ok_or(InvalidResponse)? {
        Value::Null => Ok(None),
        value => named(value).map(Some),
    }
}

fn due_date(node: &Value) -> Result<Option<Date>, LoadError> {
    match node.get("dueDate") {
        Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => parse_due_date(Some(raw)).map_err(|_| InvalidResponse),
        _ => Err(InvalidResponse),
    }
}

fn dated(node: &Value) -> Result<Option<Issue>, LoadError> {
    issue_fields(node, due_date(node)?)
}

fn undated(node: &Value) -> Result<Option<UndatedIssue>, LoadError> {
    issue_fields(node, due_date(node)?.is_none().then_some(()))
}

// Validate even records that have moved out of the requested list between pages.
fn issue_fields<D>(node: &Value, date: Option<D>) -> Result<Option<Issue<D>>, LoadError> {
    let id = required(node, "id")?;
    let identifier = required(node, "identifier")?;
    let title = required(node, "title")?;
    let state = required(&node["state"], "name")?;
    let team = named(&node["team"])?;
    let assignee = optional(node, "assignee")?;
    let project = optional(node, "project")?;
    let url = required(node, "url")?;
    if !url.starts_with("https://linear.app/") || url.contains(char::is_whitespace) {
        return Err(InvalidResponse);
    }
    Ok(date.map(|due_date| Issue {
        id: id.into(),
        identifier: identifier.into(),
        title: title.into(),
        due_date,
        state: state.into(),
        state_id: required(&node["state"], "id").ok().map(String::from),
        state_color: node["state"]["color"]
            .as_str()
            .and_then(mogu_core::workflow_color),
        team,
        assignee,
        project,
        url: url.into(),
    }))
}

#[cfg(test)]
mod tests;
