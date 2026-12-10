use daedamnesis::*;

fn draft(content: &str) -> ExperienceDraft {
    ExperienceDraft {
        title: "Import inspection".into(),
        content: content.into(),
        applicability: Applicability::default(),
        tags: vec![],
    }
}

fn classified(workspace: &Workspace, id: ExperienceId, category: FeedbackCategory) -> FeedbackId {
    let feedback = workspace
        .submit_feedback(FeedbackDraft {
            experience_id: id,
            analysis_context: "Stripped ELF with no symbol table".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::RetrievalMismatch,
            observation: "The documented lookup requires symbols".into(),
            trace_id: None,
            external_result: None,
        })
        .unwrap();
    let triage = if category == FeedbackCategory::RetrievalMismatch {
        FeedbackTriage::Confirmed {
            reason: "Query omitted the relevant conditions".into(),
        }
    } else {
        FeedbackTriage::Reclassified {
            category,
            reason: "Reproduced the failure and isolated its cause".into(),
        }
    };
    workspace.triage_feedback(feedback.id, triage).unwrap();
    feedback.id
}

fn context(feedback: Option<FeedbackId>) -> RevisionContext {
    RevisionContext {
        reason: "Preserve working symbol lookup while excluding stripped images".into(),
        triggering_feedback: feedback,
        summary: "Require a symbol table".into(),
    }
}

#[test]
fn classified_partial_failure_narrows_applicability_and_preserves_working_knowledge() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let original = workspace
        .admit(
            draft("Look up the named import in the symbol table."),
            Review::Human,
        )
        .unwrap();
    let feedback = classified(
        &workspace,
        original.id,
        FeedbackCategory::ApplicabilityMismatch,
    );
    let narrower = Applicability {
        facets: CoreFacets {
            format: Some(ArtifactFormat::Elf),
            ..Default::default()
        },
        conditions: vec!["symbol table present".into()],
    };
    let updated = workspace
        .narrow_applicability(original.id, narrower.clone(), context(Some(feedback)))
        .unwrap();
    assert_eq!(updated.content, original.content);
    assert_eq!(updated.applicability, narrower);
    assert_eq!(updated.revisions.len(), 1);
    assert_eq!(updated.revisions[0].context, context(Some(feedback)));
    assert_eq!(
        updated.revisions[0].feedback_category,
        Some(FeedbackCategory::ApplicabilityMismatch)
    );
    let without_symbols = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    assert!(without_symbols.results.is_empty());
    let with_symbols = workspace
        .retrieve(RetrievalQuery {
            context: vec!["symbol table present".into()],
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(with_symbols.results[0].experience.id, original.id);
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read(original.id)
            .unwrap(),
        Some(updated)
    );
}

#[test]
fn content_edits_keep_bounded_meaningful_history_and_recover_only_retained_snapshots() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let original = workspace
        .admit(draft("Original method"), Review::Human)
        .unwrap();
    let wording = workspace
        .update_content(
            original.id,
            "Original method.".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    assert!(wording.revisions.is_empty());
    assert!(wording.stable_snapshots.is_empty());
    let mut updated = workspace
        .update_content(
            original.id,
            "Corrected method".into(),
            daedamnesis::ContentChange::MeaningfulRevision(context(None)),
        )
        .unwrap();
    let expired = updated.revisions[0].id;
    for version in 0..MAX_REVISION_RECORDS + 2 {
        updated = workspace
            .update_content(
                original.id,
                format!("Method {version}"),
                daedamnesis::ContentChange::MeaningfulRevision(context(None)),
            )
            .unwrap();
    }
    assert_eq!(updated.revisions.len(), MAX_REVISION_RECORDS);
    assert_eq!(updated.stable_snapshots.len(), MAX_STABLE_SNAPSHOTS);
    assert!(
        workspace
            .inspect_snapshot(original.id, expired)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        workspace
            .recover_snapshot(original.id, expired, context(None))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::NotFound
    );
    let recoverable = updated.stable_snapshots[0].clone();
    let inspected = workspace
        .inspect_snapshot(original.id, recoverable.revision_id)
        .unwrap()
        .unwrap();
    assert_eq!(inspected, recoverable);
    let recovered = workspace
        .recover_snapshot(original.id, recoverable.revision_id, context(None))
        .unwrap();
    assert_eq!(recovered.content, recoverable.content);
    assert!(
        matches!(recovered.revisions.last().unwrap().kind, RevisionKind::SnapshotRecovered { snapshot_id } if snapshot_id == recoverable.revision_id)
    );
    // Recovery also keeps the state it replaced, allowing a mistaken recovery to be undone.
    assert_eq!(
        recovered.stable_snapshots.last().unwrap().content,
        updated.content
    );
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read(original.id)
            .unwrap(),
        Some(recovered)
    );
}

#[test]
fn explicit_lifecycle_changes_keep_history_and_prefer_active_even_when_unused() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let active = workspace
        .admit(draft("Rare but valid method"), Review::Human)
        .unwrap();
    let former = workspace
        .admit(draft("Older alternative"), Review::Human)
        .unwrap();
    let deprecated = workspace
        .transition_lifecycle(former.id, LifecycleState::Deprecated, context(None))
        .unwrap();
    assert_eq!(
        deprecated.lifecycle_reason.as_deref(),
        Some(context(None).reason.as_str())
    );
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        response
            .results
            .iter()
            .map(|result| result.experience.id)
            .collect::<Vec<_>>(),
        vec![active.id, former.id]
    );
    let retired = workspace
        .transition_lifecycle(former.id, LifecycleState::Retired, context(None))
        .unwrap();
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(response.results.len(), 1);
    assert_eq!(workspace.read(former.id).unwrap(), Some(retired));
    let trace = workspace
        .read_retrieval_trace(response.trace_id)
        .unwrap()
        .unwrap();
    assert!(
        trace
            .candidates
            .iter()
            .find(|candidate| candidate.experience_id == former.id)
            .unwrap()
            .exclusions
            .contains(&"lifecycle:retired".into())
    );
    // All six directed transitions remain explicit and reversible; none depend on usage.
    for target in [
        LifecycleState::Active,
        LifecycleState::Retired,
        LifecycleState::Deprecated,
        LifecycleState::Active,
    ] {
        let changed = workspace
            .transition_lifecycle(former.id, target, context(None))
            .unwrap();
        assert_eq!(changed.lifecycle, target);
    }
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read(active.id).unwrap().unwrap().lifecycle,
        LifecycleState::Active
    );
    assert_eq!(reopened.feedback_summary(active.id).unwrap().total, 0);
    assert_eq!(
        reopened.read(former.id).unwrap().unwrap().revisions.len(),
        6
    );
}

#[test]
fn splitting_requires_explicit_distinct_reviewed_knowledge_and_attributes_feedback_to_source() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let source = workspace
        .admit(
            draft("Resolve imports using the symbol table"),
            Review::Human,
        )
        .unwrap();
    let feedback = classified(
        &workspace,
        source.id,
        FeedbackCategory::ExperienceContentError,
    );
    let explanation = "Stripped images require reconstructing relocations rather than name lookup";
    assert!(
        workspace
            .split_experience(
                source.id,
                draft("  Resolve imports using the symbol table \n"),
                Review::Human,
                explanation.into(),
                context(Some(feedback))
            )
            .is_err()
    );
    assert!(
        workspace
            .split_experience(
                source.id,
                draft("Reconstruct imports from relocations"),
                Review::Unreviewed,
                explanation.into(),
                context(Some(feedback))
            )
            .is_err()
    );
    let distinct = workspace
        .split_experience(
            source.id,
            draft("Reconstruct imports from relocations"),
            Review::Human,
            explanation.into(),
            context(Some(feedback)),
        )
        .unwrap();
    assert_ne!(source.id, distinct.id);
    assert_eq!(workspace.read(source.id).unwrap(), Some(source.clone()));
    let origin = distinct.split_origin.as_ref().unwrap();
    assert_eq!(origin.source_experience, source.id);
    assert_eq!(origin.context.triggering_feedback, Some(feedback));
    assert_eq!(origin.distinct_knowledge, explanation);
    assert_eq!(
        workspace
            .read_feedback(feedback)
            .unwrap()
            .unwrap()
            .experience_id,
        source.id
    );
    // The source report is not a classified trigger for unrelated later edits to the new unit.
    assert!(
        workspace
            .update_content(
                distinct.id,
                "Changed instructions".into(),
                daedamnesis::ContentChange::MeaningfulRevision(context(Some(feedback)))
            )
            .is_err()
    );
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(response.results.len(), 2);
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read(distinct.id)
            .unwrap(),
        Some(distinct)
    );
}

fn bundle(version: &str) -> BundleDraft {
    BundleDraft {
        name: "Symbol lookup".into(),
        version: version.into(),
        usage_contract: UsageContract {
            instructions: "Run externally against an ELF image".into(),
        },
        environment: vec![],
        compatibility: CoreFacets::default(),
    }
}

#[test]
fn pin_changes_record_version_context_and_protect_snapshots_and_revision_history() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let original = workspace
        .admit(draft("Look up symbols"), Review::Human)
        .unwrap();
    let first = workspace.create_bundle(bundle("1")).unwrap();
    let second = workspace
        .publish_bundle_version(first.reference.id, bundle("2"))
        .unwrap();
    let pinned = workspace
        .set_bundle_references(original.id, vec![first.reference.clone()])
        .unwrap();
    let again = workspace
        .set_bundle_references(original.id, vec![first.reference.clone()])
        .unwrap();
    assert_eq!(again, pinned);
    let changed = workspace
        .set_bundle_references_with_revision(
            original.id,
            vec![second.reference.clone()],
            context(None),
        )
        .unwrap();
    let revision = changed.revisions.last().unwrap();
    assert_eq!(revision.bundles_before, vec![first.reference.clone()]);
    assert_eq!(revision.bundles_after, vec![second.reference.clone()]);
    assert_eq!(
        workspace.delete_bundle_version(&first.reference).unwrap(),
        BundleDeletion::Referenced(vec![original.id])
    );
    let recoverable = revision.id;
    let recovered = workspace
        .recover_snapshot(original.id, recoverable, context(None))
        .unwrap();
    assert_eq!(recovered.bundle_references, vec![first.reference.clone()]);
    workspace
        .set_bundle_references(original.id, vec![second.reference])
        .unwrap();
    // Once snapshots expire, concise revision pin context still protects the old version.
    for index in 0..MAX_STABLE_SNAPSHOTS {
        workspace
            .update_content(
                original.id,
                format!("Revised method {index}"),
                daedamnesis::ContentChange::MeaningfulRevision(context(None)),
            )
            .unwrap();
    }
    assert!(
        workspace
            .inspect_snapshot(original.id, recoverable)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        workspace.delete_bundle_version(&first.reference).unwrap(),
        BundleDeletion::Referenced(vec![original.id])
    );
    for index in 0..MAX_REVISION_RECORDS {
        workspace
            .update_content(
                original.id,
                format!("New method {index}"),
                daedamnesis::ContentChange::MeaningfulRevision(context(None)),
            )
            .unwrap();
    }
    assert_eq!(
        workspace.delete_bundle_version(&first.reference).unwrap(),
        BundleDeletion::Deleted
    );
}

#[test]
fn feedback_and_trace_pins_outlive_bounded_experience_history() {
    for evidence in ["feedback", "candidate", "historical-result"] {
        let local = tempfile::tempdir().unwrap();
        let workspace = Workspace::initialize(local.path()).unwrap();
        let original = workspace
            .admit(draft("Look up symbols"), Review::Human)
            .unwrap();
        let published = workspace.create_bundle(bundle("1")).unwrap();
        workspace
            .set_bundle_references(original.id, vec![published.reference.clone()])
            .unwrap();
        if evidence == "feedback" {
            let id = classified(&workspace, original.id, FeedbackCategory::BundleError);
            assert_eq!(
                workspace
                    .read_feedback(id)
                    .unwrap()
                    .unwrap()
                    .bundle_references,
                vec![published.reference.clone()]
            );
        } else if evidence == "candidate" {
            workspace
                .retrieve(RetrievalQuery {
                    max_results: 0,
                    ..Default::default()
                })
                .unwrap();
        }
        workspace
            .set_bundle_references(original.id, vec![])
            .unwrap();
        if evidence == "historical-result" {
            // The trace result retains the then-current bounded history even though its
            // candidate's current pins no longer contain version 1.
            workspace
                .retrieve(RetrievalQuery {
                    max_results: 1,
                    ..Default::default()
                })
                .unwrap();
        }
        for index in 0..MAX_REVISION_RECORDS + 1 {
            workspace
                .update_content(
                    original.id,
                    format!("New method {index}"),
                    daedamnesis::ContentChange::MeaningfulRevision(context(None)),
                )
                .unwrap();
        }
        let current = workspace.read(original.id).unwrap().unwrap();
        assert!(current.bundle_references.is_empty());
        assert!(current.revisions.iter().all(
            |revision| revision.bundles_before.is_empty() && revision.bundles_after.is_empty()
        ));
        let reopened = Workspace::open(local.path()).unwrap();
        assert_eq!(
            reopened
                .delete_bundle_version(&published.reference)
                .unwrap(),
            BundleDeletion::Referenced(vec![original.id]),
            "{evidence}"
        );
    }
}

#[test]
fn narrowing_rejects_undiagnosed_unrelated_wrong_cause_and_broader_changes_without_mutation() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let mut proposed = draft("Use named symbols in an ELF image");
    proposed.applicability.facets.format = Some(ArtifactFormat::Elf);
    proposed.applicability.conditions = vec!["symbols present".into()];
    let original = workspace.admit(proposed, Review::Human).unwrap();
    let mut narrower = original.applicability.clone();
    narrower.facets.platform = Some(Platform::Linux);
    let feedback = workspace
        .submit_feedback(FeedbackDraft {
            experience_id: original.id,
            analysis_context: "Linux sample".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::ApplicabilityMismatch,
            observation: "Other platforms need different instructions".into(),
            trace_id: None,
            external_result: None,
        })
        .unwrap();
    assert!(
        workspace
            .narrow_applicability(original.id, narrower.clone(), context(Some(feedback.id)))
            .is_err()
    );
    workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Unresolved {
                reason: "Could not reproduce".into(),
            },
        )
        .unwrap();
    assert!(
        workspace
            .narrow_applicability(original.id, narrower.clone(), context(Some(feedback.id)))
            .is_err()
    );
    let other = workspace
        .admit(draft("Different knowledge"), Review::Human)
        .unwrap();
    let unrelated = classified(
        &workspace,
        other.id,
        FeedbackCategory::ApplicabilityMismatch,
    );
    let retrieval_cause = classified(&workspace, original.id, FeedbackCategory::RetrievalMismatch);
    for trigger in [
        None,
        Some(unrelated),
        Some(retrieval_cause),
        Some(FeedbackId::new_v4()),
    ] {
        assert!(
            workspace
                .narrow_applicability(original.id, narrower.clone(), context(trigger))
                .is_err()
        );
    }
    workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "Reproduced on a second Linux image".into(),
            },
        )
        .unwrap();
    let mut replaced_facet = narrower.clone();
    replaced_facet.facets.format = Some(ArtifactFormat::Pe);
    let mut removed_condition = narrower.clone();
    removed_condition.conditions.clear();
    let mut removed_facet = narrower.clone();
    removed_facet.facets.format = None;
    for invalid in [
        replaced_facet,
        removed_condition,
        removed_facet,
        original.applicability.clone(),
    ] {
        assert!(
            workspace
                .narrow_applicability(original.id, invalid, context(Some(feedback.id)))
                .is_err()
        );
    }
    assert_eq!(workspace.read(original.id).unwrap(), Some(original.clone()));
    let narrowed = workspace
        .narrow_applicability(original.id, narrower, context(Some(feedback.id)))
        .unwrap();
    let stable = narrowed.stable_snapshots.last().unwrap();
    let recovered = workspace
        .recover_snapshot(original.id, stable.revision_id, context(None))
        .unwrap();
    assert_eq!(recovered.applicability, original.applicability);
    assert_eq!(recovered.content, original.content);
}

#[test]
fn revision_explanations_are_concise_and_invalid_changes_leave_no_history() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let original = workspace
        .admit(draft("Original knowledge"), Review::Human)
        .unwrap();
    for invalid in [
        RevisionContext {
            reason: " ".into(),
            ..context(None)
        },
        RevisionContext {
            summary: "x".repeat(MAX_REVISION_TEXT_BYTES + 1),
            ..context(None)
        },
    ] {
        assert!(
            workspace
                .update_content(
                    original.id,
                    "Correction".into(),
                    daedamnesis::ContentChange::MeaningfulRevision(invalid)
                )
                .is_err()
        );
    }
    assert!(
        workspace
            .update_content(
                original.id,
                " ".into(),
                daedamnesis::ContentChange::TextualCorrection
            )
            .is_err()
    );
    assert!(
        workspace
            .transition_lifecycle(original.id, LifecycleState::Active, context(None))
            .is_err()
    );
    assert_eq!(workspace.read(original.id).unwrap(), Some(original));
}

#[test]
fn merely_reordering_or_repeating_pins_does_not_accumulate_revision_slop() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let original = workspace
        .admit(draft("Use both external analyzers"), Review::Human)
        .unwrap();
    let first = workspace.create_bundle(bundle("1")).unwrap();
    let second = workspace.create_bundle(bundle("2")).unwrap();
    let pinned = workspace
        .set_bundle_references(
            original.id,
            vec![first.reference.clone(), second.reference.clone()],
        )
        .unwrap();
    let unchanged = workspace
        .set_bundle_references(
            original.id,
            vec![second.reference, first.reference.clone(), first.reference],
        )
        .unwrap();
    assert_eq!(unchanged, pinned);
}
