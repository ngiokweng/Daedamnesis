use daedamnesis::*;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn child(path: &std::path::Path, command: &[&str]) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}
fn send(mut process: std::process::Child, input: &Value) -> std::process::Output {
    process
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    process.wait_with_output().unwrap()
}

#[test]
fn independent_delete_and_report_start_cannot_publish_dangling_evidence() {
    for round in 0..12 {
        let local = tempfile::tempdir().unwrap();
        let workspace = Workspace::initialize(local.path()).unwrap();
        let target = workspace
            .admit(
                ExperienceDraft {
                    title: "Race".into(),
                    content: "Inspect imports".into(),
                    applicability: Applicability::default(),
                    tags: vec![],
                },
                Review::Human,
            )
            .unwrap();
        let current = workspace.read_current(target.id).unwrap().unwrap();
        let selection = workspace
            .read_application_selection(target.id)
            .unwrap()
            .unwrap();
        let deletion = json!({"request_id":"delete", "experience_id":target.id,"expected_state":current.state_token});
        let report = json!({"request_id":"start", "selection":{"source":"current","experience_id":target.id,"content_id":selection.content_id,"statistics_group":selection.statistics_group},"reason":"Use exact method","agent":"agent","task":"task","session":"session"});
        let delete = child(local.path(), &["delete-experience"]);
        let start = child(local.path(), &["report", "start"]);
        let (deleted, started) = if round % 2 == 0 {
            let a = std::thread::spawn(move || send(delete, &deletion));
            let b = send(start, &report);
            (a.join().unwrap(), b)
        } else {
            let a = std::thread::spawn(move || send(start, &report));
            let b = send(delete, &deletion);
            (b, a.join().unwrap())
        };
        assert!(
            deleted.status.success(),
            "{}",
            String::from_utf8_lossy(&deleted.stdout)
        );
        let deleted: Value = serde_json::from_slice(&deleted.stdout).unwrap();
        let workspace = Workspace::open(local.path()).unwrap();
        if started.status.success() {
            assert_eq!(deleted["result"]["value"]["status"], "referenced");
            assert!(workspace.read(target.id).unwrap().is_some());
            assert_eq!(
                workspace
                    .list_reports(ReportQuery::default())
                    .unwrap()
                    .total,
                1
            );
        } else {
            assert_eq!(deleted["result"]["value"]["status"], "deleted");
            assert!(workspace.read(target.id).unwrap().is_none());
            assert_eq!(
                workspace
                    .list_reports(ReportQuery::default())
                    .unwrap()
                    .total,
                0
            );
        }
        workspace.export().unwrap();
    }
}
