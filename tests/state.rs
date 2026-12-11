use daedamnesis::*;

fn draft() -> ExperienceDraft {
    ExperienceDraft {
        title: "Import inspection".into(),
        content: "Inspect imports.".into(),
        applicability: Applicability::default(),
        tags: vec![],
    }
}

fn context(feedback: Option<FeedbackId>) -> RevisionContext {
    RevisionContext {
        reason: "A concrete maintenance decision".into(),
        summary: "Correct the method".into(),
        triggering_feedback: feedback,
    }
}

fn rejects_prior_state(workspace: &Workspace, previous: CurrentExperience) -> CurrentExperience {
    let current = workspace
        .read_current(previous.experience.id)
        .unwrap()
        .unwrap();
    assert_ne!(previous.state_token, current.state_token);
    assert_eq!(
        previous.experience.created_at,
        current.experience.created_at
    );
    assert!(current.experience.updated_at > previous.experience.updated_at);
    let rejected = workspace
        .update_content_identified(
            &format!("after-{}", uuid::Uuid::new_v4()),
            previous.experience.id,
            previous.state_token,
            "A stale proposed method".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap_err();
    assert_eq!(rejected.kind(), std::io::ErrorKind::WouldBlock);
    assert_eq!(
        workspace.read_current(current.experience.id).unwrap(),
        Some(current.clone())
    );
    current
}

#[test]
fn every_existing_experience_maintenance_path_invalidates_prior_current_reads() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let admitted = workspace.admit(draft(), Review::Human).unwrap();
    let mut previous = workspace.read_current(admitted.id).unwrap().unwrap();
    workspace
        .update_content(
            admitted.id,
            "Inspect the imports.".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    previous = rejects_prior_state(&workspace, previous);
    workspace
        .update_content(
            admitted.id,
            "Inspect imports.".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    previous = rejects_prior_state(&workspace, previous);
    workspace
        .transition_lifecycle(admitted.id, LifecycleState::Deprecated, context(None))
        .unwrap();
    previous = rejects_prior_state(&workspace, previous);
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "Import helper".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Run externally".into(),
            },
            environment: vec![],
            compatibility: CoreFacets::default(),
        })
        .unwrap();
    workspace
        .set_bundle_references(admitted.id, vec![bundle.reference])
        .unwrap();
    previous = rejects_prior_state(&workspace, previous);
    let feedback = workspace
        .submit_feedback(FeedbackDraft {
            experience_id: admitted.id,
            analysis_context: "Stripped ELF".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::ApplicabilityMismatch,
            observation: "Requires symbols".into(),
            trace_id: None,
            external_result: None,
        })
        .unwrap();
    workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "Reproduced with missing symbols".into(),
            },
        )
        .unwrap();
    // Feedback alone does not change knowledge or invalidate its content precondition.
    assert_eq!(
        workspace.read_current(admitted.id).unwrap(),
        Some(previous.clone())
    );
    workspace
        .narrow_applicability(
            admitted.id,
            Applicability {
                facets: CoreFacets::default(),
                conditions: vec!["symbols present".into()],
            },
            context(Some(feedback.id)),
        )
        .unwrap();
    previous = rejects_prior_state(&workspace, previous);
    let snapshot = previous
        .experience
        .stable_snapshots
        .last()
        .unwrap()
        .revision_id;
    workspace
        .recover_snapshot(admitted.id, snapshot, context(None))
        .unwrap();
    rejects_prior_state(&workspace, previous);
}

#[test]
fn tokens_are_local_to_each_import_destination_and_identical_imports_preserve_local_state() {
    let source = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let source_workspace = Workspace::initialize(source.path()).unwrap();
    let experience = source_workspace.admit(draft(), Review::Human).unwrap();
    let original = source_workspace
        .read_current(experience.id)
        .unwrap()
        .unwrap();
    let archive = source_workspace.export().unwrap();
    let destination_workspace = Workspace::initialize(destination.path()).unwrap();
    destination_workspace.import(&archive).unwrap();
    let imported = destination_workspace
        .read_current(experience.id)
        .unwrap()
        .unwrap();
    assert_eq!(imported.experience, original.experience);
    assert_ne!(imported.state_token, original.state_token);
    destination_workspace.import(&archive).unwrap();
    assert_eq!(
        destination_workspace.read_current(experience.id).unwrap(),
        Some(imported.clone())
    );
    let result = destination_workspace
        .update_content_identified(
            "local-edit",
            experience.id,
            imported.state_token.clone(),
            "Inspect exports.".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    let exported = destination_workspace.export().unwrap();
    assert_eq!(
        result.value.experience.created_at,
        imported.experience.created_at
    );
    assert!(result.value.experience.updated_at > imported.experience.updated_at);
    destination_workspace.import(&exported).unwrap();
    let replay = destination_workspace
        .update_content_identified(
            "local-edit",
            experience.id,
            imported.state_token,
            "Inspect exports.".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, result.value);
    assert_eq!(
        Workspace::open(destination.path())
            .unwrap()
            .read_current(experience.id)
            .unwrap(),
        Some(result.value)
    );
}

#[test]
fn identical_content_is_a_replayable_noop_without_invalidating_other_current_readers() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let admitted = workspace.admit(draft(), Review::Human).unwrap();
    let original = workspace.read_current(admitted.id).unwrap().unwrap();
    let no_op = workspace
        .update_content_identified(
            "no-op",
            admitted.id,
            original.state_token.clone(),
            admitted.content.clone(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    assert_eq!(no_op.value, original);
    let edited = workspace
        .update_content_identified(
            "real-edit",
            admitted.id,
            original.state_token.clone(),
            "Inspect exports.".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    let replay = workspace
        .update_content_identified(
            "no-op",
            admitted.id,
            original.state_token,
            admitted.content,
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, no_op.value);
    assert_eq!(
        workspace.read_current(admitted.id).unwrap(),
        Some(edited.value)
    );
}
