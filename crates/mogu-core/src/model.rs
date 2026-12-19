//! Calendar values and explicit edit inputs. Credentials stay in the adapter.

use mogu_calendar::{Date, DateRange};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Identity {
    pub workspace: Named,
    pub viewer: Named,
}

/// The calendar requires a Date. Only the unscheduled list can omit it.
#[derive(Clone, PartialEq, Eq)]
pub struct Issue<D = Date> {
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub due_date: D,
    pub state: String,
    /// Name alone is enough for display, never for addressing a transition.
    pub state_id: Option<String>,
    pub state_color: Option<u32>,
    pub team: Named,
    pub assignee: Option<Named>,
    pub project: Option<Named>,
    pub url: String,
}

/// An explicitly null due date, distinct from a malformed calendar issue.
pub type UndatedIssue = Issue<()>;

/// A workflow belongs to a team. Names are user-defined and may repeat.
#[derive(Clone, PartialEq, Eq)]
pub struct WorkflowState {
    pub id: String,
    pub name: String,
    pub color: Option<u32>,
}

/// Normalize an opaque RGB swatch. Invalid colors should not hide the issue.
pub fn workflow_color(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

#[derive(Clone, PartialEq, Eq)]
pub struct TeamOptions {
    pub team: Named,
    pub states: Vec<WorkflowState>,
    pub members: Vec<Named>,
    pub projects: Vec<Named>,
}

/// A submitted draft. A missing state lets the team's default apply.
#[derive(Clone, PartialEq, Eq)]
pub struct CreateIssue {
    pub title: String,
    pub team_id: String,
    pub due_date: Date,
    pub assignee_id: Option<String>,
    pub state_id: Option<String>,
    pub project_id: Option<String>,
    pub description: Option<String>,
}

/// Empty sets mean unrestricted. A missing saved record is distinct from
/// a saved default value and starts with the viewer as sole assignee.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filters {
    pub teams: BTreeSet<String>,
    pub assignees: BTreeSet<String>,
    pub projects: BTreeSet<String>,
}

/// Every connection attempt and disconnect advances the epoch. Within it,
/// navigation and refresh each advance the generation, even for the same month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestKey {
    pub epoch: u64,
    pub generation: u64,
    pub range: DateRange,
}

/// Safe to hand to presentation code. Never include request or response text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadError {
    Unauthorized,
    Forbidden,
    Network,
    RateLimited { retry_after_seconds: Option<u64> },
    InvalidResponse,
}
