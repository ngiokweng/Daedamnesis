//! Durable Agent Report starts and immutable, deduplicated selected-content evidence.

use crate::replay::{MutationEffect, PreparedMutation};
use crate::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io, path::PathBuf};

/// Portable identity of exact application content, independent of local update tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExperienceContentId(String);

/// Application-relevant Experience fields; bounded history and mutable diagnostics are excluded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationContent {
    /// Original Experience identity.
    pub experience_id: ExperienceId,
    /// Selected title.
    pub title: String,
    /// Complete selected method or conclusion.
    pub content: String,
    /// Selected Applicability.
    pub applicability: Applicability,
    /// Selected labels in canonical order.
    pub tags: Vec<String>,
    /// Selected exact Bundle pins in canonical order.
    pub bundle_references: Vec<BundleReference>,
}

/// Complete selected content and immutable external-use instructions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationSelection {
    /// Durable fingerprint of application content, excluding statistics-group metadata.
    pub content_id: ExperienceContentId,
    /// Group to which this selected content contributes application evidence.
    pub statistics_group: StatisticsGroupId,
    /// Complete selected Experience application fields.
    pub experience: ApplicationContent,
    /// Exact pinned Bundle metadata, Usage Contracts and requirements.
    pub bundles: Vec<BundleVersion>,
}

/// Immutable application evidence, independent of the report's statistical grouping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationEvidence {
    /// Exact portable application-content fingerprint.
    pub content_id: ExperienceContentId,
    /// Complete selected Experience application fields.
    pub experience: ApplicationContent,
    /// Immutable exact Bundle-version context.
    pub bundles: Vec<BundleVersion>,
}

/// A verifiable selection; historical references never fall back to current content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum ApplicationSelectionReference {
    /// Current selection from `read_application_selection`; changed content is rejected.
    Current {
        experience_id: ExperienceId,
        content_id: ExperienceContentId,
        statistics_group: StatisticsGroupId,
    },
    /// Original complete result captured by a real retrieval.
    Retrieved {
        experience_id: ExperienceId,
        trace_id: RetrievalTraceId,
    },
    /// Exact evidence and selected group from an already registered application.
    Report { report_id: ReportId },
}

/// Caller declarations required before applying an Experience; identities are not authentication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportStart {
    /// Exact selected content reference.
    pub selection: ApplicationSelectionReference,
    /// Concise reason for applying the Experience.
    pub reason: String,
    /// Reporting Agent identity.
    pub agent: String,
    /// Analysis task identity.
    pub task: String,
    /// Analysis session identity.
    pub session: String,
}

/// Effective declaration status; elapsed time never completes a Pending report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    /// Successfully registered application awaiting completion.
    Pending,
}

/// One successfully registered Agent application, counted once by stable identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentReport {
    /// Stable report identity used by later declarations.
    pub id: ReportId,
    /// Monotonic workspace-local start order.
    pub sequence: u64,
    /// Original canonical workspace context, preserved on export/import.
    pub workspace: PathBuf,
    /// Original Experience identity.
    pub experience_id: ExperienceId,
    /// Retained immutable content evidence.
    pub snapshot_id: ApplicationSnapshotId,
    /// Evidence group selected at start.
    pub statistics_group: StatisticsGroupId,
    /// Original reference and Agent/task/session/reason declarations.
    pub start: ReportStart,
    /// System start time in Unix milliseconds.
    pub started_at: u64,
    /// Effective current declaration.
    pub status: ReportStatus,
}

/// Immutable selected evidence retained independently of bounded maintenance history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplicationSnapshot {
    /// Stable snapshot identity shared by reports selecting identical evidence.
    pub id: ApplicationSnapshotId,
    /// Exact content and Bundle context.
    pub selection: ApplicationEvidence,
}

/// Report and the complete immutable evidence it references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportDetail {
    /// Persisted Agent declaration.
    pub report: AgentReport,
    /// Complete application evidence.
    pub snapshot: ApplicationSnapshot,
}

/// Workspace-scoped report filters and bounded page parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReportQuery {
    /// Exact reporting Agent filter.
    pub agent: Option<String>,
    /// Exact task filter.
    pub task: Option<String>,
    /// Exact session filter.
    pub session: Option<String>,
    /// Effective status filter.
    pub status: Option<ReportStatus>,
    /// Optional Experience filter.
    pub experience_id: Option<ExperienceId>,
    /// Number of matching records to skip, newest first.
    pub offset: usize,
    /// Number returned, between 1 and 100.
    pub page_size: usize,
}
impl Default for ReportQuery {
    fn default() -> Self {
        Self {
            agent: None,
            task: None,
            session: None,
            status: None,
            experience_id: None,
            offset: 0,
            page_size: 25,
        }
    }
}

/// One bounded report page with the full matching count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportPage {
    /// Newest starts first, with identity as deterministic tie-breaker.
    pub items: Vec<AgentReport>,
    /// Matching report count before pagination.
    pub total: usize,
    /// Requested offset.
    pub offset: usize,
    /// Requested page size.
    pub page_size: usize,
}

impl ApplicationSelection {
    /// Copies exact immutable evidence without coupling snapshot reuse to a statistical group.
    pub fn evidence(&self) -> ApplicationEvidence {
        ApplicationEvidence {
            content_id: self.content_id.clone(),
            experience: self.experience.clone(),
            bundles: self.bundles.clone(),
        }
    }

    pub(crate) fn capture(
        experience: &Experience,
        mut bundles: Vec<BundleVersion>,
    ) -> io::Result<Self> {
        let mut tags = experience.tags.clone();
        tags.sort();
        tags.dedup();
        let mut pins = experience.bundle_references.clone();
        pins.sort_by(|a, b| (a.id, &a.version).cmp(&(b.id, &b.version)));
        pins.dedup();
        bundles.sort_by(|a, b| {
            (a.reference.id, &a.reference.version).cmp(&(b.reference.id, &b.reference.version))
        });
        let content = ApplicationContent {
            experience_id: experience.id,
            title: experience.title.clone(),
            content: experience.content.clone(),
            applicability: experience.applicability.clone(),
            tags,
            bundle_references: pins,
        };
        Ok(Self {
            content_id: content.identity()?,
            statistics_group: experience.statistics_group,
            experience: content,
            bundles,
        })
    }
}

impl ApplicationEvidence {
    pub(crate) fn validate(&self) -> io::Result<()> {
        if self.experience.content.trim().is_empty()
            || self.experience.title.trim().is_empty()
            || self.content_id != self.experience.identity()?
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid application content identity",
            ));
        }
        let mut tags = self.experience.tags.clone();
        tags.sort();
        tags.dedup();
        let mut pins = self.experience.bundle_references.clone();
        pins.sort_by(|a, b| (a.id, &a.version).cmp(&(b.id, &b.version)));
        pins.dedup();
        if tags != self.experience.tags
            || pins != self.experience.bundle_references
            || self
                .bundles
                .iter()
                .map(|b| &b.reference)
                .collect::<Vec<_>>()
                != pins.iter().collect::<Vec<_>>()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "noncanonical application Bundle context",
            ));
        }
        Ok(())
    }
}
impl ApplicationContent {
    fn identity(&self) -> io::Result<ExperienceContentId> {
        Ok(ExperienceContentId(format!(
            "sha256:{:x}",
            Sha256::digest(serde_json::to_vec(self)?)
        )))
    }
}

impl WorkspaceSession {
    pub(crate) fn stored_reports(&self) -> io::Result<Vec<AgentReport>> {
        crate::interchange::records(
            &self.experiences.parent().unwrap().join("agent-reports"),
            false,
            |r: &AgentReport| r.id.to_string(),
        )
    }
    pub(crate) fn application_snapshots(&self) -> io::Result<Vec<ApplicationSnapshot>> {
        crate::interchange::records(
            &self
                .experiences
                .parent()
                .unwrap()
                .join("application-snapshots"),
            false,
            |s: &ApplicationSnapshot| s.id.to_string(),
        )
    }
    fn current_selection(&self, id: ExperienceId) -> io::Result<Option<ApplicationSelection>> {
        self.read(id)?
            .map(|experience| {
                let bundles = experience
                    .bundle_references
                    .iter()
                    .map(|pin| {
                        self.read_bundle(pin)?.ok_or_else(|| {
                            io::Error::new(
                                io::ErrorKind::InvalidData,
                                "missing selected Bundle version",
                            )
                        })
                    })
                    .collect::<io::Result<Vec<_>>>()?;
                ApplicationSelection::capture(&experience, bundles)
            })
            .transpose()
    }
    fn resolve_selection(
        &self,
        reference: &ApplicationSelectionReference,
    ) -> io::Result<ApplicationSelection> {
        match reference {
            ApplicationSelectionReference::Current {
                experience_id,
                content_id,
                statistics_group,
            } => {
                let selected = self.current_selection(*experience_id)?.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, "selected Experience not found")
                })?;
                if selected.content_id != *content_id
                    || selected.statistics_group != *statistics_group
                {
                    return Err(io::Error::new(
                        io::ErrorKind::WouldBlock,
                        "selected content or statistics group changed; reread deliberately or use its original retrieval/report reference",
                    ));
                }
                Ok(selected)
            }
            ApplicationSelectionReference::Retrieved {
                experience_id,
                trace_id,
            } => {
                let trace = self.read_retrieval_trace(*trace_id)?.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        "selected Retrieval Trace not found",
                    )
                })?;
                let result = trace
                    .results
                    .into_iter()
                    .find(|r| r.experience.id == *experience_id)
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::NotFound,
                            "Experience was not returned by selected Retrieval Trace",
                        )
                    })?;
                ApplicationSelection::capture(&result.experience, result.bundles)
            }
            ApplicationSelectionReference::Report { report_id } => {
                let report = self
                    .stored_reports()?
                    .into_iter()
                    .find(|r| r.id == *report_id)
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::NotFound, "selected Agent Report not found")
                    })?;
                let evidence = self
                    .application_snapshots()?
                    .into_iter()
                    .find(|s| s.id == report.snapshot_id)
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            "selected report references missing snapshot",
                        )
                    })?
                    .selection;
                Ok(ApplicationSelection {
                    content_id: evidence.content_id,
                    statistics_group: report.statistics_group,
                    experience: evidence.experience,
                    bundles: evidence.bundles,
                })
            }
        }
    }
}

impl Workspace {
    /// Reads current exact application content and a portable content identity; missing IDs return None.
    pub fn read_application_selection(
        &self,
        id: ExperienceId,
    ) -> io::Result<Option<ApplicationSelection>> {
        self.session()?.current_selection(id)
    }

    /// Registers one Pending application atomically with its immutable snapshot.
    /// Apply only after confirmed success. On uncertain storage/transport responses retry the same
    /// request and payload; if success remains unconfirmed, suspend this application. Replay checks
    /// precede current-content checks; a different payload for the same request is rejected.
    pub fn start_report(
        &self,
        request_id: &str,
        start: ReportStart,
    ) -> io::Result<IdentifiedOutcome<AgentReport>> {
        let session = self.session()?;
        session.identified(request_id, "report-start/v1", &start, || {
            validate_start(&start)?;
            let selection = session.resolve_selection(&start.selection)?;
            let statistics_group = selection.statistics_group;
            let selection = selection.evidence();
            selection.validate()?;
            let snapshots = session.application_snapshots()?;
            let existing = snapshots.into_iter().find(|s| s.selection == selection);
            let mut effects = Vec::new();
            let snapshot = existing.unwrap_or_else(|| ApplicationSnapshot {
                id: ApplicationSnapshotId::new_v4(),
                selection,
            });
            let snapshot_path =
                PathBuf::from("application-snapshots").join(format!("{}.json", snapshot.id));
            if !self.root.join(&snapshot_path).try_exists()? {
                effects.push(MutationEffect::Create {
                    path: snapshot_path,
                    value: serde_json::to_value(&snapshot)?,
                });
            }
            let sequence = session
                .stored_reports()?
                .into_iter()
                .map(|r| r.sequence)
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .ok_or_else(|| io::Error::other("report sequence exhausted"))?;
            let report = AgentReport {
                id: ReportId::new_v4(),
                sequence,
                workspace: self.root.clone(),
                experience_id: snapshot.selection.experience.experience_id,
                snapshot_id: snapshot.id,
                statistics_group,
                start: start.clone(),
                started_at: crate::system_time()?,
                status: ReportStatus::Pending,
            };
            effects.push(MutationEffect::Create {
                path: PathBuf::from("agent-reports").join(format!("{}.json", report.id)),
                value: serde_json::to_value(&report)?,
            });
            Ok(PreparedMutation {
                value: report,
                effects,
                dirty: vec![],
            })
        })
    }

    /// Reads a report with its retained full snapshot; missing reports return None.
    pub fn read_report(&self, id: ReportId) -> io::Result<Option<ReportDetail>> {
        let session = self.session()?;
        let Some(report) = session.stored_reports()?.into_iter().find(|r| r.id == id) else {
            return Ok(None);
        };
        let snapshot = session
            .application_snapshots()?
            .into_iter()
            .find(|s| s.id == report.snapshot_id)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "report references missing Application Snapshot",
                )
            })?;
        snapshot.selection.validate()?;
        Ok(Some(ReportDetail { report, snapshot }))
    }

    /// Returns a bounded newest-first workspace report page with exact declaration filters.
    pub fn list_reports(&self, query: ReportQuery) -> io::Result<ReportPage> {
        if !(1..=100).contains(&query.page_size) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "report page_size must be between 1 and 100",
            ));
        }
        let mut reports = self.session()?.stored_reports()?;
        reports.retain(|r| {
            query.agent.as_ref().is_none_or(|v| v == &r.start.agent)
                && query.task.as_ref().is_none_or(|v| v == &r.start.task)
                && query.session.as_ref().is_none_or(|v| v == &r.start.session)
                && query.status.is_none_or(|v| v == r.status)
                && query.experience_id.is_none_or(|v| v == r.experience_id)
        });
        reports.sort_by_key(|report| std::cmp::Reverse((report.sequence, report.id)));
        let total = reports.len();
        Ok(ReportPage {
            items: reports
                .into_iter()
                .skip(query.offset)
                .take(query.page_size)
                .collect(),
            total,
            offset: query.offset,
            page_size: query.page_size,
        })
    }
}

pub(crate) fn validate_start(start: &ReportStart) -> io::Result<()> {
    for (label, value) in [
        ("reason", &start.reason),
        ("agent", &start.agent),
        ("task", &start.task),
        ("session", &start.session),
    ] {
        if value.trim().is_empty() || value.len() > 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("report {label} must be nonblank and at most 1024 bytes"),
            ));
        }
    }
    Ok(())
}
