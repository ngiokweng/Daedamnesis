//! Exact Bundle pin command adaptation; Workspace owns validation, history and retry safety.

use std::io;

use daedamnesis::{
    BundleReference, ExperienceId, ExperienceStateToken, RevisionContext, Workspace,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CliError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    request_id: String,
    experience_id: ExperienceId,
    expected_state: ExperienceStateToken,
    references: Vec<BundleReference>,
    context: RevisionContext,
}

impl Input {
    pub(super) fn parse() -> Result<Self, CliError> {
        serde_json::from_reader(io::stdin().lock()).map_err(|error| {
            CliError::invalid(format!("set-bundle-pins requires JSON on stdin: {error}"))
        })
    }

    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        let outcome = workspace
            .set_bundle_references_identified(
                &self.request_id,
                self.experience_id,
                self.expected_state.clone(),
                self.references.clone(),
                self.context.clone(),
            )
            .map_err(|error| {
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
            })?;
        Ok(json!({"experience": outcome.value.experience,
            "state_token": outcome.value.state_token, "replayed": outcome.replayed}))
    }
}

pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().push(json!({
        "usage": "set-bundle-pins",
        "description": "Explicitly replace all exact Bundle pins from JSON on stdin with current-state checks and a meaningful revision.",
        "input": {"request_id": "exact nonblank workspace-scoped request string", "experience_id": "Experience UUID", "expected_state": "state_token copied from current read", "references": [{"id": "Bundle UUID", "version": "exact published version"}], "context": {"reason": "why pins change", "summary": "what changed", "triggering_feedback": null}},
        "result": {"experience": "original resulting Experience with bounded history", "state_token": "original resulting token", "replayed": "whether this is a committed retry"}
    }));
    help["bundle_pins"] = json!(
        "set-bundle-pins replaces the complete pin set; [] removes all pins. Every exact version must exist; unknown versions fail not_found without partial replacement. Order and duplicate references have no effect on the stored set. Equal sets create no revision or token change. context requires nonblank reason and summary of 1..1024 bytes; optional triggering_feedback must be a confirmed/reclassified report belonging to this Experience. Publishing a newer version never repins Experiences. Changed pins retain before/after references and a pre-change snapshot. Old Retrieval Traces retain their captured exact metadata and Usage Contracts for full-read and external-result Feedback. New stale requests fail stale_state; identical committed retries return the original result before current-state checks, even after later changes. Changing any input with the same request_id fails request_conflict. Historical or replayed tokens may be stale. Execution is external; use feedback submit external_result to report a related exact pin's outcome."
    );
}
