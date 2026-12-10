#[path = "common/interchange.rs"]
mod fixture;

use daedamnesis::*;

fn draft(content: &str) -> ExperienceDraft {
    ExperienceDraft {
        title: "Import inspection".into(),
        content: content.into(),
        applicability: Applicability::default(),
        tags: vec!["elf".into()],
    }
}

#[test]
fn portable_export_restores_reviewed_identity_without_overwriting_local_knowledge() {
    let source = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source.path()).unwrap();
    let admitted = source
        .admit(
            draft("Read the ELF symbol table"),
            Review::TrustedAutomation {
                pipeline: "reviewed-analysis".into(),
            },
        )
        .unwrap();
    let bytes = source.export().unwrap();
    let target = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target.path()).unwrap();
    let local = target
        .admit(draft("Inspect relocation entries"), Review::Human)
        .unwrap();
    target.import(&bytes).unwrap();
    target.import(&bytes).unwrap();
    assert_eq!(target.read(admitted.id).unwrap(), Some(admitted));
    assert_eq!(target.read(local.id).unwrap(), Some(local));
    assert_eq!(
        target
            .retrieve(RetrievalQuery {
                max_results: 10,
                ..Default::default()
            })
            .unwrap()
            .results
            .len(),
        2
    );
}

fn context(feedback: Option<FeedbackId>) -> RevisionContext {
    RevisionContext {
        reason: "Reproduced failure in a stripped image".into(),
        triggering_feedback: feedback,
        summary: "Corrected symbol lookup instructions".into(),
    }
}

fn bundle(version: &str) -> BundleDraft {
    BundleDraft {
        name: "Symbol inspector".into(),
        version: version.into(),
        usage_contract: UsageContract {
            instructions: "Run inspect.py INPUT outside Daedamnesis".into(),
        },
        environment: vec![EnvironmentRequirement {
            name: "Python".into(),
            requirement: ">=3.12".into(),
        }],
        compatibility: CoreFacets::default(),
    }
}

#[test]
fn portable_bundle_versions_keep_case_distinct_and_windows_reserved_names() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let first = workspace.create_bundle(bundle("v1")).unwrap();
    let mut archive: serde_json::Value =
        serde_json::from_slice(&workspace.export().unwrap()).unwrap();
    let mut second = first.clone();
    second.reference.version = "V1".into();
    second.name = "Different version".into();
    archive["bundles"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::to_value(&second).unwrap());
    workspace
        .import(&serde_json::to_vec(&archive).unwrap())
        .unwrap();
    assert_eq!(
        workspace.read_bundle(&first.reference).unwrap(),
        Some(first)
    );
    assert_eq!(
        workspace.read_bundle(&second.reference).unwrap(),
        Some(second.clone())
    );
    for version in ["CON", "NUL", "COM1", &"X".repeat(128)] {
        let published = workspace
            .publish_bundle_version(second.reference.id, bundle(version))
            .unwrap();
        assert_eq!(
            workspace.read_bundle(&published.reference).unwrap(),
            Some(published)
        );
    }
    let bytes = workspace.export().unwrap();
    workspace.import(&bytes).unwrap();
    assert_eq!(workspace.export().unwrap(), bytes);
}

#[test]
fn interchange_preserves_empty_bundle_identities_in_both_workspaces() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let incoming = source.create_bundle(bundle("1")).unwrap();
    assert_eq!(
        source.delete_bundle_version(&incoming.reference).unwrap(),
        BundleDeletion::Deleted
    );
    let bytes = source.export().unwrap();
    source.import(&bytes).unwrap();
    source
        .publish_bundle_version(incoming.reference.id, bundle("2"))
        .unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    let local = target.create_bundle(bundle("1")).unwrap();
    target.delete_bundle_version(&local.reference).unwrap();
    target.import(&bytes).unwrap();
    target.import(&bytes).unwrap();
    for id in [incoming.reference.id, local.reference.id] {
        let published = target.publish_bundle_version(id, bundle("2")).unwrap();
        assert_eq!(
            target.read_bundle(&published.reference).unwrap(),
            Some(published)
        );
    }
}

#[test]
fn legacy_interchange_infers_bundle_identities_from_published_versions() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let published = source.create_bundle(bundle("1")).unwrap();
    let mut archive: serde_json::Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    archive["version"] = serde_json::json!(1);
    archive.as_object_mut().unwrap().remove("bundle_identities");
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    target
        .import(&serde_json::to_vec(&archive).unwrap())
        .unwrap();
    assert_eq!(
        target.read_bundle(&published.reference).unwrap(),
        Some(published.clone())
    );
    target
        .publish_bundle_version(published.reference.id, bundle("2"))
        .unwrap();
}

#[test]
fn legacy_bundle_files_remain_readable_without_duplicate_export_or_overwrite() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let draft = bundle("v1");
    let legacy = BundleVersion {
        reference: BundleReference {
            id: BundleId::new_v4(),
            version: draft.version,
        },
        name: draft.name,
        usage_contract: draft.usage_contract,
        environment: draft.environment,
        compatibility: draft.compatibility,
    };
    let directory = local
        .path()
        .join("bundles")
        .join(legacy.reference.id.to_string());
    std::fs::create_dir_all(&directory).unwrap();
    let old_path = directory.join("v1.json");
    std::fs::write(&old_path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert_eq!(
        workspace.read_bundle(&legacy.reference).unwrap(),
        Some(legacy.clone())
    );
    assert_eq!(
        workspace
            .publish_bundle_version(legacy.reference.id, bundle("v1"))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
    let distinct = workspace
        .publish_bundle_version(legacy.reference.id, bundle("V1"))
        .unwrap();
    let bytes = workspace.export().unwrap();
    workspace.import(&bytes).unwrap();
    // A retained legacy copy must neither duplicate nor replace the encoded record.
    std::fs::write(&old_path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert_eq!(workspace.export().unwrap(), bytes);
    let mut altered = legacy.clone();
    altered.name = "Conflicting legacy copy".into();
    std::fs::write(&old_path, serde_json::to_vec(&altered).unwrap()).unwrap();
    assert!(workspace.export().is_err());
    assert_eq!(
        workspace.read_bundle(&legacy.reference).unwrap(),
        Some(legacy.clone())
    );
    std::fs::write(old_path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert_eq!(
        workspace.delete_bundle_version(&legacy.reference).unwrap(),
        BundleDeletion::Deleted
    );
    assert_eq!(workspace.read_bundle(&legacy.reference).unwrap(), None);
    assert_eq!(
        workspace.read_bundle(&distinct.reference).unwrap(),
        Some(distinct)
    );
}

#[test]
fn complete_roundtrip_preserves_historical_pins_triage_split_recovery_and_exact_trace() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let fixture::FullGraph {
        experience,
        maintained,
        split,
        old_bundle,
        new_bundle,
        report,
        trace,
    } = fixture::full_graph(&source);
    let bytes = source.export().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    target.import(&bytes).unwrap();
    assert_eq!(target.export().unwrap(), bytes);
    assert_eq!(
        target.read(experience.id).unwrap(),
        Some(maintained.clone())
    );
    assert_eq!(target.read(split.id).unwrap(), Some(split));
    assert_eq!(
        target.read_bundle(&old_bundle.reference).unwrap(),
        Some(old_bundle.clone())
    );
    assert_eq!(
        target.read_bundle(&new_bundle.reference).unwrap(),
        Some(new_bundle)
    );
    assert_eq!(
        target.feedback_diagnostics(report.id).unwrap(),
        Some(FeedbackDiagnostics {
            feedback: report.clone(),
            trace: Some(trace.clone())
        })
    );
    assert_eq!(
        target
            .feedback_summary(experience.id)
            .unwrap()
            .maintenance_events,
        1
    );
    assert_eq!(
        target.delete_bundle_version(&old_bundle.reference).unwrap(),
        BundleDeletion::Referenced(vec![experience.id])
    );
    let snapshot = maintained.stable_snapshots.last().unwrap();
    let recovered = target
        .recover_snapshot(experience.id, snapshot.revision_id, context(None))
        .unwrap();
    assert_eq!(recovered.lifecycle, LifecycleState::Active);
    assert_eq!(target.read_retrieval_trace(trace.id).unwrap(), Some(trace));
    let next = target
        .submit_feedback(FeedbackDraft {
            experience_id: experience.id,
            analysis_context: "Retest".into(),
            outcome: FeedbackOutcome::Helpful,
            initial_category: FeedbackCategory::ExperienceContentError,
            observation: "Correction works".into(),
            trace_id: None,
            external_result: None,
        })
        .unwrap();
    assert_eq!(next.sequence, 2);
}

#[test]
fn malformed_graphs_and_identity_collisions_leave_workspace_unchanged() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let experience = source
        .admit(draft("Inspect symbols"), Review::Human)
        .unwrap();
    let bundle = source.create_bundle(bundle("1.0")).unwrap();
    source
        .set_bundle_references(experience.id, vec![bundle.reference])
        .unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    target
        .admit(draft("Local relocation workflow"), Review::Human)
        .unwrap();
    let before = target.export().unwrap();
    let mut broken: serde_json::Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    broken["bundles"] = serde_json::json!([]);
    // Missing historical and current pins must be rejected before any destination record appears.
    assert!(
        target
            .import(&serde_json::to_vec(&broken).unwrap())
            .is_err()
    );
    assert_eq!(target.export().unwrap(), before);
    target.import(&source.export().unwrap()).unwrap();
    let before = target.export().unwrap();
    let mut collision: serde_json::Value =
        serde_json::from_slice(&source.export().unwrap()).unwrap();
    collision["experiences"][0]["content"] =
        serde_json::json!("A different conclusion using the same identity");
    assert!(
        target
            .import(&serde_json::to_vec(&collision).unwrap())
            .is_err()
    );
    assert_eq!(target.export().unwrap(), before);
    assert!(target.import(b"{malformed").is_err());
    assert_eq!(target.export().unwrap(), before);
}

#[test]
fn full_graph_validation_rejects_dangling_history_evidence_and_split_references() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let experience = source
        .admit(draft("Read named symbols"), Review::Human)
        .unwrap();
    let pinned = source.create_bundle(bundle("1.0")).unwrap();
    source
        .set_bundle_references(experience.id, vec![pinned.reference.clone()])
        .unwrap();
    let response = source
        .retrieve(RetrievalQuery {
            max_results: 5,
            ..Default::default()
        })
        .unwrap();
    let report = source
        .submit_feedback(FeedbackDraft {
            experience_id: experience.id,
            analysis_context: "ELF analysis".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::ExperienceContentError,
            observation: "The conclusion was incorrect".into(),
            trace_id: Some(response.trace_id),
            external_result: None,
        })
        .unwrap();
    source
        .triage_feedback(
            report.id,
            FeedbackTriage::Confirmed {
                reason: "Reproduced".into(),
            },
        )
        .unwrap();
    source
        .update_content(
            experience.id,
            "Read both dynamic and static tables".into(),
            daedamnesis::ContentChange::MeaningfulRevision(context(Some(report.id))),
        )
        .unwrap();
    let split = source
        .split_experience(
            experience.id,
            draft("Infer stripped symbols from call sites"),
            Review::Human,
            "Call inference differs from table lookup".into(),
            context(Some(report.id)),
        )
        .unwrap();
    let archive: serde_json::Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    let experience_index = archive["experiences"]
        .as_array()
        .unwrap()
        .iter()
        .position(|e| e["id"] == experience.id.to_string())
        .unwrap();
    let split_index = archive["experiences"]
        .as_array()
        .unwrap()
        .iter()
        .position(|e| e["id"] == split.id.to_string())
        .unwrap();
    let unknown = ExperienceId::new_v4().to_string();
    let cases: Vec<(String, serde_json::Value)> = vec![
        (
            format!("/experiences/{experience_index}/stable_snapshots/0/bundle_references"),
            serde_json::json!([{"id": unknown, "version": "missing"}]),
        ),
        (
            format!("/experiences/{experience_index}/revisions/1/context/triggering_feedback"),
            serde_json::json!(unknown),
        ),
        (
            format!("/experiences/{experience_index}/revisions/0/bundles_before"),
            serde_json::json!([{"id": unknown, "version": "missing"}]),
        ),
        (
            format!("/experiences/{experience_index}/stable_snapshots/0/revision_id"),
            serde_json::json!(unknown),
        ),
        (
            format!("/experiences/{split_index}/split_origin/source_experience"),
            serde_json::json!(unknown),
        ),
        ("/feedback/0/trace_id".into(), serde_json::json!(unknown)),
        (
            "/feedback/0/experience_id".into(),
            serde_json::json!(unknown),
        ),
        (
            "/feedback/0/bundle_references/0/version".into(),
            serde_json::json!("missing"),
        ),
        (
            "/feedback/0/maintenance_event/experience_id".into(),
            serde_json::json!(unknown),
        ),
        (
            "/traces/0/candidates/0/experience_id".into(),
            serde_json::json!(unknown),
        ),
        (
            "/traces/0/results/0/experience/id".into(),
            serde_json::json!(unknown),
        ),
        (
            "/traces/0/results/0/bundles/0/usage_contract/instructions".into(),
            serde_json::json!("Different immutable instructions"),
        ),
        (
            "/bundles/0/reference/version".into(),
            serde_json::json!("../escape"),
        ),
        (
            "/experiences/0/tags/0".into(),
            serde_json::json!("invalid tag"),
        ),
        ("/version".into(), serde_json::json!(99)),
    ];
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    target
        .admit(draft("Local knowledge"), Review::Human)
        .unwrap();
    let before = target.export().unwrap();
    for (pointer, replacement) in cases {
        let mut broken = archive.clone();
        *broken.pointer_mut(&pointer).unwrap() = replacement;
        assert!(
            target
                .import(&serde_json::to_vec(&broken).unwrap())
                .is_err(),
            "accepted {pointer}"
        );
        assert_eq!(
            target.export().unwrap(),
            before,
            "mutated workspace for {pointer}"
        );
    }
    target
        .import(&serde_json::to_vec(&archive).unwrap())
        .unwrap();
}

#[test]
fn declared_conflicts_remain_independent_and_visible_when_the_peer_is_outside_the_bound() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let left = workspace
        .admit(
            draft("The dispatch table uses absolute pointers"),
            Review::Human,
        )
        .unwrap();
    let right = workspace
        .admit(
            draft("The dispatch table uses relative offsets"),
            Review::Human,
        )
        .unwrap();
    // Similar text or shared classification never establishes a conflict by itself.
    let before = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    assert!(before.results.iter().all(|r| r.conflicts.total == 0));
    let declared = workspace
        .declare_conflict(
            left.id,
            right.id,
            "Opposite interpretations of the same dispatch table".into(),
        )
        .unwrap();
    let bounded = workspace
        .retrieve(RetrievalQuery {
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(bounded.results.len(), 1);
    let result = &bounded.results[0];
    assert_eq!(result.conflicts.total, 1);
    let peer_id = if result.experience.id == left.id {
        right.id
    } else {
        left.id
    };
    let visible = &result.conflicts.entries[0];
    assert_eq!(visible.conflict, declared);
    assert_eq!(visible.peer.experience_id, peer_id);
    assert!(visible.peer.exclusions.is_empty());
    assert_eq!(visible.peer.factors.lifecycle, LifecycleState::Active);
    let both = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    assert!(both.results.iter().any(|r| r.experience == left));
    assert!(both.results.iter().any(|r| r.experience == right));
    // Excluded peers still expose the reason and ranking context, without bypassing filtering.
    workspace
        .transition_lifecycle(peer_id, LifecycleState::Retired, context(None))
        .unwrap();
    let filtered = workspace
        .retrieve(RetrievalQuery {
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        filtered.results[0].conflicts.entries[0].peer.exclusions,
        vec!["lifecycle:retired"]
    );
    let portable = workspace.export().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let destination = Workspace::initialize(destination.path()).unwrap();
    destination.import(&portable).unwrap();
    assert_eq!(destination.export().unwrap(), portable);
    assert_eq!(
        destination
            .read_retrieval_trace(bounded.trace_id)
            .unwrap()
            .unwrap()
            .results,
        bounded.results
    );
    assert_eq!(
        destination
            .retrieve(RetrievalQuery {
                max_results: 1,
                ..Default::default()
            })
            .unwrap()
            .results,
        filtered.results
    );
}

#[test]
fn conflicts_have_a_fixed_context_bound_and_invalid_declarations_cannot_mutate_knowledge() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let central = workspace
        .admit(
            draft("Use the original dispatch interpretation"),
            Review::Human,
        )
        .unwrap();
    let peers = (0..8)
        .map(|n| {
            workspace
                .admit(
                    draft(&format!("Alternative interpretation {n}")),
                    Review::Human,
                )
                .unwrap()
        })
        .collect::<Vec<_>>();
    // Prefer the central record so the assertion does not depend on random identity ordering.
    let selection = workspace
        .read_application_selection(central.id)
        .unwrap()
        .unwrap();
    let application = workspace
        .start_report(
            "central-application",
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id: central.id,
                    content_id: selection.content_id,
                    statistics_group: selection.statistics_group,
                },
                agent: "conflict-test".into(),
                task: "dispatch-analysis".into(),
                session: "one".into(),
                reason: "Apply the original dispatch interpretation".into(),
            },
        )
        .unwrap()
        .value;
    workspace
        .complete_report("central-success", application.id, ReportOutcome::Success)
        .unwrap();
    for peer in &peers {
        workspace
            .declare_conflict(
                central.id,
                peer.id,
                "Competing dispatch interpretation".into(),
            )
            .unwrap();
    }
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(response.results[0].experience.id, central.id);
    assert_eq!(response.results[0].conflicts.total, 8);
    assert_eq!(response.results[0].conflicts.entries.len(), 5);
    let bytes = workspace.export().unwrap();
    assert!(
        workspace
            .declare_conflict(central.id, central.id, "Cannot disagree with itself".into())
            .is_err()
    );
    assert!(
        workspace
            .declare_conflict(central.id, ExperienceId::new_v4(), "Unknown peer".into())
            .is_err()
    );
    assert!(
        workspace
            .declare_conflict(central.id, peers[0].id, " ".into())
            .is_err()
    );
    assert_eq!(workspace.export().unwrap(), bytes);
    let target = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target.path()).unwrap();
    let before = target.export().unwrap();
    for pointer in [
        "/conflicts/0/right",
        "/traces/0/results/0/conflicts/entries/0/peer/experience_id",
    ] {
        let mut broken: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        *broken.pointer_mut(pointer).unwrap() = serde_json::json!(ExperienceId::new_v4());
        assert!(
            target
                .import(&serde_json::to_vec(&broken).unwrap())
                .is_err(),
            "accepted {pointer}"
        );
        assert_eq!(target.export().unwrap(), before);
    }
    target.import(&bytes).unwrap();
    assert_eq!(
        target
            .retrieve(RetrievalQuery {
                max_results: 1,
                ..Default::default()
            })
            .unwrap()
            .results,
        response.results
    );
}

#[test]
fn versioned_import_rejects_unknown_or_incomplete_schema_and_invalid_domain_metadata() {
    let local = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(local.path()).unwrap();
    source
        .admit(draft("Inspect the dispatch table"), Review::Human)
        .unwrap();
    source.create_bundle(bundle("1.0")).unwrap();
    let bytes = source.export().unwrap();
    let archive: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let target = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target.path()).unwrap();
    let before = target.export().unwrap();
    let mut cases = Vec::new();
    let mut unknown = archive.clone();
    unknown["experiences"][0]["unrecognized_state"] = serde_json::json!(true);
    cases.push(unknown);
    let mut missing = archive.clone();
    missing["experiences"][0]
        .as_object_mut()
        .unwrap()
        .remove("revisions");
    cases.push(missing);
    for (pointer, value) in [
        (
            "/experiences/0/review_source",
            serde_json::json!("unreviewed"),
        ),
        (
            "/experiences/0/review_source",
            serde_json::json!({"trusted_automation": {"pipeline": " "}}),
        ),
        (
            "/experiences/0/applicability/facets/platform",
            serde_json::json!("unknown-platform"),
        ),
        (
            "/bundles/0/usage_contract/instructions",
            serde_json::json!(" "),
        ),
        (
            "/bundles/0/environment/0/requirement",
            serde_json::json!(""),
        ),
    ] {
        let mut invalid = archive.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        cases.push(invalid);
    }
    for invalid in cases {
        assert!(
            target
                .import(&serde_json::to_vec(&invalid).unwrap())
                .is_err(),
            "accepted {invalid}"
        );
        assert_eq!(target.export().unwrap(), before);
    }
}

#[test]
fn imports_share_equal_application_evidence_and_keep_distinct_bundle_context() {
    let first_dir = tempfile::tempdir().unwrap();
    let first = Workspace::initialize(first_dir.path()).unwrap();
    let experience = first
        .admit(
            draft("Inspect imports with the pinned helper"),
            Review::Human,
        )
        .unwrap();
    let helper = first.create_bundle(bundle("1")).unwrap();
    first
        .set_bundle_references(experience.id, vec![helper.reference.clone()])
        .unwrap();
    let base = first.export().unwrap();
    let second_dir = tempfile::tempdir().unwrap();
    let second = Workspace::initialize(second_dir.path()).unwrap();
    second.import(&base).unwrap();
    let selected = first
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let start = ReportStart {
        selection: ApplicationSelectionReference::Current {
            experience_id: experience.id,
            content_id: selected.content_id,
            statistics_group: selected.statistics_group,
        },
        agent: "archive-agent".into(),
        task: "imports".into(),
        session: "one".into(),
        reason: "Apply the pinned helper".into(),
    };
    let local = first.start_report("local", start.clone()).unwrap().value;
    let incoming = second
        .start_report("incoming", start.clone())
        .unwrap()
        .value;
    assert_ne!(local.snapshot_id, incoming.snapshot_id);
    let bytes = second.export().unwrap();
    assert!(
        !first
            .import_identified("merge-second", &bytes)
            .unwrap()
            .replayed
    );
    assert!(
        first
            .import_identified("merge-second", &bytes)
            .unwrap()
            .replayed
    );
    first.import(&bytes).unwrap();
    second.import(&first.export().unwrap()).unwrap();
    assert_eq!(
        second.read_report(incoming.id).unwrap().unwrap().report,
        incoming
    );
    first.import(&second.export().unwrap()).unwrap();
    let reopened = Workspace::open(first_dir.path()).unwrap();
    let merged = reopened.read_report(incoming.id).unwrap().unwrap();
    let mut expected = incoming.clone();
    expected.snapshot_id = local.snapshot_id;
    assert_eq!(merged.report, expected);
    assert_eq!(
        reopened.read_report(local.id).unwrap().unwrap().report,
        local
    );
    let archive: serde_json::Value = serde_json::from_slice(&reopened.export().unwrap()).unwrap();
    assert_eq!(
        archive["application_snapshots"].as_array().unwrap().len(),
        1
    );
    assert_eq!(archive["agent_reports"].as_array().unwrap().len(), 2);
    assert!(reopened.start_report("local", start).unwrap().replayed);

    // A second exact Bundle version changes full evidence even when Experience content is unchanged.
    let helper2 = first
        .publish_bundle_version(helper.reference.id, bundle("2"))
        .unwrap();
    let retained = first
        .retrieve(RetrievalQuery {
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    first
        .set_bundle_references(experience.id, vec![helper2.reference.clone()])
        .unwrap();
    let selected2 = first
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let changed = first
        .start_report(
            "different-context",
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id: experience.id,
                    content_id: selected2.content_id,
                    statistics_group: selected2.statistics_group,
                },
                agent: "archive-agent".into(),
                task: "imports".into(),
                session: "two".into(),
                reason: "Apply helper version two".into(),
            },
        )
        .unwrap()
        .value;
    let restored_dir = tempfile::tempdir().unwrap();
    let restored = Workspace::initialize(restored_dir.path()).unwrap();
    let archive = first.export().unwrap();
    restored.import(&archive).unwrap();
    restored.import(&archive).unwrap();
    let historical = restored
        .start_report(
            "historical-context",
            ReportStart {
                selection: ApplicationSelectionReference::Retrieved {
                    trace_id: retained.trace_id,
                    experience_id: experience.id,
                },
                agent: "archive-agent".into(),
                task: "imports".into(),
                session: "three".into(),
                reason: "Apply retained version one".into(),
            },
        )
        .unwrap()
        .value;
    assert_eq!(historical.snapshot_id, local.snapshot_id);
    assert_ne!(changed.snapshot_id, local.snapshot_id);
    assert_eq!(
        restored
            .read_report(changed.id)
            .unwrap()
            .unwrap()
            .snapshot
            .selection
            .bundles[0]
            .reference,
        helper2.reference
    );
    assert_eq!(
        restored
            .read_report(historical.id)
            .unwrap()
            .unwrap()
            .snapshot
            .selection
            .bundles[0]
            .reference,
        helper.reference
    );
    let exported: serde_json::Value = serde_json::from_slice(&restored.export().unwrap()).unwrap();
    assert_eq!(
        exported["application_snapshots"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn import_reports_require_snapshots_in_the_combined_graph_without_partial_publication() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let experience = source
        .admit(draft("Read retained report evidence"), Review::Human)
        .unwrap();
    let report = fixture::pending_report(&source, experience.id, "source-report");
    let complete = source.export().unwrap();
    let mut missing: serde_json::Value = serde_json::from_slice(&complete).unwrap();
    missing["application_snapshots"] = serde_json::json!([]);
    let missing = serde_json::to_vec(&missing).unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    let before = target.export().unwrap();
    let error = target.import_identified("restore", &missing).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(
        error
            .to_string()
            .contains("report references missing Application Snapshot")
    );
    assert_eq!(
        Workspace::open(target_dir.path())
            .unwrap()
            .export()
            .unwrap(),
        before
    );
    assert!(
        !target
            .import_identified("restore", &complete)
            .unwrap()
            .replayed
    );
    assert!(
        target
            .import_identified("restore", &complete)
            .unwrap()
            .replayed
    );
    // Partial archives may refer to evidence already in the destination, as other graph records do.
    target.import(&missing).unwrap();
    assert_eq!(
        target.read_report(report.id).unwrap().unwrap().report,
        report
    );
    assert_eq!(target.export().unwrap(), complete);
}

#[test]
fn import_rejects_colliding_raw_snapshot_ids_even_when_the_first_evidence_deduplicates() {
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    let experience = target
        .admit(draft("First retained method"), Review::Human)
        .unwrap();
    let base = target.export().unwrap();
    let local = fixture::pending_report(&target, experience.id, "local");
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    source.import(&base).unwrap();
    let equal = fixture::pending_report(&source, experience.id, "equal");
    assert_ne!(equal.snapshot_id, local.snapshot_id);
    let other = source
        .admit(draft("Second distinct method"), Review::Human)
        .unwrap();
    let distinct = fixture::pending_report(&source, other.id, "distinct");
    let mut archive: serde_json::Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    let equal_snapshot =
        serde_json::to_value(source.read_report(equal.id).unwrap().unwrap().snapshot).unwrap();
    let distinct_snapshot =
        serde_json::to_value(source.read_report(distinct.id).unwrap().unwrap().snapshot).unwrap();
    let mut collision = distinct_snapshot.clone();
    collision["id"] = serde_json::json!(equal.snapshot_id);
    let mut declaration = serde_json::to_value(&distinct).unwrap();
    declaration["snapshot_id"] = serde_json::json!(equal.snapshot_id);
    // Keep only the second report: remapping away the first snapshot must not hide its raw identity.
    archive["agent_reports"] = serde_json::json!([declaration]);
    archive["application_snapshots"] = serde_json::json!([equal_snapshot, collision]);
    let before = target.export().unwrap();
    let error = target
        .import_identified("restore", &serde_json::to_vec(&archive).unwrap())
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(
        error
            .to_string()
            .contains("same identity has different content")
    );
    assert_eq!(
        Workspace::open(target_dir.path())
            .unwrap()
            .export()
            .unwrap(),
        before
    );
    assert_eq!(target.read_report(local.id).unwrap().unwrap().report, local);

    // Equal duplicate UUID records remain idempotent; only conflicting evidence is rejected.
    archive["agent_reports"] = serde_json::json!([distinct]);
    archive["application_snapshots"] =
        serde_json::json!([equal_snapshot, distinct_snapshot, distinct_snapshot]);
    let valid = serde_json::to_vec(&archive).unwrap();
    assert!(
        !target
            .import_identified("restore", &valid)
            .unwrap()
            .replayed
    );
    assert!(
        target
            .import_identified("restore", &valid)
            .unwrap()
            .replayed
    );
    target.import(&valid).unwrap();
    assert_eq!(
        target.read_report(distinct.id).unwrap().unwrap().report,
        distinct
    );
    assert_eq!(target.read_report(local.id).unwrap().unwrap().report, local);
    let exported: serde_json::Value = serde_json::from_slice(&target.export().unwrap()).unwrap();
    assert_eq!(
        exported["application_snapshots"].as_array().unwrap().len(),
        2
    );
}
