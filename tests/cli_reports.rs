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
}
