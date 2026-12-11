use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use daedamnesis::{Applicability, ExperienceDraft, Review, Workspace};
use serde_json::{Value, json};

fn run(path: &Path, command: &[&str], input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn success(output: Output) -> Value {
    let body = response(&output);
    assert!(output.status.success(), "{body}");
    body["result"].clone()
}

fn admit(path: &Path, content: &str, tags: &[&str]) -> Value {
    let workspace = Workspace::open(path).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: content.into(),
                applicability: Applicability::default(),
                tags: tags.iter().map(|tag| (*tag).into()).collect(),
            },
            Review::Human,
        )
        .unwrap();
    success(run(
        path,
        &["read", &experience.id.to_string()],
        &Value::Null,
    ))
}

fn declaration(left: &Value, right: &Value, request: &str) -> Value {
    json!({"request_id": request, "left": left["experience"]["id"],
        "right": right["experience"]["id"], "expected_left_state": left["state_token"],
        "expected_right_state": right["state_token"], "reason": "The conclusions disagree for stripped imports"})
}

#[test]
fn declaration_preserves_both_records_and_replays_once_after_later_maintenance() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let left = admit(local.path(), "Inspect imports via symbols.", &["imports"]);
    let right = admit(
        local.path(),
        "Inspect imports via relocations.",
        &["relocations"],
    );
    let right_id = right["experience"]["id"].as_str().unwrap();
    success(run(
        local.path(),
        &["lifecycle"],
        &json!({
            "request_id": "deprecate-peer", "experience_id": right_id,
            "expected_state": right["state_token"], "target": "deprecated",
            "revision": {"reason": "Keep for comparison", "summary": "Prefer newer methods", "triggering_feedback": null}
        }),
    ));
    let right = success(run(local.path(), &["read", right_id], &Value::Null));
    let input = declaration(&left, &right, "conflict/1");
    let declared = success(run(local.path(), &["declare-conflict"], &input));
    assert_eq!(declared["replayed"], false);
    assert_eq!(declared["conflict"]["reason"], input["reason"]);

    let reopened = Workspace::open(local.path()).unwrap();
    for before in [&left, &right] {
        let id = before["experience"]["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            serde_json::to_value(reopened.read_current(id).unwrap().unwrap()).unwrap(),
            *before
        );
    }
    let retrieval = success(run(
        local.path(),
        &["retrieve"],
        &json!({"keywords": ["imports"], "max_results": 1}),
    ));
    let selected = &retrieval["results"][0];
    let peer = if selected["experience_id"] == left["experience"]["id"] {
        &right
    } else {
        &left
    };
    assert_eq!(retrieval["results"].as_array().unwrap().len(), 1);
    assert_eq!(selected["conflicts"]["total"], 1);
    assert_eq!(
        selected["conflicts"]["entries"][0]["peer"]["experience_id"],
        peer["experience"]["id"]
    );
    assert_eq!(
        selected["conflicts"]["entries"][0]["conflict"],
        declared["conflict"]
    );
    let reverse = success(run(
        local.path(),
        &["retrieve"],
        &json!({"keywords": ["relocations"], "max_results": 1}),
    ));
    assert_eq!(
        reverse["results"][0]["experience_id"],
        right["experience"]["id"]
    );
    assert_eq!(
        reverse["results"][0]["conflicts"]["entries"][0]["peer"]["experience_id"],
        left["experience"]["id"]
    );

    let id = left["experience"]["id"].as_str().unwrap();
    success(run(
        local.path(),
        &["update-content"],
        &json!({"change":"textual_correction", "request_id": "later-edit", "experience_id": id,
        "expected_state": left["state_token"], "content": "Inspect imports through a revised method."}),
    ));
    let retry = success(run(local.path(), &["declare-conflict"], &input));
    assert_eq!(retry["replayed"], true);
    assert_eq!(retry["conflict"], declared["conflict"]);
    let reopened = Workspace::open(local.path()).unwrap();
    let archive: Value = serde_json::from_slice(&reopened.export().unwrap()).unwrap();
    assert_eq!(archive["conflicts"].as_array().unwrap().len(), 1);
}

#[test]
fn summaries_bound_disagreement_context_and_retain_the_total_for_excluded_peers() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let selected = admit(
        local.path(),
        "Inspect imports through symbols.",
        &["imports"],
    );
    let mut peer_ids = Vec::new();
    for index in 0..7 {
        let peer = admit(
            local.path(),
            &format!("Alternative conclusion {index}."),
            &[],
        );
        peer_ids.push(peer["experience"]["id"].clone());
        success(run(
            local.path(),
            &["declare-conflict"],
            &declaration(&selected, &peer, &format!("peer/{index}")),
        ));
    }
    let retrieval = success(run(
        local.path(),
        &["retrieve"],
        &json!({"keywords": ["imports"], "max_results": 1}),
    ));
    let summaries = retrieval["results"].as_array().unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0]["experience_id"], selected["experience"]["id"]);
    assert_eq!(summaries[0]["conflicts"]["total"], 7);
    let entries = summaries[0]["conflicts"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 5);
    for entry in entries {
        assert!(peer_ids.contains(&entry["peer"]["experience_id"]));
        assert!(!entry["peer"]["exclusions"].as_array().unwrap().is_empty());
        assert!(entry["peer"].get("content").is_none());
        assert!(entry["peer"].get("experience").is_none());
    }
    let trace = Workspace::open(local.path())
        .unwrap()
        .read_retrieval_trace(retrieval["trace_id"].as_str().unwrap().parse().unwrap())
        .unwrap()
        .unwrap();
    let captured = serde_json::to_value(trace.results).unwrap();
    assert_eq!(captured[0]["conflicts"], summaries[0]["conflicts"]);
}

#[test]
fn invalid_declarations_publish_nothing_and_do_not_reserve_the_request() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let left = admit(local.path(), "Inspect imports.", &[]);
    let right = admit(local.path(), "Inspect relocations.", &[]);
    let valid = declaration(&left, &right, "invalid-then-fixed");
    let before = workspace.export().unwrap();
    for (field, value) in [
        ("left", json!(right["experience"]["id"])),
        ("left", json!("00000000-0000-0000-0000-000000000001")),
        ("right", json!("00000000-0000-0000-0000-000000000002")),
        ("left", json!("bad-uuid")),
        ("reason", json!(" \n\t")),
        ("reason", json!("é".repeat(513))),
        ("request_id", json!("  ")),
        ("unexpected", json!(true)),
    ] {
        let mut input = valid.clone();
        input[field] = value;
        let output = run(local.path(), &["declare-conflict"], &input);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
        let reopened = Workspace::open(local.path()).unwrap();
        assert_eq!(reopened.export().unwrap(), before, "invalid field {field}");
        for current in [&left, &right] {
            let id = current["experience"]["id"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(
                serde_json::to_value(reopened.read_current(id).unwrap().unwrap()).unwrap(),
                *current
            );
        }
    }
    for field in ["request_id", "expected_left_state", "expected_right_state"] {
        let mut input = valid.clone();
        input.as_object_mut().unwrap().remove(field);
        let output = run(local.path(), &["declare-conflict"], &input);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(
            Workspace::open(local.path()).unwrap().export().unwrap(),
            before
        );
    }
    assert_eq!(
        success(run(local.path(), &["declare-conflict"], &valid))["replayed"],
        false
    );
}

#[test]
fn superseded_state_of_either_experience_rejects_the_whole_declaration() {
    for changed_side in ["left", "right"] {
        let local = tempfile::tempdir().unwrap();
        Workspace::initialize(local.path()).unwrap();
        let left = admit(local.path(), "Inspect imports.", &[]);
        let right = admit(local.path(), "Inspect relocations.", &[]);
        let input = declaration(&left, &right, "stale-then-fixed");
        let changed = if changed_side == "left" {
            &left
        } else {
            &right
        };
        let id = changed["experience"]["id"].as_str().unwrap();
        let updated = success(run(
            local.path(),
            &["update-content"],
            &json!({"change":"textual_correction", "request_id": "intervening-wording",
            "experience_id": id, "expected_state": changed["state_token"], "content": "Refined conclusion."}),
        ));
        let before = Workspace::open(local.path()).unwrap().export().unwrap();
        let output = run(local.path(), &["declare-conflict"], &input);
        assert_eq!(output.status.code(), Some(6));
        assert_eq!(response(&output)["error"]["code"], "stale_state");
        let reopened = Workspace::open(local.path()).unwrap();
        assert_eq!(reopened.export().unwrap(), before);
        let mut refreshed = input;
        refreshed[format!("expected_{changed_side}_state")] = updated["state_token"].clone();
        assert_eq!(
            success(run(local.path(), &["declare-conflict"], &refreshed))["replayed"],
            false
        );
    }
}

#[test]
fn simultaneous_identical_requests_publish_one_conflict_and_reject_changed_reuse() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let left = admit(local.path(), "Inspect imports.", &[]);
    let right = admit(local.path(), "Inspect relocations.", &[]);
    let input = declaration(&left, &right, "concurrent-request");
    let outcomes = std::thread::scope(|scope| {
        let first = scope.spawn(|| success(run(local.path(), &["declare-conflict"], &input)));
        let second = scope.spawn(|| success(run(local.path(), &["declare-conflict"], &input)));
        [first.join().unwrap(), second.join().unwrap()]
    });
    assert_ne!(outcomes[0]["replayed"], outcomes[1]["replayed"]);
    assert_eq!(outcomes[0]["conflict"], outcomes[1]["conflict"]);
    let before = Workspace::open(local.path()).unwrap().export().unwrap();
    for field in ["reason", "expected_left_state", "expected_right_state"] {
        let mut changed = input.clone();
        changed[field] = json!("different input");
        let output = run(local.path(), &["declare-conflict"], &changed);
        assert_eq!(output.status.code(), Some(5));
        assert_eq!(response(&output)["error"]["code"], "request_conflict");
        assert_eq!(
            Workspace::open(local.path()).unwrap().export().unwrap(),
            before
        );
    }
    let cross_operation = run(
        local.path(),
        &["admit"],
        &json!({
            "request_id": "concurrent-request", "title": "Import inspection", "content": "Distinct admission.",
            "applicability": {"facets": {}, "conditions": []}, "tags": [], "review": "human"
        }),
    );
    assert_eq!(cross_operation.status.code(), Some(5));
    assert_eq!(
        response(&cross_operation)["error"]["code"],
        "request_conflict"
    );
    assert_eq!(
        Workspace::open(local.path()).unwrap().export().unwrap(),
        before
    );
    let archive: Value = serde_json::from_slice(&before).unwrap();
    assert_eq!(archive["conflicts"].as_array().unwrap().len(), 1);
}

#[test]
fn help_exposes_conflict_input_validation_bounds_and_retry_requirements() {
    let local = tempfile::tempdir().unwrap();
    let help = success(run(local.path(), &["help", "--json"], &Value::Null));
    let command = help["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|command| command["usage"] == "declare-conflict")
        .unwrap();
    for field in [
        "request_id",
        "left",
        "right",
        "expected_left_state",
        "expected_right_state",
        "reason",
    ] {
        assert!(command["input"].get(field).is_some());
    }
    let rules = help["conflict_declarations"].as_str().unwrap();
    for rule in [
        "1024",
        "stale_state",
        "request_conflict",
        "five",
        "outside returned K",
    ] {
        assert!(rules.contains(rule), "missing {rule}");
    }
}
