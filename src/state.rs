//! Workspace-local current-state preconditions, independent of bounded domain history.

use std::{fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::atomic_json::{self, Publication};
use crate::replay::{MutationEffect, PreparedMutation};
use crate::{
    BundleReference, Experience, ExperienceId, IdentifiedOutcome, LifecycleState, RevisionContext,
    RevisionId, Workspace, WorkspaceSession,
};

/// Opaque workspace-local generation; callers must copy it from a current read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExperienceStateToken(String);

impl ExperienceStateToken {
    pub(crate) fn fresh() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }
}

/// A current Experience and its atomically observed stale-update precondition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentExperience {
    /// Complete current domain record, including retained history.
    pub experience: Experience,
    /// Generation changes on every actual Experience state change, including wording edits.
    pub state_token: ExperienceStateToken,
}

impl Workspace {
    /// Replaces exact Bundle pins once using the current read's token and revision context.
    /// All references are validated before publication; identical retries return the original
    /// record and token even after later maintenance. Stale new requests fail with `WouldBlock`.
    pub fn set_bundle_references_identified(
        &self,
        request_id: &str,
        id: ExperienceId,
        expected_state: ExperienceStateToken,
        references: Vec<BundleReference>,
        context: RevisionContext,
    ) -> io::Result<IdentifiedOutcome<CurrentExperience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "set-bundle-references/v1",
            &(&id, &expected_state, &references, &context),
            || {
                let previous = session.require_current(id, &expected_state)?;
                let experience =
                    session.prepare_bundle_references(id, references.clone(), context.clone())?;
                session.prepare_experience_change(previous, experience)
            },
        )
    }

    /// Restores a retained snapshot once against the current read's state token.
    /// Retained Bundle pins are validated and recovery creates a new bounded Revision Record.
    pub fn recover_snapshot_identified(
        &self,
        request_id: &str,
        id: ExperienceId,
        expected_state: ExperienceStateToken,
        snapshot_id: RevisionId,
        context: RevisionContext,
    ) -> io::Result<IdentifiedOutcome<CurrentExperience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "recover-snapshot/v1",
            &(&id, &expected_state, &snapshot_id, &context),
            || {
                let previous = session.require_current(id, &expected_state)?;
                let experience =
                    session.prepare_snapshot_recovery(id, snapshot_id, context.clone())?;
                session.prepare_experience_change(previous, experience)
            },
        )
    }

    /// Changes lifecycle once with a required reason and the current read's state token.
    /// Identical retries return the original result even after subsequent maintenance.
    pub fn transition_lifecycle_identified(
        &self,
        request_id: &str,
        id: ExperienceId,
        expected_state: ExperienceStateToken,
        target: LifecycleState,
        context: RevisionContext,
    ) -> io::Result<IdentifiedOutcome<CurrentExperience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "lifecycle/v1",
            &(&id, &expected_state, &target, &context),
            || {
                let previous = session.require_current(id, &expected_state)?;
                let experience =
                    session.prepare_lifecycle_transition(id, target, context.clone())?;
                session.prepare_experience_change(previous, experience)
            },
        )
    }

    /// Reads current content and a workspace-local precondition under one lock; unknown IDs return None.
    pub fn read_current(&self, id: ExperienceId) -> io::Result<Option<CurrentExperience>> {
        self.session()?.read_current(id)
    }

    /// Updates text once against `expected_state`, with explicit text-change semantics.
    /// Identical retries return the original record/token before checking current state.
    /// New stale requests fail with `WouldBlock`; reread and reconsider using a new request ID.
    pub fn update_content_identified(
        &self,
        request_id: &str,
        id: ExperienceId,
        expected_state: ExperienceStateToken,
        content: String,
        change: crate::ContentChange,
    ) -> io::Result<IdentifiedOutcome<CurrentExperience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "update-content/v1",
            &(&id, &expected_state, &content, &change),
            || {
                let previous = session.require_current(id, &expected_state)?;
                let experience =
                    session.prepare_content_update(id, content.clone(), change.clone())?;
                session.prepare_experience_change(previous, experience)
            },
        )
    }
}

impl WorkspaceSession {
    /// Imported identities use fresh local generations; identical local records keep theirs.
    pub(crate) fn prepare_import_state(
        &self,
        id: ExperienceId,
    ) -> io::Result<Option<MutationEffect>> {
        if self.stored_state_token(id)?.is_some() {
            return Ok(None);
        }
        Ok(Some(MutationEffect::Create {
            path: Self::state_path(id),
            value: serde_json::to_value(ExperienceStateToken::fresh())?,
        }))
    }

    pub(crate) fn read_current(&self, id: ExperienceId) -> io::Result<Option<CurrentExperience>> {
        let Some(experience) = self.read(id)? else {
            return Ok(None);
        };
        let state_token = match self.stored_state_token(id)? {
            Some(token) => token,
            None => self.rotate_state_token(id)?,
        };
        Ok(Some(CurrentExperience {
            experience,
            state_token,
        }))
    }

    pub(crate) fn state_path(id: ExperienceId) -> PathBuf {
        PathBuf::from(".experience-state").join(format!("{id}.json"))
    }

    fn stored_state_token(&self, id: ExperienceId) -> io::Result<Option<ExperienceStateToken>> {
        match fs::File::open(
            self.experiences
                .parent()
                .unwrap()
                .join(Self::state_path(id)),
        ) {
            Ok(file) => Ok(Some(serde_json::from_reader(io::BufReader::new(file))?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn rotate_state_token(&self, id: ExperienceId) -> io::Result<ExperienceStateToken> {
        let path = self
            .experiences
            .parent()
            .unwrap()
            .join(Self::state_path(id));
        fs::create_dir_all(path.parent().unwrap())?;
        let token = ExperienceStateToken::fresh();
        atomic_json::write(&path, &token, Publication::Replace)?;
        Ok(token)
    }

    /// Checks an already-issued token without writing anything during mutation preparation.
    pub(crate) fn require_current(
        &self,
        id: ExperienceId,
        expected: &ExperienceStateToken,
    ) -> io::Result<CurrentExperience> {
        let experience = self.read(id)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "unknown Experience identity")
        })?;
        if self.stored_state_token(id)?.as_ref() != Some(expected) {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Experience state changed; reread the current Experience and reconsider the edit with a new request_id",
            ));
        }
        Ok(CurrentExperience {
            experience,
            state_token: expected.clone(),
        })
    }

    /// Prepares content and generation together for the durable identified mutation decision.
    pub(crate) fn prepare_experience_change(
        &self,
        previous: CurrentExperience,
        mut experience: Experience,
    ) -> io::Result<PreparedMutation<CurrentExperience>> {
        if previous.experience == experience {
            return Ok(PreparedMutation {
                value: previous,
                effects: vec![],
                dirty: vec![],
            });
        }
        crate::maintain_experience_time(&previous.experience, &mut experience)?;
        let state_token = ExperienceStateToken::fresh();
        let id = experience.id;
        Ok(PreparedMutation {
            effects: vec![
                MutationEffect::Replace {
                    path: Self::state_path(id),
                    value: serde_json::to_value(&state_token)?,
                },
                MutationEffect::Replace {
                    path: PathBuf::from("experiences").join(format!("{id}.json")),
                    value: serde_json::to_value(&experience)?,
                },
            ],
            dirty: vec![PathBuf::from("retrieval-index").join(format!("{id}.dirty"))],
            value: CurrentExperience {
                experience,
                state_token,
            },
        })
    }
}
