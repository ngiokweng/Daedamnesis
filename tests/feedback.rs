use daedamnesis::{
    Applicability, ExperienceDraft, FeedbackCategory, FeedbackDraft, FeedbackOutcome,
    FeedbackTriage, RetrievalQuery, Review, Workspace,
};

fn admit(workspace: &Workspace) -> daedamnesis::Experience {
    workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Inspect the import table.".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap()
}

#[test]
fn trace_links_must_exist_and_include_the_reported_experience_even_if_it_was_excluded() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let expected = admit(&workspace);
    let response = workspace
        .retrieve(RetrievalQuery {
            tags: vec!["missing-tag".into()],
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    assert!(response.results.is_empty());
    let mut missing_expected = report(expected.id);
    missing_expected.trace_id = Some(response.trace_id);
    missing_expected.initial_category = FeedbackCategory::RetrievalMismatch;
    assert!(workspace.submit_feedback(missing_expected.clone()).is_ok());

    let unrelated = admit(&workspace);
    missing_expected.experience_id = unrelated.id;
    assert_eq!(
        workspace
            .submit_feedback(missing_expected.clone())
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    missing_expected.experience_id = expected.id;
    missing_expected.trace_id = Some(daedamnesis::RetrievalTraceId::new_v4());
    assert_eq!(
        workspace
            .submit_feedback(missing_expected)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::NotFound
    );
}

fn report(id: daedamnesis::ExperienceId) -> FeedbackDraft {
    FeedbackDraft {
        experience_id: id,
        analysis_context: "Stripped Linux ELF; imported symbol names unavailable".into(),
        outcome: FeedbackOutcome::Unhelpful,
        initial_category: FeedbackCategory::ExperienceContentError,
        observation: "Method assumes symbols that are absent".into(),
        trace_id: None,
        external_result: None,
    }
}

#[test]
fn contextual_negative_feedback_persists_as_a_maintenance_event_without_rewriting_knowledge() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let feedback = workspace.submit_feedback(report(experience.id)).unwrap();
    assert_eq!(feedback.triage, FeedbackTriage::Reported);
    assert!(feedback.maintenance_event.is_some());
    assert_eq!(
        workspace.read(experience.id).unwrap(),
        Some(experience.clone())
    );
    drop(workspace);
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(reopened.read_feedback(feedback.id).unwrap(), Some(feedback));
    assert_eq!(reopened.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn missing_expected_result_keeps_exclusion_evidence_for_explicit_triage() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let expected = admit(&workspace);
    let response = workspace
        .retrieve(RetrievalQuery {
            tags: vec!["missing-tag".into()],
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    let trace = workspace
        .read_retrieval_trace(response.trace_id)
        .unwrap()
        .unwrap();
    let mut draft = report(expected.id);
    draft.trace_id = Some(response.trace_id);
    draft.initial_category = FeedbackCategory::RetrievalMismatch;
    draft.observation = "Expected import-table guidance was omitted".into();
    let feedback = workspace.submit_feedback(draft).unwrap();
    let diagnosed = workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "The query's missing tag filtered otherwise relevant guidance".into(),
            },
        )
        .unwrap();
    assert_eq!(
        diagnosed.initial_category,
        FeedbackCategory::RetrievalMismatch
    );
    let diagnostics = workspace
        .feedback_diagnostics(feedback.id)
        .unwrap()
        .unwrap();
    assert_eq!(diagnostics.feedback, diagnosed);
    assert_eq!(diagnostics.trace, Some(trace));
    assert_eq!(
        diagnostics.trace.unwrap().candidates[0].exclusions,
        vec!["tag:missing-tag"]
    );
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read_feedback(feedback.id).unwrap(),
        Some(diagnosed)
    );
}

#[test]
fn incorrectly_returned_result_can_be_confirmed_without_changing_the_experience() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    let mut draft = report(experience.id);
    draft.trace_id = Some(response.trace_id);
    draft.initial_category = FeedbackCategory::RetrievalMismatch;
    draft.outcome = FeedbackOutcome::Irrelevant;
    draft.observation =
        "Import analysis was returned for an analysis of function boundaries".into();
    let feedback = workspace.submit_feedback(draft).unwrap();
    let diagnosed = workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "Broad query supplied no facets or tags to discriminate the analysis task"
                    .into(),
            },
        )
        .unwrap();
    assert!(matches!(diagnosed.triage, FeedbackTriage::Confirmed { .. }));
    assert_eq!(workspace.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn applicability_boundary_failure_is_reclassified_without_overwriting_initial_category() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    let mut draft = report(experience.id);
    draft.trace_id = Some(response.trace_id);
    draft.initial_category = FeedbackCategory::RetrievalMismatch;
    let feedback = workspace.submit_feedback(draft).unwrap();
    let diagnosis = FeedbackTriage::Reclassified {
        category: FeedbackCategory::ApplicabilityMismatch,
        reason: "Trace shows unrestricted Applicability; method requires a non-stripped image"
            .into(),
    };
    let diagnosed = workspace
        .triage_feedback(feedback.id, diagnosis.clone())
        .unwrap();
    assert_eq!(
        diagnosed.initial_category,
        FeedbackCategory::RetrievalMismatch
    );
    assert_eq!(diagnosed.triage, diagnosis);
    assert_eq!(workspace.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn content_error_can_be_confirmed_with_contextual_evidence_without_a_trace() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let feedback = workspace.submit_feedback(report(experience.id)).unwrap();
    let diagnosed = workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "Manual inspection confirmed the documented import offset is incorrect"
                    .into(),
            },
        )
        .unwrap();
    assert_eq!(
        diagnosed.initial_category,
        FeedbackCategory::ExperienceContentError
    );
    assert_eq!(
        workspace
            .feedback_diagnostics(feedback.id)
            .unwrap()
            .unwrap()
            .trace,
        None
    );
    assert_eq!(workspace.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn insufficient_evidence_stays_unresolved_even_when_removing_a_result_promotes_another() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experiences = ["first", "second"].map(|tag| {
        workspace
            .admit(
                ExperienceDraft {
                    title: "Import inspection".into(),
                    content: "Inspect the import table.".into(),
                    applicability: Applicability::default(),
                    tags: vec![tag.into()],
                },
                Review::Human,
            )
            .unwrap()
    });
    let [first, second] = experiences;
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    let top = response.results[0].experience.id;
    let mut draft = report(top);
    draft.trace_id = Some(response.trace_id);
    draft.initial_category = FeedbackCategory::RetrievalMismatch;
    draft.observation = "The next result might have worked; target no longer available".into();
    let feedback = workspace.submit_feedback(draft).unwrap();
    assert_eq!(feedback.triage, FeedbackTriage::Reported);
    let other = if top == first.id { &second } else { &first };
    let counterfactual = workspace
        .retrieve(RetrievalQuery {
            tags: other.tags.clone(),
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(counterfactual.results[0].experience.id, other.id);
    assert_eq!(
        workspace
            .read_feedback(feedback.id)
            .unwrap()
            .unwrap()
            .triage,
        FeedbackTriage::Reported
    );
    let decision = FeedbackTriage::Unresolved {
        reason: "Another candidate ranking higher after removal does not establish a cause".into(),
    };
    let diagnosed = workspace
        .triage_feedback(feedback.id, decision.clone())
        .unwrap();
    let later = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(later.results.len(), 2);
    assert_eq!(
        workspace
            .read_feedback(feedback.id)
            .unwrap()
            .unwrap()
            .triage,
        decision
    );
    assert_eq!(
        diagnosed.initial_category,
        FeedbackCategory::RetrievalMismatch
    );
    assert_eq!(workspace.read(first.id).unwrap(), Some(first));
    assert_eq!(workspace.read(second.id).unwrap(), Some(second));
}

#[test]
fn externally_executed_bundle_results_require_a_related_exact_pin_and_are_only_metadata() {
    use daedamnesis::{
        BundleDraft, CoreFacets, ExternalBundleResult, ExternalExecutionOutcome, UsageContract,
    };
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "external script".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "This is opaque, non-executable metadata".into(),
            },
            environment: vec![],
            compatibility: CoreFacets::default(),
        })
        .unwrap();
    let mut draft = report(experience.id);
    draft.initial_category = FeedbackCategory::BundleError;
    draft.external_result = Some(ExternalBundleResult {
        reference: bundle.reference.clone(),
        runner: "external test runner".into(),
        outcome: ExternalExecutionOutcome::Failed,
        diagnostics: "exit 2: could not parse imports; $(never executed)".into(),
    });
    assert_eq!(
        workspace.submit_feedback(draft.clone()).unwrap_err().kind(),
        std::io::ErrorKind::InvalidInput
    );
    let pinned = workspace
        .set_bundle_references(experience.id, vec![bundle.reference.clone()])
        .unwrap();
    let feedback = workspace.submit_feedback(draft.clone()).unwrap();
    assert_eq!(feedback.external_result, draft.external_result);
    assert_eq!(feedback.initial_category, FeedbackCategory::BundleError);
    assert_eq!(workspace.read(experience.id).unwrap(), Some(pinned));
    assert_eq!(
        workspace.read_bundle(&bundle.reference).unwrap(),
        Some(bundle)
    );
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read_feedback(feedback.id)
            .unwrap(),
        Some(feedback)
    );
}

#[test]
fn feedback_is_bounded_diagnostic_evidence_and_does_not_supply_ranking_inputs() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experienced = admit(&workspace);
    let unused = admit(&workspace);
    let mut submitted = Vec::new();
    for _ in 0..8 {
        let mut draft = report(experienced.id);
        draft.outcome = FeedbackOutcome::Helpful;
        submitted.push(workspace.submit_feedback(draft).unwrap());
    }
    let negative = workspace.submit_feedback(report(experienced.id)).unwrap();
    let summary = workspace.feedback_summary(experienced.id).unwrap();
    assert_eq!(summary.total, 9);
    assert_eq!(summary.usage.helpful, 8);
    assert_eq!(summary.usage.unhelpful, 1);
    assert_eq!(summary.maintenance_events, 1);
    assert_eq!(summary.recent.len(), daedamnesis::MAX_RECENT_FEEDBACK);
    assert_eq!(summary.recent[0].id, negative.id);
    let decision = FeedbackTriage::Reclassified {
        category: FeedbackCategory::ApplicabilityMismatch,
        reason: "Only stripped binaries failed".into(),
    };
    workspace.triage_feedback(negative.id, decision).unwrap();
    let updated = workspace.feedback_summary(experienced.id).unwrap();
    assert_eq!(updated.total, 9);
    assert_eq!(
        updated.recent[0].triaged_category,
        Some(FeedbackCategory::ApplicabilityMismatch)
    );
    assert_eq!(
        workspace.read_feedback(submitted[0].id).unwrap(),
        Some(submitted[0].clone())
    );
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 2,
            ..Default::default()
        })
        .unwrap();
    let result = response
        .results
        .iter()
        .find(|r| r.experience.id == experienced.id)
        .unwrap();
    assert_eq!(result.feedback, updated);
    assert_eq!(result.factors.report_evidence.success, 0);
    assert_eq!(result.factors.report_evidence.failure, 0);
    let expected = experienced.id.min(unused.id);
    assert_eq!(response.results[0].experience.id, expected);
    let trace = workspace
        .read_retrieval_trace(response.trace_id)
        .unwrap()
        .unwrap();
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(reopened.feedback_summary(experienced.id).unwrap(), updated);
    assert_eq!(
        reopened.read_retrieval_trace(trace.id).unwrap(),
        Some(trace)
    );
}

#[test]
fn all_initial_categories_and_negative_outcomes_survive_reasoned_triage() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    for category in [
        FeedbackCategory::RetrievalMismatch,
        FeedbackCategory::ApplicabilityMismatch,
        FeedbackCategory::ExperienceContentError,
        FeedbackCategory::BundleError,
    ] {
        let mut draft = report(experience.id);
        draft.initial_category = category;
        let feedback = workspace.submit_feedback(draft).unwrap();
        let mut expected = feedback.clone();
        expected.triage = FeedbackTriage::Unresolved {
            reason: "Target unavailable; preserve report for review".into(),
        };
        let result = workspace
            .triage_feedback(feedback.id, expected.triage.clone())
            .unwrap();
        assert_eq!(result, expected);
    }
    let summary = workspace.feedback_summary(experience.id).unwrap();
    assert_eq!(summary.total, 4);
    assert_eq!(summary.usage.unhelpful, 4);
    assert_eq!(summary.maintenance_events, 4);
    assert_eq!(workspace.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn invalid_context_and_triage_are_rejected_without_changing_reports_or_usage() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let mut draft = report(experience.id);
    draft.analysis_context = "  ".into();
    assert_eq!(
        workspace.submit_feedback(draft).unwrap_err().kind(),
        std::io::ErrorKind::InvalidInput
    );
    let mut draft = report(experience.id);
    draft.observation.clear();
    assert!(workspace.submit_feedback(draft).is_err());
    assert!(
        workspace
            .submit_feedback(report(daedamnesis::ExperienceId::new_v4()))
            .is_err()
    );
    let feedback = workspace.submit_feedback(report(experience.id)).unwrap();
    for decision in [
        FeedbackTriage::Reported,
        FeedbackTriage::Confirmed { reason: " ".into() },
        FeedbackTriage::Reclassified {
            category: feedback.initial_category,
            reason: "Same cause".into(),
        },
    ] {
        assert_eq!(
            workspace
                .triage_feedback(feedback.id, decision)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            workspace.read_feedback(feedback.id).unwrap(),
            Some(feedback.clone())
        );
    }
    assert_eq!(workspace.feedback_summary(experience.id).unwrap().total, 1);
}

#[test]
fn retrieval_evidence_and_external_pins_remain_historical_after_later_bundle_and_feedback_changes()
{
    use daedamnesis::{
        BundleDraft, CoreFacets, ExternalBundleResult, ExternalExecutionOutcome, UsageContract,
    };
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "external analyzer".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Execute with the external runner".into(),
            },
            environment: vec![],
            compatibility: CoreFacets::default(),
        })
        .unwrap();
    workspace
        .set_bundle_references(experience.id, vec![bundle.reference.clone()])
        .unwrap();
    let response = workspace
        .retrieve(RetrievalQuery {
            max_results: 1,
            ..Default::default()
        })
        .unwrap();
    let trace = workspace
        .read_retrieval_trace(response.trace_id)
        .unwrap()
        .unwrap();
    let current = workspace
        .set_bundle_references(experience.id, vec![])
        .unwrap();
    let mut draft = report(experience.id);
    draft.trace_id = Some(response.trace_id);
    draft.initial_category = FeedbackCategory::BundleError;
    draft.external_result = Some(ExternalBundleResult {
        reference: bundle.reference,
        runner: "external analyzer".into(),
        outcome: ExternalExecutionOutcome::Failed,
        diagnostics: "Incorrect import offset".into(),
    });
    let feedback = workspace.submit_feedback(draft).unwrap();
    workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "Runner output reproduces the version-one defect".into(),
            },
        )
        .unwrap();
    assert_eq!(
        workspace
            .feedback_diagnostics(feedback.id)
            .unwrap()
            .unwrap()
            .trace,
        Some(trace)
    );
    assert_eq!(workspace.read(experience.id).unwrap(), Some(current));
}

#[test]
fn interrupted_feedback_summary_publication_blocks_stale_ranking_and_recovers_on_reopen() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let feedback = workspace.submit_feedback(report(experience.id)).unwrap();
    let expected = workspace.feedback_summary(experience.id).unwrap();
    // Inject a filesystem interruption between publishing the authoritative report and
    // publishing its derived summary; assertions still use the Workspace seam.
    let summary = local
        .path()
        .join("feedback")
        .join("summaries")
        .join(format!("{}.json", experience.id));
    std::fs::remove_file(&summary).unwrap();
    std::fs::write(summary.with_extension("dirty"), []).unwrap();
    assert_eq!(
        workspace
            .feedback_summary(experience.id)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidData
    );
    assert!(
        workspace
            .retrieve(RetrievalQuery {
                max_results: 1,
                ..Default::default()
            })
            .is_err()
    );
    assert_eq!(
        workspace.read_feedback(feedback.id).unwrap(),
        Some(feedback)
    );
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(reopened.feedback_summary(experience.id).unwrap(), expected);
    assert_eq!(
        reopened
            .retrieve(RetrievalQuery {
                max_results: 1,
                ..Default::default()
            })
            .unwrap()
            .results[0]
            .factors
            .report_evidence
            .failure,
        0
    );
}
