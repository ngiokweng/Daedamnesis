//! JSON adaptation for explicit disagreement between independently retained Experiences.

use std::io;

use daedamnesis::{ExperienceId, ExperienceStateToken, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CliError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Declaration {
    request_id: String,
    left: ExperienceId,
    expected_left_state: ExperienceStateToken,
    right: ExperienceId,
    expected_right_state: ExperienceStateToken,
    reason: String,
}

impl Declaration {
    pub(super) fn parse() -> Result<Self, CliError> {
        serde_json::from_reader(io::stdin().lock()).map_err(|error| {
            CliError::invalid(format!("declare-conflict requires JSON on stdin: {error}"))
        })
    }

    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        let outcome = workspace
            .declare_conflict_identified(
                &self.request_id,
                self.left,
                self.expected_left_state.clone(),
                self.right,
                self.expected_right_state.clone(),
                self.reason.clone(),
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
        Ok(json!({"conflict": outcome.value, "replayed": outcome.replayed}))
    }
}

pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().push(json!({
        "usage": "declare-conflict",
        "description": "Declare explicit disagreement without changing either Experience; JSON on stdin.",
        "input": {"request_id": "exact nonblank workspace-local identifier", "left": "Experience UUID",
            "expected_left_state": "state_token from current read of left", "right": "distinct Experience UUID",
            "expected_right_state": "state_token from current read of right", "reason": "why the knowledge disagrees, 1..1024 bytes"},
        "result": {"conflict": "original declaration with stable id, left/right in identity order and reason", "replayed": "whether this is a committed retry"}
    }));
    help["conflict_declarations"] = json!(
        "Both identities must exist and differ; reason must be nonblank and at most 1024 bytes. Copy both expected state tokens from current reads. Stale new requests fail with stale_state and publish nothing. Identical committed retries return the original declaration before state checks, even after later maintenance; changed input with the same request_id fails with request_conflict. Declarations preserve both Experiences' content and lifecycle. Retrieval summaries expose total conflict count and at most five peer contexts, including peers outside returned K or excluded by the query, without peer content."
    );
}
