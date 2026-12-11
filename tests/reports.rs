use daedamnesis::*;

fn admitted(workspace: &Workspace) -> Experience {
    workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Inspect imports before naming the compiler.".into(),
                applicability: Applicability::default(),
                tags: vec!["imports".into()],
            },
            Review::Human,
        )
        .unwrap()
}

fn start(selection: ApplicationSelectionReference) -> ReportStart {
    ReportStart {
        selection,
        reason: "Identify the imported runtime".into(),
        agent: "analysis-agent".into(),
        task: "compiler-identification".into(),
        session: "analysis-1".into(),
    }
}

#[test]
fn original_completion_survives_retry_reopen_and_derives_lifetime_metrics() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admitted(&workspace);
    let selection = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let input = start(ApplicationSelectionReference::Current {
        experience_id: experience.id,
        content_id: selection.content_id,
        statistics_group: selection.statistics_group,
    });
    let mut reports = Vec::new();
    for index in 0..4 {
        reports.push(
            workspace
                .start_report(&format!("start/{index}"), input.clone())
                .unwrap()
                .value,
        );
    }
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime
            .pending,
        4
    );
    for (index, outcome) in [
        ReportOutcome::Success,
        ReportOutcome::Cancelled,
        ReportOutcome::Inconclusive,
    ]
    .into_iter()
    .enumerate()
    {
        let request = format!("finish/{index}");
        let finished = workspace
            .complete_report(&request, reports[index].id, outcome)
            .unwrap();
        let completion = finished.value.completion.as_ref().unwrap();
        assert_eq!(completion.outcome, outcome);
        assert!(completion.completed_at >= reports[index].started_at);
        assert!(finished.value.activity_sequence > reports[index].activity_sequence);
        let reopened = Workspace::open(local.path()).unwrap();
        let retried = reopened
            .complete_report(&request, reports[index].id, outcome)
            .unwrap();
        assert!(retried.replayed);
        assert_eq!(finished.value, retried.value);
        assert_eq!(
            reopened
                .complete_report(&request, reports[index].id, ReportOutcome::Cancelled)
                .is_err(),
            outcome != ReportOutcome::Cancelled
        );
        assert_eq!(
            reopened
                .complete_report(
                    &format!("overwrite/{index}"),
                    reports[index].id,
                    ReportOutcome::Success
                )
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            reopened
                .read_report(reports[index].id)
                .unwrap()
                .unwrap()
                .report,
            finished.value
        );
    }
    let workspace = Workspace::open(local.path()).unwrap();
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime,
        ReportMetrics {
            usage: 4,
            success: 1,
            failure: 0,
            pending: 1,
            cancelled: 1,
            inconclusive: 1,
        }
    );
    let row = &workspace
        .list_experiences(ManagementQuery::default())
        .unwrap()
        .items[0];
    assert_eq!(row.report_metrics.lifetime.usage, 4);
    assert_eq!(row.report_metrics.lifetime.success, 1);
    assert!(
        workspace
            .read_report(reports[3].id)
            .unwrap()
            .unwrap()
            .report
            .completion
            .is_none()
    );
    assert_eq!(
        workspace
            .list_reports(ReportQuery {
                status: Some(ReportStatus::Success),
                ..Default::default()
            })
            .unwrap()
            .total,
        1
    );
    assert!(
        workspace
            .complete_report("missing", ReportId::new_v4(), ReportOutcome::Success)
            .is_err()
    );
    let exported = workspace.export().unwrap();
    let target = tempfile::tempdir().unwrap();
    let imported = Workspace::initialize(target.path()).unwrap();
    imported.import(&exported).unwrap();
    assert_eq!(
        imported.read_report_metrics(experience.id).unwrap(),
        workspace.read_report_metrics(experience.id).unwrap()
    );
    assert_eq!(
        imported.read_report(reports[0].id).unwrap(),
        workspace.read_report(reports[0].id).unwrap()
    );
    let mut corrupt: serde_json::Value = serde_json::from_slice(&exported).unwrap();
    assert!(corrupt["feedback"].as_array().unwrap().is_empty());
    let completed = corrupt["agent_reports"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|report| report["id"] == serde_json::json!(reports[0].id))
        .unwrap();
    completed["status"] = serde_json::json!("pending");
    let empty = tempfile::tempdir().unwrap();
    assert!(
        Workspace::initialize(empty.path())
            .unwrap()
            .import(&serde_json::to_vec(&corrupt).unwrap())
            .is_err()
    );
}

#[test]
fn durable_start_replays_original_pending_report_and_deduplicates_selected_snapshot() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admitted(&workspace);
    let selected = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let input = start(ApplicationSelectionReference::Current {
        experience_id: experience.id,
        content_id: selected.content_id.clone(),
        statistics_group: selected.statistics_group,
    });
    let first = workspace.start_report("apply/1", input.clone()).unwrap();
    assert!(!first.replayed);
    assert_eq!(first.value.status, ReportStatus::Pending);
    assert!(first.value.started_at > 0);
    assert_eq!(first.value.workspace, local.path().canonicalize().unwrap());
    let workspace = Workspace::open(local.path()).unwrap();
    let replay = workspace.start_report("apply/1", input.clone()).unwrap();
    assert!(replay.replayed);
    assert_eq!(first.value, replay.value);
    let second = workspace.start_report("apply/2", input.clone()).unwrap();
    assert_ne!(first.value.id, second.value.id);
    assert_eq!(first.value.snapshot_id, second.value.snapshot_id);
    let detail = workspace.read_report(first.value.id).unwrap().unwrap();
    assert_eq!(detail.snapshot.selection, selected.evidence());
    let page = workspace.list_reports(ReportQuery::default()).unwrap();
    assert_eq!(page.total, 2);
    let mut changed = input;
    changed.reason = "A different reason".into();
    assert_eq!(
        workspace
            .start_report("apply/1", changed)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
}

#[test]
fn selected_history_outlives_bounded_edits_and_roundtrips_with_bundle_protection() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admitted(&workspace);
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "Inspector".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Run the original inspector externally".into(),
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
    let reference = ApplicationSelectionReference::Current {
        experience_id: experience.id,
        content_id: selected.content_id.clone(),
        statistics_group: selected.statistics_group,
    };
    let first = workspace
        .start_report("old-application", start(reference.clone()))
        .unwrap()
        .value;
    let trace = workspace
        .retrieve(RetrievalQuery {
            max_results: 5,
            ..Default::default()
        })
        .unwrap();
    workspace
        .set_bundle_references(experience.id, vec![])
        .unwrap();
    for index in 0..12 {
        workspace
            .update_content(
                experience.id,
                format!("New method {index}"),
                ContentChange::MeaningfulRevision(RevisionContext {
                    reason: "Method changed".into(),
                    summary: "Replace the algorithm".into(),
                    triggering_feedback: None,
                }),
            )
            .unwrap();
    }
    assert_eq!(
        workspace
            .start_report("stale-current", start(reference))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
    let historical = workspace
        .start_report(
            "historical",
            start(ApplicationSelectionReference::Retrieved {
                experience_id: experience.id,
                trace_id: trace.trace_id,
            }),
        )
        .unwrap()
        .value;
    assert_eq!(historical.snapshot_id, first.snapshot_id);
    let detail = workspace.read_report(first.id).unwrap().unwrap();
    assert_eq!(detail.snapshot.selection, selected.evidence());
    // Remove the trace from the portable graph to prove snapshots alone protect Bundles.
    let mut archive: serde_json::Value =
        serde_json::from_slice(&workspace.export().unwrap()).unwrap();
    archive["traces"] = serde_json::json!([]);
    archive["agent_reports"]
        .as_array_mut()
        .unwrap()
        .retain(|r| r["id"] == first.id.to_string());
    let imported = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(imported.path()).unwrap();
    target
        .import(&serde_json::to_vec(&archive).unwrap())
        .unwrap();
    assert_eq!(target.read_report(first.id).unwrap().unwrap(), detail);
    assert_eq!(
        target.delete_bundle_version(&bundle.reference).unwrap(),
        BundleDeletion::Referenced(vec![experience.id])
    );
}

#[cfg(windows)]
#[test]
fn uncertain_publication_rolls_forward_one_start_before_any_reader_or_retry() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admitted(&workspace);
    let selected = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let input = start(ApplicationSelectionReference::Current {
        experience_id: experience.id,
        content_id: selected.content_id,
        statistics_group: selected.statistics_group,
    });
    use std::process::Command;
    struct DenyNewFiles {
        path: std::path::PathBuf,
        principal: String,
    }
    impl Drop for DenyNewFiles {
        fn drop(&mut self) {
            let result = Command::new("icacls.exe")
                .arg(&self.path)
                .arg("/remove:d")
                .arg(&self.principal)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "restore disposable directory ACL: {result:?}"
            );
        }
    }
    std::fs::create_dir(local.path().join("agent-reports")).unwrap();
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
    let path = local.path().join("agent-reports").canonicalize().unwrap();
    assert!(path.starts_with(local.path().canonicalize().unwrap()));
    let guard = DenyNewFiles {
        path,
        principal: format!("*{sid}"),
    };
    // Reading succeeds, but adding report files fails after the commit decision and snapshot.
    let denied = Command::new("icacls.exe")
        .arg(&guard.path)
        .arg("/deny")
        .arg(format!("{}:(WD)", guard.principal))
        .output()
        .unwrap();
    assert!(denied.status.success(), "{denied:?}");
    assert!(workspace.start_report("uncertain", input.clone()).is_err());
    assert!(workspace.list_reports(ReportQuery::default()).is_err());
    drop(guard);
    let workspace = Workspace::open(local.path()).unwrap();
    let original = workspace.list_reports(ReportQuery::default()).unwrap();
    assert_eq!(original.total, 1);
    assert_eq!(original.items[0].status, ReportStatus::Pending);
    let retry = workspace.start_report("uncertain", input).unwrap();
    assert!(retry.replayed);
    assert_eq!(retry.value, original.items[0]);
    assert_eq!(
        workspace
            .read_report(retry.value.id)
            .unwrap()
            .unwrap()
            .snapshot
            .selection
            .experience
            .content,
        "Inspect imports before naming the compiler."
    );
    let guard = DenyNewFiles {
        path: local.path().join("agent-reports").canonicalize().unwrap(),
        principal: format!("*{sid}"),
    };
    let denied = Command::new("icacls.exe")
        .arg(&guard.path)
        .arg("/deny")
        .arg(format!("{}:(WD)", guard.principal))
        .output()
        .unwrap();
    assert!(denied.status.success(), "{denied:?}");
    assert!(
        workspace
            .complete_report(
                "uncertain-completion",
                retry.value.id,
                ReportOutcome::Success
            )
            .is_err()
    );
    assert!(workspace.read_report(retry.value.id).is_err());
    drop(guard);
    let workspace = Workspace::open(local.path()).unwrap();
    let completed = workspace
        .read_report(retry.value.id)
        .unwrap()
        .unwrap()
        .report;
    assert_eq!(completed.status, ReportStatus::Success);
    assert_eq!(completed.start, retry.value.start);
    assert_eq!(completed.started_at, retry.value.started_at);
    let replay = workspace
        .complete_report("uncertain-completion", completed.id, ReportOutcome::Success)
        .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.value, completed);
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime
            .usage,
        1
    );
    assert_eq!(
        workspace
            .read_report_metrics(experience.id)
            .unwrap()
            .unwrap()
            .lifetime
            .success,
        1
    );
}

#[test]
fn invalid_start_and_failed_commit_add_no_application_and_pages_filter_all_declarations() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admitted(&workspace);
    let selected = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let input = start(ApplicationSelectionReference::Current {
        experience_id: experience.id,
        content_id: selected.content_id,
        statistics_group: selected.statistics_group,
    });
    let mut invalid = input.clone();
    invalid.reason = " ".into();
    assert_eq!(
        workspace
            .start_report("invalid", invalid)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    std::fs::create_dir(local.path().join(".identified-operations.json")).unwrap();
    assert!(
        workspace
            .start_report("uncommitted", input.clone())
            .is_err()
    );
    std::fs::remove_dir(local.path().join(".identified-operations.json")).unwrap();
    assert_eq!(
        workspace
            .list_reports(ReportQuery::default())
            .unwrap()
            .total,
        0
    );
    let first = workspace
        .start_report("first", input.clone())
        .unwrap()
        .value;
    let mut other = input.clone();
    other.agent = "other-agent".into();
    other.task = "other-task".into();
    other.session = "other-session".into();
    workspace.start_report("second", other).unwrap();
    let third = workspace.start_report("third", input).unwrap().value;
    let query = ReportQuery {
        statistics_group: None,
        agent: Some("analysis-agent".into()),
        task: Some("compiler-identification".into()),
        session: Some("analysis-1".into()),
        status: Some(ReportStatus::Pending),
        experience_id: Some(experience.id),
        offset: 1,
        page_size: 1,
    };
    let page = workspace.list_reports(query).unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items, vec![first]);
    assert_eq!(
        workspace
            .list_reports(ReportQuery {
                page_size: 1,
                ..Default::default()
            })
            .unwrap()
            .items,
        vec![third]
    );
}

#[test]
fn identical_evidence_shares_snapshot_across_groups_and_prior_reports_keep_original_group() {
    let source = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(source.path()).unwrap();
    let experience = admitted(&workspace);
    let selected = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let input = start(ApplicationSelectionReference::Current {
        experience_id: experience.id,
        content_id: selected.content_id,
        statistics_group: selected.statistics_group,
    });
    let original = workspace
        .start_report("original", input.clone())
        .unwrap()
        .value;
    let mut archive: serde_json::Value =
        serde_json::from_slice(&workspace.export().unwrap()).unwrap();
    let new_group = StatisticsGroupId::new_v4();
    archive["experiences"][0]["statistics_group"] = serde_json::json!(new_group);
    let target = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(target.path()).unwrap();
    workspace
        .import(&serde_json::to_vec(&archive).unwrap())
        .unwrap();
    assert_eq!(
        workspace
            .start_report("stale-group", input.clone())
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
    let mut input = input;
    if let ApplicationSelectionReference::Current {
        statistics_group, ..
    } = &mut input.selection
    {
        *statistics_group = new_group;
    }
    let current = workspace
        .start_report("current-group", input)
        .unwrap()
        .value;
    assert_eq!(current.snapshot_id, original.snapshot_id);
    assert_eq!(current.statistics_group, new_group);
    let historical = workspace
        .start_report(
            "old-group",
            start(ApplicationSelectionReference::Report {
                report_id: original.id,
            }),
        )
        .unwrap()
        .value;
    assert_eq!(historical.snapshot_id, original.snapshot_id);
    assert_eq!(historical.statistics_group, original.statistics_group);
    assert_ne!(historical.statistics_group, current.statistics_group);
}
