//! Explicit disagreement without merging or replacing independently reviewed Experiences.

use std::{fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::replay::{MutationEffect, PreparedMutation};
use crate::{
    CandidateTrace, ConflictId, ExperienceId, ExperienceStateToken, IdentifiedOutcome,
    WorkspaceSession,
};

/// Maximum conflict contexts accompanying one complete retrieval result.
pub const MAX_VISIBLE_CONFLICTS: usize = 5;

/// Immutable maintainer declaration that two independent Experiences disagree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperienceConflict {
    /// Stable identity for interchange and historical retrieval context.
    pub id: ConflictId,
    /// First Experience, in stable identity order.
    pub left: ExperienceId,
    /// Other independently addressable Experience.
    pub right: ExperienceId,
    /// Why the conclusions conflict, at most 1024 bytes.
    pub reason: String,
}

/// A declared disagreement with its peer's captured filtering and ranking inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictContext {
    /// Explicit declaration, never inferred from content or similarity.
    pub conflict: ExperienceConflict,
    /// Peer metadata, including exclusion reasons even when it falls outside the result bound.
    pub peer: CandidateTrace,
}

/// Bounded visibility; the total announces additional declarations without loading peer content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictSummary {
    /// Number of declared conflicts involving this Experience.
    pub total: usize,
    /// At most five declarations in stable identity order, with peer ranking context.
    pub entries: Vec<ConflictContext>,
}

impl WorkspaceSession {
    pub(crate) fn declare_conflict(
        &self,
        left: ExperienceId,
        right: ExperienceId,
        reason: String,
    ) -> io::Result<ExperienceConflict> {
        let conflict = self.prepare_conflict(left, right, reason)?;
        let directory = self.experiences.parent().unwrap().join("conflicts");
        fs::create_dir_all(&directory)?;
        crate::atomic_json::write(
            &directory.join(format!("{}.json", conflict.id)),
            &conflict,
            crate::atomic_json::Publication::Create,
        )?;
        Ok(conflict)
    }

    fn prepare_conflict(
        &self,
        left: ExperienceId,
        right: ExperienceId,
        reason: String,
    ) -> io::Result<ExperienceConflict> {
        if left == right
            || self.read(left)?.is_none()
            || self.read(right)?.is_none()
            || reason.trim().is_empty()
            || reason.len() > crate::MAX_REVISION_TEXT_BYTES
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "conflict requires two known distinct Experiences and a reason of 1..1024 bytes",
            ));
        }
        Ok(ExperienceConflict {
            id: ConflictId::new_v4(),
            left: left.min(right),
            right: left.max(right),
            reason,
        })
    }

    pub(crate) fn stored_conflicts(&self) -> io::Result<Vec<ExperienceConflict>> {
        crate::interchange::records(
            &self.experiences.parent().unwrap().join("conflicts"),
            false,
            |c: &ExperienceConflict| c.id.to_string(),
        )
    }
}

impl crate::Workspace {
    /// Declares disagreement once using current read tokens for both Experiences.
    /// Returns the original declaration on identical retries before checking current state.
    /// New stale requests fail with `WouldBlock`; neither Experience is modified.
    pub fn declare_conflict_identified(
        &self,
        request_id: &str,
        left: ExperienceId,
        expected_left_state: ExperienceStateToken,
        right: ExperienceId,
        expected_right_state: ExperienceStateToken,
        reason: String,
    ) -> io::Result<IdentifiedOutcome<ExperienceConflict>> {
        let session = self.session()?;
        session.identified(
            request_id,
            "declare-conflict/v1",
            &(
                &left,
                &expected_left_state,
                &right,
                &expected_right_state,
                &reason,
            ),
            || {
                let conflict = session.prepare_conflict(left, right, reason.clone())?;
                session.require_current(left, &expected_left_state)?;
                session.require_current(right, &expected_right_state)?;
                Ok(PreparedMutation {
                    effects: vec![MutationEffect::Create {
                        path: PathBuf::from("conflicts").join(format!("{}.json", conflict.id)),
                        value: serde_json::to_value(&conflict)?,
                    }],
                    dirty: vec![],
                    value: conflict,
                })
            },
        )
    }

    /// Declares disagreement between existing distinct Experiences without changing their content.
    pub fn declare_conflict(
        &self,
        left: ExperienceId,
        right: ExperienceId,
        reason: String,
    ) -> io::Result<ExperienceConflict> {
        self.session()?.declare_conflict(left, right, reason)
    }
}
