use crate::{Filters, Identity, Issue, LoadError, Named, RequestKey};
use mogu_calendar::{Date, DateRange, Month};
use std::collections::{BTreeSet, HashMap};
use std::time::SystemTime;

/// Reserved filter value for a missing assignee or project.
pub const UNASSIGNED: &str = "__unassigned__";

impl Filters {
    pub fn set_mine(&mut self, viewer_id: &str) {
        self.assignees = BTreeSet::from([viewer_id.to_owned()]);
    }

    pub fn set_all(&mut self) {
        self.assignees.clear();
    }

    pub fn is_mine(&self, viewer_id: &str) -> bool {
        self.assignees.len() == 1 && self.assignees.contains(viewer_id)
    }

    pub fn is_all(&self) -> bool {
        self.assignees.is_empty()
    }

    pub fn matches<D>(&self, issue: &Issue<D>) -> bool {
        fn selected(ids: &BTreeSet<String>, value: Option<&Named>) -> bool {
            ids.is_empty()
                || match value {
                    Some(item) => item.id != UNASSIGNED && ids.contains(&item.id),
                    None => ids.contains(UNASSIGNED),
                }
        }
        selected(&self.teams, Some(&issue.team))
            && selected(&self.assignees, issue.assignee.as_ref())
            && selected(&self.projects, issue.project.as_ref())
    }
}

/// Compare decimal suffixes by significant length and digits without integer overflow.
pub fn identifier_key<D>(issue: &Issue<D>) -> (&str, usize, &str, &str, &str) {
    let identifier = issue.identifier.as_str();
    let (prefix, digits) = identifier
        .rsplit_once('-')
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or((identifier, ""));
    let digits = digits.trim_start_matches('0');
    (prefix, digits.len(), digits, identifier, &issue.id)
}

#[derive(Default)]
struct Snapshot {
    issues: Vec<Issue>,
    by_day: HashMap<Date, Vec<usize>>,
    by_id: HashMap<String, usize>,
}

impl Snapshot {
    fn new(range: DateRange, issues: Vec<Issue>, filters: &Filters) -> Self {
        let mut snapshot = Self::default();
        // Resolve repeated IDs before sorting so the last occurrence wins.
        let mut unique = HashMap::with_capacity(issues.len());
        for issue in issues {
            unique.insert(issue.id.clone(), issue);
        }
        snapshot.issues = unique
            .into_values()
            .filter(|issue| range.contains(issue.due_date))
            .collect();
        snapshot.issues.sort_unstable_by(|a, b| {
            a.due_date
                .cmp(&b.due_date)
                .then_with(|| identifier_key(a).cmp(&identifier_key(b)))
        });
        for (index, issue) in snapshot.issues.iter().enumerate() {
            snapshot.by_id.insert(issue.id.clone(), index);
        }
        snapshot.filter(filters);
        snapshot
    }

    fn filter(&mut self, filters: &Filters) {
        self.by_day.clear();
        for (index, issue) in self.issues.iter().enumerate() {
            if filters.matches(issue) {
                self.by_day.entry(issue.due_date).or_default().push(index);
            }
        }
    }
}

/// One connection and one grid. Only the latest pending key may publish a result.
#[derive(Default)]
pub struct Board {
    epoch: u64,
    identity: Option<Identity>,
    filters: Filters,
    latest: Option<RequestKey>,
    loading: bool,
    error: Option<LoadError>,
    last_success: Option<SystemTime>,
    snapshot: Snapshot,
}

impl Board {
    pub fn begin_session(&mut self) -> u64 {
        *self = Self {
            epoch: self.epoch + 1,
            ..Self::default()
        };
        self.epoch
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The caller supplies only settings saved for this workspace and viewer.
    pub fn attach(&mut self, epoch: u64, identity: Identity, saved: Option<Filters>) -> bool {
        if epoch == 0 || epoch != self.epoch || self.identity.is_some() {
            return false;
        }
        self.filters = saved.unwrap_or_else(|| {
            let mut filters = Filters::default();
            filters.set_mine(&identity.viewer.id);
            filters
        });
        self.identity = Some(identity);
        true
    }

    pub fn request(&mut self, range: DateRange) -> Option<RequestKey> {
        self.identity.as_ref()?;
        if self.latest.is_some_and(|key| key.range != range) {
            self.snapshot = Snapshot::default();
            self.last_success = None;
        }
        let key = RequestKey {
            epoch: self.epoch,
            generation: self.latest.map_or(1, |key| key.generation + 1),
            range,
        };
        self.latest = Some(key);
        self.loading = true;
        self.error = None;
        Some(key)
    }

    pub fn finish(
        &mut self,
        key: RequestKey,
        result: Result<Vec<Issue>, LoadError>,
        at: SystemTime,
    ) -> bool {
        if !self.loading || self.latest != Some(key) {
            return false;
        }
        self.loading = false;
        match result {
            Ok(issues) => {
                self.snapshot = Snapshot::new(key.range, issues, &self.filters);
                self.last_success = Some(at);
            }
            Err(error) => {
                if matches!(error, LoadError::Unauthorized | LoadError::Forbidden) {
                    self.snapshot = Snapshot::default();
                }
                self.error = Some(error);
            }
        }
        true
    }

    /// Apply only the confirmed status, preserving concurrent changes to other
    /// fields. Status does not affect the day or filter indexes.
    pub fn reconcile_state(&mut self, updated: Issue) {
        self.loading = false; // Invalidate reads started before confirmation.
        if let Some(&index) = self.snapshot.by_id.get(&updated.id) {
            let issue = &mut self.snapshot.issues[index];
            if issue.team.id == updated.team.id {
                issue.state_id = updated.state_id;
                issue.state = updated.state;
                issue.state_color = updated.state_color;
            }
        }
    }

    /// Reflect a confirmed due-date change while the replacement read is in flight.
    /// Keep the timestamp of the last full snapshot and reject prior reads.
    pub fn reconcile_due_date(&mut self, id: &str, updated: Option<Issue>) {
        let Some(key) = self.latest else {
            return;
        };
        self.loading = false;
        let mut issues = std::mem::take(&mut self.snapshot.issues);
        issues.retain(|i| i.id != id);
        issues.extend(updated);
        self.snapshot = Snapshot::new(key.range, issues, &self.filters);
    }

    pub fn set_filters(&mut self, filters: Filters) {
        if self.filters != filters {
            self.snapshot.filter(&filters);
            self.filters = filters;
        }
    }

    pub fn identity(&self) -> Option<&Identity> {
        self.identity.as_ref()
    }
    pub fn filters(&self) -> &Filters {
        &self.filters
    }
    pub fn loading(&self) -> bool {
        self.loading
    }
    pub fn error(&self) -> Option<LoadError> {
        self.error
    }
    pub fn last_success(&self) -> Option<SystemTime> {
        self.last_success
    }

    /// All unfiltered issues ordered by due date, then by natural identifier and ID.
    pub fn issues(&self) -> &[Issue] {
        &self.snapshot.issues
    }

    pub fn on_day(&self, date: Date) -> Vec<&Issue> {
        self.snapshot
            .by_day
            .get(&date)
            .into_iter()
            .flatten()
            .map(|&index| &self.snapshot.issues[index])
            .collect()
    }

    pub fn visible_issue(&self, id: &str) -> Option<&Issue> {
        let issue = &self.snapshot.issues[*self.snapshot.by_id.get(id)?];
        self.filters.matches(issue).then_some(issue)
    }

    pub fn count(&self, month: Month) -> usize {
        self.snapshot
            .by_day
            .iter()
            .filter(|(day, _)| month.contains(**day))
            .map(|(_, issues)| issues.len())
            .sum()
    }
}

#[cfg(test)]
mod tests;
