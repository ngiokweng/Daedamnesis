//! Complete workspace management reads, independent of bounded agent retrieval.

use crate::{Applicability, Experience, ExperienceId, LifecycleState, Workspace};
use serde::{Deserialize, Serialize};
use std::io;

/// Field used to order management results, with identity as a deterministic tie breaker.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagementSort {
    /// Case-insensitive recognizable title.
    #[default]
    Title,
    /// Original system admission time.
    CreatedAt,
    /// Latest system mutation time.
    UpdatedAt,
    /// Active, Deprecated, then Retired.
    Lifecycle,
}

/// Search and pagination over every lifecycle state in a single workspace.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ManagementQuery {
    /// Case-insensitive substring in title, body, tags, conditions, or identity.
    pub search: String,
    /// Optional exact lifecycle; absent includes Retired.
    pub lifecycle: Option<LifecycleState>,
    /// Primary ordering field.
    pub sort: ManagementSort,
    /// Reverse primary ordering; identity ties remain ascending.
    pub descending: bool,
    /// Number of matching records to skip.
    pub offset: usize,
    /// Page bound from 1 through 200; callers can traverse the entire collection.
    pub page_size: usize,
}

impl Default for ManagementQuery {
    fn default() -> Self {
        Self {
            search: String::new(),
            lifecycle: None,
            sort: ManagementSort::Title,
            descending: false,
            offset: 0,
            page_size: 25,
        }
    }
}

/// Lightweight current metadata for a management table, without invented application metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedExperience {
    /// Stable Experience identity.
    pub id: ExperienceId,
    /// Recognizable current title.
    pub title: String,
    /// Current lifecycle, including Retired.
    pub lifecycle: LifecycleState,
    /// Current classification.
    pub applicability: Applicability,
    /// Current author-supplied labels.
    pub tags: Vec<String>,
    /// Original system admission time as Unix milliseconds.
    pub created_at: u64,
    /// Latest actual mutation time as Unix milliseconds.
    pub updated_at: u64,
    /// Lifetime application evidence across all historical content groups.
    pub report_metrics: crate::ReportMetrics,
}

/// One page and its total, observed under the same workspace lock.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagementPage {
    /// Matching records in deterministic order.
    pub items: Vec<ManagedExperience>,
    /// Count before pagination, with no retrieval cap.
    pub total: usize,
    /// Requested offset.
    pub offset: usize,
    /// Requested page bound.
    pub page_size: usize,
}

impl Workspace {
    /// Lists authoritative records using management search, lifecycle, ordering and pagination.
    /// Every page is a fresh atomic read; concurrent maintenance may change subsequent pages.
    pub fn list_experiences(&self, query: ManagementQuery) -> io::Result<ManagementPage> {
        if !(1..=200).contains(&query.page_size) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "management page_size must be between 1 and 200",
            ));
        }
        let session = self.session()?;
        let mut records =
            crate::interchange::records(&session.experiences, false, |e: &Experience| {
                e.id.to_string()
            })?;
        let search = query.search.trim().to_lowercase();
        records.retain(|e| {
            query.lifecycle.is_none_or(|state| e.lifecycle == state)
                && (search.is_empty()
                    || [&e.title, &e.content, &e.id.to_string()]
                        .into_iter()
                        .chain(e.tags.iter())
                        .chain(e.applicability.conditions.iter())
                        .any(|text| text.to_lowercase().contains(&search)))
        });
        records.sort_by(|left, right| {
            let order = match query.sort {
                ManagementSort::Title => left.title.to_lowercase().cmp(&right.title.to_lowercase()),
                ManagementSort::CreatedAt => left.created_at.cmp(&right.created_at),
                ManagementSort::UpdatedAt => left.updated_at.cmp(&right.updated_at),
                ManagementSort::Lifecycle => {
                    lifecycle_order(left.lifecycle).cmp(&lifecycle_order(right.lifecycle))
                }
            };
            (if query.descending {
                order.reverse()
            } else {
                order
            })
            .then_with(|| left.id.cmp(&right.id))
        });
        let total = records.len();
        let reports = session.stored_reports()?;
        let items = records
            .into_iter()
            .skip(query.offset)
            .take(query.page_size)
            .map(|e| ManagedExperience {
                report_metrics: crate::ReportMetrics::from_reports(
                    reports.iter().filter(|r| r.experience_id == e.id),
                ),
                id: e.id,
                title: e.title,
                lifecycle: e.lifecycle,
                applicability: e.applicability,
                tags: e.tags,
                created_at: e.created_at,
                updated_at: e.updated_at,
            })
            .collect();
        Ok(ManagementPage {
            items,
            total,
            offset: query.offset,
            page_size: query.page_size,
        })
    }
}

fn lifecycle_order(state: LifecycleState) -> u8 {
    match state {
        LifecycleState::Active => 0,
        LifecycleState::Deprecated => 1,
        LifecycleState::Retired => 2,
    }
}
