//! Shared values for the read-only calendar. Credentials stay in the adapter.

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

/// Only issues with a calendar due date reach the display model.
#[derive(Clone, PartialEq, Eq)]
pub struct Issue {
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub due_date: Date,
    pub state: String,
    pub team: Named,
    pub assignee: Option<Named>,
    pub project: Option<Named>,
    pub url: String,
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
