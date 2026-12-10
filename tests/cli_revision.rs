use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use daedamnesis::{Applicability, ExperienceDraft, Review, Workspace};
use serde_json::{Value, json};

fn start(path: &Path, arguments: &[&str], input: Option<&Value>) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(arguments)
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
    child
}

fn run(path: &Path, arguments: &[&str], input: Option<&Value>) -> Output {
    let mut child = start(path, arguments, input);
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn success(output: Output) -> Value {
    let response = response(&output);
    assert!(output.status.success(), "{response}");
    response["result"].clone()
}

fn fixture() -> (tempfile::TempDir, String) {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Inspect imports.".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    (local, experience.id.to_string())
}

#[test]
fn text_maintenance_requires_explicit_classification() {
    let (local, id) = fixture();
    let current = success(run(local.path(), &["read", &id], None));
    let input = json!({"request_id": "explicit", "experience_id": id,
        "expected_state": current["state_token"], "content": "Inspect the imports."});
    let rejected = run(local.path(), &["update-content"], Some(&input));
    assert_eq!(rejected.status.code(), Some(2), "{}", response(&rejected));
    assert_eq!(success(run(local.path(), &["read", &id], None)), current);
}

#[test]
fn wording_edits_invalidate_prior_reads_and_replay_the_original_result_after_later_edits() {
    let (local, id) = fixture();
    let original = success(run(local.path(), &["read", &id], None));
    assert!(original["state_token"].is_string(), "{original}");
    let edit = json!({"request_id": "wording-1", "experience_id": id,
        "expected_state": original["state_token"], "content": "Inspect the imports.", "change": "textual_correction"});
    let updated = success(run(local.path(), &["update-content"], Some(&edit)));
    assert_ne!(updated["state_token"], original["state_token"]);
    assert_eq!(updated["experience"]["revisions"], json!([]));
    assert_eq!(updated["experience"]["stable_snapshots"], json!([]));
    let later = json!({"request_id": "wording-2", "experience_id": id,
        "expected_state": updated["state_token"], "content": "Inspect imports.", "change": "textual_correction"});
    let final_state = success(run(local.path(), &["update-content"], Some(&later)));
    assert_ne!(final_state["state_token"], original["state_token"]);
    let mut stale = edit.clone();
    stale["request_id"] = json!("stale-new-request");
    let rejected = run(local.path(), &["update-content"], Some(&stale));
    assert_eq!(rejected.status.code(), Some(6), "{}", response(&rejected));
    assert_eq!(response(&rejected)["error"]["code"], "stale_state");
    let mut replay = success(run(local.path(), &["update-content"], Some(&edit)));
    assert_eq!(replay["replayed"], true);
    replay["replayed"] = json!(false);
    assert_eq!(replay, updated);
    let current = success(run(local.path(), &["read", &id], None));
    assert_eq!(current["state_token"], final_state["state_token"]);
    assert_eq!(current["experience"]["content"], "Inspect imports.");
}

#[test]
fn competing_processes_using_one_read_commit_exactly_one_edit() {
    let (local, id) = fixture();
    let original = success(run(local.path(), &["read", &id], None));
    let mut children: Vec<_> = ["Inspect exports.", "Inspect relocations."].iter().enumerate()
        .map(|(index, content)| start(local.path(), &["update-content"], Some(&json!({
            "request_id": format!("agent-{index}"), "experience_id": id,
            "expected_state": original["state_token"], "content": content,
            "change": {"meaningful_revision": {"reason": "Correct the method", "summary": "Inspect another table", "triggering_feedback": null}}
        })))).collect();
    // Both independent processes receive the same state before either can execute its JSON request.
    for child in &mut children {
        drop(child.stdin.take());
    }
    let outputs: Vec<_> = children
        .into_iter()
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    assert_eq!(
        outputs
            .iter()
            .filter(|output| output.status.success())
            .count(),
        1
    );
    let losing = outputs
        .iter()
        .find(|output| !output.status.success())
        .unwrap();
    assert_eq!(losing.status.code(), Some(6), "{}", response(losing));
    let winning = response(
        outputs
            .iter()
            .find(|output| output.status.success())
            .unwrap(),
    )["result"]
        .clone();
    let current = success(run(local.path(), &["read", &id], None));
    assert_eq!(current["experience"], winning["experience"]);
    assert_eq!(current["state_token"], winning["state_token"]);
    assert_eq!(
        current["experience"]["revisions"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        current["experience"]["stable_snapshots"][0]["content"],
        "Inspect imports."
    );
}

#[test]
fn meaningful_cli_revisions_keep_bounded_history_refresh_search_and_preserve_old_traces() {
    let (local, id) = fixture();
    let workspace = Workspace::open(local.path()).unwrap();
    let trace = workspace
        .retrieve_keywords(daedamnesis::KeywordRetrievalQuery {
            keywords: vec!["imports".into()],
            context: daedamnesis::RetrievalQuery {
                max_results: 1,
                ..Default::default()
            },
        })
        .unwrap();
    let original_trace = workspace
        .read_retrieval_trace(trace.trace_id)
        .unwrap()
        .unwrap();
    let mut current = success(run(local.path(), &["read", &id], None));
    let mut first_edit = None;
    let mut first_result = None;
    for index in 0..11 {
        let edit = json!({"request_id": format!("revision-{index}"), "experience_id": id,
            "expected_state": current["state_token"], "content": format!("Inspect relocation table {index}."),
            "change": {"meaningful_revision": {"reason": "Imports were misleading", "summary": "Inspect relocations instead", "triggering_feedback": null}}});
        current = success(run(local.path(), &["update-content"], Some(&edit)));
        if index == 0 {
            first_edit = Some(edit);
            first_result = Some(current.clone());
        }
    }
    assert_eq!(
        current["experience"]["revisions"].as_array().unwrap().len(),
        8
    );
    assert_eq!(
        current["experience"]["stable_snapshots"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let mut replay = success(run(local.path(), &["update-content"], first_edit.as_ref()));
    assert_eq!(replay["replayed"], true);
    replay["replayed"] = json!(false);
    assert_eq!(replay, first_result.unwrap());
    let imported = success(run(
        local.path(),
        &["retrieve"],
        Some(&json!({"keywords": ["imports"]})),
    ));
    assert_eq!(imported["results"], json!([]));
    let relocations = success(run(
        local.path(),
        &["retrieve"],
        Some(&json!({"keywords": ["relocation"]})),
    ));
    assert_eq!(relocations["results"][0]["experience_id"], id);
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read_retrieval_trace(trace.trace_id)
            .unwrap()
            .unwrap(),
        original_trace
    );
}

#[test]
fn content_update_contract_rejects_incomplete_invalid_and_conflicting_requests() {
    let (local, id) = fixture();
    let current = success(run(local.path(), &["read", &id], None));
    let edit = json!({"request_id": "edit", "experience_id": id,
        "expected_state": current["state_token"], "content": "Inspect exports.",
        "change": {"meaningful_revision": {"reason": "Wrong table", "summary": "Inspect exports", "triggering_feedback": null}}});
    for key in [
        "request_id",
        "experience_id",
        "expected_state",
        "content",
        "change",
    ] {
        let mut invalid = edit.clone();
        invalid.as_object_mut().unwrap().remove(key);
        let failed = run(local.path(), &["update-content"], Some(&invalid));
        assert_eq!(failed.status.code(), Some(2), "{}", response(&failed));
    }
    for (key, value) in [
        ("content", json!(" ")),
        ("request_id", json!(" ")),
        (
            "change",
            json!({"meaningful_revision": {"reason": "", "summary": "changed", "triggering_feedback": null}}),
        ),
        (
            "change",
            json!({"meaningful_revision": {"reason": "x".repeat(1025), "summary": "changed", "triggering_feedback": null}}),
        ),
    ] {
        let mut invalid = edit.clone();
        invalid[key] = value;
        let failed = run(local.path(), &["update-content"], Some(&invalid));
        assert_eq!(failed.status.code(), Some(2), "{}", response(&failed));
    }
    assert_eq!(success(run(local.path(), &["read", &id], None)), current);
    let committed = success(run(local.path(), &["update-content"], Some(&edit)));
    for (key, value) in [
        ("content", json!("Inspect relocations.")),
        ("expected_state", committed["state_token"].clone()),
        ("change", json!("textual_correction")),
    ] {
        let mut conflicting = edit.clone();
        conflicting[key] = value;
        let failed = run(local.path(), &["update-content"], Some(&conflicting));
        assert_eq!(failed.status.code(), Some(5), "{}", response(&failed));
    }
    let help = success(run(local.path(), &["help", "--json"], None));
    assert_eq!(help["exit_status"]["6"], "stale_state");
    assert!(
        help["content_updates"]
            .as_str()
            .unwrap()
            .contains("expected_state")
    );
}

#[test]
fn lost_revision_response_replays_one_meaningful_change_after_process_restart() {
    let (local, id) = fixture();
    let original = success(run(local.path(), &["read", &id], None));
    let edit = json!({"request_id": "lost-revision-response", "experience_id": id,
        "expected_state": original["state_token"], "content": "Inspect relocation tables. ".repeat(32_768),
        "change": {"meaningful_revision": {"reason": "Correct the table", "summary": "Use relocations", "triggering_feedback": null}}});
    let mut child = start(local.path(), &["update-content"], Some(&edit));
    drop(child.stdin.take());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let committed = loop {
        let current = success(run(local.path(), &["read", &id], None));
        if current["experience"]["content"] == edit["content"] {
            break current;
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("revision did not become visible before its response");
        }
        std::thread::yield_now();
    };
    // The complete result exceeds stdout pipe capacity, so commit is visible before delivery.
    assert!(child.try_wait().unwrap().is_none());
    child.kill().unwrap();
    child.wait().unwrap();
    let replay = success(run(local.path(), &["update-content"], Some(&edit)));
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["experience"], committed["experience"]);
    assert_eq!(replay["state_token"], committed["state_token"]);
    assert_eq!(
        replay["experience"]["revisions"].as_array().unwrap().len(),
        1
    );
    assert_eq!(success(run(local.path(), &["read", &id], None)), committed);
}
