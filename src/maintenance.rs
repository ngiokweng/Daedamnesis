//! Explicit maintenance with concise causality and bounded recovery states.

use std::io;

use serde::{Deserialize, Serialize};

use crate::{
    Applicability, BundleReference, Experience, ExperienceDraft, ExperienceId, FeedbackCategory,
    FeedbackId, FeedbackTriage, LifecycleState, Review, RevisionId, WorkspaceSession,
};

/// Eight meaningful changes preserve recent causality without an indefinite edit log.
pub const MAX_REVISION_RECORDS: usize = 8;
/// Two pre-change states allow recovery from a bad revision and inspection of its predecessor.
pub const MAX_STABLE_SNAPSHOTS: usize = 2;
/// Each reason or summary is limited to 1 KiB; full evidence belongs in Feedback.
pub const MAX_REVISION_TEXT_BYTES: usize = 1024;

/// Maintainer-supplied explanation of a meaningful change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionContext {
    /// Why the change is needed, limited by `MAX_REVISION_TEXT_BYTES`.
    pub reason: String,
    /// Classified report for this Experience, absent for deliberate maintenance without Feedback.
    pub triggering_feedback: Option<FeedbackId>,
    /// Concise resulting change, limited by `MAX_REVISION_TEXT_BYTES`.
    pub summary: String,
}

/// Durable provenance of an explicitly distinct, separately reviewed knowledge unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitOrigin {
    /// Original knowledge unit to which the triggering Feedback belongs.
    pub source_experience: ExperienceId,
    /// Maintainer's explanation of how the underlying knowledge differs, at most 1 KiB.
    pub distinct_knowledge: String,
    /// Reason, source Feedback, and resulting summary of the split.
    pub context: RevisionContext,
    /// Classified source diagnosis at the time of splitting.
    pub feedback_category: FeedbackCategory,
}

/// Kind of deliberate knowledge maintenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionKind {
    /// Existing knowledge remains valid within a narrower context.
    ApplicabilityNarrowed,
    /// Current method or conclusion was meaningfully corrected.
    ContentUpdated,
    /// A maintainer explicitly changed lifecycle preference with a reason.
    LifecycleChanged,
    /// Exact independently published Bundle pins were deliberately changed.
    BundleReferencesChanged,
    /// A retained pre-change state was deliberately restored.
    SnapshotRecovered {
        /// Identity of the inspected state that was restored.
        snapshot_id: RevisionId,
    },
}

/// Concise causal account of a meaningful change, retained independently of snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionRecord {
    /// Stable identity, also used to address its pre-change snapshot when retained.
    pub id: RevisionId,
    /// Maintenance action taken.
    pub kind: RevisionKind,
    /// Reason, original triggering report, and resulting summary.
    pub context: RevisionContext,
    /// Effective classified cause at the time of maintenance, preserved through later triage.
    pub feedback_category: Option<FeedbackCategory>,
    /// Exact pins before the change, retained even after the snapshot expires.
    pub bundles_before: Vec<BundleReference>,
    /// Exact pins resulting from the change.
    pub bundles_after: Vec<BundleReference>,
}

/// Pre-change current content without recursively copying revision history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StableSnapshot {
    /// Recognizable pre-change title restored during deliberate recovery.
    pub title: String,
    /// Revision whose pre-change state this captures.
    pub revision_id: RevisionId,
    /// Previous method or conclusion.
    pub content: String,
    /// Previous applicable contexts.
    pub applicability: Applicability,
    /// Previous lifecycle state.
    pub lifecycle: LifecycleState,
    /// Reason for the previous explicit lifecycle transition.
    pub lifecycle_reason: Option<String>,
    /// Previous project-specific labels.
    pub tags: Vec<String>,
    /// Exact Bundle versions used in this state.
    pub bundle_references: Vec<BundleReference>,
}

/// Retained causal records and recoverable pre-change states for one Experience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperienceHistory {
    /// Stable identity whose retained history is returned.
    pub experience_id: ExperienceId,
    /// Meaningful changes in chronological order, bounded by `MAX_REVISION_RECORDS`.
    pub revisions: Vec<RevisionRecord>,
    /// Recoverable pre-change states, bounded by `MAX_STABLE_SNAPSHOTS`.
    pub stable_snapshots: Vec<StableSnapshot>,
}

impl WorkspaceSession {
    pub(crate) fn set_bundle_references_with_revision(
        &self,
        id: ExperienceId,
        references: Vec<BundleReference>,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.prepare_bundle_references(id, references, context)?;
        self.persist_experience(&mut experience, false)?;
        Ok(experience)
    }

    pub(crate) fn prepare_bundle_references(
        &self,
        id: ExperienceId,
        mut references: Vec<BundleReference>,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.require_experience(id)?;
        let category = self.validate_revision_context(id, &context)?;
        self.validate_bundle_references(&references)?;
        // Pins form a set: presentation order and duplicates do not change the workflow.
        canonicalize_pins(&mut references);
        let mut current_references = experience.bundle_references.clone();
        canonicalize_pins(&mut current_references);
        if current_references == references {
            return Ok(experience);
        }
        let previous = experience.clone();
        experience.bundle_references = references;
        self.record_revision(
            &mut experience,
            &previous,
            RevisionKind::BundleReferencesChanged,
            context,
            category,
        );
        Ok(experience)
    }

    pub(crate) fn split_experience(
        &self,
        source_id: ExperienceId,
        draft: ExperienceDraft,
        review: Review,
        distinct_knowledge: String,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience =
            self.prepare_split_experience(source_id, draft, review, distinct_knowledge, context)?;
        self.persist_experience(&mut experience, true)?;
        Ok(experience)
    }

    pub(crate) fn prepare_split_experience(
        &self,
        source_id: ExperienceId,
        draft: ExperienceDraft,
        review: Review,
        distinct_knowledge: String,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let source = self.require_experience(source_id)?;
        let category = self.validate_revision_context(source_id, &context)?;
        let Some(
            category @ (FeedbackCategory::ApplicabilityMismatch
            | FeedbackCategory::ExperienceContentError),
        ) = category
        else {
            return Err(invalid(
                "splitting requires classified Applicability or content Feedback",
            ));
        };
        validate_text(&distinct_knowledge)?;
        if draft.content.trim().is_empty()
            || draft
                .content
                .split_whitespace()
                .eq(source.content.split_whitespace())
        {
            return Err(invalid(
                "a split must describe different knowledge rather than copying existing content",
            ));
        }
        let mut experience = Self::prepare_experience(draft, review)?;
        experience.split_origin = Some(SplitOrigin {
            source_experience: source_id,
            distinct_knowledge,
            context,
            feedback_category: category,
        });
        Ok(experience)
    }

    pub(crate) fn transition_lifecycle(
        &self,
        id: ExperienceId,
        target: LifecycleState,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.prepare_lifecycle_transition(id, target, context)?;
        self.persist_experience(&mut experience, false)?;
        Ok(experience)
    }

    pub(crate) fn prepare_lifecycle_transition(
        &self,
        id: ExperienceId,
        target: LifecycleState,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.require_experience(id)?;
        let category = self.validate_revision_context(id, &context)?;
        if experience.lifecycle == target {
            return Err(invalid(
                "Experience already has the requested lifecycle state",
            ));
        }
        let previous = experience.clone();
        experience.lifecycle = target;
        experience.lifecycle_reason = Some(context.reason.clone());
        self.record_revision(
            &mut experience,
            &previous,
            RevisionKind::LifecycleChanged,
            context,
            category,
        );
        Ok(experience)
    }

    pub(crate) fn update_content(
        &self,
        id: ExperienceId,
        content: String,
        change: crate::ContentChange,
    ) -> io::Result<Experience> {
        let mut experience = self.prepare_content_update(id, content, change)?;
        self.persist_experience(&mut experience, false)?;
        Ok(experience)
    }

    pub(crate) fn prepare_content_update(
        &self,
        id: ExperienceId,
        content: String,
        change: crate::ContentChange,
    ) -> io::Result<Experience> {
        let mut experience = self.require_experience(id)?;
        if content.trim().is_empty() {
            return Err(invalid("Experience content must not be blank"));
        }
        let revision = match change {
            crate::ContentChange::TextualCorrection => None,
            crate::ContentChange::MeaningfulRevision(context) => Some(context),
        };
        let category = revision
            .as_ref()
            .map(|context| self.validate_revision_context(id, context))
            .transpose()?
            .flatten();
        if experience.content == content {
            return Ok(experience);
        }
        let previous = experience.clone();
        experience.content = content;
        if let Some(context) = revision {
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

    pub(crate) fn inspect_snapshot(
        &self,
        id: ExperienceId,
        revision_id: RevisionId,
    ) -> io::Result<Option<StableSnapshot>> {
        Ok(self
            .require_experience(id)?
            .stable_snapshots
            .into_iter()
            .find(|snapshot| snapshot.revision_id == revision_id))
    }

    pub(crate) fn recover_snapshot(
        &self,
        id: ExperienceId,
        snapshot_id: RevisionId,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.prepare_snapshot_recovery(id, snapshot_id, context)?;
        self.persist_experience(&mut experience, false)?;
        Ok(experience)
    }

    pub(crate) fn prepare_snapshot_recovery(
        &self,
        id: ExperienceId,
        snapshot_id: RevisionId,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.require_experience(id)?;
        let category = self.validate_revision_context(id, &context)?;
        let snapshot = experience
            .stable_snapshots
            .iter()
            .find(|snapshot| snapshot.revision_id == snapshot_id)
            .cloned()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "snapshot is unknown or no longer retained",
                )
            })?;
        self.validate_bundle_references(&snapshot.bundle_references)?;
        let previous = experience.clone();
        experience.title = snapshot.title;
        experience.content = snapshot.content;
        experience.applicability = snapshot.applicability;
        experience.lifecycle = snapshot.lifecycle;
        experience.lifecycle_reason = snapshot.lifecycle_reason;
        experience.tags = snapshot.tags;
        experience.bundle_references = snapshot.bundle_references;
        self.record_revision(
            &mut experience,
            &previous,
            RevisionKind::SnapshotRecovered { snapshot_id },
            context,
            category,
        );
        Ok(experience)
    }

    pub(crate) fn narrow_applicability(
        &self,
        id: ExperienceId,
        applicability: Applicability,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.prepare_narrow_applicability(id, applicability, context)?;
        self.persist_experience(&mut experience, false)?;
        Ok(experience)
    }

    pub(crate) fn prepare_narrow_applicability(
        &self,
        id: ExperienceId,
        applicability: Applicability,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        let mut experience = self.require_experience(id)?;
        let category = self.validate_revision_context(id, &context)?;
        if category != Some(FeedbackCategory::ApplicabilityMismatch) {
            return Err(invalid(
                "narrowing requires classified Applicability Feedback",
            ));
        }
        if !strictly_narrows(&experience.applicability, &applicability) {
            return Err(invalid(
                "Applicability must add restrictions without replacing or removing existing ones",
            ));
        }
        let previous = experience.clone();
        experience.applicability = applicability;
        self.record_revision(
            &mut experience,
            &previous,
            RevisionKind::ApplicabilityNarrowed,
            context,
            category,
        );
        Ok(experience)
    }

    fn require_experience(&self, id: ExperienceId) -> io::Result<Experience> {
        self.read(id)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown Experience identity"))
    }

    pub(crate) fn validate_bundle_references(
        &self,
        references: &[BundleReference],
    ) -> io::Result<()> {
        for reference in references {
            if self.read_bundle(reference)?.is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "unknown Bundle version",
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn validate_revision_context(
        &self,
        id: ExperienceId,
        context: &RevisionContext,
    ) -> io::Result<Option<FeedbackCategory>> {
        validate_text(&context.reason)?;
        validate_text(&context.summary)?;
        let Some(feedback_id) = context.triggering_feedback else {
            return Ok(None);
        };
        let diagnostics = self.feedback_diagnostics(feedback_id)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "unknown triggering Feedback")
        })?;
        let feedback = diagnostics.feedback;
        if feedback.experience_id != id {
            return Err(invalid(
                "triggering Feedback must refer to the maintained Experience",
            ));
        }
        match feedback.triage {
            FeedbackTriage::Confirmed { .. } => Ok(Some(feedback.initial_category)),
            FeedbackTriage::Reclassified { category, .. } => Ok(Some(category)),
            FeedbackTriage::Reported | FeedbackTriage::Unresolved { .. } => Err(invalid(
                "triggering Feedback requires a confirmed or reclassified diagnosis",
            )),
        }
    }

    pub(crate) fn record_revision(
        &self,
        experience: &mut Experience,
        previous: &Experience,
        kind: RevisionKind,
        context: RevisionContext,
        feedback_category: Option<FeedbackCategory>,
    ) {
        let method_changed = match &kind {
            RevisionKind::ContentUpdated
            | RevisionKind::ApplicabilityNarrowed
            | RevisionKind::BundleReferencesChanged => true,
            RevisionKind::LifecycleChanged => false,
            RevisionKind::SnapshotRecovered { .. } => {
                let mut previous_pins = previous.bundle_references.clone();
                let mut restored_pins = experience.bundle_references.clone();
                canonicalize_pins(&mut previous_pins);
                canonicalize_pins(&mut restored_pins);
                previous.content != experience.content
                    || previous.applicability != experience.applicability
                    || previous_pins != restored_pins
            }
        };
        if method_changed {
            // Recovery starts fresh evidence too: it must never reuse an earlier cohort.
            experience.statistics_group = crate::StatisticsGroupId::new_v4();
        }
        let id = RevisionId::new_v4();
        experience.stable_snapshots.push(StableSnapshot {
            revision_id: id,
            title: previous.title.clone(),
            content: previous.content.clone(),
            applicability: previous.applicability.clone(),
            lifecycle: previous.lifecycle,
            lifecycle_reason: previous.lifecycle_reason.clone(),
            tags: previous.tags.clone(),
            bundle_references: previous.bundle_references.clone(),
        });
        experience.revisions.push(RevisionRecord {
            id,
            kind,
            context,
            feedback_category,
            bundles_before: previous.bundle_references.clone(),
            bundles_after: experience.bundle_references.clone(),
        });
        if experience.revisions.len() > MAX_REVISION_RECORDS {
            experience
                .revisions
                .drain(..experience.revisions.len() - MAX_REVISION_RECORDS);
        }
        if experience.stable_snapshots.len() > MAX_STABLE_SNAPSHOTS {
            experience
                .stable_snapshots
                .drain(..experience.stable_snapshots.len() - MAX_STABLE_SNAPSHOTS);
        }
    }
}

fn validate_text(text: &str) -> io::Result<()> {
    if text.trim().is_empty() || text.len() > MAX_REVISION_TEXT_BYTES {
        return Err(invalid(
            "revision reasons and summaries must be nonblank and at most 1024 bytes",
        ));
    }
    Ok(())
}

pub(crate) fn canonicalize_pins(references: &mut Vec<BundleReference>) {
    references.sort_by(|left, right| {
        left.id
            .cmp(&right.id)
            .then_with(|| left.version.cmp(&right.version))
    });
    references.dedup();
}

fn strictly_narrows(previous: &Applicability, next: &Applicability) -> bool {
    if previous == next
        || next
            .conditions
            .iter()
            .any(|condition| condition.trim().is_empty())
    {
        return false;
    }
    macro_rules! preserves {
        ($($facet:ident),+) => { $(previous.facets.$facet.is_none_or(|value| next.facets.$facet == Some(value)))&&+ };
    }
    preserves!(domain, platform, format, toolchain, stage)
        && previous
            .conditions
            .iter()
            .all(|condition| next.conditions.contains(condition))
        && (previous.facets != next.facets
            || next
                .conditions
                .iter()
                .any(|condition| !previous.conditions.contains(condition)))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

impl crate::Workspace {
    /// Returns bounded Revision Records and snapshots; an unknown Experience fails with NotFound.
    pub fn inspect_history(&self, id: ExperienceId) -> io::Result<ExperienceHistory> {
        let experience = self.session()?.require_experience(id)?;
        Ok(ExperienceHistory {
            experience_id: id,
            revisions: experience.revisions,
            stable_snapshots: experience.stable_snapshots,
        })
    }

    /// Returns a retained causal record by identity; an expired or unknown revision returns None.
    pub fn inspect_revision(
        &self,
        id: ExperienceId,
        revision_id: RevisionId,
    ) -> io::Result<Option<RevisionRecord>> {
        Ok(self
            .inspect_history(id)?
            .revisions
            .into_iter()
            .find(|revision| revision.id == revision_id))
    }

    /// Replaces exact pins with a reasoned meaningful revision; unchanged pins add no history.
    pub fn set_bundle_references_with_revision(
        &self,
        id: ExperienceId,
        references: Vec<BundleReference>,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        self.session()?
            .set_bundle_references_with_revision(id, references, context)
    }

    /// Admits explicitly distinct knowledge after source Feedback diagnosis and independent review.
    /// The source is preserved; pins are not copied and the new Experience keeps source provenance.
    pub fn split_experience(
        &self,
        source_id: ExperienceId,
        draft: ExperienceDraft,
        review: Review,
        distinct_knowledge: String,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        self.session()?
            .split_experience(source_id, draft, review, distinct_knowledge, context)
    }

    /// Explicitly transitions to a different lifecycle state, retaining the reason and recovery state.
    pub fn transition_lifecycle(
        &self,
        id: ExperienceId,
        target: LifecycleState,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        self.session()?.transition_lifecycle(id, target, context)
    }

    /// Updates current text with an explicit textual correction or reasoned meaningful revision.
    /// Textual corrections preserve bounded history; meaningful revisions capture a pre-change state.
    pub fn update_content(
        &self,
        id: ExperienceId,
        content: String,
        change: crate::ContentChange,
    ) -> io::Result<Experience> {
        self.session()?.update_content(id, content, change)
    }

    /// Inspects a retained pre-change state by revision identity; expired states return `None`.
    pub fn inspect_snapshot(
        &self,
        id: ExperienceId,
        revision_id: RevisionId,
    ) -> io::Result<Option<StableSnapshot>> {
        self.session()?.inspect_snapshot(id, revision_id)
    }

    /// Restores a retained state after validating its pins, and records recovery with a new snapshot.
    pub fn recover_snapshot(
        &self,
        id: ExperienceId,
        snapshot_id: RevisionId,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        self.session()?.recover_snapshot(id, snapshot_id, context)
    }

    /// Narrows conditions for existing knowledge after an Applicability diagnosis; rejects broadening.
    pub fn narrow_applicability(
        &self,
        id: ExperienceId,
        applicability: Applicability,
        context: RevisionContext,
    ) -> io::Result<Experience> {
        self.session()?
            .narrow_applicability(id, applicability, context)
    }
}
