use daedamnesis::*;

fn revision(reason: &str) -> RevisionContext {
    RevisionContext {
        reason: reason.into(),
        summary: "Explicit lifecycle decision".into(),
        triggering_feedback: None,
    }
}

#[test]
fn lifecycle_management_retains_evidence_and_feedback_never_maintains_knowledge() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(directory.path()).unwrap();
    let original = workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Follow import callers.".into(),
                applicability: Default::default(),
                tags: vec!["imports".into()],
            },
            Review::Human,
        )
        .unwrap();
    let retrieval = workspace.retrieve(RetrievalQuery::default()).unwrap();
    let trace = workspace
        .read_retrieval_trace(retrieval.trace_id)
        .unwrap()
        .unwrap();
    let feedback = workspace
        .submit_feedback(FeedbackDraft {
            experience_id: original.id,
            analysis_context: "Stripped ELF".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::ExperienceContentError,
            observation: "Import names are absent".into(),
            trace_id: Some(retrieval.trace_id),
            external_result: None,
        })
        .unwrap();
    assert_eq!(workspace.read(original.id).unwrap(), Some(original.clone()));
    let mut current = workspace.read_current(original.id).unwrap().unwrap();
    for (index, target, reason) in [
        (0, LifecycleState::Deprecated, "Prefer relocation analysis"),
        (
            1,
            LifecycleState::Active,
            "Confirmed applicable with import names",
        ),
        (
            2,
            LifecycleState::Retired,
            "Remove from recommendations; retain evidence",
        ),
    ] {
        current = workspace
            .transition_lifecycle_identified(
                &format!("lifecycle-{index}"),
                original.id,
                current.state_token,
                target,
                revision(reason),
            )
            .unwrap()
            .value;
        assert_eq!(current.experience.lifecycle, target);
        assert_eq!(current.experience.lifecycle_reason.as_deref(), Some(reason));
    }
    let retired = current.clone();
    let triaged = workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "Reproduced without import names".into(),
            },
        )
        .unwrap();
    assert_eq!(
        workspace.read_current(original.id).unwrap(),
        Some(retired.clone())
    );
    drop(workspace);
    let reopened = Workspace::open(directory.path()).unwrap();
    assert_eq!(
        reopened.read_current(original.id).unwrap(),
        Some(retired.clone())
    );
    assert_eq!(retired.experience.content, original.content);
    assert_eq!(retired.experience.revisions.len(), 3);
    assert_eq!(reopened.read_feedback(feedback.id).unwrap(), Some(triaged));
    assert_eq!(
        reopened.read_retrieval_trace(retrieval.trace_id).unwrap(),
        Some(trace)
    );
    assert_eq!(
        reopened
            .list_experiences(ManagementQuery::default())
            .unwrap()
            .items[0]
            .lifecycle,
        LifecycleState::Retired
    );
    assert_eq!(
        reopened
            .list_experiences(ManagementQuery {
                lifecycle: Some(LifecycleState::Retired),
                ..Default::default()
            })
            .unwrap()
            .total,
        1
    );
    assert!(
        reopened
            .retrieve(RetrievalQuery::default())
            .unwrap()
            .results
            .is_empty()
    );
}

#[test]
fn current_lifecycle_reason_survives_bounded_maintenance_history_pruning() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(directory.path()).unwrap();
    let original = workspace
        .admit(
            ExperienceDraft {
                title: "Historical import method".into(),
                content: "Original method".into(),
                applicability: Default::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    workspace
        .transition_lifecycle(
            original.id,
            LifecycleState::Deprecated,
            revision("Requires import names; prefer relocation analysis"),
        )
        .unwrap();
    for index in 0..12 {
        workspace
            .update_content(
                original.id,
                format!("Refined import method {index}"),
                ContentChange::MeaningfulRevision(revision("Clarify retained historical method")),
            )
            .unwrap();
    }
    drop(workspace);
    let reopened = Workspace::open(directory.path()).unwrap();
    let current = reopened.read(original.id).unwrap().unwrap();
    assert_eq!(current.lifecycle, LifecycleState::Deprecated);
    assert_eq!(
        current.lifecycle_reason.as_deref(),
        Some("Requires import names; prefer relocation analysis")
    );
    assert_eq!(current.revisions.len(), 8);
    assert!(
        current
            .revisions
            .iter()
            .all(|record| record.context.reason == "Clarify retained historical method")
    );
}
