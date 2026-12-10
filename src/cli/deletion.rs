//! Thin permanent-deletion command; reference and stale checks belong to Workspace.
use super::CliError;
use daedamnesis::{ExperienceId, ExperienceStateToken, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    request_id: String,
    experience_id: ExperienceId,
    expected_state: ExperienceStateToken,
}

impl Input {
    pub(super) fn parse() -> Result<Self, CliError> {
        serde_json::from_reader(io::stdin().lock()).map_err(|error| {
            CliError::invalid(format!("delete-experience requires JSON on stdin: {error}"))
        })
    }
    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        let result = workspace
            .delete_experience_identified(
                &self.request_id,
                self.experience_id,
                self.expected_state.clone(),
            )
            .map_err(CliError::mutation)?;
        Ok(json!(result))
    }
}

pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().push(json!({"usage":"delete-experience", "description":"Permanently delete only an unreferenced Experience; ordinary removal uses lifecycle Retired. JSON stdin requires request_id, experience_id and expected_state copied from read. Returns value.status deleted or referenced with retained record identities; never cascades evidence deletion. Exact retries replay the original decision, including refusal; reread and use a new request to reconsider."}));
}
