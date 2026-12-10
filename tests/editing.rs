use daedamnesis::*;

fn draft() -> ExperienceDraft {
    ExperienceDraft {
        title: "Inspect imports".into(),
        content: "# Imports\nInspect DLL imports.".into(),
        applicability: Applicability::default(),
        tags: vec!["imports".into()],
    }
}

#[test]
fn admission_with_initial_pins_is_reviewed_atomic_and_replayable() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let missing = BundleReference {
        id: BundleId::new_v4(),
        version: "1".into(),
    };
    assert!(
        workspace
            .admit_with_references_identified("admit", draft(), Review::Human, vec![missing])
            .is_err()
    );
    assert_eq!(
        workspace
            .list_experiences(ManagementQuery::default())
            .unwrap()
            .total,
        0
    );
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "Imports helper".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Run externally".into(),
            },
            environment: vec![],
            compatibility: CoreFacets::default(),
        })
        .unwrap();
    let review = Review::TrustedAutomation {
        pipeline: "reviewed-analysis".into(),
    };
    let result = workspace
        .admit_with_references_identified(
            "admit",
            draft(),
            review.clone(),
            vec![bundle.reference.clone()],
        )
        .unwrap();
    assert_eq!(
        result.value.experience.bundle_references,
        vec![bundle.reference.clone()]
    );
    assert!(result.value.experience.revisions.is_empty());
    drop(workspace);
    let reopened = Workspace::open(disk.path()).unwrap();
    let replay = reopened
        .admit_with_references_identified("admit", draft(), review, vec![bundle.reference])
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, result.value);
    assert_eq!(
        reopened
            .read_current(result.value.experience.id)
            .unwrap()
            .unwrap(),
        result.value
    );
}

#[test]
fn general_edit_requires_declared_text_semantics_and_preserves_reasoned_history_after_reopen() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let experience = workspace.admit(draft(), Review::Human).unwrap();
    let original = workspace.read_current(experience.id).unwrap().unwrap();
    let mut edit = ExperienceEdit {
        title: "Import callers".into(),
        content: "# Imports\nInspect the DLL imports.".into(),
        applicability: experience.applicability.clone(),
        tags: vec!["dll".into()],
        change: None,
    };
    assert_eq!(
        workspace
            .update_experience_identified(
                "missing",
                experience.id,
                original.state_token.clone(),
                edit.clone()
            )
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    edit.change = Some(ContentChange::TextualCorrection);
    let corrected = workspace
        .update_experience_identified(
            "correction",
            experience.id,
            original.state_token.clone(),
            edit.clone(),
        )
        .unwrap()
        .value;
    assert!(corrected.experience.revisions.is_empty());
    assert_eq!(corrected.experience.created_at, experience.created_at);
    assert!(corrected.experience.updated_at > experience.updated_at);
    edit.applicability.facets.platform = Some(Platform::Linux);
    assert_eq!(
        workspace
            .update_experience_identified(
                "facet-cosmetic",
                experience.id,
                corrected.state_token.clone(),
                edit.clone()
            )
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    edit.change = Some(ContentChange::MeaningfulRevision(RevisionContext {
        reason: "Requires Linux dynamic symbols".into(),
        summary: "Restrict platform".into(),
        triggering_feedback: None,
    }));
    let revised = workspace
        .update_experience_identified(
            "facet",
            experience.id,
            corrected.state_token.clone(),
            edit.clone(),
        )
        .unwrap()
        .value;
    assert_eq!(revised.experience.revisions.len(), 1);
    assert_eq!(
        revised.experience.revisions[0].context.reason,
        "Requires Linux dynamic symbols"
    );
    assert_eq!(
        revised.experience.stable_snapshots[0].title,
        "Import callers"
    );
    assert_eq!(
        workspace
            .update_experience_identified(
                "stale",
                experience.id,
                original.state_token,
                edit.clone()
            )
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
    drop(workspace);
    let reopened = Workspace::open(disk.path()).unwrap();
    assert_eq!(
        reopened.read_current(experience.id).unwrap().unwrap(),
        revised
    );
    assert!(
        reopened
            .update_experience_identified("facet", experience.id, corrected.state_token, edit)
            .unwrap()
            .replayed
    );
    let mut condition_edit = ExperienceEdit {
        title: revised.experience.title.clone(),
        content: revised.experience.content.clone(),
        applicability: revised.experience.applicability.clone(),
        tags: revised.experience.tags.clone(),
        change: None,
    };
    condition_edit.applicability.conditions = vec!["Dynamic symbols available".into()];
    assert_eq!(
        reopened
            .update_experience_identified(
                "conditions-missing",
                experience.id,
                revised.state_token.clone(),
                condition_edit.clone()
            )
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    condition_edit.change = Some(ContentChange::TextualCorrection);
    let conditions = reopened
        .update_experience_identified(
            "conditions",
            experience.id,
            revised.state_token.clone(),
            condition_edit.clone(),
        )
        .unwrap()
        .value;
    assert_eq!(conditions.experience.revisions.len(), 1);
    condition_edit.title = "Inspect dynamic import callers".into();
    condition_edit.tags = vec!["dynamic-imports".into()];
    condition_edit.change = None;
    let metadata = reopened
        .update_experience_identified(
            "metadata",
            experience.id,
            conditions.state_token,
            condition_edit,
        )
        .unwrap()
        .value;
    assert_eq!(metadata.experience.title, "Inspect dynamic import callers");
    assert_eq!(metadata.experience.tags, vec!["dynamic-imports"]);
    assert_eq!(metadata.experience.revisions.len(), 1);
}
