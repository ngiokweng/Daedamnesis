//! JSON adaptation for immutable original retrieval-result reads.

use std::io;

use daedamnesis::{ExperienceId, RetrievalTraceId, RetrievedExperienceRead, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CliError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    trace_id: RetrievalTraceId,
    experience_id: ExperienceId,
}

impl Input {
    pub(super) fn parse() -> Result<Self, CliError> {
        serde_json::from_reader(io::stdin().lock()).map_err(|error| {
            CliError::invalid(format!("full-read requires JSON on stdin: {error}"))
        })
    }

    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        match workspace
            .read_retrieved(self.trace_id, self.experience_id)
            .map_err(|error| CliError {
                code: "persistence_error",
                message: error.to_string(),
                exit: 1,
            })? {
            RetrievedExperienceRead::Found(result) => Ok(json!(result)),
            RetrievedExperienceRead::TraceNotFound => Err(CliError {
                code: "trace_not_found",
                message: format!(
                    "Retrieval Trace {} is unknown in this workspace",
                    self.trace_id
                ),
                exit: 3,
            }),
            RetrievedExperienceRead::ExperienceNotReturned => Err(CliError {
                code: "experience_not_returned",
                message: format!(
                    "Experience {} was not returned by Retrieval Trace {}; select an identity from that retrieval's summaries",
                    self.experience_id, self.trace_id
                ),
                exit: 3,
            }),
        }
    }
}

pub(super) fn help() -> Value {
    json!({
        "input": {"trace_id": "Retrieval Trace UUID from retrieve", "experience_id": "Experience UUID selected from that retrieval's returned summaries"},
        "result": {"result": "original complete RetrievalResult: experience, factors, bundles, feedback and conflicts", "current": {"changed_since_retrieval": "whether the current complete Experience differs from the captured record", "lifecycle": "current active | deprecated | retired"}},
        "description": "Return the original captured result even after maintenance snapshots expire. Exact pinned Bundle-version metadata and Usage Contracts are captured; actual Bundle packages and execution remain external. Current status is separate (null if the Experience is absent); use read EXPERIENCE_ID to deliberately inspect current content and its state_token. Reads do not modify old traces.",
        "changes": "changed_since_retrieval compares complete captured and current Experience records, including wording, applicability, pins, lifecycle and retained history. It cannot establish intervening edits reverted without retained evidence.",
        "errors": "Unknown trace: trace_not_found (exit 3). Existing trace without this Experience in its returned results, including excluded or truncated candidates: experience_not_returned (exit 3). Malformed UUIDs, missing or unexpected fields: invalid_input (exit 2)."
    })
}
