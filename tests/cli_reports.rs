use daedamnesis::*;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run(path: &std::path::Path, command: &[&str], input: Option<&Value>) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = input {
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
    }
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}
fn body(output: &std::process::Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn failed_application_and_independent_review_replay_through_real_processes() {
    let disk = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(disk.path()).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Failure evidence".into(),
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
    let report = workspace
        .start_report(
            "start",
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id: experience.id,
                    content_id: selection.content_id,
                    statistics_group: selection.statistics_group,
                },
                reason: "Identify runtime".into(),
                agent: "agent".into(),
                task: "task".into(),
                session: "session".into(),
            },
        )
        .unwrap()
        .value;
    let input = json!({"request_id":"failure","report_id":report.id,"outcome":"failure","feedback":{"analysis_context":"Packed PE","initial_category":"experience_content_error","observation":"Wrong compiler","trace_id":null,"external_result":null}});
    let completed = run(disk.path(), &["report", "complete"], Some(&input));
    assert!(completed.status.success(), "{}", body(&completed));
    let retry = run(disk.path(), &["report", "complete"], Some(&input));
    assert_eq!(body(&retry)["result"]["replayed"], true);
    assert_eq!(
        body(&completed)["result"]["report"],
        body(&retry)["result"]["report"]
    );
    let review = json!({"request_id":"review","report_id":report.id,"reviewer":"Analyst","interpretation":"Agent claim is uncertain"});
    let first = run(disk.path(), &["report", "interpret"], Some(&review));
    assert!(first.status.success(), "{}", body(&first));
    assert_eq!(
        body(&run(disk.path(), &["report", "interpret"], Some(&review)))["result"]["replayed"],
        true
    );
    let detail = body(&run(
        disk.path(),
        &["report", "read", &report.id.to_string()],
        None,
    ));
    assert_eq!(
        detail["result"]["linked_feedback"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        detail["result"]["report"]["interpretations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        detail["result"]["report"]["completion"]["outcome"],
        "failure"
    );
    let metrics = body(&run(
        disk.path(),
        &["report", "metrics", &experience.id.to_string()],
        None,
    ));
    assert_eq!(metrics["result"]["lifetime"]["usage"], 1);
    assert_eq!(metrics["result"]["lifetime"]["failure"], 1);
    let correction = json!({"request_id":"correct", "report_id":report.id, "agent":"agent", "reason":"Independent reproduction succeeded", "outcome":"success"});
    let corrected = run(disk.path(), &["report", "correct"], Some(&correction));
    assert!(corrected.status.success(), "{}", body(&corrected));
    assert_eq!(body(&corrected)["result"]["report"]["status"], "success");
    assert_eq!(
        body(&corrected)["result"]["report"]["completion"]["outcome"],
        "failure"
    );
    assert_eq!(
        body(&run(disk.path(), &["report", "correct"], Some(&correction)))["result"]["replayed"],
        true
    );
    let mut changed = correction.clone();
    changed["reason"] = json!("Different reason");
    assert!(
        !run(disk.path(), &["report", "correct"], Some(&changed))
            .status
            .success()
    );
    let mut failure_correction = input.clone();
    failure_correction["request_id"] = json!("correct-failure");
    failure_correction["agent"] = json!("agent");
    failure_correction["reason"] = json!("Reproduction failed again");
    let failed = run(
        disk.path(),
        &["report", "correct"],
        Some(&failure_correction),
    );
    assert!(failed.status.success(), "{}", body(&failed));
    assert_eq!(
        body(&failed)["result"]["report"]["corrections"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn report_start_works_without_host_and_replays_across_processes_with_workspace_isolation() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Original imports".into(),
                content: "Inspect the import table".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    let selected = run(
        local.path(),
        &["report", "selection", &experience.id.to_string()],
        None,
    );
    assert!(selected.status.success(), "{}", body(&selected));
    let input = json!({"request_id":"analysis/apply", "selection":{"source":"current", "experience_id":experience.id,"content_id":body(&selected)["result"]["content_id"],"statistics_group":body(&selected)["result"]["statistics_group"]},"reason":"Identify runtime", "agent":"agent-one", "task":"imports", "session":"session-one"});
    let first = run(local.path(), &["report", "start"], Some(&input));
    assert!(first.status.success(), "{}", body(&first));
    assert_eq!(body(&first)["result"]["application_confirmed"], true);
    let second = run(local.path(), &["report", "start"], Some(&input));
    assert!(second.status.success(), "{}", body(&second));
    assert_eq!(body(&second)["result"]["replayed"], true);
    assert_eq!(
        body(&first)["result"]["report"],
        body(&second)["result"]["report"]
    );
    let mut changed = input.clone();
    changed["reason"] = json!("Changed declaration");
    let conflict = run(local.path(), &["report", "start"], Some(&changed));
    assert_eq!(conflict.status.code(), Some(5));
    assert_eq!(body(&conflict)["error"]["code"], "request_conflict");
    let id = body(&first)["result"]["report"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let read = run(local.path(), &["report", "read", &id], None);
    assert_eq!(
        body(&read)["result"]["snapshot"]["selection"]["experience"]["content"],
        "Inspect the import table"
    );
    let other = tempfile::tempdir().unwrap();
    Workspace::initialize(other.path()).unwrap();
    let absent = run(other.path(), &["report", "read", &id], None);
    assert_eq!(absent.status.code(), Some(3));
    let page = run(
        local.path(),
        &["report", "list"],
        Some(&json!({"agent":"agent-one","page_size":1})),
    );
    assert_eq!(body(&page)["result"]["total"], 1);
    let finish = json!({"request_id":"analysis/complete","report_id":id,"outcome":"success"});
    let completed = run(local.path(), &["report", "complete"], Some(&finish));
    assert!(completed.status.success(), "{}", body(&completed));
    assert_eq!(body(&completed)["result"]["report"]["status"], "success");
    let retry = run(local.path(), &["report", "complete"], Some(&finish));
    assert!(retry.status.success(), "{}", body(&retry));
    assert_eq!(body(&retry)["result"]["replayed"], true);
    assert_eq!(
        body(&retry)["result"]["report"],
        body(&completed)["result"]["report"]
    );
    let mut changed = finish.clone();
    changed["outcome"] = json!("cancelled");
    let conflict = run(local.path(), &["report", "complete"], Some(&changed));
    assert_eq!(body(&conflict)["error"]["code"], "request_conflict");
    assert_eq!(
        run(other.path(), &["report", "complete"], Some(&finish))
            .status
            .code(),
        Some(3)
    );
    let metrics = run(
        local.path(),
        &["report", "metrics", &experience.id.to_string()],
        None,
    );
    assert_eq!(body(&metrics)["result"]["lifetime"]["usage"], 1);
    assert_eq!(body(&metrics)["result"]["lifetime"]["success"], 1);
    assert_eq!(
        body(&metrics)["result"]["current_group"],
        body(&metrics)["result"]["lifetime"]
    );
    let updated = workspace
        .update_content(
            experience.id,
            "A different import method".into(),
            ContentChange::MeaningfulRevision(RevisionContext {
                reason: "Method changed".into(),
                summary: "New import method".into(),
                triggering_feedback: None,
            }),
        )
        .unwrap();
    let metrics = body(&run(
        local.path(),
        &["report", "metrics", &experience.id.to_string()],
        None,
    ));
    assert_eq!(
        metrics["result"]["statistics_group"],
        json!(updated.statistics_group)
    );
    assert_eq!(metrics["result"]["lifetime"]["success"], 1);
    assert_eq!(metrics["result"]["current_group"]["usage"], 0);
    for (group, total) in [
        (experience.statistics_group, 1),
        (updated.statistics_group, 0),
    ] {
        let page = run(
            local.path(),
            &["report", "list"],
            Some(&json!({"experience_id":experience.id,"statistics_group":group})),
        );
        assert!(page.status.success(), "{}", body(&page));
        assert_eq!(body(&page)["result"]["total"], total);
    }
}
