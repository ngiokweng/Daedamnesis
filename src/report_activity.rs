//! Durable report activity and stable historical pages for independent local readers.

use crate::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
};

/// One persisted declaration change, committed atomically with its report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportActivity {
    /// Monotonic workspace-local activity order, independent of start order.
    pub sequence: u64,
    /// State before this declaration; absent only for the original start.
    pub previous_status: Option<ReportStatus>,
    /// State after this declaration.
    pub status: ReportStatus,
}

/// A historical page and new activity observed under the same workspace lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportLivePage {
    /// Page as of the requested reading cursor, or current page when following.
    pub page: ReportPage,
    /// Effective outcomes at the reading cursor, before status filtering and pagination.
    pub totals: ReportMetrics,
    /// Titles from the exact snapshots selected by this page's reports.
    pub titles: BTreeMap<ApplicationSnapshotId, String>,
    /// Latest durable activity observed in this workspace.
    pub activity_cursor: u64,
    /// Matching declarations since the reading cursor, including departures from a status filter.
    pub new_activity: usize,
    /// Current matching report with the most recent declaration, for explicit following.
    pub latest_report_id: Option<ReportId>,
}

// Imported reports retain their original event sequences. Assign local observation order without
// rewriting portable evidence; otherwise an old foreign sequence can hide behind an existing cursor.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivityIndex {
    cursor: u64,
    observations: BTreeMap<String, u64>,
}

fn event_key(report: &AgentReport, event: &ReportActivity) -> String {
    format!("{}/{}", report.id, event.sequence)
}

impl WorkspaceSession {
    pub(crate) fn report_at_cursor(
        &self,
        id: ReportId,
        cursor: Option<u64>,
    ) -> io::Result<Option<AgentReport>> {
        let reports = self.stored_reports()?;
        let Some(cursor) = cursor else {
            return Ok(reports.into_iter().find(|r| r.id == id));
        };
        let index = self.observe_report_activity(&reports)?;
        if cursor > index.cursor {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "report activity cursor is ahead of this workspace",
            ));
        }
        let Some(mut report) = reports.into_iter().find(|r| r.id == id) else {
            return Ok(None);
        };
        let Some(event) = report
            .activity
            .iter()
            .rev()
            .find(|e| index.observations[&event_key(&report, e)] <= cursor)
        else {
            return Ok(None);
        };
        let sequence = event.sequence;
        report.retain_activity(sequence);
        Ok(Some(report))
    }

    fn observe_report_activity(&self, reports: &[AgentReport]) -> io::Result<ActivityIndex> {
        let path = self
            .experiences
            .parent()
            .unwrap()
            .join(".report-activity-index.json");
        let mut index: ActivityIndex = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => ActivityIndex::default(),
            Err(error) => return Err(error),
        };
        let revisions: BTreeSet<_> = index.observations.values().copied().collect();
        if revisions.len() != index.observations.len()
            || revisions.contains(&0)
            || revisions.last().copied().unwrap_or(0) != index.cursor
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid local report activity index",
            ));
        }
        let mut unseen = Vec::new();
        for report in reports {
            report.validate_activity()?;
            for event in &report.activity {
                let key = event_key(report, event);
                if !index.observations.contains_key(&key) {
                    unseen.push((event.sequence, report.id, key));
                }
            }
        }
        unseen.sort();
        if !unseen.is_empty() {
            for (_, _, key) in unseen {
                index.cursor = index
                    .cursor
                    .checked_add(1)
                    .ok_or_else(|| io::Error::other("local report activity cursor exhausted"))?;
                index.observations.insert(key, index.cursor);
            }
            crate::atomic_json::write(&path, &index, crate::atomic_json::Publication::Replace)?;
        }
        Ok(index)
    }
}

impl AgentReport {
    fn retain_activity(&mut self, sequence: u64) {
        self.status = self
            .activity
            .iter()
            .find(|e| e.sequence == sequence)
            .unwrap()
            .status;
        self.activity_sequence = sequence;
        self.activity.retain(|e| e.sequence <= sequence);
        self.interpretations
            .retain(|i| i.activity_sequence <= sequence);
        self.corrections.retain(|c| c.activity_sequence <= sequence);
        if self.status == ReportStatus::Pending {
            self.completion = None;
        }
    }

    pub(crate) fn validate_activity(&self) -> io::Result<()> {
        let mut previous_sequence = 0;
        let mut previous_status = None;
        for event in &self.activity {
            if event.sequence <= previous_sequence || event.previous_status != previous_status {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid report activity chain",
                ));
            }
            if previous_status.is_none() && event.status != ReportStatus::Pending {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "report activity must begin Pending",
                ));
            }
            previous_sequence = event.sequence;
            previous_status = Some(event.status);
        }
        if previous_status != Some(self.status) || previous_sequence != self.activity_sequence {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "report activity does not match effective declaration",
            ));
        }
        Ok(())
    }
}

impl Workspace {
    /// Reads authoritative reports afresh and returns a stable page at `view_cursor`.
    /// Pass None to follow current activity. Filters and pagination apply to the historical view;
    /// the activity count also includes matching reports which left the requested status.
    pub fn poll_reports(
        &self,
        query: ReportQuery,
        view_cursor: Option<u64>,
    ) -> io::Result<ReportLivePage> {
        if !(1..=100).contains(&query.page_size) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "report page_size must be between 1 and 100",
            ));
        }
        let session = self.session()?;
        let reports = session.stored_reports()?;
        let index = session.observe_report_activity(&reports)?;
        let activity_cursor = index.cursor;
        // Imported events retain portable source sequences; the local observation cursor records
        // when this workspace first saw each event, so newly imported older events still count.
        let cursor = view_cursor.unwrap_or(activity_cursor);
        if cursor > activity_cursor {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "report activity cursor is ahead of this workspace",
            ));
        }
        let matches_identity = |r: &AgentReport| {
            query.agent.as_ref().is_none_or(|v| *v == r.start.agent)
                && query.task.as_ref().is_none_or(|v| *v == r.start.task)
                && query.session.as_ref().is_none_or(|v| *v == r.start.session)
                && query.experience_id.is_none_or(|v| v == r.experience_id)
                && query
                    .statistics_group
                    .is_none_or(|v| v == r.statistics_group)
        };
        let mut new_activity = 0;
        let mut latest = None;
        let mut history = Vec::new();
        let mut totals = ReportMetrics::default();
        for mut report in reports.into_iter().filter(matches_identity) {
            for event in &report.activity {
                // A departure from the selected status changes that view too (e.g. Pending -> Success).
                if index.observations[&event_key(&report, event)] > cursor
                    && query.status.is_none_or(|status| {
                        event.status == status || event.previous_status == Some(status)
                    })
                {
                    new_activity += 1;
                }
            }
            if query.status.is_none_or(|v| v == report.status) {
                let candidate = (
                    index.observations[&event_key(&report, report.activity.last().unwrap())],
                    report.id,
                );
                if latest.is_none_or(|v| candidate > v) {
                    latest = Some(candidate);
                }
            }
            // Freeze at the last locally observed event, then reconstruct declarations using its
            // portable sequence. Later completions/corrections must not leak into the reader's view.
            let Some(event) = report
                .activity
                .iter()
                .rev()
                .find(|e| index.observations[&event_key(&report, e)] <= cursor)
            else {
                continue;
            };
            totals.record(event.status);
            if !query.status.is_none_or(|v| v == event.status) {
                continue;
            }
            let historical_sequence = event.sequence;
            let observed_sequence = index.observations[&event_key(&report, event)];
            report.retain_activity(historical_sequence);
            history.push((observed_sequence, report));
        }
        history.sort_by_key(|item| std::cmp::Reverse((item.0, item.1.id)));
        let total = history.len();
        let items: Vec<_> = history
            .into_iter()
            .skip(query.offset)
            .take(query.page_size)
            .map(|(_, report)| report)
            .collect();
        let mut titles = BTreeMap::new();
        for report in &items {
            if let std::collections::btree_map::Entry::Vacant(entry) =
                titles.entry(report.snapshot_id)
            {
                entry.insert(
                    session
                        .application_snapshot(report.snapshot_id)?
                        .selection
                        .experience
                        .title,
                );
            }
        }
        Ok(ReportLivePage {
            totals,
            titles,
            page: ReportPage {
                items,
                total,
                offset: query.offset,
                page_size: query.page_size,
                activity_cursor: cursor,
            },
            activity_cursor,
            new_activity,
            latest_report_id: latest.map(|(_, id)| id),
        })
    }
}
