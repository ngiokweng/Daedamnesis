//! Atomic failure diagnostics and human interpretations of retained application evidence.

use crate::replay::PreparedMutation;
use crate::*;
use std::io;

impl WorkspaceSession {
    /// Prepares diagnostic effects for composition with a completion or explicit correction.
    pub(crate) fn prepare_report_failure_feedback(
        &self,
        report: &AgentReport,
        draft: FailureFeedbackDraft,
    ) -> io::Result<PreparedMutation<Feedback>> {
        let snapshot = self
            .application_snapshots()?
            .into_iter()
            .find(|s| s.id == report.snapshot_id)
            .ok_or_else(|| invalid("report references missing Application Snapshot"))?;
        let trace_id = draft.trace_id.or(match report.start.selection {
            ApplicationSelectionReference::Retrieved { trace_id, .. } => Some(trace_id),
            _ => None,
        });
        let feedback = self.prepare_feedback_with_pins(
            FeedbackDraft {
                experience_id: report.experience_id,
                analysis_context: draft.analysis_context,
                outcome: FeedbackOutcome::Unhelpful,
                initial_category: draft.initial_category,
                observation: draft.observation,
                trace_id,
                external_result: draft.external_result,
            },
            snapshot.selection.experience.bundle_references.clone(),
            Some(report.id),
        )?;
        let trace = trace_id
            .map(|id| {
                self.read_retrieval_trace(id)?.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "unknown diagnostic Retrieval Trace",
                    )
                })
            })
            .transpose()?;
        validate_linked_feedback(report, &snapshot, &feedback, trace.as_ref())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        self.feedback_mutation(feedback, true)
    }
}

impl Workspace {
    /// Appends a reasoned correction by the original reporting Agent in one durable decision.
    /// Failure diagnostics commit atomically; retry the identical request after uncertain responses.
    pub fn correct_report(
        &self,
        request_id: &str,
        id: ReportId,
        draft: ReportCorrectionDraft,
    ) -> io::Result<IdentifiedOutcome<AgentReport>> {
        let session = self.session()?;
        session.identified(request_id, "report-correction/v1", &(id, &draft), || {
            let mut report = session
                .stored_reports()?
                .into_iter()
                .find(|r| r.id == id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Agent Report not found"))?;
            validate_correction(&report, &draft.agent, &draft.reason)?;
            let completion = report.completion.as_ref().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "correction requires an already completed Agent Report",
                )
            })?;
            if (draft.outcome == ReportOutcome::Failure) != draft.feedback.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "correction Feedback is required exactly for Failure",
                ));
            }
            let feedback = draft
                .feedback
                .clone()
                .map(|f| session.prepare_report_failure_feedback(&report, f))
                .transpose()?;
            let previous_time = report
                .corrections
                .last()
                .map_or(completion.completed_at, |c| c.recorded_at);
            report.corrections.push(ReportCorrection {
                activity_sequence: session.next_report_activity_sequence()?,
                agent: draft.agent.clone(),
                reason: draft.reason.clone(),
                outcome: draft.outcome,
                recorded_at: crate::system_time()?.max(previous_time),
                feedback_id: feedback.as_ref().map(|f| f.value.id),
            });
            report.status = draft.outcome.status();
            let mut prepared = session.prepare_report_change(report)?;
            if let Some(feedback) = feedback {
                prepared.effects.extend(feedback.effects);
                prepared.dirty.extend(feedback.dirty);
            }
            Ok(prepared)
        })
    }

    /// Completes a Pending application as Failure and records its diagnostic Feedback in one decision.
    /// Retry the same request and payload after uncertain responses; no additional usage is created.
    pub fn complete_failed_report(
        &self,
        request_id: &str,
        id: ReportId,
        draft: FailureFeedbackDraft,
    ) -> io::Result<IdentifiedOutcome<AgentReport>> {
        let session = self.session()?;
        session.identified(request_id, "report-failure/v1", &(id, &draft), || {
            let mut report = session.stored_reports()?.into_iter().find(|r| r.id == id)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Agent Report not found"))?;
            if report.completion.is_some() || report.status != ReportStatus::Pending {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists, "Agent Report already completed; retry original request or use an explicit correction"));
            }
            let feedback = session.prepare_report_failure_feedback(&report, draft.clone())?;
            report.completion = Some(ReportCompletion {
                outcome: ReportOutcome::Failure,
                completed_at: crate::system_time()?.max(report.started_at),
                feedback_id: Some(feedback.value.id),
            });
            report.status = ReportStatus::Failure;
            let mut prepared = session.prepare_report_change(report)?;
            prepared.effects.extend(feedback.effects);
            prepared.dirty.extend(feedback.dirty);
            Ok(prepared)
        })
    }

    /// Appends an independent human assessment without replacing Agent declarations or metrics.
    pub fn interpret_report(
        &self,
        request_id: &str,
        id: ReportId,
        draft: ReportInterpretationDraft,
    ) -> io::Result<IdentifiedOutcome<AgentReport>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "report-interpretation/v1",
            &(id, &draft),
            || {
                validate_interpretation(&draft)?;
                let mut report = session
                    .stored_reports()?
                    .into_iter()
                    .find(|r| r.id == id)
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::NotFound, "Agent Report not found")
                    })?;
                report.interpretations.push(ReportInterpretation {
                    activity_sequence: session.next_report_activity_sequence()?,
                    reviewer: draft.reviewer.clone(),
                    interpretation: draft.interpretation.clone(),
                    recorded_at: crate::system_time()?.max(report.started_at),
                });
                session.prepare_report_change(report)
            },
        )
    }
}

pub(crate) fn validate_interpretation(draft: &ReportInterpretationDraft) -> io::Result<()> {
    if draft.reviewer.trim().is_empty()
        || draft.reviewer.len() > 1024
        || draft.interpretation.trim().is_empty()
        || draft.interpretation.len() > 16_384
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "interpretation requires reviewer (1..1024 bytes) and assessment (1..16384 bytes)",
        ));
    }
    Ok(())
}

pub(crate) fn validate_report_declarations(report: &AgentReport) -> io::Result<()> {
    match &report.completion {
        None if report.status == ReportStatus::Pending && report.corrections.is_empty() => {}
        Some(completion)
            if report
                .corrections
                .last()
                .map_or(completion.outcome, |c| c.outcome)
                .status()
                == report.status
                && completion.completed_at >= report.started_at
                && (completion.outcome == ReportOutcome::Failure)
                    == completion.feedback_id.is_some() => {}
        _ => {
            return Err(invalid(
                "report completion requires matching outcome and Failure Feedback",
            ));
        }
    }
    let completion_event = report
        .activity
        .iter()
        .find(|e| e.status != ReportStatus::Pending);
    if completion_event.map(|e| e.status) != report.completion.as_ref().map(|c| c.outcome.status())
    {
        return Err(invalid(
            "original completion disagrees with first terminal event",
        ));
    }
    let mut previous_sequence = completion_event.map_or(0, |e| e.sequence);
    let mut previous_time = report
        .completion
        .as_ref()
        .map_or(report.started_at, |c| c.completed_at);
    let mut previous_status = report
        .completion
        .as_ref()
        .map_or(ReportStatus::Pending, |c| c.outcome.status());
    let mut feedback_ids = std::collections::BTreeSet::new();
    if let Some(id) = report.completion.as_ref().and_then(|c| c.feedback_id) {
        feedback_ids.insert(id);
    }
    for correction in &report.corrections {
        validate_correction(report, &correction.agent, &correction.reason)?;
        if correction.activity_sequence <= previous_sequence
            || correction.recorded_at < previous_time
            || (correction.outcome == ReportOutcome::Failure) != correction.feedback_id.is_some()
            || correction
                .feedback_id
                .is_some_and(|id| !feedback_ids.insert(id))
            || !report.activity.iter().any(|e| {
                e.sequence == correction.activity_sequence
                    && e.previous_status == Some(previous_status)
                    && e.status == correction.outcome.status()
            })
        {
            return Err(invalid(
                "invalid correction declaration, time, event or Failure Feedback",
            ));
        }
        previous_sequence = correction.activity_sequence;
        previous_time = correction.recorded_at;
        previous_status = correction.outcome.status();
    }
    for event in report
        .activity
        .iter()
        .filter(|e| e.previous_status.is_some_and(|s| s != e.status))
    {
        if Some(event) != completion_event
            && !report
                .corrections
                .iter()
                .any(|c| c.activity_sequence == event.sequence)
        {
            return Err(invalid("report transition has no retained declaration"));
        }
    }
    let mut previous_sequence = 0;
    for interpretation in &report.interpretations {
        validate_interpretation(&ReportInterpretationDraft {
            reviewer: interpretation.reviewer.clone(),
            interpretation: interpretation.interpretation.clone(),
        })?;
        if interpretation.activity_sequence <= previous_sequence
            || report
                .corrections
                .iter()
                .any(|c| c.activity_sequence == interpretation.activity_sequence)
            || interpretation.recorded_at < report.started_at
            || !report.activity.iter().any(|event| {
                event.sequence == interpretation.activity_sequence
                    && event.previous_status == Some(event.status)
            })
        {
            return Err(invalid(
                "interpretation has invalid time or declaration event",
            ));
        }
        previous_sequence = interpretation.activity_sequence;
    }
    Ok(())
}

fn validate_correction(report: &AgentReport, agent: &str, reason: &str) -> io::Result<()> {
    if agent != report.start.agent || reason.trim().is_empty() || reason.len() > 16_384 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "correction requires the original reporting Agent and a nonblank reason (1..16384 bytes)",
        ));
    }
    Ok(())
}

impl AgentReport {
    pub(crate) fn failure_feedback_ids(&self) -> impl Iterator<Item = FeedbackId> + '_ {
        self.completion
            .iter()
            .filter_map(|c| c.feedback_id)
            .chain(self.corrections.iter().filter_map(|c| c.feedback_id))
    }
}

pub(crate) fn validate_linked_feedback(
    report: &AgentReport,
    snapshot: &ApplicationSnapshot,
    feedback: &Feedback,
    trace: Option<&RetrievalTrace>,
) -> io::Result<()> {
    if feedback.report_id != Some(report.id)
        || feedback.experience_id != report.experience_id
        || snapshot.id != report.snapshot_id
        || snapshot.selection.experience.experience_id != report.experience_id
        || feedback.outcome != FeedbackOutcome::Unhelpful
        || feedback.bundle_references != snapshot.selection.experience.bundle_references
    {
        return Err(invalid(
            "linked Feedback disagrees with application evidence",
        ));
    }
    if feedback.trace_id != trace.map(|t| t.id) {
        return Err(invalid(
            "linked Feedback references missing Retrieval Trace",
        ));
    }
    if let Some(trace) = trace {
        let selected = trace
            .results
            .iter()
            .find(|r| r.experience.id == report.experience_id)
            .ok_or_else(|| invalid("diagnostic trace did not return selected Experience"))?;
        if ApplicationSelection::capture(&selected.experience, selected.bundles.clone())?.evidence()
            != snapshot.selection
            || selected.experience.statistics_group != report.statistics_group
        {
            return Err(invalid(
                "diagnostic trace does not match selected application evidence",
            ));
        }
    }
    crate::feedback::validate_feedback(feedback).map_err(invalid)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
