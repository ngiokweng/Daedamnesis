use daedamnesis::*;

fn admitted(workspace: &Workspace) -> Experience {
    workspace
        .admit(
            ExperienceDraft {
                title: "Imports".into(),
                content: "Inspect imports".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap()
}

fn reason() -> RevisionContext {
    RevisionContext {
        reason: "New method".into(),
        summary: "Use the revised method".into(),
        triggering_feedback: None,
    }
}

fn failure() -> FailureFeedbackDraft {
    FailureFeedbackDraft {
        analysis_context: "Imports analysis".into(),
        initial_category: FeedbackCategory::ExperienceContentError,
        observation: "Method failed".into(),
        trace_id: None,
        external_result: None,
    }
}

fn edit(
    workspace: &Workspace,
    id: ExperienceId,
    request: &str,
    apply: impl FnOnce(&mut ExperienceEdit),
) -> Experience {
    let current = workspace.read_current(id).unwrap().unwrap();
    let mut edit = ExperienceEdit {
        title: current.experience.title,
        content: current.experience.content,
        applicability: current.experience.applicability,
        tags: current.experience.tags,
        change: None,
    };
    apply(&mut edit);
    workspace
        .update_experience_identified(request, id, current.state_token, edit)
        .unwrap()
        .value
        .experience
}

#[test]
fn general_edits_classify_text_and_facets_while_exact_snapshot_identity_ignores_groups() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let original = admitted(&workspace);
    let selected = workspace
        .read_application_selection(original.id)
        .unwrap()
        .unwrap();
    let original_report = start(&workspace, original.id, "original");
    let titled = edit(&workspace, original.id, "title", |e| {
        e.title = "Renamed".into();
        e.tags = vec!["imports".into()];
        e.change = Some(ContentChange::MeaningfulRevision(reason()));
    });
    assert_eq!(titled.statistics_group, original.statistics_group);
    let cosmetic = edit(&workspace, original.id, "cosmetic", |e| {
        e.content.push('.');
        e.applicability.conditions.push("Symbols present".into());
        e.change = Some(ContentChange::TextualCorrection);
    });
    assert_eq!(cosmetic.statistics_group, original.statistics_group);
    let corrected = workspace
        .read_application_selection(original.id)
        .unwrap()
        .unwrap();
    assert_ne!(corrected.content_id, selected.content_id);
    let corrected_report = start(&workspace, original.id, "corrected");
    assert_ne!(corrected_report.snapshot_id, original_report.snapshot_id);
    assert_eq!(
        corrected_report.statistics_group,
        original_report.statistics_group
    );
    let conditions = edit(&workspace, original.id, "conditions", |e| {
        e.applicability.conditions = vec!["Dynamic symbols present".into()];
        e.change = Some(ContentChange::MeaningfulRevision(reason()));
    });
    assert_ne!(conditions.statistics_group, original.statistics_group);
    let facets = edit(&workspace, original.id, "facets", |e| {
        e.applicability.facets.platform = Some(Platform::Linux);
        e.change = Some(ContentChange::MeaningfulRevision(reason()));
    });
    assert_ne!(facets.statistics_group, conditions.statistics_group);
    let restored = edit(&workspace, original.id, "restore", |e| {
        e.title = original.title;
        e.content = original.content;
        e.tags = original.tags;
        e.applicability = original.applicability;
        e.change = Some(ContentChange::MeaningfulRevision(reason()));
    });
    assert_ne!(restored.statistics_group, original.statistics_group);
    let restored_selection = workspace
        .read_application_selection(original.id)
        .unwrap()
        .unwrap();
    assert_eq!(restored_selection.content_id, selected.content_id);
    let restored_report = start(&workspace, original.id, "restored");
    assert_eq!(restored_report.snapshot_id, original_report.snapshot_id);
    assert_ne!(
        restored_report.statistics_group,
        original_report.statistics_group
    );
}

#[test]
fn identified_content_pins_recovery_and_lifecycle_keep_prepared_groups_on_replay() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let bundle_draft = BundleDraft {
        name: "Imports helper".into(),
        version: "1".into(),
        usage_contract: UsageContract {
            instructions: "Run externally".into(),
        },
        environment: vec![],
        compatibility: CoreFacets::default(),
    };
    let bundle = workspace.create_bundle(bundle_draft.clone()).unwrap();
    let admitted = workspace
        .admit_with_references_identified(
            "admission",
            ExperienceDraft {
                title: "Imports".into(),
                content: "Inspect imports".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
            vec![bundle.reference.clone(), bundle.reference.clone()],
        )
        .unwrap()
        .value;
    assert_eq!(admitted.experience.bundle_references.len(), 1);
    assert!(admitted.experience.revisions.is_empty());
    let original_group = admitted.experience.statistics_group;
    let id = admitted.experience.id;
    let content = workspace
        .update_content_identified(
            "content",
            id,
            admitted.state_token.clone(),
            "New method".into(),
            ContentChange::MeaningfulRevision(reason()),
        )
        .unwrap()
        .value;
    assert_ne!(content.experience.statistics_group, original_group);
    let mut next_bundle = bundle_draft;
    next_bundle.version = "2".into();
    let published = workspace
        .publish_bundle_version(bundle.reference.id, next_bundle)
        .unwrap();
    assert_eq!(
        workspace.read(id).unwrap().unwrap().statistics_group,
        content.experience.statistics_group
    );
    let pins = workspace
        .set_bundle_references_identified(
            "pins",
            id,
            content.state_token.clone(),
            vec![published.reference.clone()],
            reason(),
        )
        .unwrap()
        .value;
    assert_ne!(
        pins.experience.statistics_group,
        content.experience.statistics_group
    );
    let noop = workspace
        .set_bundle_references_identified(
            "pin-noop",
            id,
            pins.state_token.clone(),
            vec![published.reference.clone(), published.reference],
            reason(),
        )
        .unwrap()
        .value;
    assert_eq!(noop, pins);
    let lifecycle = workspace
        .transition_lifecycle_identified(
            "lifecycle",
            id,
            pins.state_token,
            LifecycleState::Deprecated,
            reason(),
        )
        .unwrap()
        .value;
    assert_eq!(
        lifecycle.experience.statistics_group,
        pins.experience.statistics_group
    );
    let snapshot = lifecycle.experience.revisions.last().unwrap().id;
    let recovered = workspace
        .recover_snapshot_identified(
            "recover-lifecycle",
            id,
            lifecycle.state_token,
            snapshot,
            reason(),
        )
        .unwrap()
        .value;
    assert_eq!(
        recovered.experience.statistics_group,
        lifecycle.experience.statistics_group
    );
    // Keep a separate pin revision available within the bounded recovery window.
    let ordinary = workspace
        .set_bundle_references(id, vec![bundle.reference])
        .unwrap();
    assert_ne!(
        ordinary.statistics_group,
        recovered.experience.statistics_group
    );
    let current = workspace.read_current(id).unwrap().unwrap();
    let restored = workspace
        .recover_snapshot_identified(
            "recover-pins",
            id,
            current.state_token,
            ordinary.revisions.last().unwrap().id,
            reason(),
        )
        .unwrap()
        .value;
    assert_ne!(
        restored.experience.statistics_group,
        ordinary.statistics_group
    );
    let replay = Workspace::open(disk.path())
        .unwrap()
        .update_content_identified(
            "content",
            id,
            admitted.state_token,
            "New method".into(),
            ContentChange::MeaningfulRevision(reason()),
        )
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, content);
}

#[test]
fn narrowing_and_splitting_rotate_independently_in_both_maintenance_interfaces() {
    for identified in [false, true] {
        let disk = tempfile::tempdir().unwrap();
        let workspace = Workspace::initialize(disk.path()).unwrap();
        let original = admitted(&workspace);
        let feedback = workspace
            .submit_feedback(FeedbackDraft {
                experience_id: original.id,
                analysis_context: "Stripped image".into(),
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
                    reason: "Reproduced".into(),
                },
            )
            .unwrap();
        let mut context = reason();
        context.triggering_feedback = Some(feedback.id);
        let narrower = Applicability {
            facets: CoreFacets::default(),
            conditions: vec!["Symbols present".into()],
        };
        let narrowed = if identified {
            workspace
                .narrow_applicability_identified(
                    "narrow",
                    original.id,
                    workspace
                        .read_current(original.id)
                        .unwrap()
                        .unwrap()
                        .state_token,
                    narrower,
                    context.clone(),
                )
                .unwrap()
                .value
                .experience
        } else {
            workspace
                .narrow_applicability(original.id, narrower, context.clone())
                .unwrap()
        };
        assert_ne!(narrowed.statistics_group, original.statistics_group);
        let split = ReviewedSplit {
            draft: ExperienceDraft {
                title: "Stripped images".into(),
                content: "Inspect dynamic imports in stripped images".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            review: Review::Human,
            distinct_knowledge: "Dynamic imports need no static symbol table".into(),
            context,
        };
        let separate = if identified {
            workspace
                .split_experience_identified(
                    "split",
                    original.id,
                    workspace
                        .read_current(original.id)
                        .unwrap()
                        .unwrap()
                        .state_token,
                    split,
                )
                .unwrap()
                .value
        } else {
            workspace
                .split_experience(
                    original.id,
                    split.draft,
                    split.review,
                    split.distinct_knowledge,
                    split.context,
                )
                .unwrap()
        };
        assert_ne!(separate.statistics_group, original.statistics_group);
        assert_ne!(separate.statistics_group, narrowed.statistics_group);
        assert_eq!(workspace.read(original.id).unwrap().unwrap(), narrowed);
    }
}

fn start(workspace: &Workspace, id: ExperienceId, request: &str) -> AgentReport {
    let selected = workspace.read_application_selection(id).unwrap().unwrap();
    workspace
        .start_report(
            request,
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id: id,
                    content_id: selected.content_id,
                    statistics_group: selected.statistics_group,
                },
                agent: "agent".into(),
                task: "task".into(),
                session: "session".into(),
                reason: request.into(),
            },
        )
        .unwrap()
        .value
}

#[test]
fn late_outcomes_stay_in_the_selected_group_and_metrics_use_latest_declarations() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let original = admitted(&workspace);
    let old_report = start(&workspace, original.id, "old");
    let revised = workspace
        .update_content(
            original.id,
            "Inspect dynamic imports".into(),
            ContentChange::MeaningfulRevision(reason()),
        )
        .unwrap();
    workspace
        .complete_report("late", old_report.id, ReportOutcome::Success)
        .unwrap();
    let current = start(&workspace, original.id, "current");
    workspace
        .complete_report("cancel", current.id, ReportOutcome::Cancelled)
        .unwrap();
    let frozen = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    workspace
        .correct_report(
            "correct",
            old_report.id,
            ReportCorrectionDraft {
                agent: "agent".into(),
                reason: "More analysis".into(),
                outcome: ReportOutcome::Inconclusive,
                feedback: None,
            },
        )
        .unwrap();
    let current_page = workspace
        .poll_reports(
            ReportQuery {
                statistics_group: Some(revised.statistics_group),
                ..Default::default()
            },
            Some(frozen),
        )
        .unwrap();
    assert_eq!(current_page.new_activity, 0);
    assert_eq!(current_page.page.items[0].id, current.id);
    let old_page = workspace
        .poll_reports(
            ReportQuery {
                statistics_group: Some(original.statistics_group),
                ..Default::default()
            },
            Some(frozen),
        )
        .unwrap();
    assert_eq!(old_page.new_activity, 1);
    assert_eq!(old_page.page.items[0].status, ReportStatus::Success);
    let metrics = workspace.read_report_metrics(original.id).unwrap().unwrap();
    assert_eq!(metrics.statistics_group, revised.statistics_group);
    assert_eq!(
        metrics.lifetime,
        ReportMetrics {
            usage: 2,
            cancelled: 1,
            inconclusive: 1,
            ..Default::default()
        }
    );
    assert_eq!(
        metrics.current_group,
        ReportMetrics {
            usage: 1,
            cancelled: 1,
            ..Default::default()
        }
    );
    let filtered = workspace
        .list_reports(ReportQuery {
            experience_id: Some(original.id),
            statistics_group: Some(original.statistics_group),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.items[0].id, old_report.id);
    assert_eq!(
        workspace
            .poll_reports(
                ReportQuery {
                    statistics_group: Some(revised.statistics_group),
                    ..Default::default()
                },
                None
            )
            .unwrap()
            .page
            .items[0]
            .id,
        current.id
    );
    let reopened = Workspace::open(disk.path()).unwrap();
    assert_eq!(
        reopened.read_report_metrics(original.id).unwrap().unwrap(),
        metrics
    );
    let archive = reopened.export().unwrap();
    let imported_disk = tempfile::tempdir().unwrap();
    let imported = Workspace::initialize(imported_disk.path()).unwrap();
    imported.import(&archive).unwrap();
    assert_eq!(
        imported.read_report_metrics(original.id).unwrap().unwrap(),
        metrics
    );
}

#[test]
fn ranking_uses_current_group_latest_report_outcomes_and_keeps_old_trace_evidence() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let first = admitted(&workspace);
    let second = admitted(&workspace);
    let query = RetrievalQuery {
        max_results: 10,
        ..Default::default()
    };
    let initial = workspace.retrieve(query.clone()).unwrap();
    let target = if initial.results[0].experience.id == first.id {
        second
    } else {
        first
    };
    let application = start(&workspace, target.id, "apply");
    workspace
        .complete_report("success", application.id, ReportOutcome::Success)
        .unwrap();
    let successful = workspace.retrieve(query.clone()).unwrap();
    assert_eq!(successful.results[0].experience.id, target.id);
    assert_eq!(successful.results[0].factors.report_evidence.success, 1);
    assert_eq!(successful.results[0].factors.report_evidence.failure, 0);
    assert_eq!(
        successful.results[0]
            .factors
            .report_evidence
            .statistics_group,
        target.statistics_group
    );
    workspace
        .correct_report(
            "failure",
            application.id,
            ReportCorrectionDraft {
                agent: "agent".into(),
                reason: "Reproduction failed".into(),
                outcome: ReportOutcome::Failure,
                feedback: Some(FailureFeedbackDraft {
                    analysis_context: "Imports analysis".into(),
                    initial_category: FeedbackCategory::ExperienceContentError,
                    observation: "Method failed".into(),
                    trace_id: None,
                    external_result: None,
                }),
            },
        )
        .unwrap();
    let failed = workspace.retrieve(query.clone()).unwrap();
    let result = failed
        .results
        .iter()
        .find(|r| r.experience.id == target.id)
        .unwrap();
    assert_eq!(result.factors.report_evidence.success, 0);
    assert_eq!(result.factors.report_evidence.failure, 1);
    assert_eq!(result.feedback.usage.unhelpful, 1);
    assert_eq!(
        workspace
            .read_report_metrics(target.id)
            .unwrap()
            .unwrap()
            .lifetime
            .usage,
        1
    );
    let revised = workspace
        .update_content(
            target.id,
            "Inspect dynamic imports".into(),
            ContentChange::MeaningfulRevision(reason()),
        )
        .unwrap();
    let neutral = workspace.retrieve(query).unwrap();
    let result = neutral
        .results
        .iter()
        .find(|r| r.experience.id == target.id)
        .unwrap();
    assert_eq!(
        result.factors.report_evidence.statistics_group,
        revised.statistics_group
    );
    assert_eq!(result.factors.report_evidence.success, 0);
    assert_eq!(result.factors.report_evidence.failure, 0);
    let captured = workspace
        .read_retrieval_trace(successful.trace_id)
        .unwrap()
        .unwrap();
    assert_eq!(captured.results[0].factors.report_evidence.success, 1);
    let archive = workspace.export().unwrap();
    for corruption in ["group", "legacy-usage", "diagnostic-count"] {
        let mut invalid: serde_json::Value = serde_json::from_slice(&archive).unwrap();
        let trace = invalid["traces"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|t| t["id"] == serde_json::json!(successful.trace_id))
            .unwrap();
        match corruption {
            "group" => {
                let wrong = serde_json::json!(StatisticsGroupId::new_v4());
                trace["results"][0]["factors"]["report_evidence"]["statistics_group"] =
                    wrong.clone();
                let id = trace["results"][0]["experience"]["id"].clone();
                for candidate in trace["candidates"].as_array_mut().unwrap() {
                    if candidate["experience_id"] == id {
                        candidate["factors"]["report_evidence"]["statistics_group"] = wrong.clone();
                    }
                }
            }
            "legacy-usage" => {
                trace["results"][0]["factors"]
                    .as_object_mut()
                    .unwrap()
                    .remove("report_evidence");
                trace["results"][0]["factors"]["usage"] =
                    serde_json::json!({"helpful":1,"unhelpful":0});
            }
            "diagnostic-count" => trace["results"][0]["feedback"]["total"] = serde_json::json!(99),
            _ => unreachable!(),
        }
        let rejected_disk = tempfile::tempdir().unwrap();
        let rejected = Workspace::initialize(rejected_disk.path()).unwrap();
        assert!(
            rejected
                .import(&serde_json::to_vec(&invalid).unwrap())
                .is_err(),
            "{corruption}"
        );
        assert_eq!(
            rejected
                .list_experiences(ManagementQuery::default())
                .unwrap()
                .total,
            0
        );
    }
    let imported_disk = tempfile::tempdir().unwrap();
    let imported = Workspace::initialize(imported_disk.path()).unwrap();
    imported.import(&archive).unwrap();
    assert_eq!(
        imported
            .read_retrieval_trace(successful.trace_id)
            .unwrap()
            .unwrap(),
        captured
    );
}

fn declare(workspace: &Workspace, id: ExperienceId, request: &str, outcome: ReportOutcome) {
    let report = start(workspace, id, request);
    if outcome == ReportOutcome::Failure {
        workspace
            .complete_failed_report(&format!("finish/{request}"), report.id, failure())
            .unwrap();
    } else {
        workspace
            .complete_report(&format!("finish/{request}"), report.id, outcome)
            .unwrap();
    }
}

#[test]
fn report_evidence_remains_below_every_existing_retrieval_priority() {
    for dimension in ["lifecycle", "keywords", "tags", "facets", "bundles"] {
        let disk = tempfile::tempdir().unwrap();
        let workspace = Workspace::initialize(disk.path()).unwrap();
        let preferred = admitted(&workspace);
        let other = admitted(&workspace);
        let mut query = KeywordRetrievalQuery {
            keywords: vec![],
            context: RetrievalQuery {
                max_results: 10,
                ..Default::default()
            },
        };
        match dimension {
            "lifecycle" => {
                workspace
                    .transition_lifecycle(other.id, LifecycleState::Deprecated, reason())
                    .unwrap();
            }
            "keywords" => {
                workspace
                    .update_content(
                        preferred.id,
                        "Inspect imports callers".into(),
                        ContentChange::TextualCorrection,
                    )
                    .unwrap();
                query.keywords = vec!["imports".into(), "callers".into()];
            }
            "tags" => {
                edit(&workspace, preferred.id, "tag", |e| {
                    e.tags = vec!["imports".into()]
                });
                query.keywords = vec!["imports".into()];
            }
            "facets" => {
                edit(&workspace, preferred.id, "facet", |e| {
                    e.applicability.facets.platform = Some(Platform::Linux);
                    e.change = Some(ContentChange::MeaningfulRevision(reason()));
                });
                query.context.facets.platform = Some(Platform::Linux);
            }
            "bundles" => {
                let bundle = workspace
                    .create_bundle(BundleDraft {
                        name: "Imports".into(),
                        version: "1".into(),
                        usage_contract: UsageContract {
                            instructions: "Run externally".into(),
                        },
                        environment: vec![],
                        compatibility: CoreFacets {
                            platform: Some(Platform::Linux),
                            ..Default::default()
                        },
                    })
                    .unwrap();
                workspace
                    .set_bundle_references(preferred.id, vec![bundle.reference])
                    .unwrap();
                query.context.facets.platform = Some(Platform::Linux);
            }
            _ => unreachable!(),
        }
        for index in 0..3 {
            declare(
                &workspace,
                other.id,
                &format!("successful/{index}"),
                ReportOutcome::Success,
            );
        }
        declare(&workspace, preferred.id, "failed", ReportOutcome::Failure);
        let ranked = workspace.retrieve_keywords(query).unwrap();
        assert_eq!(ranked.results[0].experience_id, preferred.id, "{dimension}");
        assert_eq!(ranked.results[1].factors.report_evidence.success, 3);
        assert_eq!(ranked.results[0].factors.report_evidence.failure, 1);
    }
}

#[test]
fn tie_break_prefers_success_count_then_fewer_failures_and_never_counts_feedback_twice() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let first = admitted(&workspace);
    let second = admitted(&workspace);
    for (id, prefix) in [(first.id, "one"), (second.id, "two")] {
        declare(
            &workspace,
            id,
            &format!("{prefix}/success"),
            ReportOutcome::Success,
        );
    }
    declare(
        &workspace,
        first.id,
        "first-failure",
        ReportOutcome::Failure,
    );
    let query = RetrievalQuery {
        max_results: 10,
        ..Default::default()
    };
    assert_eq!(
        workspace.retrieve(query.clone()).unwrap().results[0]
            .experience
            .id,
        second.id
    );
    declare(
        &workspace,
        first.id,
        "extra-success",
        ReportOutcome::Success,
    );
    for index in 0..3 {
        declare(
            &workspace,
            first.id,
            &format!("more-failures/{index}"),
            ReportOutcome::Failure,
        );
    }
    for outcome in [ReportOutcome::Cancelled, ReportOutcome::Inconclusive] {
        declare(
            &workspace,
            second.id,
            &format!("neutral/{outcome:?}"),
            outcome,
        );
    }
    start(&workspace, second.id, "pending");
    for outcome in [
        FeedbackOutcome::Helpful,
        FeedbackOutcome::Unhelpful,
        FeedbackOutcome::Irrelevant,
    ] {
        workspace
            .submit_feedback(FeedbackDraft {
                experience_id: second.id,
                analysis_context: "Imports analysis".into(),
                outcome,
                initial_category: FeedbackCategory::ExperienceContentError,
                observation: "Diagnostic only".into(),
                trace_id: None,
                external_result: None,
            })
            .unwrap();
    }
    let ranked = workspace.retrieve(query).unwrap();
    assert_eq!(ranked.results[0].experience.id, first.id);
    assert_eq!(ranked.results[0].factors.report_evidence.success, 2);
    assert_eq!(ranked.results[0].factors.report_evidence.failure, 4);
    assert_eq!(ranked.results[0].feedback.usage.unhelpful, 4);
    assert_eq!(ranked.results[1].factors.report_evidence.success, 1);
    assert_eq!(ranked.results[1].factors.report_evidence.failure, 0);
    let totals = workspace.read_report_metrics(second.id).unwrap().unwrap();
    assert_eq!(
        totals.current_group,
        ReportMetrics {
            usage: 4,
            success: 1,
            pending: 1,
            cancelled: 1,
            inconclusive: 1,
            failure: 0
        }
    );
}

#[test]
fn meaningful_changes_rotate_groups_but_corrections_and_lifecycle_preserve_them() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let original = admitted(&workspace);
    let cosmetic = workspace
        .update_content(
            original.id,
            "Inspect imports.".into(),
            ContentChange::TextualCorrection,
        )
        .unwrap();
    assert_eq!(cosmetic.statistics_group, original.statistics_group);
    let unchanged = workspace
        .update_content(
            original.id,
            cosmetic.content.clone(),
            ContentChange::MeaningfulRevision(reason()),
        )
        .unwrap();
    assert_eq!(unchanged.statistics_group, original.statistics_group);
    let revised = workspace
        .update_content(
            original.id,
            "Inspect dynamic imports".into(),
            ContentChange::MeaningfulRevision(reason()),
        )
        .unwrap();
    assert_ne!(revised.statistics_group, original.statistics_group);
    let content_revision = revised.revisions.last().unwrap().id;
    let restored = workspace
        .recover_snapshot(original.id, content_revision, reason())
        .unwrap();
    assert_ne!(restored.statistics_group, revised.statistics_group);
    assert_ne!(restored.statistics_group, original.statistics_group);
    assert_eq!(restored.content, cosmetic.content);
    let deprecated = workspace
        .transition_lifecycle(original.id, LifecycleState::Deprecated, reason())
        .unwrap();
    assert_eq!(deprecated.statistics_group, restored.statistics_group);
    let lifecycle_revision = deprecated.revisions.last().unwrap().id;
    edit(&workspace, original.id, "presentation", |e| {
        e.title = "Corrected title".into();
        e.tags = vec!["imports".into()];
    });
    let recovered = workspace
        .recover_snapshot(original.id, lifecycle_revision, reason())
        .unwrap();
    assert_eq!(recovered.statistics_group, restored.statistics_group);
    assert_eq!(
        Workspace::open(disk.path())
            .unwrap()
            .read(original.id)
            .unwrap()
            .unwrap()
            .statistics_group,
        restored.statistics_group
    );
}
