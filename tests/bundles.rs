use daedamnesis::{
    Applicability, BundleDeletion, BundleDraft, CoreFacets, EnvironmentRequirement,
    ExperienceDraft, Platform, RetrievalQuery, Review, UsageContract, Workspace,
};

fn bundle(version: &str) -> BundleDraft {
    BundleDraft {
        name: "Import inspection".into(),
        version: version.into(),
        usage_contract: UsageContract {
            instructions: "Run inspect.py INPUT externally; interpret JSON output.".into(),
        },
        environment: vec![EnvironmentRequirement {
            name: "Python".into(),
            requirement: ">=3.12".into(),
        }],
        compatibility: CoreFacets {
            platform: Some(Platform::Linux),
            ..CoreFacets::default()
        },
    }
}

#[test]
fn published_choices_and_reasoned_pins_survive_reopen_without_partial_invalid_updates() {
    use daedamnesis::{BundleReference, RevisionContext, RevisionKind};
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let first = workspace.create_bundle(bundle("1.0")).unwrap();
    let second = workspace
        .publish_bundle_version(first.reference.id, bundle("2.0"))
        .unwrap();
    assert_eq!(
        workspace.list_bundle_versions().unwrap(),
        vec![first.clone(), second.clone()]
    );
    let admitted = experience(&workspace);
    let before = workspace.read_current(admitted.id).unwrap().unwrap();
    let context = RevisionContext {
        reason: "Use the parser matching this firmware".into(),
        summary: "Pin import helper 2.0".into(),
        triggering_feedback: None,
    };
    let saved = workspace
        .set_bundle_references_identified(
            "pin-2",
            admitted.id,
            before.state_token.clone(),
            vec![second.reference.clone()],
            context.clone(),
        )
        .unwrap();
    assert_ne!(saved.value.state_token, before.state_token);
    let revision = saved.value.experience.revisions.last().unwrap();
    assert_eq!(revision.kind, RevisionKind::BundleReferencesChanged);
    assert_eq!(revision.bundles_before, vec![]);
    assert_eq!(revision.bundles_after, vec![second.reference.clone()]);
    assert_eq!(revision.context, context);
    let unknown = BundleReference {
        id: first.reference.id,
        version: "missing".into(),
    };
    assert_eq!(
        workspace
            .set_bundle_references_identified(
                "invalid",
                admitted.id,
                saved.value.state_token.clone(),
                vec![unknown],
                context.clone()
            )
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::NotFound
    );
    assert_eq!(
        workspace
            .set_bundle_references_identified(
                "stale",
                admitted.id,
                before.state_token.clone(),
                vec![],
                context.clone()
            )
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
    drop(workspace);
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read_current(admitted.id).unwrap(),
        Some(saved.value.clone())
    );
    assert!(
        reopened
            .set_bundle_references_identified(
                "pin-2",
                admitted.id,
                before.state_token,
                vec![second.reference],
                context.clone()
            )
            .unwrap()
            .replayed
    );
    let removed = reopened
        .set_bundle_references_identified(
            "remove",
            admitted.id,
            saved.value.state_token,
            vec![],
            context,
        )
        .unwrap();
    assert!(
        Workspace::open(local.path())
            .unwrap()
            .read(admitted.id)
            .unwrap()
            .unwrap()
            .bundle_references
            .is_empty()
    );
    assert_eq!(removed.value.experience.revisions.len(), 2);
}

#[test]
fn retrieval_prefers_explicit_bundle_compatibility_over_unknown_evidence() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let mut experiences = (0..2)
        .map(|_| {
            workspace
                .admit(
                    ExperienceDraft {
                        title: "Import inspection".into(),
                        content: "Inspect symbols".into(),
                        applicability: Applicability::default(),
                        tags: vec![],
                    },
                    Review::Human,
                )
                .unwrap()
        })
        .collect::<Vec<_>>();
    experiences.sort_by_key(|experience| experience.id);
    let mut unknown = bundle("unknown");
    unknown.compatibility = CoreFacets::default();
    let unknown = workspace.create_bundle(unknown).unwrap();
    let mut known = bundle("known");
    known.compatibility.platform = Some(Platform::Linux);
    let known = workspace.create_bundle(known).unwrap();
    workspace
        .set_bundle_references(experiences[0].id, vec![unknown.reference])
        .unwrap();
    workspace
        .set_bundle_references(experiences[1].id, vec![known.reference])
        .unwrap();
    let results = workspace
        .retrieve(RetrievalQuery {
            facets: CoreFacets {
                platform: Some(Platform::Linux),
                ..Default::default()
            },
            max_results: 2,
            ..Default::default()
        })
        .unwrap()
        .results;
    assert_eq!(results[0].experience.id, experiences[1].id);
    assert_eq!(
        results[0].factors.bundle_compatibility[0].matched_facets,
        vec!["platform"]
    );
    assert!(
        results[1].factors.bundle_compatibility[0]
            .matched_facets
            .is_empty()
    );
}

#[test]
fn deletion_reports_shared_references_and_only_removes_an_unreferenced_version() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let published = workspace.create_bundle(bundle("1.0.0")).unwrap();
    let left = experience(&workspace);
    let right = experience(&workspace);
    workspace
        .set_bundle_references(left.id, vec![published.reference.clone()])
        .unwrap();
    workspace
        .set_bundle_references(right.id, vec![published.reference.clone()])
        .unwrap();

    let mut expected = vec![left.id, right.id];
    expected.sort();
    assert_eq!(
        workspace
            .delete_bundle_version(&published.reference)
            .unwrap(),
        BundleDeletion::Referenced(expected.clone())
    );
    assert_eq!(
        workspace.read_bundle(&published.reference).unwrap(),
        Some(published.clone())
    );
    workspace.set_bundle_references(left.id, vec![]).unwrap();
    workspace.set_bundle_references(right.id, vec![]).unwrap();
    assert_eq!(
        workspace
            .delete_bundle_version(&published.reference)
            .unwrap(),
        BundleDeletion::Referenced(expected)
    );
    // Releasing current pins is insufficient while recoverable history still uses them.
    // With no Feedback or traces, deletion becomes possible once bounded history expires.
    for id in [left.id, right.id] {
        for revision in 0..daedamnesis::MAX_REVISION_RECORDS {
            workspace
                .update_content(
                    id,
                    format!("Updated import guidance {revision}"),
                    daedamnesis::ContentChange::MeaningfulRevision(daedamnesis::RevisionContext {
                        reason: "Corrected import inspection workflow".into(),
                        triggering_feedback: None,
                        summary: "Updated current method".into(),
                    }),
                )
                .unwrap();
        }
    }
    assert_eq!(
        workspace
            .delete_bundle_version(&published.reference)
            .unwrap(),
        BundleDeletion::Deleted
    );
    assert_eq!(workspace.read_bundle(&published.reference).unwrap(), None);
    assert_eq!(
        workspace
            .delete_bundle_version(&published.reference)
            .unwrap(),
        BundleDeletion::NotFound
    );
}

fn experience(workspace: &Workspace) -> daedamnesis::Experience {
    workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Inspect import names before reconstructing their callers.".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap()
}

#[test]
fn returns_external_usage_metadata_after_reopening_without_resolving_or_executing_it() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let published = workspace.create_bundle(bundle("1.0.0")).unwrap();
    drop(workspace);

    let reopened = Workspace::open(local.path()).unwrap();
    let metadata = reopened.read_bundle(&published.reference).unwrap().unwrap();
    assert_eq!(metadata.name, "Import inspection");
    assert_eq!(metadata.reference.version, "1.0.0");
    assert_eq!(
        metadata.usage_contract.instructions,
        "Run inspect.py INPUT externally; interpret JSON output."
    );
    assert_eq!(metadata.environment[0].name, "Python");
    assert_eq!(metadata.environment[0].requirement, ">=3.12");
    assert_eq!(metadata.compatibility.platform, Some(Platform::Linux));
}

#[test]
fn shared_references_remain_pinned_when_a_bundle_is_updated_independently() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let first = workspace.create_bundle(bundle("1.0.0")).unwrap();
    let left = experience(&workspace);
    let right = experience(&workspace);
    workspace
        .set_bundle_references(left.id, vec![first.reference.clone()])
        .unwrap();
    workspace
        .set_bundle_references(right.id, vec![first.reference.clone()])
        .unwrap();

    let mut update = bundle("2.0.0");
    update.usage_contract.instructions = "Run inspect-v2.py INPUT externally.".into();
    let second = workspace
        .publish_bundle_version(first.reference.id, update)
        .unwrap();
    assert_eq!(second.reference.id, first.reference.id);
    assert_eq!(second.reference.version, "2.0.0");
    assert_eq!(
        workspace.read_bundle(&first.reference).unwrap().unwrap(),
        first
    );
    for id in [left.id, right.id] {
        assert_eq!(
            workspace.read(id).unwrap().unwrap().bundle_references,
            vec![first.reference.clone()]
        );
    }
    workspace
        .set_bundle_references(left.id, vec![second.reference.clone()])
        .unwrap();
    drop(workspace);
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read(left.id).unwrap().unwrap().bundle_references,
        vec![second.reference]
    );
    assert_eq!(
        reopened.read(right.id).unwrap().unwrap().bundle_references,
        vec![first.reference]
    );
}

#[test]
fn published_versions_cannot_be_overwritten() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let first = workspace.create_bundle(bundle("1.0.0")).unwrap();
    let mut replacement = bundle("1.0.0");
    replacement.usage_contract.instructions = "Changed instructions".into();

    let error = workspace
        .publish_bundle_version(first.reference.id, replacement)
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        workspace.read_bundle(&first.reference).unwrap(),
        Some(first)
    );
}

#[test]
fn bundle_versions_are_explicit_identifiers_and_cannot_traverse_the_workspace() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    for version in ["", " ", "../escaped", "..\\escaped", "1/2", "1:2"] {
        let error = workspace.create_bundle(bundle(version)).unwrap_err();
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::InvalidInput,
            "{version:?}"
        );
    }
}

#[test]
fn bundles_require_a_name_usage_contract_and_nonblank_declared_dependencies() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let mut unnamed = bundle("1.0.0");
    unnamed.name = " ".into();
    let mut undocumented = bundle("1.0.0");
    undocumented.usage_contract.instructions = "\n".into();
    let mut missing_dependency_name = bundle("1.0.0");
    missing_dependency_name.environment[0].name = "".into();
    let mut missing_dependency_requirement = bundle("1.0.0");
    missing_dependency_requirement.environment[0].requirement = "".into();
    for invalid in [
        unnamed,
        undocumented,
        missing_dependency_name,
        missing_dependency_requirement,
    ] {
        assert_eq!(
            workspace.create_bundle(invalid).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
    }
}

#[test]
fn unknown_bundle_versions_do_not_partially_replace_existing_pins() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let published = workspace.create_bundle(bundle("1.0.0")).unwrap();
    let experience = experience(&workspace);
    workspace
        .set_bundle_references(experience.id, vec![published.reference.clone()])
        .unwrap();
    let unknown = daedamnesis::BundleReference {
        id: published.reference.id,
        version: "9.0.0".into(),
    };
    assert_eq!(workspace.read_bundle(&unknown).unwrap(), None);

    let error = workspace
        .set_bundle_references(experience.id, vec![published.reference.clone(), unknown])
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
    assert_eq!(
        workspace
            .read(experience.id)
            .unwrap()
            .unwrap()
            .bundle_references,
        vec![published.reference]
    );
}
