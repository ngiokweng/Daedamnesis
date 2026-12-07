//! Applicability command adaptation over the Workspace application service.

use std::io;

use daedamnesis::{
    Applicability, ExperienceDraft, ExperienceId, ExperienceStateToken, Review, ReviewedSplit,
    RevisionContext, Workspace,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CliError;

pub(super) enum Command {
    Narrow(NarrowInput),
    Split(SplitInput),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SplitInput {
    request_id: String,
    source_experience_id: ExperienceId,
    expected_state: ExperienceStateToken,
    content: String,
    applicability: Applicability,
    tags: Vec<String>,
    review: Review,
    distinct_knowledge: String,
    context: RevisionContext,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NarrowInput {
    request_id: String,
    experience_id: ExperienceId,
    expected_state: ExperienceStateToken,
    applicability: Applicability,
    context: RevisionContext,
}

pub(super) fn parse(command: &str) -> Result<Command, CliError> {
    match command {
        "narrow-applicability" => serde_json::from_reader(io::stdin().lock())
            .map(Command::Narrow)
            .map_err(|error| {
                CliError::invalid(format!("{command} requires JSON on stdin: {error}"))
            }),
        "split-experience" => serde_json::from_reader(io::stdin().lock())
            .map(Command::Split)
            .map_err(|error| {
                CliError::invalid(format!("{command} requires JSON on stdin: {error}"))
            }),
        _ => unreachable!(),
    }
}

impl Command {
    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        match self {
            Self::Split(input) => {
                let outcome = workspace
                    .split_experience_identified(
                        &input.request_id,
                        input.source_experience_id,
                        input.expected_state.clone(),
                        ReviewedSplit {
                            draft: ExperienceDraft {
                                content: input.content.clone(),
                                applicability: input.applicability.clone(),
                                tags: input.tags.clone(),
                            },
                            review: input.review.clone(),
                            distinct_knowledge: input.distinct_knowledge.clone(),
                            context: input.context.clone(),
                        },
                    )
                    .map_err(error)?;
                Ok(json!({"experience": outcome.value, "replayed": outcome.replayed}))
            }
            Self::Narrow(input) => {
                let outcome = workspace
                    .narrow_applicability_identified(
                        &input.request_id,
                        input.experience_id,
                        input.expected_state.clone(),
                        input.applicability.clone(),
                        input.context.clone(),
                    )
                    .map_err(error)?;
                Ok(json!({"experience": outcome.value.experience,
                    "state_token": outcome.value.state_token, "replayed": outcome.replayed}))
            }
        }
    }
}

fn error(error: io::Error) -> CliError {
    let (code, exit) = match error.kind() {
        io::ErrorKind::WouldBlock => ("stale_state", 6),
        io::ErrorKind::AlreadyExists => ("request_conflict", 5),
        io::ErrorKind::NotFound => ("not_found", 3),
        io::ErrorKind::InvalidInput => ("invalid_input", 2),
        _ => ("persistence_error", 1),
    };
    CliError {
        code,
        exit,
        message: error.to_string(),
    }
}

pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().push(json!({
        "usage": "split-experience",
        "description": "Admit explicitly distinct reviewed knowledge with diagnosed source provenance; JSON on stdin. Source content, history and Bundle pins are preserved.",
        "input": {"request_id": "exact nonblank request string", "source_experience_id": "source Experience UUID", "expected_state": "state_token copied from source current read", "content": "independently reusable distinct knowledge", "applicability": {"facets": {}, "conditions": []}, "tags": [], "review": "human", "distinct_knowledge": "how the underlying knowledge differs, 1..1024 bytes", "context": {"reason": "why this split is needed", "summary": "what knowledge was separated", "triggering_feedback": "confirmed/reclassified Applicability or content Feedback UUID belonging to source"}},
        "result": {"experience": "original admitted Experience with split_origin source provenance and its own review_source; no inherited Bundle pins", "replayed": "whether this is a committed retry"}
    }));
    help["commands"].as_array_mut().unwrap().push(json!({
        "usage": "narrow-applicability",
        "description": "Narrow existing knowledge after diagnosed Applicability Feedback; JSON on stdin.",
        "input": {"request_id": "exact nonblank request string", "experience_id": "Experience UUID", "expected_state": "state_token copied from current read", "applicability": {"facets": {}, "conditions": ["new restriction"]}, "context": {"reason": "why the change is needed", "summary": "what changed", "triggering_feedback": "confirmed/reclassified Applicability Feedback UUID belonging to this Experience"}},
        "result": {"experience": "original narrowed Experience with revision and pre-change snapshot", "state_token": "original resulting token", "replayed": "whether this is a committed retry"}
    }));
    help["applicability_maintenance"] = json!(
        "narrow-applicability requires a strict narrowing: retain every existing facet and condition and add a restriction. context requires nonblank reason and summary of at most 1024 bytes and triggering_feedback from the source Experience with a confirmed/reclassified applicability_mismatch diagnosis. Both source state and evidence are checked under the workspace lock. Use expected_state from a current read and a nonblank request_id. Stale new requests fail with stale_state. Identical committed retries replay the original result before state/evidence checks, even after subsequent maintenance; changed input with the same identifier fails with request_conflict. Rejected requests have no maintenance effect."
    );
    help["reviewed_splitting"] = json!(
        "split-experience requires separately reviewed distinct content, a nonblank distinct_knowledge explanation of at most 1024 bytes, and confirmed/reclassified applicability_mismatch or experience_content_error Feedback belonging to source_experience_id. Review accepts human or {trusted_automation:{pipeline:nonblank name}} after actual external review; unreviewed is rejected. Copies differing from source content only in whitespace are rejected. split_origin retains source identity, distinct_knowledge, context and the diagnosis at admission. The new Experience has its own review_source and no inherited Bundle pins or history. A source read's expected_state and request_id are required. Identical retries return the original split, even after later source/Feedback changes; use different request identifiers for intentional new admissions. Invalid or stale requests admit nothing and leave the source unchanged."
    );
}
