//! Explicit disagreement without merging or replacing independently reviewed Experiences.

use std::{fs, io};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{CandidateTrace, ExperienceId, Workspace};

/// Maximum conflict contexts accompanying one complete retrieval result.
pub const MAX_VISIBLE_CONFLICTS: usize = 5;

/// Immutable maintainer declaration that two independent Experiences disagree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperienceConflict {
    /// Stable identity for interchange and historical retrieval context.
    pub id: Uuid,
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

impl Workspace {
    /// Declares disagreement between existing distinct Experiences without changing their content.
    pub fn declare_conflict(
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
        let conflict = ExperienceConflict {
            id: Uuid::new_v4(),
            left: left.min(right),
            right: left.max(right),
            reason,
        };
        let directory = self.experiences.parent().unwrap().join("conflicts");
        fs::create_dir_all(&directory)?;
        let mut pending = tempfile::NamedTempFile::new_in(&directory)?;
        serde_json::to_writer(pending.as_file_mut(), &conflict)?;
        pending.as_file().sync_all()?;
        pending
            .persist_noclobber(directory.join(format!("{}.json", conflict.id)))
            .map_err(|error| error.error)?;
        Ok(conflict)
    }

    pub(crate) fn stored_conflicts(&self) -> io::Result<Vec<ExperienceConflict>> {
        crate::interchange::records(
            &self.experiences.parent().unwrap().join("conflicts"),
            false,
            |c: &ExperienceConflict| c.id.to_string(),
        )
    }
}
