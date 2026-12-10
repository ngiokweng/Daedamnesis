use daedamnesis::{
    AnalysisDomain, Applicability, CoreFacets, ExperienceDraft, LifecycleState, Review,
    ReviewSource, Workspace,
};

#[test]
fn initializes_and_reopens_a_local_workspace() {
    let local = tempfile::tempdir().unwrap();
    let path = local.path().join("knowledge");

    assert!(Workspace::open(&path).is_err());
    Workspace::initialize(&path).unwrap();
    Workspace::open(&path).unwrap();
}

fn draft() -> ExperienceDraft {
    ExperienceDraft {
        title: "Import inspection".into(),
        content: "Compare the executable's imports with the build manifest.".into(),
        applicability: Applicability {
            facets: CoreFacets {
                domain: Some(AnalysisDomain::Executable),
                ..CoreFacets::default()
            },
            conditions: vec!["Build manifest available".into()],
        },
        tags: vec!["build-provenance".into()],
    }
}

#[test]
fn reads_the_reviewed_experience_from_a_reopened_workspace() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let expected = draft();
    let id = workspace.admit(expected.clone(), Review::Human).unwrap().id;
    drop(workspace);

    let reopened = Workspace::open(local.path()).unwrap();
    let experience = reopened.read(id).unwrap().unwrap();
    assert_eq!(experience.id, id);
    assert_eq!(experience.content, expected.content);
    assert_eq!(experience.applicability, expected.applicability);
    assert_eq!(experience.tags, expected.tags);
    assert_eq!(experience.lifecycle, LifecycleState::Active);
    assert_eq!(experience.review_source, ReviewSource::Human);
}

#[test]
fn records_explicit_trusted_automation_as_the_review_source() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let id = workspace
        .admit(
            draft(),
            Review::TrustedAutomation {
                pipeline: "review-ci".into(),
            },
        )
        .unwrap()
        .id;

    assert_eq!(
        workspace.read(id).unwrap().unwrap().review_source,
        ReviewSource::TrustedAutomation {
            pipeline: "review-ci".into()
        },
    );
}

#[test]
fn rejects_unreviewed_analysis() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let result = workspace.admit(draft(), Review::Unreviewed);

    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn rejects_invalid_experience_tags() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();

    for tag in [
        "",
        "analysis stage",
        "-analysis",
        "analysis-",
        "../../analysis",
    ] {
        let mut invalid = draft();
        invalid.tags = vec![tag.into()];

        let error = workspace.admit(invalid, Review::Human).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput, "{tag:?}");
    }
}

#[test]
fn workspace_process_worker() {
    use daedamnesis::{ExperienceId, FeedbackCategory, FeedbackDraft, FeedbackOutcome};
    use std::io::Read;
    let Some(root) = std::env::var_os("DAEDAMNESIS_TEST_ROOT") else {
        return;
    };
    let workspace = Workspace::open(root).unwrap();
    std::fs::write(
        std::env::var_os("DAEDAMNESIS_TEST_READY").unwrap(),
        b"ready",
    )
    .unwrap();
    std::io::stdin().read_exact(&mut [0]).unwrap();
    let id = ExperienceId::parse_str(&std::env::var("DAEDAMNESIS_TEST_ID").unwrap()).unwrap();
    for _ in 0..12 {
        workspace
            .submit_feedback(FeedbackDraft {
                experience_id: id,
                analysis_context: "ELF import analysis".into(),
                outcome: FeedbackOutcome::Helpful,
                initial_category: FeedbackCategory::ExperienceContentError,
                observation: "Import inspection identified the API family".into(),
                trace_id: None,
                external_result: None,
            })
            .unwrap();
    }
}

#[test]
fn independent_workspace_processes_preserve_every_feedback_update() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let local = tempfile::tempdir().unwrap();
    let barriers = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let admitted = workspace.admit(draft(), Review::Human).unwrap();
    let mut children = Vec::new();
    for index in 0..8 {
        let ready = barriers.path().join(index.to_string());
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "workspace_process_worker", "--nocapture"])
            .env("DAEDAMNESIS_TEST_ROOT", local.path())
            .env("DAEDAMNESIS_TEST_ID", admitted.id.to_string())
            .env("DAEDAMNESIS_TEST_READY", &ready)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        children.push((child, ready));
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while children.iter().any(|(_, ready)| !ready.exists()) {
        assert!(
            Instant::now() < deadline,
            "workers did not reach the start barrier"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    for (child, _) in &mut children {
        child.stdin.take().unwrap().write_all(b"go").unwrap();
    }
    for (child, _) in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(reopened.feedback_summary(admitted.id).unwrap().total, 96);
    let archive: serde_json::Value = serde_json::from_slice(&reopened.export().unwrap()).unwrap();
    let reports = archive["feedback"].as_array().unwrap();
    assert_eq!(reports.len(), 96);
    let mut sequences = reports
        .iter()
        .map(|report| report["sequence"].as_u64().unwrap())
        .collect::<Vec<_>>();
    sequences.sort();
    assert_eq!(sequences, (1..=96).collect::<Vec<_>>());
    assert_eq!(reopened.read(admitted.id).unwrap(), Some(admitted));
}

#[test]
fn rejects_blank_content_and_unnamed_automation_without_changing_the_collection() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let mut blank = draft();
    blank.content = " \n\t".into();
    assert_eq!(
        workspace.admit(blank, Review::Human).unwrap_err().kind(),
        std::io::ErrorKind::InvalidInput
    );
    for pipeline in ["", " \t"] {
        assert_eq!(
            workspace
                .admit(
                    draft(),
                    Review::TrustedAutomation {
                        pipeline: pipeline.into()
                    }
                )
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidInput
        );
    }
    let reopened = Workspace::open(local.path()).unwrap();
    let archive: serde_json::Value = serde_json::from_slice(&reopened.export().unwrap()).unwrap();
    assert_eq!(archive["experiences"], serde_json::json!([]));
}

#[test]
fn independent_handles_and_shared_handles_coordinate_threads() {
    use daedamnesis::{FeedbackCategory, FeedbackDraft, FeedbackOutcome};
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let admitted = workspace.admit(draft(), Review::Human).unwrap();
    let other = Workspace::open(local.path()).unwrap();
    let barrier = std::sync::Barrier::new(4);
    std::thread::scope(|scope| {
        for handle in [&workspace, &other, &workspace, &other] {
            let barrier = &barrier;
            let id = admitted.id;
            scope.spawn(move || {
                barrier.wait();
                for _ in 0..4 {
                    handle
                        .submit_feedback(FeedbackDraft {
                            experience_id: id,
                            analysis_context: "Executable import analysis".into(),
                            outcome: FeedbackOutcome::Helpful,
                            initial_category: FeedbackCategory::ExperienceContentError,
                            observation: "Imports identify the API family".into(),
                            trace_id: None,
                            external_result: None,
                        })
                        .unwrap();
                }
            });
        }
    });
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .feedback_summary(admitted.id)
            .unwrap()
            .total,
        16
    );
}
