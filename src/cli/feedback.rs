//! Feedback request adaptation; validation and persisted evidence belong to Workspace.

use std::ffi::OsString;
use std::io;

use daedamnesis::{
    ExperienceId, ExternalBundleResult, FeedbackCategory, FeedbackDraft, FeedbackId,
    FeedbackOutcome, FeedbackTriage, IdentifiedOutcome, RetrievalTraceId, Workspace,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CliError;

pub(super) enum Command {
    Submit(SubmissionInput),
    Read(FeedbackId),
    Diagnostics(FeedbackId),
    Triage(FeedbackId, TriageInput),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TriageInput {
    request_id: Option<String>,
    triage: FeedbackTriage,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SubmissionInput {
    request_id: Option<String>,
    experience_id: ExperienceId,
    analysis_context: String,
    outcome: FeedbackOutcome,
    initial_category: FeedbackCategory,
    observation: String,
    trace_id: Option<RetrievalTraceId>,
    external_result: Option<ExternalBundleResult>,
}

impl SubmissionInput {
    fn draft(&self) -> FeedbackDraft {
        FeedbackDraft {
            experience_id: self.experience_id,
            analysis_context: self.analysis_context.clone(),
            outcome: self.outcome,
            initial_category: self.initial_category,
            observation: self.observation.clone(),
            trace_id: self.trace_id,
            external_result: self.external_result.clone(),
        }
    }
}

pub(super) fn parse(arguments: &[OsString]) -> Result<Command, CliError> {
    match (
        arguments.first().and_then(|value| value.to_str()),
        arguments.len(),
    ) {
        (Some("submit"), 1) => Ok(Command::Submit(
            serde_json::from_reader(io::stdin().lock()).map_err(|error| {
                CliError::invalid(format!(
                    "feedback submit requires a JSON report on stdin: {error}"
                ))
            })?,
        )),
        (Some(command @ ("read" | "diagnostics" | "triage")), 2) => {
            let id = arguments[1]
                .to_str()
                .and_then(|value| FeedbackId::parse_str(value).ok())
                .ok_or_else(|| {
                    CliError::invalid("feedback lookup requires a valid Feedback UUID")
                })?;
            Ok(match command {
                "read" => Command::Read(id),
                "diagnostics" => Command::Diagnostics(id),
                _ => Command::Triage(
                    id,
                    serde_json::from_reader(io::stdin().lock()).map_err(|error| {
                        CliError::invalid(format!(
                            "feedback triage requires a JSON diagnosis on stdin: {error}"
                        ))
                    })?,
                ),
            })
        }
        _ => Err(CliError::invalid(
            "expected feedback submit, feedback read FEEDBACK_ID, feedback diagnostics FEEDBACK_ID, or feedback triage FEEDBACK_ID; use --help for details",
        )),
    }
}

impl Command {
    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        match self {
            Self::Submit(input) => {
                let outcome =
                    match &input.request_id {
                        Some(id) => workspace.submit_feedback_identified(id, input.draft()),
                        None => workspace.submit_feedback(input.draft()).map(|value| {
                            IdentifiedOutcome {
                                value,
                                replayed: false,
                            }
                        }),
                    }
                    .map_err(domain_error)?;
                Ok(json!({"feedback": outcome.value, "replayed": outcome.replayed}))
            }
            Self::Read(id) => workspace
                .read_feedback(*id)
                .map_err(domain_error)?
                .map(|feedback| json!({"feedback": feedback}))
                .ok_or_else(|| missing(*id)),
            Self::Diagnostics(id) => workspace
                .feedback_diagnostics(*id)
                .map_err(domain_error)?
                .map(|diagnostics| json!(diagnostics))
                .ok_or_else(|| missing(*id)),
            Self::Triage(id, input) => {
                let outcome = match &input.request_id {
                    Some(request_id) => {
                        workspace.triage_feedback_identified(request_id, *id, input.triage.clone())
                    }
                    None => workspace
                        .triage_feedback(*id, input.triage.clone())
                        .map(|value| IdentifiedOutcome {
                            value,
                            replayed: false,
                        }),
                }
                .map_err(domain_error)?;
                Ok(json!({"feedback": outcome.value, "replayed": outcome.replayed}))
            }
        }
    }
}

fn missing(id: FeedbackId) -> CliError {
    CliError {
        code: "not_found",
        message: format!("Feedback {id} does not exist"),
        exit: 3,
    }
}

fn domain_error(error: io::Error) -> CliError {
    let (code, exit) = match error.kind() {
        io::ErrorKind::InvalidInput => ("invalid_input", 2),
        io::ErrorKind::NotFound => ("not_found", 3),
        io::ErrorKind::AlreadyExists => ("request_conflict", 5),
        _ => ("persistence_error", 1),
    };
    CliError {
        code,
        message: error.to_string(),
        exit,
    }
}

pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().extend([
        json!({"usage": "feedback submit", "description": "Record a contextual observation from JSON on stdin. Feedback is diagnostic evidence and creates no application usage or ranking evidence; unhelpful and irrelevant observations also require maintenance review. Knowledge remains unchanged.", "input": {"request_id": "optional nonblank workspace-scoped request string", "experience_id": "existing Experience UUID", "analysis_context": "nonblank concrete analysis situation", "outcome": "helpful", "initial_category": "retrieval_mismatch", "observation": "nonblank observed outcome and evidence", "trace_id": "optional related Retrieval Trace UUID, or null", "external_result": {"reference": {"id": "Bundle UUID", "version": "exact version pinned in reported context"}, "runner": "nonblank external runner name", "outcome": "failed", "diagnostics": "nonblank opaque external result"}}, "result": {"feedback": "complete original Feedback record, initially reported", "replayed": "true for an identical committed retry"}}),
        json!({"usage": "feedback read FEEDBACK_ID", "description": "Read the persisted report and current triage by Feedback UUID.", "result": {"feedback": "complete Feedback record"}}),
        json!({"usage": "feedback diagnostics FEEDBACK_ID", "description": "Read the report and its exact original Retrieval Trace, including query, candidates, exclusions, ranking and captured results. Retrieval is never rerun.", "result": {"feedback": "complete Feedback record", "trace": "original linked Retrieval Trace, or null"}}),
        json!({"usage": "feedback triage FEEDBACK_ID", "description": "Record an explicit diagnosis from JSON on stdin. Initial classification remains immutable; triage does not perform maintenance.", "input": {"request_id": "optional nonblank workspace-scoped request string", "triage": {"confirmed": {"reason": "nonblank supporting evidence"}}}, "accepted_triage": [{"confirmed": {"reason": "nonblank supporting evidence"}}, {"reclassified": {"category": "a feedback_category distinct from initial_category", "reason": "nonblank supporting evidence"}}, {"unresolved": {"reason": "nonblank explanation of insufficient evidence"}}], "result": {"feedback": "Feedback with current diagnosis, or original result on replay", "replayed": "true for an identical committed retry"}}),
    ]);
    help["values"]["feedback_category"] = json!([
        FeedbackCategory::RetrievalMismatch,
        FeedbackCategory::ApplicabilityMismatch,
        FeedbackCategory::ExperienceContentError,
        FeedbackCategory::BundleError
    ]);
    help["values"]["feedback_outcome"] = json!([
        FeedbackOutcome::Helpful,
        FeedbackOutcome::Unhelpful,
        FeedbackOutcome::Irrelevant
    ]);
    help["values"]["external_execution_outcome"] = json!([
        daedamnesis::ExternalExecutionOutcome::Succeeded,
        daedamnesis::ExternalExecutionOutcome::Failed
    ]);
    help["feedback_policy"] = json!(
        "Submit experience_id, nonblank analysis_context and observation, outcome and initial_category. Optional trace_id must identify an original Retrieval Trace containing the Experience as a candidate, including an excluded expected result. Optional external_result must name an exact Bundle pin from that reported context, with nonblank runner and diagnostics; execution remains external. Triage accepts confirmed, reclassified (a category different from initial_category), or unresolved, each with a nonblank reason. The initial_category and trace remain immutable. Negative Feedback creates diagnostic maintenance evidence without application usage or ranking counts while Experience content, Applicability, lifecycle, Bundle pins and retrieval rules remain unchanged. Supply optional request_id for submission or triage: an identical retry returns the original Feedback result with replayed=true even after later triage. Changed payload or another operation with that identifier fails as request_conflict. Omit request_id for a new operation; use distinct identifiers for intentionally similar reports."
    );
}
