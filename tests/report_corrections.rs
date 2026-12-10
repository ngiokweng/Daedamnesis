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

fn correction(outcome: ReportOutcome) -> ReportCorrectionDraft {
    ReportCorrectionDraft {
        agent: "agent".into(),
        reason: "External reproduction changed the assessment".into(),
        outcome,
        feedback: (outcome == ReportOutcome::Failure).then(failure),
    }
}

#[test]
fn correction_retains_original_and_diagnostics_while_counting_only_latest_outcome() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (experience, started) = application(&workspace);
    let completed = workspace
        .complete_report("complete", started.id, ReportOutcome::Success)
        .unwrap()
        .value;
    let failed = workspace
        .correct_report(
            "correct-failure",
            started.id,
            correction(ReportOutcome::Failure),
        )
        .unwrap()
        .value;
    assert_eq!(failed.status, ReportStatus::Failure);
    assert_eq!(failed.completion, completed.completion);
    assert_eq!(failed.start, started.start);
    assert_eq!(failed.snapshot_id, started.snapshot_id);
    assert_eq!(failed.statistics_group, started.statistics_group);
    assert_eq!(failed.corrections.len(), 1);
    assert_eq!(failed.corrections[0].agent, "agent");
    assert!(
        failed.corrections[0].recorded_at >= completed.completion.as_ref().unwrap().completed_at
    );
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
    let workspace = Workspace::open(disk.path()).unwrap();
    let replay = workspace
        .correct_report(
            "correct-failure",
            started.id,
            correction(ReportOutcome::Failure),
        )
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, failed);
    let mut changed = correction(ReportOutcome::Failure);
    changed.reason = "Changed payload".into();
    assert_eq!(
        workspace
            .correct_report("correct-failure", started.id, changed)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
    for (request, outcome) in [
        ("success", ReportOutcome::Success),
        ("cancelled", ReportOutcome::Cancelled),
        ("inconclusive", ReportOutcome::Inconclusive),
        ("failure-again", ReportOutcome::Failure),
    ] {
        let corrected = workspace
            .correct_report(request, started.id, correction(outcome))
            .unwrap()
            .value;
        assert_eq!(corrected.status, outcome.status());
        assert_eq!(corrected.completion, completed.completion);
        let metrics = workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime;
        assert_eq!(metrics.usage, 1);
        match outcome {
            ReportOutcome::Success => assert_eq!(
                metrics,
                ReportMetrics {
                    usage: 1,
                    success: 1,
                    ..Default::default()
                }
            ),
            ReportOutcome::Cancelled => assert_eq!(
                metrics,
                ReportMetrics {
                    usage: 1,
                    cancelled: 1,
                    ..Default::default()
                }
            ),
            ReportOutcome::Inconclusive => assert_eq!(
                metrics,
                ReportMetrics {
                    usage: 1,
                    inconclusive: 1,
                    ..Default::default()
                }
            ),
            ReportOutcome::Failure => assert_eq!(
                metrics,
                ReportMetrics {
                    usage: 1,
                    failure: 1,
                    ..Default::default()
                }
            ),
        }
    }
    let detail = workspace.read_report(started.id).unwrap().unwrap();
    assert_eq!(detail.report.corrections.len(), 5);
    assert_eq!(detail.linked_feedback.len(), 2);
    let replay = workspace
        .correct_report(
            "correct-failure",
            started.id,
            correction(ReportOutcome::Failure),
        )
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, failed);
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
}

#[test]
fn original_failure_is_retained_and_historical_reads_exclude_later_corrections_and_feedback() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (experience, started) = application(&workspace);
    let pending_cursor = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    let original = workspace
        .complete_failed_report("original-failure", started.id, failure())
        .unwrap()
        .value;
    let original_cursor = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    let success = workspace
        .correct_report("success", started.id, correction(ReportOutcome::Success))
        .unwrap()
        .value;
    let success_cursor = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    let selected_snapshot = workspace.read_report(started.id).unwrap().unwrap().snapshot;
    for index in 0..12 {
        workspace
            .update_content(
                experience.id,
                format!("Different method {index}"),
                ContentChange::MeaningfulRevision(RevisionContext {
                    reason: "Changed method".into(),
                    summary: "Replace algorithm".into(),
                    triggering_feedback: None,
                }),
            )
            .unwrap();
    }
    workspace
        .correct_report("again", started.id, correction(ReportOutcome::Failure))
        .unwrap();
    workspace
        .interpret_report(
            "review",
            started.id,
            ReportInterpretationDraft {
                reviewer: "Human".into(),
                interpretation: "Independent view".into(),
            },
        )
        .unwrap();
    let frozen = workspace
        .poll_reports(ReportQuery::default(), Some(original_cursor))
        .unwrap();
    assert_eq!(frozen.page.items[0], original);
    assert_eq!(frozen.new_activity, 3);
    let at_original = workspace
        .read_report_at_cursor(started.id, Some(original_cursor))
        .unwrap()
        .unwrap();
    assert_eq!(at_original.report, original);
    assert_eq!(at_original.linked_feedback.len(), 1);
    let at_success = workspace
        .read_report_at_cursor(started.id, Some(success_cursor))
        .unwrap()
        .unwrap();
    assert_eq!(at_success.report, success);
    assert_eq!(at_success.linked_feedback.len(), 1);
    let pending = workspace
        .read_report_at_cursor(started.id, Some(pending_cursor))
        .unwrap()
        .unwrap();
    assert!(pending.report.completion.is_none());
    assert!(pending.report.corrections.is_empty());
    assert!(pending.linked_feedback.is_empty());
    let detail = workspace.read_report(started.id).unwrap().unwrap();
    assert_eq!(detail.snapshot, selected_snapshot);
    assert_eq!(detail.report.statistics_group, started.statistics_group);
    assert_eq!(
        detail.snapshot.selection.experience.content,
        "Inspect runtime imports"
    );
    assert_eq!(
        workspace.read(experience.id).unwrap().unwrap().content,
        "Different method 11"
    );
    assert_eq!(detail.report.completion, original.completion);
    assert_eq!(detail.linked_feedback.len(), 2);
    assert_eq!(detail.report.interpretations.len(), 1);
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
    let target = tempfile::tempdir().unwrap();
    let imported = Workspace::initialize(target.path()).unwrap();
    let archive = workspace.export().unwrap();
    imported.import(&archive).unwrap();
    imported.import(&archive).unwrap();
    assert_eq!(imported.read_report(started.id).unwrap().unwrap(), detail);
    let events = imported.poll_reports(ReportQuery::default(), None).unwrap();
    imported.import(&archive).unwrap();
    assert_eq!(
        imported
            .poll_reports(ReportQuery::default(), Some(events.activity_cursor))
            .unwrap()
            .new_activity,
        0
    );
}

#[test]
fn corrections_require_completed_report_original_agent_reason_and_exact_failure_diagnostics() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (experience, report) = application(&workspace);
    assert!(
        workspace
            .correct_report("pending", report.id, correction(ReportOutcome::Success))
            .is_err()
    );
    workspace
        .complete_report("complete", report.id, ReportOutcome::Cancelled)
        .unwrap();
    for (identity, draft) in [
        (
            "blank-reason",
            ReportCorrectionDraft {
                reason: " \n\t".into(),
                ..correction(ReportOutcome::Success)
            },
        ),
        (
            "wrong-agent",
            ReportCorrectionDraft {
                agent: "human".into(),
                ..correction(ReportOutcome::Success)
            },
        ),
        (
            "trimmed-agent",
            ReportCorrectionDraft {
                agent: "agent ".into(),
                ..correction(ReportOutcome::Success)
            },
        ),
        (
            "missing-feedback",
            ReportCorrectionDraft {
                feedback: None,
                ..correction(ReportOutcome::Failure)
            },
        ),
        (
            "extra-feedback",
            ReportCorrectionDraft {
                feedback: Some(failure()),
                ..correction(ReportOutcome::Success)
            },
        ),
        (
            "invalid-feedback",
            ReportCorrectionDraft {
                feedback: Some(FailureFeedbackDraft {
                    observation: " ".into(),
                    ..failure()
                }),
                ..correction(ReportOutcome::Failure)
            },
        ),
    ] {
        assert!(
            workspace
                .correct_report(identity, report.id, draft)
                .is_err(),
            "accepted {identity}"
        );
    }
    let detail = workspace.read_report(report.id).unwrap().unwrap();
    assert!(detail.report.corrections.is_empty());
    assert!(detail.linked_feedback.is_empty());
    assert_eq!(workspace.feedback_summary(experience.id).unwrap().total, 0);
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime,
        ReportMetrics {
            usage: 1,
            cancelled: 1,
            ..Default::default()
        }
    );
    assert!(
        workspace
            .complete_report("replacement", report.id, ReportOutcome::Success)
            .is_err()
    );
}

#[test]
fn archives_and_authoritative_reads_reject_orphaned_or_mismatched_correction_graphs() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let (_, report) = application(&workspace);
    workspace
        .complete_failed_report("failure", report.id, failure())
        .unwrap();
    workspace
        .correct_report("success", report.id, correction(ReportOutcome::Success))
        .unwrap();
    workspace
        .correct_report(
            "failure-again",
            report.id,
            correction(ReportOutcome::Failure),
        )
        .unwrap();
    let archive: serde_json::Value = serde_json::from_slice(&workspace.export().unwrap()).unwrap();
    for corruption in [
        "missing-original",
        "missing-correction",
        "wrong-owner",
        "orphan",
        "nonfailure-link",
        "duplicate-link",
        "wrong-agent",
        "blank-reason",
        "bad-time",
        "wrong-event",
        "lost-correction",
    ] {
        let mut value = archive.clone();
        let original_id = value["agent_reports"][0]["completion"]["feedback_id"].clone();
        let corrected_id = value["agent_reports"][0]["corrections"][1]["feedback_id"].clone();
        match corruption {
            "missing-original" | "missing-correction" => {
                let id = if corruption == "missing-original" {
                    original_id
                } else {
                    corrected_id
                };
                value["feedback"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|f| f["id"] != id);
            }
            "wrong-owner" => {
                value["feedback"][0]["report_id"] = serde_json::json!(ReportId::new_v4())
            }
            "orphan" => {
                let mut extra = value["feedback"][0].clone();
                extra["id"] = serde_json::json!(FeedbackId::new_v4());
                value["feedback"].as_array_mut().unwrap().push(extra);
            }
            "nonfailure-link" => {
                value["agent_reports"][0]["corrections"][0]["feedback_id"] = corrected_id
            }
            "duplicate-link" => {
                value["agent_reports"][0]["corrections"][1]["feedback_id"] = original_id
            }
            "wrong-agent" => {
                value["agent_reports"][0]["corrections"][0]["agent"] = serde_json::json!("other")
            }
            "blank-reason" => {
                value["agent_reports"][0]["corrections"][0]["reason"] = serde_json::json!(" ")
            }
            "bad-time" => {
                value["agent_reports"][0]["corrections"][0]["recorded_at"] = serde_json::json!(0)
            }
            "wrong-event" => {
                value["agent_reports"][0]["corrections"][0]["activity_sequence"] =
                    serde_json::json!(1)
            }
            _ => {
                value["agent_reports"][0]["corrections"]
                    .as_array_mut()
                    .unwrap()
                    .remove(0);
            }
        }
        let target = tempfile::tempdir().unwrap();
        assert!(
            Workspace::initialize(target.path())
                .unwrap()
                .import(&serde_json::to_vec(&value).unwrap())
                .is_err(),
            "accepted {corruption}"
        );
    }
    let mut orphan = archive["feedback"][0].clone();
    let id = FeedbackId::new_v4();
    orphan["id"] = serde_json::json!(id);
    std::fs::write(
        disk.path()
            .join("feedback/records")
            .join(format!("{id}.json")),
        serde_json::to_vec(&orphan).unwrap(),
    )
    .unwrap();
    assert!(workspace.read_report(report.id).is_err());
    assert!(workspace.list_reports(ReportQuery::default()).is_err());
    assert!(
        workspace
            .poll_reports(ReportQuery::default(), None)
            .is_err()
    );
    assert!(workspace.export().is_err());
}

#[test]
fn imported_correction_detail_uses_local_observation_cursor_with_interleaved_source_sequences() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let (_, local_report) = application(&workspace);
    workspace
        .complete_report("local-complete", local_report.id, ReportOutcome::Success)
        .unwrap();
    workspace
        .interpret_report(
            "local-review",
            local_report.id,
            ReportInterpretationDraft {
                reviewer: "Human".into(),
                interpretation: "Local assessment".into(),
            },
        )
        .unwrap();
    let before_import = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap()
        .activity_cursor;
    let foreign = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(foreign.path()).unwrap();
    let (_, imported) = application(&source);
    let original = source
        .complete_failed_report("foreign-failure", imported.id, failure())
        .unwrap()
        .value;
    assert!(original.activity_sequence < before_import);
    workspace.import(&source.export().unwrap()).unwrap();
    let observed = workspace
        .poll_reports(ReportQuery::default(), Some(before_import))
        .unwrap();
    assert_eq!(observed.new_activity, 2);
    assert!(
        workspace
            .read_report_at_cursor(imported.id, Some(before_import))
            .unwrap()
            .is_none()
    );
    let imported_cursor = observed.activity_cursor;
    assert!(imported_cursor > original.activity_sequence);
    workspace
        .correct_report(
            "foreign-correction",
            imported.id,
            correction(ReportOutcome::Cancelled),
        )
        .unwrap();
    workspace
        .interpret_report(
            "interleaved-local-review",
            local_report.id,
            ReportInterpretationDraft {
                reviewer: "Human".into(),
                interpretation: "Interleaved local assessment".into(),
            },
        )
        .unwrap();
    workspace
        .correct_report(
            "foreign-failure-again",
            imported.id,
            correction(ReportOutcome::Failure),
        )
        .unwrap();
    let historical = workspace
        .read_report_at_cursor(imported.id, Some(imported_cursor))
        .unwrap()
        .unwrap();
    assert_eq!(historical.report, original);
    assert_eq!(historical.linked_feedback.len(), 1);
    let page = workspace
        .poll_reports(ReportQuery::default(), Some(imported_cursor))
        .unwrap();
    assert_eq!(page.new_activity, 3);
    assert_eq!(
        page.page
            .items
            .iter()
            .find(|r| r.id == imported.id)
            .unwrap(),
        &original
    );
    assert_eq!(
        workspace
            .read_report(imported.id)
            .unwrap()
            .unwrap()
            .linked_feedback
            .len(),
        2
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
    let original = workspace
        .complete_report("complete", report.id, ReportOutcome::Success)
        .unwrap()
        .value;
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
            .correct_report(
                "uncertain-failure",
                report.id,
                correction(ReportOutcome::Failure)
            )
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
    assert_eq!(detail.report.completion, original.completion);
    assert_eq!(detail.report.corrections.len(), 1);
    assert_eq!(
        detail.report.corrections[0].feedback_id,
        Some(detail.linked_feedback[0].feedback.id)
    );
    let retry = workspace
        .correct_report(
            "uncertain-failure",
            report.id,
            correction(ReportOutcome::Failure),
        )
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
