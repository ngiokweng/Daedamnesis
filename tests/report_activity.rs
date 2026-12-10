use daedamnesis::*;

#[test]
fn polling_reopens_authoritative_reports_and_keeps_history_pages_stable() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Original method".into(),
                content: "Inspect imports".into(),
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
    let start = ReportStart {
        selection: ApplicationSelectionReference::Current {
            experience_id: experience.id,
            content_id: selection.content_id,
            statistics_group: selection.statistics_group,
        },
        reason: "Identify runtime".into(),
        agent: "agent-a".into(),
        task: "task-a".into(),
        session: "session-a".into(),
    };
    let first = workspace
        .start_report("first", start.clone())
        .unwrap()
        .value;
    let query = ReportQuery {
        page_size: 1,
        ..Default::default()
    };
    let initial = workspace.poll_reports(query.clone(), None).unwrap();
    let other_process = Workspace::open(local.path()).unwrap();
    let second = other_process
        .start_report("second", start.clone())
        .unwrap()
        .value;
    other_process.start_report("second", start.clone()).unwrap();
    let mut unrelated = start;
    unrelated.agent = "agent-b".into();
    other_process.start_report("unrelated", unrelated).unwrap();
    let frozen = workspace
        .poll_reports(
            ReportQuery {
                agent: Some("agent-a".into()),
                ..query.clone()
            },
            Some(initial.activity_cursor),
        )
        .unwrap();
    assert_eq!(frozen.page.items, vec![first]);
    assert_eq!(frozen.page.total, 1);
    assert_eq!(frozen.new_activity, 1);
    assert_eq!(frozen.latest_report_id, Some(second.id));
    assert!(frozen.activity_cursor > initial.activity_cursor);
    let latest = workspace
        .poll_reports(
            ReportQuery {
                agent: Some("agent-a".into()),
                ..query
            },
            None,
        )
        .unwrap();
    assert_eq!(latest.page.total, 2);
    assert_eq!(latest.page.items, vec![second]);
    assert_eq!(latest.new_activity, 0);
}

#[test]
fn completion_activity_counts_departures_and_preserves_the_pending_reading_view() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Method".into(),
                content: "Inspect imports".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    let selected = workspace
        .read_application_selection(experience.id)
        .unwrap()
        .unwrap();
    let report = workspace
        .start_report(
            "start",
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id: experience.id,
                    content_id: selected.content_id,
                    statistics_group: selected.statistics_group,
                },
                reason: "Identify runtime".into(),
                agent: "agent".into(),
                task: "task".into(),
                session: "session".into(),
            },
        )
        .unwrap()
        .value;
    let initial = workspace
        .poll_reports(ReportQuery::default(), None)
        .unwrap();
    workspace
        .complete_report("finish", report.id, ReportOutcome::Success)
        .unwrap();
    workspace
        .complete_report("finish", report.id, ReportOutcome::Success)
        .unwrap();
    let pending_query = ReportQuery {
        status: Some(ReportStatus::Pending),
        ..Default::default()
    };
    let pending = workspace
        .poll_reports(pending_query.clone(), Some(initial.activity_cursor))
        .unwrap();
    assert_eq!(pending.new_activity, 1);
    assert_eq!(pending.page.items[0].status, ReportStatus::Pending);
    assert_eq!(pending.page.items[0].completion, None);
    assert_eq!(
        workspace
            .poll_reports(pending_query, None)
            .unwrap()
            .page
            .total,
        0
    );
    let success = workspace
        .poll_reports(
            ReportQuery {
                status: Some(ReportStatus::Success),
                ..Default::default()
            },
            Some(initial.activity_cursor),
        )
        .unwrap();
    assert_eq!(success.new_activity, 1);
    assert_eq!(success.page.total, 0);
    assert_eq!(success.latest_report_id, Some(report.id));
    let reopened = Workspace::open(local.path())
        .unwrap()
        .poll_reports(ReportQuery::default(), None)
        .unwrap();
    assert_eq!(reopened.page.items[0].status, ReportStatus::Success);
    assert!(reopened.activity_cursor > initial.activity_cursor);
}
