//! Thin JSON adapter for confirmed pre-application registration and report reads.
use super::{CliError, RequestInput};
use daedamnesis::*;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{ffi::OsString, io};

pub(super) enum Command {
    Selection(ExperienceId),
    Start(String, ReportStart),
    Complete(CompletionInput),
    Correct(CorrectionInput),
    Interpret(InterpretationInput),
    Metrics(ExperienceId),
    Read(ReportId),
    List(ReportQuery),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CompletionInput {
    request_id: String,
    report_id: ReportId,
    outcome: ReportOutcome,
    feedback: Option<FailureFeedbackDraft>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InterpretationInput {
    request_id: String,
    report_id: ReportId,
    reviewer: String,
    interpretation: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CorrectionInput {
    request_id: String,
    report_id: ReportId,
    agent: String,
    reason: String,
    outcome: ReportOutcome,
    feedback: Option<FailureFeedbackDraft>,
}

impl Command {
    /// Parses report arguments and reads any required JSON from the selected source.
    pub(super) fn parse(args: &[OsString], input: &mut RequestInput) -> Result<Self, CliError> {
        match args.first().and_then(|a| a.to_str()) {
            Some("start") if args.len() == 1 => {
                let mut value: Value = input.read("report start")?;
                let request = value
                    .as_object_mut()
                    .and_then(|o| o.remove("request_id"))
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .ok_or_else(|| CliError::invalid("report start requires request_id"))?;
                Ok(Self::Start(
                    request,
                    serde_json::from_value(value).map_err(|e| CliError::invalid(e.to_string()))?,
                ))
            }
            Some("list") if args.len() == 1 => Ok(Self::List(input.read("report list")?)),
            Some("complete") if args.len() == 1 => {
                Ok(Self::Complete(input.read("report complete")?))
            }
            Some("correct") if args.len() == 1 => Ok(Self::Correct(input.read("report correct")?)),
            Some("interpret") if args.len() == 1 => {
                Ok(Self::Interpret(input.read("report interpret")?))
            }
            Some("metrics") if args.len() == 2 => Ok(Self::Metrics(
                args[1]
                    .to_str()
                    .and_then(|s| ExperienceId::parse_str(s).ok())
                    .ok_or_else(|| {
                        CliError::invalid("report metrics requires an Experience UUID")
                    })?,
            )),
            Some("read") if args.len() == 2 => Ok(Self::Read(
                args[1]
                    .to_str()
                    .and_then(|s| ReportId::parse_str(s).ok())
                    .ok_or_else(|| CliError::invalid("report read requires a report UUID"))?,
            )),
            Some("selection") if args.len() == 2 => Ok(Self::Selection(
                args[1]
                    .to_str()
                    .and_then(|s| ExperienceId::parse_str(s).ok())
                    .ok_or_else(|| {
                        CliError::invalid("report selection requires an Experience UUID")
                    })?,
            )),
            _ => Err(CliError::invalid(
                "expected report start|complete|correct|interpret|list (JSON stdin), report read REPORT_ID, or report selection|metrics EXPERIENCE_ID",
            )),
        }
    }
    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        match self {
            Self::Correct(input) => {
                let result = workspace
                    .correct_report(
                        &input.request_id,
                        input.report_id,
                        ReportCorrectionDraft {
                            agent: input.agent.clone(),
                            reason: input.reason.clone(),
                            outcome: input.outcome,
                            feedback: input.feedback.clone(),
                        },
                    )
                    .map_err(CliError::mutation)?;
                Ok(json!({"report": result.value, "replayed": result.replayed}))
            }
            Self::Complete(input) => {
                let result = match (input.outcome, &input.feedback) {
                    (ReportOutcome::Failure, Some(feedback)) => workspace.complete_failed_report(
                        &input.request_id,
                        input.report_id,
                        feedback.clone(),
                    ),
                    (ReportOutcome::Failure, None) => {
                        return Err(CliError::invalid("Failure requires feedback"));
                    }
                    (_, Some(_)) => {
                        return Err(CliError::invalid("feedback is only accepted for Failure"));
                    }
                    (_, None) => {
                        workspace.complete_report(&input.request_id, input.report_id, input.outcome)
                    }
                }
                .map_err(CliError::mutation)?;
                Ok(json!({"report":result.value,"replayed":result.replayed}))
            }
            Self::Interpret(input) => {
                let result = workspace
                    .interpret_report(
                        &input.request_id,
                        input.report_id,
                        ReportInterpretationDraft {
                            reviewer: input.reviewer.clone(),
                            interpretation: input.interpretation.clone(),
                        },
                    )
                    .map_err(CliError::mutation)?;
                Ok(json!({"report": result.value, "replayed": result.replayed}))
            }
            Self::Metrics(id) => workspace
                .read_report_metrics(*id)
                .map_err(CliError::mutation)?
                .map(|metrics| json!(metrics))
                .ok_or_else(|| {
                    CliError::mutation(io::Error::new(
                        io::ErrorKind::NotFound,
                        "Experience not found",
                    ))
                }),
            Self::Start(id, start) => {
                let result = workspace
                    .start_report(id, start.clone())
                    .map_err(CliError::mutation)?;
                Ok(
                    json!({"report":result.value,"replayed":result.replayed,"application_confirmed":true,"instruction":"Start is durably confirmed; this application may proceed. Preserve report.id for completion."}),
                )
            }
            Self::Selection(id) => workspace
                .read_application_selection(*id)
                .map_err(CliError::mutation)?
                .map(|s| json!(s))
                .ok_or_else(|| {
                    CliError::mutation(io::Error::new(
                        io::ErrorKind::NotFound,
                        "Experience not found",
                    ))
                }),
            Self::Read(id) => workspace
                .read_report(*id)
                .map_err(CliError::mutation)?
                .map(|s| json!(s))
                .ok_or_else(|| {
                    CliError::mutation(io::Error::new(
                        io::ErrorKind::NotFound,
                        "Agent Report not found",
                    ))
                }),
            Self::List(query) => Ok(json!(
                workspace
                    .list_reports(query.clone())
                    .map_err(CliError::mutation)?
            )),
        }
    }
}

pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().push(json!({"usage":"report start|complete|correct|interpret|list|read REPORT_ID|selection EXPERIENCE_ID|metrics EXPERIENCE_ID","description":"Register, complete, correct, review and inspect retained Agent Reports; CLI works independently of the GUI host."}));
    help["agent_reports"] = json!({
        "selection":"report selection EXPERIENCE_ID returns current complete application fields, exact Bundle-version context, content_id and statistics_group. content_id is portable exact-content identity, independent of maintenance state_token.",
        "start":{"request_id":"exact nonblank workspace-scoped retry identity","selection":{"source":"current","experience_id":"Experience UUID","content_id":"copy from report selection","statistics_group":"copy selected statistics_group from report selection"},"reason":"one concise sentence explaining use","agent":"reporting Agent identity","task":"analysis task identity","session":"analysis session identity"},
        "historical_selection":[{"source":"retrieved","experience_id":"Experience UUID returned by this trace","trace_id":"real original Retrieval Trace UUID"},{"source":"report","report_id":"previously registered Agent Report UUID with retained content and selected group"}],
        "confirmation":"Only apply after a successful response with application_confirmed=true. On error or uncertain response, retry exactly the same request identity and payload. If success remains unconfirmed, suspend this application. Storage and registration errors are not Experience failures.",
        "replay":"Same request and payload returns the original report, even after edits. Reusing a request identity with different input fails with request_conflict. A stale current content_id or statistics_group fails explicitly; historical selections never silently point to current content.",
        "read":"report read REPORT_ID returns report and full immutable snapshot. A Pending report never expires or becomes Failure because time passes.",
        "complete":{"request_id":"nonblank retry identity; reuse identical payload on uncertain response","report_id":"original report UUID","outcome":"success | failure | cancelled | inconclusive","feedback":"required only for failure: {analysis_context, initial_category, observation, trace_id?, external_result?}; selected Experience and pins derive from report snapshot, optional real trace must match selected evidence"},
        "correct":{"request_id":"nonblank retry identity; reuse identical payload on uncertain response","report_id":"existing completed report UUID","agent":"must exactly match original reporting Agent declaration; not authentication","reason":"required explanation of changed assessment","outcome":"success | failure | cancelled | inconclusive","feedback":"required exactly for failure; same diagnostic fields as complete. Earlier completions, corrections and Feedback remain retained; usage stays one."},
        "interpret":{"request_id":"nonblank retry identity","report_id":"report UUID","reviewer":"human reviewer name","interpretation":"independent assessment and rationale; never changes Agent outcome or counts"},
        "completion":"Completion preserves original start, selected evidence and system completion time. Success requires no Feedback or failure category. Different results require report correct with the original Agent identity and a reason; never overwrite the original completion by retrying.",
        "metrics":"report metrics EXPERIENCE_ID returns {statistics_group, lifetime, current_group}. Both metric objects contain usage, success, failure, pending, cancelled and inconclusive derived from validated latest effective report statuses; lifetime spans all groups and current_group includes only the current statistics_group. Each start counts once; late completion or correction stays in its selected group. Pending/Cancelled/Inconclusive contribute no success or failure.",
        "list":{"agent":"optional exact identity","task":"optional exact identity","session":"optional exact identity","status":"optional pending | success | failure | cancelled | inconclusive","experience_id":"optional Experience UUID","statistics_group":"optional exact selected group UUID, combined with other filters","offset":0,"page_size":25}
    });
}
