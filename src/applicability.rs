//! Coordinated, retry-safe maintenance of applicability and distinct reviewed knowledge.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::replay::{MutationEffect, PreparedMutation};

use crate::{
    Applicability, CurrentExperience, Experience, ExperienceDraft, ExperienceId,
    ExperienceStateToken, IdentifiedOutcome, Review, RevisionContext, Workspace,
};

/// Independently reviewed distinct knowledge proposed for admission with source provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedSplit {
    /// New knowledge content, Applicability and tags; source pins are never copied.
    pub draft: ExperienceDraft,
    /// Explicit external review declaration for the new knowledge.
    pub review: Review,
    /// Why the new knowledge differs from the source, at most 1024 bytes.
    pub distinct_knowledge: String,
    /// Reason, summary and diagnosed source Feedback causing the split.
    pub context: RevisionContext,
}

impl Workspace {
    /// Admits a distinct reviewed Experience once while retaining diagnosed source provenance.
    /// New requests require the source's current-state token; committed retries replay even
    /// after the source or its Feedback changes. The source's content, pins and history remain intact.
    pub fn split_experience_identified(
        &self,
        request_id: &str,
        source_id: ExperienceId,
        expected_state: ExperienceStateToken,
        split: ReviewedSplit,
    ) -> io::Result<IdentifiedOutcome<Experience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "split-experience/v1",
            &(&source_id, &expected_state, &split),
            || {
                session.require_current(source_id, &expected_state)?;
                let experience = session.prepare_split_experience(
                    source_id,
                    split.draft.clone(),
                    split.review.clone(),
                    split.distinct_knowledge.clone(),
                    split.context.clone(),
                )?;
                Ok(PreparedMutation {
                    effects: vec![MutationEffect::Create {
                        path: PathBuf::from("experiences").join(format!("{}.json", experience.id)),
                        value: serde_json::to_value(&experience)?,
                    }],
                    dirty: vec![
                        PathBuf::from("retrieval-index").join(format!("{}.dirty", experience.id)),
                    ],
                    value: experience,
                })
            },
        )
    }

    /// Narrows Applicability using diagnosed source Feedback and the current read's token.
    /// Identical retries replay the original result before checking the source's current state.
    pub fn narrow_applicability_identified(
        &self,
        request_id: &str,
        id: ExperienceId,
        expected_state: ExperienceStateToken,
        applicability: Applicability,
        context: RevisionContext,
    ) -> io::Result<IdentifiedOutcome<CurrentExperience>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "narrow-applicability/v1",
            &(&id, &expected_state, &applicability, &context),
            || {
                let previous = session.require_current(id, &expected_state)?;
                let experience = session.prepare_narrow_applicability(
                    id,
                    applicability.clone(),
                    context.clone(),
                )?;
                session.prepare_experience_change(previous, experience)
            },
        )
    }
}
