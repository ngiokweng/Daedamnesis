//! Original retrieval-result reads with separately observed current Experience status.

use std::io;

use serde::{Deserialize, Serialize};

use crate::{ExperienceId, LifecycleState, RetrievalResult, RetrievalTraceId, Workspace};

/// A captured complete result and the current Experience status observed under the same lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievedExperience {
    /// Original content, evidence, exact Bundle-version metadata and Usage Contracts.
    /// Actual Bundle package bytes remain external to the workspace.
    pub result: RetrievalResult,
    /// Current status; absent if the captured Experience no longer exists locally.
    pub current: Option<RetrievedCurrentStatus>,
}

/// Current Experience status, separate from the original result used for selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievedCurrentStatus {
    /// Whether the current complete Experience differs from the captured record.
    /// This includes wording edits, applicability, pins, lifecycle and retained history.
    /// It does not claim to detect edits reverted without retained evidence.
    pub changed_since_retrieval: bool,
    /// Current lifecycle, including explicit retirement even when original content remains usable.
    pub lifecycle: LifecycleState,
}

/// Distinguishes an unknown trace from an Experience outside its bounded returned results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetrievedExperienceRead {
    /// The trace has never been captured in this workspace.
    TraceNotFound,
    /// The trace exists but did not return this Experience, including excluded candidates.
    ExperienceNotReturned,
    /// Original result with separately observed current status.
    Found(Box<RetrievedExperience>),
}

impl Workspace {
    /// Reads the original complete result returned for `experience_id` in `trace_id`.
    ///
    /// Captured content, evidence and exact Bundle metadata are never replaced with current
    /// data or reconstructed from bounded maintenance snapshots. Current Experience changes
    /// and lifecycle are reported separately. Unknown traces and unreturned identities have
    /// distinct outcomes; storage failures return an I/O error. Use `read_current` deliberately
    /// to obtain current content and a valid maintenance precondition.
    pub fn read_retrieved(
        &self,
        trace_id: RetrievalTraceId,
        experience_id: ExperienceId,
    ) -> io::Result<RetrievedExperienceRead> {
        let session = self.session()?;
        let Some(trace) = session.read_retrieval_trace(trace_id)? else {
            return Ok(RetrievedExperienceRead::TraceNotFound);
        };
        let Some(result) = trace
            .results
            .into_iter()
            .find(|result| result.experience.id == experience_id)
        else {
            return Ok(RetrievedExperienceRead::ExperienceNotReturned);
        };
        let current = session
            .read(experience_id)?
            .map(|experience| RetrievedCurrentStatus {
                changed_since_retrieval: experience != result.experience,
                lifecycle: experience.lifecycle,
            });
        Ok(RetrievedExperienceRead::Found(Box::new(
            RetrievedExperience { result, current },
        )))
    }
}
