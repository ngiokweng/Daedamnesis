//! JSON adaptation for explicit lifecycle maintenance and retained recovery history.

use std::io;

use daedamnesis::{
    ExperienceId, ExperienceStateToken, LifecycleState, RevisionContext, RevisionId, Workspace,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use super::CliError;

pub(super) enum Operation {
    Transition(TransitionInput),
    History(HistoryInput),
    Revision(RevisionInput),
    Snapshot(RevisionInput),
    Recover(RecoveryInput),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransitionInput {
    request_id: String,
    experience_id: ExperienceId,
    expected_state: ExperienceStateToken,
    target: LifecycleState,
    revision: RevisionContext,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HistoryInput {
    experience_id: ExperienceId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RevisionInput {
    experience_id: ExperienceId,
    revision_id: RevisionId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecoveryInput {
    request_id: String,
    experience_id: ExperienceId,
    expected_state: ExperienceStateToken,
    snapshot_id: RevisionId,
    revision: RevisionContext,
}

fn failure(error: io::Error) -> CliError {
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

fn input<T: DeserializeOwned>(command: &str) -> Result<T, CliError> {
    serde_json::from_reader(io::stdin().lock())
        .map_err(|error| CliError::invalid(format!("{command} requires JSON on stdin: {error}")))
}

fn unavailable(kind: &str) -> CliError {
    CliError {
        code: "not_found",
        exit: 3,
        message: format!(
            "{kind} is unknown or no longer retained; inspect history for available identities"
        ),
    }
}

impl Operation {
    pub(super) fn parse(command: &str) -> Result<Self, CliError> {
        match command {
            "lifecycle" => input(command).map(Self::Transition),
            "history" => input(command).map(Self::History),
            "revision" => input(command).map(Self::Revision),
            "snapshot" => input(command).map(Self::Snapshot),
            "recover-snapshot" => input(command).map(Self::Recover),
            _ => unreachable!(),
        }
    }

    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        match self {
            Self::Transition(input) => {
                let outcome = workspace
                    .transition_lifecycle_identified(
                        &input.request_id,
                        input.experience_id,
                        input.expected_state.clone(),
                        input.target,
                        input.revision.clone(),
                    )
                    .map_err(failure)?;
                Ok(json!({"experience": outcome.value.experience,
                    "state_token": outcome.value.state_token, "replayed": outcome.replayed}))
            }
            Self::Recover(input) => {
                let outcome = workspace
                    .recover_snapshot_identified(
                        &input.request_id,
                        input.experience_id,
                        input.expected_state.clone(),
                        input.snapshot_id,
                        input.revision.clone(),
                    )
                    .map_err(failure)?;
                Ok(json!({"experience": outcome.value.experience,
                    "state_token": outcome.value.state_token, "replayed": outcome.replayed}))
            }
            Self::History(input) => Ok(json!(
                workspace
                    .inspect_history(input.experience_id)
                    .map_err(failure)?
            )),
            Self::Revision(input) => Ok(json!(
                workspace
                    .inspect_revision(input.experience_id, input.revision_id)
                    .map_err(failure)?
                    .ok_or_else(|| unavailable("Revision Record"))?
            )),
            Self::Snapshot(input) => Ok(json!(
                workspace
                    .inspect_snapshot(input.experience_id, input.revision_id)
                    .map_err(failure)?
                    .ok_or_else(|| unavailable("Snapshot"))?
            )),
        }
    }
}

pub(super) fn help() -> Value {
    json!({
        "lifecycle": {"input": {"request_id": "nonblank exact workspace-local identifier",
            "experience_id": "Experience UUID", "expected_state": "state_token from current read",
            "target": "active | deprecated | retired", "revision": {"reason": "why lifecycle must change",
            "summary": "what changed", "triggering_feedback": null}},
            "description": "Explicit transition to a different state with reasoned bounded history. Retired Experiences remain directly readable and are excluded from ordinary retrieval."},
        "history": {"input": {"experience_id": "Experience UUID"},
            "result": "experience_id, up to 8 chronological revisions and 2 retained stable_snapshots with exact Bundle pins; wording edits create no history"},
        "revision": {"input": {"experience_id": "Experience UUID", "revision_id": "Revision UUID from history"},
            "result": "Retained Revision Record, including reason, triggering Feedback, classified cause and exact before/after Bundle pins. Records may outlive their recoverable snapshots."},
        "snapshot": {"input": {"experience_id": "Experience UUID", "revision_id": "Revision UUID from history"},
            "result": "Retained pre-change state, including content, applicability, lifecycle, reason, tags and exact Bundle pins"},
        "recover-snapshot": {"input": {"request_id": "nonblank exact workspace-local identifier",
            "experience_id": "Experience UUID", "expected_state": "state_token from current read",
            "snapshot_id": "retained snapshot revision_id", "revision": {"reason": "why recovery is needed",
            "summary": "what is restored", "triggering_feedback": null}},
            "description": "Restore the retained state after validating its exact Bundle versions; preserve provenance and record recovery as a new meaningful revision within the same bounds."},
        "input": "These commands read one JSON object from stdin through EOF. revision.reason and summary must contain 1..1024 bytes, with nonblank text. Optional triggering_feedback must belong to the Experience and have a confirmed or reclassified diagnosis.",
        "retry": "Mutations require request_id and expected_state from a current read. Identical committed retries return the original Experience/token before current-state or retention validation, including after later edits or snapshot expiry. Changed input with the same request_id fails with request_conflict; new stale requests fail with stale_state. Reread and reconsider with a new request identifier.",
        "unavailable": "Unknown Experiences and unknown or expired Revision Records or snapshots fail with not_found (exit 3); inspect history for available identities."
    })
}
