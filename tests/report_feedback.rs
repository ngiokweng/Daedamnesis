use daedamnesis::*;

fn application(workspace: &Workspace) -> (Experience, AgentReport) {
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Inspect runtime imports".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    let selection = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let report = workspace
        .start_report(
            "start",
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id: experience.id,
                    content_id: selection.content_id,
                    statistics_group: selection.statistics_group,
                },
                agent: "agent".into(),
                task: "task".into(),
                session: "session".into(),
                reason: "Identify compiler".into(),
            },
        )
        .unwrap()
        .value;
    (experience, report)
}

fn failure() -> FailureFeedbackDraft {
    FailureFeedbackDraft {
        analysis_context: "Packed PE compiler identification".into(),
        initial_category: FeedbackCategory::ExperienceContentError,
        observation: "Runtime imports were misleading".into(),
        trace_id: None,
        external_result: None,
    }
}

#[test]
fn failure_requires_feedback_and_retries_preserve_one_application_and_one_diagnosis() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (experience, report) = application(&workspace);
    assert!(
        workspace
            .complete_report("invalid", report.id, ReportOutcome::Failure)
            .is_err()
    );
    assert_eq!(
        workspace
            .read_report(report.id)
            .unwrap()
            .unwrap()
            .report
            .status,
        ReportStatus::Pending
    );
    let completed = workspace
        .complete_failed_report("failed", report.id, failure())
        .unwrap();
    assert_eq!(completed.value.status, ReportStatus::Failure);
    let feedback_id = completed
        .value
        .completion
        .as_ref()
        .unwrap()
        .feedback_id
        .unwrap();
    let workspace = Workspace::open(disk.path()).unwrap();
    let replay = workspace
        .complete_failed_report("failed", report.id, failure())
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, completed.value);
    let detail = workspace.read_report(report.id).unwrap().unwrap();
    assert_eq!(detail.linked_feedback.len(), 1);
    let feedback = workspace.read_feedback(feedback_id).unwrap().unwrap();
    assert_eq!(feedback.report_id, Some(report.id));
    assert_eq!(feedback.experience_id, experience.id);
    assert_eq!(feedback.outcome, FeedbackOutcome::Unhelpful);
    assert!(detail.linked_feedback[0].trace.is_none());
    assert_eq!(workspace.feedback_summary(experience.id).unwrap().total, 1);
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime,
        ReportMetrics {
            usage: 1,
            failure: 1,
            ..Default::default()
        }
    );
    assert_eq!(workspace.read(experience.id).unwrap().unwrap(), experience);
    let mut changed = failure();
    changed.observation = "different".into();
    assert_eq!(
        workspace
            .complete_failed_report("failed", report.id, changed)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert!(
        workspace
            .complete_failed_report("another", report.id, failure())
            .is_err()
    );
}

#[test]
fn pending_review_history_does_not_expose_later_failure_or_interpretations() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (_, report) = application(&workspace);
    let start_cursor = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    workspace
        .interpret_report(
            "pending-review",
            report.id,
            ReportInterpretationDraft {
                reviewer: "Analyst".into(),
                interpretation: "Still investigating".into(),
            },
        )
        .unwrap();
    let review_cursor = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    workspace
        .complete_failed_report("failure", report.id, failure())
        .unwrap();
    let frozen = workspace
        .poll_reports(ReportQuery::default(), Some(review_cursor))
        .unwrap();
    assert_eq!(frozen.page.items[0].status, ReportStatus::Pending);
    assert!(frozen.page.items[0].completion.is_none());
    assert_eq!(frozen.page.items[0].interpretations.len(), 1);
    assert!(
        workspace
            .poll_reports(ReportQuery::default(), Some(start_cursor))
            .unwrap()
            .page
            .items[0]
            .interpretations
            .is_empty()
    );
    assert_eq!(
        workspace
            .read_report(report.id)
            .unwrap()
            .unwrap()
            .report
            .status,
        ReportStatus::Failure
    );
}

#[test]
fn independent_review_and_standalone_omission_keep_agent_claim_and_archive_graph_intact() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (experience, report) = application(&workspace);
    let completed = workspace
        .complete_failed_report("failed", report.id, failure())
        .unwrap()
        .value;
    let cursor = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    let feedback_id = completed.completion.as_ref().unwrap().feedback_id.unwrap();
    let interpretation = ReportInterpretationDraft {
        reviewer: "Human analyst".into(),
        interpretation: "Insufficient evidence to blame the method".into(),
    };
    let reviewed = workspace
        .interpret_report("review", report.id, interpretation.clone())
        .unwrap()
        .value;
    let frozen = workspace
        .poll_reports(ReportQuery::default(), Some(cursor))
        .unwrap();
    assert!(frozen.page.items[0].interpretations.is_empty());
    assert_eq!(frozen.new_activity, 1);
    assert_eq!(reviewed.start, completed.start);
    assert_eq!(reviewed.completion, completed.completion);
    assert_eq!(reviewed.interpretations.len(), 1);
    assert_eq!(reviewed.status, ReportStatus::Failure);
    assert!(
        workspace
            .interpret_report("review", report.id, interpretation)
            .unwrap()
            .replayed
    );
    workspace
        .triage_feedback_identified(
            "triage",
            feedback_id,
            FeedbackTriage::Unresolved {
                reason: "No external reproduction".into(),
            },
        )
        .unwrap();
    assert!(
        workspace
            .read_report(report.id)
            .unwrap()
            .unwrap()
            .report
            .activity_sequence
            > reviewed.activity_sequence
    );
    let trace = workspace
        .retrieve(RetrievalQuery {
            tags: vec!["absent".into()],
            ..Default::default()
        })
        .unwrap();
    assert!(trace.results.is_empty());
    let standalone = workspace
        .submit_feedback_identified(
            "omission",
            FeedbackDraft {
                experience_id: experience.id,
                analysis_context: "Candidate omitted from search".into(),
                outcome: FeedbackOutcome::Irrelevant,
                initial_category: FeedbackCategory::RetrievalMismatch,
                observation: "Expected guidance was excluded".into(),
                trace_id: Some(trace.trace_id),
                external_result: None,
            },
        )
        .unwrap()
        .value;
    assert!(standalone.report_id.is_none());
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime,
        ReportMetrics {
            usage: 1,
            failure: 1,
            ..Default::default()
        }
    );
    let archive = workspace.export().unwrap();
    let target = tempfile::tempdir().unwrap();
    let imported = Workspace::initialize(target.path()).unwrap();
    imported.import(&archive).unwrap();
    assert_eq!(
        workspace.read_report(report.id).unwrap(),
        imported.read_report(report.id).unwrap()
    );
    for corruption in [
        "missing_feedback",
        "wrong_report",
        "missing_link",
        "nonfailure_link",
    ] {
        let mut value: serde_json::Value = serde_json::from_slice(&archive).unwrap();
        match corruption {
            "missing_feedback" => value["feedback"]
                .as_array_mut()
                .unwrap()
                .retain(|f| f["id"] != serde_json::json!(feedback_id)),
            "wrong_report" => {
                value["feedback"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|f| f["id"] == serde_json::json!(feedback_id))
                    .unwrap()["report_id"] = serde_json::json!(ReportId::new_v4())
            }
            "missing_link" => {
                value["agent_reports"][0]["completion"]["feedback_id"] = serde_json::Value::Null
            }
            _ => {
                value["agent_reports"][0]["completion"]["outcome"] = serde_json::json!("success");
                value["agent_reports"][0]["status"] = serde_json::json!("success");
                value["agent_reports"][0]["activity"][1]["status"] = serde_json::json!("success");
            }
        }
        let empty = tempfile::tempdir().unwrap();
        assert!(
            Workspace::initialize(empty.path())
                .unwrap()
                .import(&serde_json::to_vec(&value).unwrap())
                .is_err(),
            "accepted {corruption}"
        );
    }
}

#[test]
fn delayed_failure_uses_selected_pins_and_rejects_a_real_but_different_trace() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (experience, original) = application(&workspace);
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "Inspector".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Run original inspector externally".into(),
            },
            environment: vec![],
            compatibility: CoreFacets::default(),
        })
        .unwrap();
    workspace
        .set_bundle_references(experience.id, vec![bundle.reference.clone()])
        .unwrap();
    let selected = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let mut input = original.start.clone();
    input.selection = ApplicationSelectionReference::Current {
        experience_id: experience.id,
        content_id: selected.content_id,
        statistics_group: selected.statistics_group,
    };
    let direct = workspace
        .start_report("pinned", input.clone())
        .unwrap()
        .value;
    let old_trace = workspace
        .retrieve(RetrievalQuery {
            max_results: 10,
            ..Default::default()
        })
        .unwrap();
    input.selection = ApplicationSelectionReference::Retrieved {
        experience_id: experience.id,
        trace_id: old_trace.trace_id,
    };
    let retrieved = workspace.start_report("retrieved", input).unwrap().value;
    workspace
        .set_bundle_references(experience.id, vec![])
        .unwrap();
    for index in 0..12 {
        workspace
            .update_content(
                experience.id,
                format!("Different method {index}"),
                ContentChange::MeaningfulRevision(RevisionContext {
                    reason: "Different method".into(),
                    summary: "Replace algorithm".into(),
                    triggering_feedback: None,
                }),
            )
            .unwrap();
    }
    let newer_trace = workspace
        .retrieve(RetrievalQuery {
            max_results: 10,
            ..Default::default()
        })
        .unwrap();
    let mut invalid = failure();
    invalid.trace_id = Some(newer_trace.trace_id);
    assert!(
        workspace
            .complete_failed_report("wrong-trace", direct.id, invalid)
            .is_err()
    );
    let mut valid = failure();
    valid.external_result = Some(ExternalBundleResult {
        reference: bundle.reference.clone(),
        runner: "external-inspector".into(),
        outcome: ExternalExecutionOutcome::Failed,
        diagnostics: "Unexpected import data".into(),
    });
    workspace
        .complete_failed_report("direct-failed", direct.id, valid.clone())
        .unwrap();
    workspace
        .complete_failed_report("retrieved-failed", retrieved.id, valid)
        .unwrap();
    for (id, trace_id) in [(direct.id, None), (retrieved.id, Some(old_trace.trace_id))] {
        let detail = workspace.read_report(id).unwrap().unwrap();
        assert_eq!(
            detail.linked_feedback[0].feedback.bundle_references,
            vec![bundle.reference.clone()]
        );
        assert_eq!(
            detail.linked_feedback[0].trace.as_ref().map(|t| t.id),
            trace_id
        );
        assert_eq!(detail.report.statistics_group, direct.statistics_group);
    }
    let destination = tempfile::tempdir().unwrap();
    Workspace::initialize(destination.path())
        .unwrap()
        .import(&workspace.export().unwrap())
        .unwrap();
    let omitted = workspace
        .retrieve(RetrievalQuery {
            tags: vec!["absent".into()],
            ..Default::default()
        })
        .unwrap();
    let mut invalid = failure();
    invalid.trace_id = Some(omitted.trace_id);
    assert!(
        workspace
            .complete_failed_report("excluded-trace", original.id, invalid)
            .is_err()
    );
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime,
        ReportMetrics {
            usage: 3,
            failure: 2,
            pending: 1,
            ..Default::default()
        }
    );
}

#[cfg(windows)]
#[test]
fn interrupted_feedback_publication_blocks_readers_then_recovers_one_failure_and_diagnosis() {
    use std::process::Command;
    struct Denied {
        path: std::path::PathBuf,
        principal: String,
    }
    impl Drop for Denied {
        fn drop(&mut self) {
            let result = Command::new("icacls.exe")
                .arg(&self.path)
                .arg("/remove:d")
                .arg(&self.principal)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "restore disposable ACL: {result:?}"
            );
        }
    }
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (experience, report) = application(&workspace);
    std::fs::create_dir_all(disk.path().join("feedback/records")).unwrap();
    let who = Command::new("whoami.exe")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .unwrap();
    assert!(who.status.success());
    let text = String::from_utf8(who.stdout).unwrap();
    let sid = text
        .trim()
        .split(',')
        .next_back()
        .unwrap()
        .trim_matches('"');
    assert!(sid.starts_with("S-1-"));
    let path = disk.path().join("feedback/records").canonicalize().unwrap();
    assert!(path.starts_with(disk.path().canonicalize().unwrap()));
    let denied = Denied {
        path,
        principal: format!("*{sid}"),
    };
    let result = Command::new("icacls.exe")
        .arg(&denied.path)
        .arg("/deny")
        .arg(format!("{}:(WD)", denied.principal))
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert!(
        workspace
            .complete_failed_report("uncertain-failure", report.id, failure())
            .is_err()
    );
    assert!(workspace.read_report(report.id).is_err());
    assert!(workspace.read_report_metrics(experience.id).is_err());
    assert!(Workspace::open(disk.path()).is_err());
    drop(denied);
    let workspace = Workspace::open(disk.path()).unwrap();
    let detail = workspace.read_report(report.id).unwrap().unwrap();
    assert_eq!(detail.report.status, ReportStatus::Failure);
    assert_eq!(detail.linked_feedback.len(), 1);
    assert_eq!(
        detail.report.completion.as_ref().unwrap().feedback_id,
        Some(detail.linked_feedback[0].feedback.id)
    );
    let retry = workspace
        .complete_failed_report("uncertain-failure", report.id, failure())
        .unwrap();
    assert!(retry.replayed);
    assert_eq!(retry.value, detail.report);
    assert_eq!(workspace.feedback_summary(experience.id).unwrap().total, 1);
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime,
        ReportMetrics {
            usage: 1,
            failure: 1,
            ..Default::default()
        }
    );
}
