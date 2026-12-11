//! Complete authoritative graph built exclusively through the public Workspace service.

use daedamnesis::*;

/// Original evidence and maintained records used by service and subprocess roundtrips.
pub struct FullGraph {
    pub experience: Experience,
    pub maintained: Experience,
    pub split: Experience,
    pub old_bundle: BundleVersion,
    pub new_bundle: BundleVersion,
    pub report: Feedback,
    pub trace: RetrievalTrace,
}

fn draft(content: &str) -> ExperienceDraft {
    ExperienceDraft {
        title: "Import inspection".into(),
        content: content.into(),
        applicability: Applicability::default(),
        tags: vec!["elf".into()],
    }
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

/// Populates `source` with bounded history, split knowledge, conflict and pinned evidence.
pub fn full_graph(source: &Workspace) -> FullGraph {
    let experience = source
        .admit(draft("Read named symbols"), Review::Human)
        .unwrap();
    let old_bundle = source.create_bundle(bundle("1.0")).unwrap();
    source
        .set_bundle_references(experience.id, vec![old_bundle.reference.clone()])
        .unwrap();
    let retrieved = source
        .retrieve(RetrievalQuery {
            max_results: 5,
            ..Default::default()
        })
        .unwrap();
    let trace = source
        .read_retrieval_trace(retrieved.trace_id)
        .unwrap()
        .unwrap();
    let report = source
        .submit_feedback(FeedbackDraft {
            experience_id: experience.id,
            analysis_context: "Stripped ELF on Linux".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::RetrievalMismatch,
            observation: "The symbol lookup failed".into(),
            trace_id: Some(trace.id),
            external_result: Some(ExternalBundleResult {
                reference: old_bundle.reference.clone(),
                runner: "local-python".into(),
                outcome: ExternalExecutionOutcome::Failed,
                diagnostics: "No symbol table".into(),
            }),
        })
        .unwrap();
    let report = source
        .triage_feedback(
            report.id,
            FeedbackTriage::Reclassified {
                category: FeedbackCategory::ApplicabilityMismatch,
                reason: "Requires a symbol table".into(),
            },
        )
        .unwrap();
    let narrower = Applicability {
        facets: CoreFacets {
            format: Some(ArtifactFormat::Elf),
            ..Default::default()
        },
        conditions: vec!["symbols present".into()],
    };
    source
        .narrow_applicability(experience.id, narrower, context(Some(report.id)))
        .unwrap();
    let split = source
        .split_experience(
            experience.id,
            draft("Recover stripped imports from relocation entries"),
            Review::Human,
            "Relocation inference uses distinct evidence from symbol lookup".into(),
            context(Some(report.id)),
        )
        .unwrap();
    let new_bundle = source
        .publish_bundle_version(old_bundle.reference.id, bundle("2.0"))
        .unwrap();
    source
        .set_bundle_references(experience.id, vec![new_bundle.reference.clone()])
        .unwrap();
    for number in 0..10 {
        source
            .update_content(
                experience.id,
                format!("Corrected symbol lookup step {number}"),
                daedamnesis::ContentChange::MeaningfulRevision(context(None)),
            )
            .unwrap();
    }
    let maintained = source
        .transition_lifecycle(experience.id, LifecycleState::Deprecated, context(None))
        .unwrap();
    assert_eq!(maintained.revisions.len(), 8);
    assert_eq!(maintained.stable_snapshots.len(), 2);
    // Historical pins in Feedback/traces survive after all corresponding revision entries expire.
    assert!(
        !maintained
            .revisions
            .iter()
            .any(|r| r.bundles_before.contains(&old_bundle.reference))
    );
    source
        .declare_conflict(
            experience.id,
            split.id,
            "Symbol lookup and relocation inference disagree on stripped inputs".into(),
        )
        .unwrap();
    FullGraph {
        experience,
        maintained,
        split,
        old_bundle,
        new_bundle,
        report,
        trace,
    }
}

/// Returns a pending declaration for experience_id's current selection in workspace,
/// using request_id as its retryable start identity.
pub fn pending_report(
    workspace: &Workspace,
    experience_id: ExperienceId,
    request_id: &str,
) -> AgentReport {
    let selection = workspace
        .read_application_selection(experience_id)
        .unwrap()
        .unwrap();
    workspace
        .start_report(
            request_id,
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id,
                    content_id: selection.content_id,
                    statistics_group: selection.statistics_group,
                },
                reason: "Apply retained evidence".into(),
                agent: "archive-agent".into(),
                task: "imports".into(),
                session: "one".into(),
            },
        )
        .unwrap()
        .value
}
