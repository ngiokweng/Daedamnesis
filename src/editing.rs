//! Reviewed admission with initial pins and explicit general Experience maintenance.

use std::{io, path::PathBuf};

use crate::maintenance::canonicalize_pins;
use crate::replay::{MutationEffect, PreparedMutation};
use crate::*;
use serde::{Deserialize, Serialize};

/// Caller-declared meaning of changes to body or free-text Applicability conditions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ContentChange {
    /// Wording, formatting, or typo correction that preserves the method and conditions.
    TextualCorrection,
    /// Deliberate change to the method or applicable context, with bounded causal history.
    MeaningfulRevision(RevisionContext),
}

/// Independently editable current fields; pins and lifecycle use separate maintenance operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExperienceEdit {
    /// Nonblank recognizable title.
    pub title: String,
    /// Nonblank Markdown method or conclusion.
    pub content: String,
    /// Structured facets and author-supplied conditions.
    pub applicability: Applicability,
    /// Valid project-specific labels.
    pub tags: Vec<String>,
    /// Required for changed body or conditions; structured facet changes require meaningful context.
    pub change: Option<ContentChange>,
}

impl Workspace {
    /// Updates independent fields once against a current read, preserving replay and stale protection.
    /// Missing text classification or cosmetic classification of facet changes is rejected before publication.
    pub fn update_experience_identified(
        &self,
        request_id: &str,
        id: ExperienceId,
        expected_state: ExperienceStateToken,
        edit: ExperienceEdit,
    ) -> io::Result<IdentifiedOutcome<CurrentExperience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "update-experience/v1",
            &(&id, &expected_state, &edit),
            || {
                let previous = session.require_current(id, &expected_state)?;
                let experience =
                    session.prepare_experience_edit(previous.experience.clone(), edit.clone())?;
                session.prepare_experience_change(previous, experience)
            },
        )
    }
    /// Admits reviewed knowledge and validated initial pins in one replayable decision.
    /// Returns the admitted record and its current-state precondition; no repinning revision is added.
    pub fn admit_with_references_identified(
        &self,
        request_id: &str,
        draft: ExperienceDraft,
        review: Review,
        references: Vec<BundleReference>,
    ) -> io::Result<IdentifiedOutcome<CurrentExperience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "admit-with-references/v1",
            &(&draft, &review, &references),
            || {
                let mut experience =
                    WorkspaceSession::prepare_experience(draft.clone(), review.clone())?;
                session.validate_bundle_references(&references)?;
                experience.bundle_references = references.clone();
                canonicalize_pins(&mut experience.bundle_references);
                let state_token = ExperienceStateToken::fresh();
                let id = experience.id;
                Ok(PreparedMutation {
                    effects: vec![
                        MutationEffect::Create {
                            path: PathBuf::from("experiences").join(format!("{id}.json")),
                            value: serde_json::to_value(&experience)?,
                        },
                        MutationEffect::Create {
                            path: WorkspaceSession::state_path(id),
                            value: serde_json::to_value(&state_token)?,
                        },
                    ],
                    dirty: vec![PathBuf::from("retrieval-index").join(format!("{id}.dirty"))],
                    value: CurrentExperience {
                        experience,
                        state_token,
                    },
                })
            },
        )
    }
}

impl WorkspaceSession {
    pub(crate) fn prepare_experience_edit(
        &self,
        mut experience: Experience,
        edit: ExperienceEdit,
    ) -> io::Result<Experience> {
        let invalid = |message| io::Error::new(io::ErrorKind::InvalidInput, message);
        if edit.title.trim().is_empty() || edit.content.trim().is_empty() {
            return Err(invalid("Experience title and content must not be blank"));
        }
        if edit.tags.iter().any(|tag| !crate::valid_tag(tag)) {
            return Err(invalid("invalid Experience tag"));
        }
        let text_changed = experience.content != edit.content
            || experience.applicability.conditions != edit.applicability.conditions;
        let facets_changed = experience.applicability.facets != edit.applicability.facets;
        if text_changed && edit.change.is_none() {
            return Err(invalid(
                "body or free-text conditions changes require explicit textual_correction or meaningful_revision",
            ));
        }
        if facets_changed && !matches!(edit.change, Some(ContentChange::MeaningfulRevision(_))) {
            return Err(invalid(
                "structured Applicability facet changes require meaningful_revision with reason and summary",
            ));
        }
        let context = match edit.change {
            Some(ContentChange::MeaningfulRevision(context)) => {
                let category = self.validate_revision_context(experience.id, &context)?;
                Some((context, category))
            }
            _ => None,
        };
        let previous = experience.clone();
        experience.title = edit.title;
        experience.content = edit.content;
        experience.applicability = edit.applicability;
        experience.tags = edit.tags;
        if (text_changed || facets_changed)
            && let Some((context, category)) = context
        {
            self.record_revision(
                &mut experience,
                &previous,
                RevisionKind::ContentUpdated,
                context,
                category,
            );
        }
        Ok(experience)
    }
}
