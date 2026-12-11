//! Contextual observations and explicit maintenance triage, separate from Experience content.

use std::{fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    BundleReference, ExperienceId, FeedbackId, RetrievalTrace, RetrievalTraceId, WorkspaceSession,
};

/// Maximum compact observations included per Experience in lookup or retrieval.
pub const MAX_RECENT_FEEDBACK: usize = 5;

/// Submitted cause of an observation, independent of later triage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackCategory {
    /// Retrieval omitted an expected result or returned an inappropriate result.
    RetrievalMismatch,
    /// The declared Applicability did not capture the actual boundary.
    ApplicabilityMismatch,
    /// The method or conclusion itself was incorrect.
    ExperienceContentError,
    /// The referenced Bundle failed in external use.
    BundleError,
}

/// Diagnostic usefulness in context; submitting Feedback does not declare an application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackOutcome {
    /// The application helped the analysis.
    Helpful,
    /// The application failed or produced an incorrect result.
    Unhelpful,
    /// The Experience was irrelevant to this analysis.
    Irrelevant,
}

/// Review state, retaining a reason when a maintainer has examined the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackTriage {
    /// Initial submission awaiting contextual diagnosis.
    Reported,
    /// Evidence supports the original category.
    Confirmed {
        /// Evidence supporting the original category.
        reason: String,
    },
    /// Evidence supports a different category, preserving the original submission.
    Reclassified {
        /// Diagnosed cause, distinct from the submitted category.
        category: FeedbackCategory,
        /// Evidence supporting the revised diagnosis.
        reason: String,
    },
    /// Available evidence cannot establish a cause.
    Unresolved {
        /// Why the available evidence cannot establish a cause.
        reason: String,
    },
}

/// Observed outcome supplied by an external Bundle runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalExecutionOutcome {
    /// The runner completed successfully.
    Succeeded,
    /// The runner reported failure.
    Failed,
}

/// Metadata from execution owned by an external tool; no instructions are executed here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalBundleResult {
    /// Exact Bundle version applied in the analysis.
    pub reference: BundleReference,
    /// Name of the external runner providing this result.
    pub runner: String,
    /// Runner-reported completion state.
    pub outcome: ExternalExecutionOutcome,
    /// Opaque output or diagnostics from the runner.
    pub diagnostics: String,
}

/// Contextual observation submitted against an existing Experience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeedbackDraft {
    /// Applied or expected Experience, including an excluded retrieval candidate.
    pub experience_id: ExperienceId,
    /// Concrete analysis situation in which the observation was made.
    pub analysis_context: String,
    /// Observed usefulness of this application.
    pub outcome: FeedbackOutcome,
    /// Submitter's initial diagnosis, preserved through all subsequent triage.
    pub initial_category: FeedbackCategory,
    /// Analysis outcome and supporting observation.
    pub observation: String,
    /// Exact retrieval context, when the report followed retrieval.
    pub trace_id: Option<RetrievalTraceId>,
    /// Optional metadata from an external Bundle execution.
    pub external_result: Option<ExternalBundleResult>,
}

/// Durable maintenance trigger created by negative Feedback without modifying knowledge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceEvent {
    /// Report that explains why maintenance may be needed.
    pub feedback_id: FeedbackId,
    /// Experience to investigate rather than automatically rewrite.
    pub experience_id: ExperienceId,
}

/// Persisted submission and its separate current triage state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feedback {
    /// Stable identity for direct lookup and revision causality.
    pub id: FeedbackId,
    /// Submission order within this Experience, retained for recent ordering after recovery.
    pub sequence: u64,
    /// Applied or expected Experience.
    pub experience_id: ExperienceId,
    /// Failed application, absent for standalone retrieval or contextual observations.
    #[serde(default)]
    pub report_id: Option<crate::ReportId>,
    /// Concrete analysis context preserved as submitted.
    pub analysis_context: String,
    /// Observed usefulness preserved as submitted.
    pub outcome: FeedbackOutcome,
    /// Original diagnosis, never overwritten by triage.
    pub initial_category: FeedbackCategory,
    /// Outcome and evidence preserved as submitted.
    pub observation: String,
    /// Exact immutable retrieval evidence when supplied.
    pub trace_id: Option<RetrievalTraceId>,
    /// Opaque metadata supplied by an external runner.
    pub external_result: Option<ExternalBundleResult>,
    /// Exact pins from the reported context, retained even when there is no trace or runner result.
    #[serde(default)]
    pub bundle_references: Vec<BundleReference>,
    /// Current explicit diagnosis, initially reported.
    pub triage: FeedbackTriage,
    /// Negative observations create a maintenance trigger, never an Experience mutation.
    pub maintenance_event: Option<MaintenanceEvent>,
}

/// Full report together with its exact preserved retrieval context for maintenance review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackDiagnostics {
    /// Original observation and current explicit diagnosis.
    pub feedback: Feedback,
    /// Immutable evidence, absent for contextual reports submitted without retrieval.
    pub trace: Option<RetrievalTrace>,
}

/// Compact triage state for bounded retrieval; reasons remain available by report identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriageStatus {
    /// Awaiting diagnosis.
    Reported,
    /// Original category supported by evidence.
    Confirmed,
    /// Evidence supports a different category.
    Reclassified,
    /// Evidence is insufficient to establish a cause.
    Unresolved,
}

/// Small contextual observation with a stable reference to its full evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackOverview {
    /// Identity for direct report or diagnostic lookup.
    pub id: FeedbackId,
    /// Submission order within the Experience.
    pub sequence: u64,
    /// Submitted usefulness observation.
    pub outcome: FeedbackOutcome,
    /// Original diagnosis.
    pub initial_category: FeedbackCategory,
    /// Current explicit triage state.
    pub triage: TriageStatus,
    /// Confirmed or reclassified cause, absent while reported or unresolved.
    pub triaged_category: Option<FeedbackCategory>,
}

/// Diagnostic submission tallies, independent of application and ranking evidence.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackOutcomeCounts {
    /// Helpful diagnostic observations, without implying an application.
    pub helpful: u64,
    /// Negative diagnostic observations requiring review.
    pub unhelpful: u64,
}

/// Fixed-size retrieval metadata; full observations remain addressable separately.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackSummary {
    /// Total diagnostic observations, independent of Agent Report application totals.
    pub total: u64,
    /// Diagnostic outcome counts; these do not contribute usage or ranking evidence.
    pub usage: FeedbackOutcomeCounts,
    /// Number of negative reports requiring maintenance review.
    pub maintenance_events: u64,
    /// At most five most recently submitted reports, newest first.
    pub recent: Vec<FeedbackOverview>,
}

#[derive(Serialize, Deserialize)]
struct StoredFeedbackSummary {
    experience_id: ExperienceId,
    summary: FeedbackSummary,
}

impl FeedbackSummary {
    fn record(&mut self, feedback: &Feedback, create: bool) {
        if create {
            self.total += 1;
            match feedback.outcome {
                FeedbackOutcome::Helpful => self.usage.helpful += 1,
                FeedbackOutcome::Unhelpful | FeedbackOutcome::Irrelevant => {
                    self.usage.unhelpful += 1;
                    self.maintenance_events += 1;
                }
            }
        }
        let (triage, triaged_category) = match &feedback.triage {
            FeedbackTriage::Reported => (TriageStatus::Reported, None),
            FeedbackTriage::Confirmed { .. } => {
                (TriageStatus::Confirmed, Some(feedback.initial_category))
            }
            FeedbackTriage::Reclassified { category, .. } => {
                (TriageStatus::Reclassified, Some(*category))
            }
            FeedbackTriage::Unresolved { .. } => (TriageStatus::Unresolved, None),
        };
        self.recent.retain(|entry| entry.id != feedback.id);
        self.recent.push(FeedbackOverview {
            id: feedback.id,
            sequence: feedback.sequence,
            outcome: feedback.outcome,
            initial_category: feedback.initial_category,
            triage,
            triaged_category,
        });
        self.recent
            .sort_by_key(|entry| std::cmp::Reverse((entry.sequence, entry.id)));
        self.recent.truncate(MAX_RECENT_FEEDBACK);
    }
}

impl WorkspaceSession {
    pub(crate) fn submit_feedback(&self, draft: FeedbackDraft) -> io::Result<Feedback> {
        let feedback = self.prepare_feedback(draft)?;
        self.persist_feedback(&feedback, true)?;
        Ok(feedback)
    }

    fn prepare_feedback(&self, draft: FeedbackDraft) -> io::Result<Feedback> {
        let experience = self.read(draft.experience_id)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "unknown Feedback Experience")
        })?;
        validate_submission(&draft.analysis_context, &draft.observation).map_err(input_error)?;
        let mut bundle_references = experience.bundle_references;
        if let Some(id) = draft.trace_id {
            let trace = self.read_retrieval_trace(id)?.ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "unknown Feedback Retrieval Trace")
            })?;
            // Missing expected results can be excluded candidates, so requiring a returned
            // result would discard the evidence needed to diagnose those reports.
            let candidate = trace
                .candidates
                .iter()
                .find(|candidate| candidate.experience_id == draft.experience_id)
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Feedback Experience is unrelated to the Retrieval Trace",
                    )
                })?;
            bundle_references = candidate
                .factors
                .bundle_compatibility
                .iter()
                .map(|bundle| bundle.reference.clone())
                .collect();
        }
        validate_external_result(&bundle_references, draft.external_result.as_ref())
            .map_err(input_error)?;
        self.prepare_feedback_with_pins(draft, bundle_references, None)
    }

    pub(crate) fn prepare_feedback_with_pins(
        &self,
        draft: FeedbackDraft,
        bundle_references: Vec<BundleReference>,
        report_id: Option<crate::ReportId>,
    ) -> io::Result<Feedback> {
        validate_submission(&draft.analysis_context, &draft.observation).map_err(input_error)?;
        validate_external_result(&bundle_references, draft.external_result.as_ref())
            .map_err(input_error)?;
        let id = FeedbackId::new_v4();
        let feedback = Feedback {
            id,
            sequence: self.feedback_summary(draft.experience_id)?.total + 1,
            experience_id: draft.experience_id,
            report_id,
            analysis_context: draft.analysis_context,
            outcome: draft.outcome,
            initial_category: draft.initial_category,
            observation: draft.observation,
            trace_id: draft.trace_id,
            external_result: draft.external_result,
            bundle_references,
            triage: FeedbackTriage::Reported,
            maintenance_event: maintenance_event(id, draft.experience_id, draft.outcome),
        };
        Ok(feedback)
    }

    pub(crate) fn read_feedback(&self, id: FeedbackId) -> io::Result<Option<Feedback>> {
        let file = match fs::File::open(self.feedback_path(id)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let feedback: Feedback = serde_json::from_reader(io::BufReader::new(file))?;
        if feedback.id != id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Feedback identity does not match its record path",
            ));
        }
        Ok(Some(feedback))
    }

    fn prepare_triage(&self, id: FeedbackId, triage: FeedbackTriage) -> io::Result<Feedback> {
        let mut feedback = self
            .read_feedback(id)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown Feedback identity"))?;
        if triage == FeedbackTriage::Reported {
            return Err(input_error("triage requires a diagnosis and reason"));
        }
        validate_triage(feedback.initial_category, &triage).map_err(input_error)?;
        feedback.triage = triage;
        Ok(feedback)
    }

    pub(crate) fn feedback_mutation(
        &self,
        feedback: Feedback,
        create: bool,
    ) -> io::Result<crate::replay::PreparedMutation<Feedback>> {
        use crate::replay::{MutationEffect, PreparedMutation};
        let path = PathBuf::from("feedback")
            .join("records")
            .join(format!("{}.json", feedback.id));
        let value = serde_json::to_value(&feedback)?;
        Ok(PreparedMutation {
            effects: vec![if create {
                MutationEffect::Create { path, value }
            } else {
                MutationEffect::Replace { path, value }
            }],
            // Recovery derives counts from the authoritative fixed report, so a retry
            // cannot increment usage or create another maintenance trigger.
            dirty: vec![
                PathBuf::from("feedback")
                    .join("summaries")
                    .join(format!("{}.dirty", feedback.experience_id)),
            ],
            value: feedback,
        })
    }

    fn triage_mutation(
        &self,
        feedback: Feedback,
    ) -> io::Result<crate::replay::PreparedMutation<Feedback>> {
        let mut prepared = self.feedback_mutation(feedback, false)?;
        if let Some(id) = prepared.value.report_id {
            let report = self
                .stored_reports()?
                .into_iter()
                .find(|r| r.id == id)
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "linked Feedback references missing Agent Report",
                    )
                })?;
            let activity = self.prepare_report_change(report)?;
            prepared.effects.extend(activity.effects);
            prepared.dirty.extend(activity.dirty);
        }
        Ok(prepared)
    }

    pub(crate) fn feedback_diagnostics(
        &self,
        id: FeedbackId,
    ) -> io::Result<Option<FeedbackDiagnostics>> {
        let Some(feedback) = self.read_feedback(id)? else {
            return Ok(None);
        };
        let trace = feedback
            .trace_id
            .map(|id| {
                self.read_retrieval_trace(id)?.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Feedback references a missing Retrieval Trace",
                    )
                })
            })
            .transpose()?;
        Ok(Some(FeedbackDiagnostics { feedback, trace }))
    }

    pub(crate) fn feedback_summary(&self, id: ExperienceId) -> io::Result<FeedbackSummary> {
        if self.read(id)?.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "unknown Feedback Experience",
            ));
        }
        self.cached_feedback_summary(id)
    }

    fn cached_feedback_summary(&self, id: ExperienceId) -> io::Result<FeedbackSummary> {
        if self
            .feedback_summary_path(id)
            .with_extension("dirty")
            .exists()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Feedback summary needs recovery; reopen the workspace",
            ));
        }
        let file = match fs::File::open(self.feedback_summary_path(id)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(FeedbackSummary::default());
            }
            Err(error) => return Err(error),
        };
        let stored: StoredFeedbackSummary = serde_json::from_reader(io::BufReader::new(file))?;
        if stored.experience_id != id || stored.summary.recent.len() > MAX_RECENT_FEEDBACK {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid Feedback summary",
            ));
        }
        Ok(stored.summary)
    }

    fn feedback_summary_path(&self, id: ExperienceId) -> PathBuf {
        self.experiences
            .parent()
            .unwrap()
            .join("feedback")
            .join("summaries")
            .join(format!("{id}.json"))
    }

    fn feedback_path(&self, id: FeedbackId) -> PathBuf {
        self.experiences
            .parent()
            .unwrap()
            .join("feedback")
            .join("records")
            .join(format!("{id}.json"))
    }

    fn persist_feedback(&self, feedback: &Feedback, create: bool) -> io::Result<()> {
        let mut summary = self.cached_feedback_summary(feedback.experience_id)?;
        let path = self.feedback_path(feedback.id);
        let directory = path.parent().unwrap();
        fs::create_dir_all(directory)?;
        let pending = crate::atomic_json::PreparedJson::prepare(&path, feedback)?;
        let summary_path = self.feedback_summary_path(feedback.experience_id);
        fs::create_dir_all(summary_path.parent().unwrap())?;
        let marker = summary_path.with_extension("dirty");
        // The report is authoritative. A durable marker prevents ranking from silently
        // using stale counts if publication succeeds but the summary update is interrupted.
        fs::File::create(&marker)?.sync_all()?;
        pending.publish(if create {
            crate::atomic_json::Publication::Create
        } else {
            crate::atomic_json::Publication::Replace
        })?;
        summary.record(feedback, create);
        self.persist_feedback_summary(feedback.experience_id, summary)?;
        fs::remove_file(marker)?;
        Ok(())
    }

    fn persist_feedback_summary(
        &self,
        id: ExperienceId,
        summary: FeedbackSummary,
    ) -> io::Result<()> {
        let path = self.feedback_summary_path(id);
        crate::atomic_json::write(
            &path,
            &StoredFeedbackSummary {
                experience_id: id,
                summary,
            },
            crate::atomic_json::Publication::Replace,
        )?;
        Ok(())
    }

    pub(crate) fn initialize_feedback(&self) -> io::Result<()> {
        let directory = self
            .experiences
            .parent()
            .unwrap()
            .join("feedback")
            .join("summaries");
        fs::create_dir_all(&directory)?;
        let mut dirty = Vec::new();
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "dirty")
            {
                let id = path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .and_then(|name| ExperienceId::parse_str(name).ok())
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            "invalid Feedback recovery marker",
                        )
                    })?;
                dirty.push((id, path));
            }
        }
        if dirty.is_empty() {
            return Ok(());
        }
        // Recovery scans reports only after an interrupted write, never per retrieval candidate.
        let records = self
            .feedback_path(FeedbackId::nil())
            .parent()
            .unwrap()
            .to_path_buf();
        let mut reports = Vec::new();
        if records.exists() {
            for entry in fs::read_dir(records)? {
                let path = entry?.path();
                if path
                    .extension()
                    .is_some_and(|extension| extension == "json")
                {
                    let id = path
                        .file_stem()
                        .and_then(|name| name.to_str())
                        .and_then(|name| FeedbackId::parse_str(name).ok())
                        .ok_or_else(|| {
                            io::Error::new(io::ErrorKind::InvalidData, "invalid Feedback filename")
                        })?;
                    reports.push(self.read_feedback(id)?.unwrap());
                }
            }
        }
        for (id, marker) in dirty {
            let mut summary = FeedbackSummary::default();
            for feedback in reports
                .iter()
                .filter(|feedback| feedback.experience_id == id)
            {
                summary.record(feedback, true);
            }
            self.persist_feedback_summary(id, summary)?;
            fs::remove_file(marker)?;
        }
        Ok(())
    }
}

fn input_error(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn validate_submission(context: &str, observation: &str) -> Result<(), &'static str> {
    if context.trim().is_empty() || observation.trim().is_empty() {
        return Err("Feedback requires analysis context and an observation");
    }
    Ok(())
}

fn validate_triage(initial: FeedbackCategory, triage: &FeedbackTriage) -> Result<(), &'static str> {
    let reason = match triage {
        FeedbackTriage::Reported => return Ok(()),
        FeedbackTriage::Confirmed { reason } | FeedbackTriage::Unresolved { reason } => reason,
        FeedbackTriage::Reclassified { category, reason } => {
            if *category == initial {
                return Err("reclassification must differ from the initial category");
            }
            reason
        }
    };
    if reason.trim().is_empty() {
        return Err("triage requires a nonempty reason");
    }
    Ok(())
}

fn validate_external_result(
    pins: &[BundleReference],
    result: Option<&ExternalBundleResult>,
) -> Result<(), &'static str> {
    if let Some(result) = result {
        if !pins.contains(&result.reference) {
            return Err("external result must reference a Bundle pinned in the reported context");
        }
        if result.runner.trim().is_empty() || result.diagnostics.trim().is_empty() {
            return Err("external result requires runner identity and diagnostics");
        }
    }
    Ok(())
}

fn maintenance_event(
    feedback_id: FeedbackId,
    experience_id: ExperienceId,
    outcome: FeedbackOutcome,
) -> Option<MaintenanceEvent> {
    (outcome != FeedbackOutcome::Helpful).then_some(MaintenanceEvent {
        feedback_id,
        experience_id,
    })
}

/// Validates report invariants without resolving workspace graph references.
pub(crate) fn validate_feedback(report: &Feedback) -> Result<(), &'static str> {
    validate_submission(&report.analysis_context, &report.observation)?;
    validate_triage(report.initial_category, &report.triage)?;
    validate_external_result(&report.bundle_references, report.external_result.as_ref())?;
    if report.sequence == 0 {
        return Err("Feedback sequence must be positive");
    }
    if report.maintenance_event
        != maintenance_event(report.id, report.experience_id, report.outcome)
    {
        return Err("Feedback maintenance event disagrees with submission");
    }
    Ok(())
}

impl crate::Workspace {
    /// Validates and persists a contextual report, without modifying its Experience.
    pub fn submit_feedback(&self, draft: FeedbackDraft) -> io::Result<Feedback> {
        self.session()?.submit_feedback(draft)
    }

    /// Records one contextual report per request, replaying its original result on identical retries.
    ///
    /// The exact nonblank identifier is workspace-scoped. Different input or operation returns
    /// `AlreadyExists`; a publication error may follow a committed decision, so retry unchanged.
    pub fn submit_feedback_identified(
        &self,
        request_id: &str,
        draft: FeedbackDraft,
    ) -> io::Result<crate::IdentifiedOutcome<Feedback>> {
        let session = self.session()?;
        session.identified(request_id, "feedback/submit/v1", &draft, || {
            let feedback = session.prepare_feedback(draft.clone())?;
            session.feedback_mutation(feedback, true)
        })
    }

    /// Returns a complete report by identity, or no record if it is unknown.
    pub fn read_feedback(&self, id: FeedbackId) -> io::Result<Option<Feedback>> {
        self.session()?.read_feedback(id)
    }

    /// Records a reasoned diagnosis without changing any submitted field or underlying knowledge.
    pub fn triage_feedback(&self, id: FeedbackId, triage: FeedbackTriage) -> io::Result<Feedback> {
        self.triage_feedback_identified(&uuid::Uuid::new_v4().to_string(), id, triage)
            .map(|outcome| outcome.value)
    }

    /// Records a diagnosis once per request and replays its original result after later triage.
    ///
    /// The request includes the report identity and complete diagnosis. Reusing a nonblank
    /// workspace-scoped identifier for different input or another operation returns `AlreadyExists`.
    pub fn triage_feedback_identified(
        &self,
        request_id: &str,
        id: FeedbackId,
        triage: FeedbackTriage,
    ) -> io::Result<crate::IdentifiedOutcome<Feedback>> {
        let session = self.session()?;
        session.identified(request_id, "feedback/triage/v1", &(id, &triage), || {
            let feedback = session.prepare_triage(id, triage.clone())?;
            session.triage_mutation(feedback)
        })
    }

    /// Returns a report and its immutable Retrieval Trace; never reruns retrieval to infer a cause.
    pub fn feedback_diagnostics(&self, id: FeedbackId) -> io::Result<Option<FeedbackDiagnostics>> {
        self.session()?.feedback_diagnostics(id)
    }

    /// Returns bounded recent observations and outcome counts for an existing Experience.
    pub fn feedback_summary(&self, id: ExperienceId) -> io::Result<FeedbackSummary> {
        self.session()?.feedback_summary(id)
    }
}
