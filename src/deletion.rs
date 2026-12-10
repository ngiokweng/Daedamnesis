//! Guarded permanent deletion, separate from the retained Retired lifecycle.

use crate::replay::{MutationEffect, PreparedMutation};
use crate::{ExperienceId, ExperienceStateToken, IdentifiedOutcome, Workspace};
use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf};

/// An authoritative retained record preventing permanent deletion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperienceReference {
    /// Evidence collection, suitable for explaining why deletion is refused.
    pub collection: String,
    /// Stable identity of the retained record.
    pub record_id: String,
}

/// Persisted result of a guarded permanent-deletion decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ExperienceDeletion {
    /// The Experience and its disposable derived state have been removed.
    Deleted { experience_id: ExperienceId },
    /// Retained external records prohibit deletion; Retired remains available.
    Referenced {
        experience_id: ExperienceId,
        references: Vec<ExperienceReference>,
    },
}

impl Workspace {
    /// Permanently removes an unreferenced Experience against a current state token.
    /// Validation, reference discovery and removal share the cross-process lock. Identical
    /// requests replay the original outcome; a refused decision needs a new request to retry.
    pub fn delete_experience_identified(
        &self,
        request_id: &str,
        id: ExperienceId,
        expected_state: ExperienceStateToken,
    ) -> io::Result<IdentifiedOutcome<ExperienceDeletion>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "delete-experience/v1",
            &(&id, &expected_state),
            || {
                session.require_current(id, &expected_state)?;
                let references = session.experience_reference_records(id)?;
                if !references.is_empty() {
                    return Ok(PreparedMutation {
                        value: ExperienceDeletion::Referenced {
                            experience_id: id,
                            references,
                        },
                        effects: vec![],
                        dirty: vec![],
                    });
                }
                // Derived summaries must disappear with the record: orphan retrieval JSON would
                // otherwise make the next retrieval fail before it can rebuild the index.
                let paths = [
                    PathBuf::from("experiences").join(format!("{id}.json")),
                    crate::WorkspaceSession::state_path(id),
                    PathBuf::from("retrieval-index").join(format!("{id}.json")),
                    PathBuf::from("retrieval-index").join(format!("{id}.dirty")),
                    PathBuf::from("feedback/summaries").join(format!("{id}.json")),
                    PathBuf::from("feedback/summaries").join(format!("{id}.dirty")),
                ];
                Ok(PreparedMutation {
                    value: ExperienceDeletion::Deleted { experience_id: id },
                    effects: paths
                        .into_iter()
                        .map(|path| MutationEffect::Remove { path })
                        .collect(),
                    dirty: vec![],
                })
            },
        )
    }
}
