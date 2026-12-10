use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use daedamnesis::{Applicability, ExperienceDraft, Review, Workspace};
use serde_json::{Value, json};

fn run(path: &Path, command: &str, input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .arg(command)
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

fn fixture() -> (tempfile::TempDir, String, Value) {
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
    let current =
        serde_json::to_value(workspace.read_current(experience.id).unwrap().unwrap()).unwrap();
    (local, experience.id.to_string(), current)
}

fn context(reason: &str) -> Value {
    json!({"reason": reason, "summary": "Explicit maintenance", "triggering_feedback": null})
}

#[test]
fn reasoned_lifecycle_persists_and_retired_knowledge_leaves_ordinary_retrieval() {
    let (local, id, original) = fixture();
    let deprecated = success(run(
        local.path(),
        "lifecycle",
        &json!({
            "request_id": "deprecate", "experience_id": id, "expected_state": original["state_token"],
            "target": "deprecated", "revision": context("Prefer the replacement method")
        }),
    ));
    assert_eq!(deprecated["experience"]["lifecycle"], "deprecated");
    assert_eq!(
        deprecated["experience"]["lifecycle_reason"],
        "Prefer the replacement method"
    );
    let result = success(run(
        local.path(),
        "retrieve",
        &json!({"keywords": ["imports"]}),
    ));
    assert_eq!(result["results"][0]["experience_id"], id);
    let retired = success(run(
        local.path(),
        "lifecycle",
        &json!({
            "request_id": "retire", "experience_id": id, "expected_state": deprecated["state_token"],
            "target": "retired", "revision": context("No longer recommended")
        }),
    ));
    assert_eq!(retired["experience"]["lifecycle"], "retired");
    assert_eq!(
        retired["experience"]["revisions"][1]["kind"],
        "lifecycle_changed"
    );
    let reopened = Workspace::open(local.path()).unwrap();
    let current = reopened.read_current(id.parse().unwrap()).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(current.experience).unwrap(),
        retired["experience"]
    );
    let result = success(run(
        local.path(),
        "retrieve",
        &json!({"keywords": ["imports"]}),
    ));
    assert_eq!(result["results"], json!([]));
}

#[test]
fn inspected_snapshot_recovery_restores_state_and_replays_without_duplicate_history() {
    let (local, id, original) = fixture();
    let retired = success(run(
        local.path(),
        "lifecycle",
        &json!({
            "request_id": "retire", "experience_id": id, "expected_state": original["state_token"],
            "target": "retired", "revision": context("Retire pending investigation")
        }),
    ));
    let history = success(run(local.path(), "history", &json!({"experience_id": id})));
    assert_eq!(history["experience_id"], id);
    assert_eq!(history["revisions"], retired["experience"]["revisions"]);
    let snapshot_id = &history["revisions"][0]["id"];
    let snapshot = success(run(
        local.path(),
        "snapshot",
        &json!({"experience_id": id, "revision_id": snapshot_id}),
    ));
    assert_eq!(snapshot["lifecycle"], "active");
    assert_eq!(snapshot["content"], "Inspect imports.");
    let revision = success(run(
        local.path(),
        "revision",
        &json!({"experience_id": id, "revision_id": snapshot_id}),
    ));
    assert_eq!(revision, history["revisions"][0]);
    let recovery = json!({"request_id": "restore", "experience_id": id,
        "expected_state": retired["state_token"], "snapshot_id": snapshot_id,
        "revision": context("Investigation confirms original method")});
    let recovered = success(run(local.path(), "recover-snapshot", &recovery));
    assert_eq!(recovered["experience"]["lifecycle"], "active");
    assert_eq!(recovered["experience"]["lifecycle_reason"], Value::Null);
    assert_eq!(
        recovered["experience"]["revisions"][1]["kind"]["snapshot_recovered"]["snapshot_id"],
        *snapshot_id
    );
    let mut replay = success(run(local.path(), "recover-snapshot", &recovery));
    assert_eq!(replay["replayed"], true);
    replay["replayed"] = json!(false);
    assert_eq!(replay, recovered);
    let current = Workspace::open(local.path())
        .unwrap()
        .read(id.parse().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(current.revisions.len(), 2);
    assert_eq!(current.stable_snapshots.len(), 2);
    let result = success(run(
        local.path(),
        "retrieve",
        &json!({"keywords": ["imports"]}),
    ));
    assert_eq!(result["results"][0]["experience_id"], id);
}

#[test]
fn stale_and_invalid_lifecycle_or_recovery_requests_leave_current_state_unchanged() {
    let (local, id, original) = fixture();
    let transition = json!({"request_id": "retire", "experience_id": id,
        "expected_state": original["state_token"], "target": "retired", "revision": context("Stop recommending")});
    for (key, value) in [
        ("request_id", json!(" ")),
        ("target", json!("archived")),
        ("revision", context("")),
        ("revision", context(&"x".repeat(1025))),
        (
            "revision",
            json!({"reason": "why", "summary": " ", "triggering_feedback": null}),
        ),
    ] {
        let mut invalid = transition.clone();
        invalid[key] = value;
        let failed = run(local.path(), "lifecycle", &invalid);
        assert_eq!(failed.status.code(), Some(2), "{}", response(&failed));
    }
    let same_state = run(
        local.path(),
        "lifecycle",
        &json!({"request_id": "no-op", "experience_id": id,
        "expected_state": original["state_token"], "target": "active", "revision": context("Already active")}),
    );
    assert_eq!(same_state.status.code(), Some(2));
    let retired = success(run(local.path(), "lifecycle", &transition));
    let snapshot_id = &retired["experience"]["stable_snapshots"][0]["revision_id"];
    let recovery = json!({"request_id": "restore", "experience_id": id,
        "expected_state": retired["state_token"], "snapshot_id": snapshot_id, "revision": context("Restore")});
    let mut stale_recovery = recovery.clone();
    stale_recovery["expected_state"] = original["state_token"].clone();
    let failed = run(local.path(), "recover-snapshot", &stale_recovery);
    assert_eq!(failed.status.code(), Some(6), "{}", response(&failed));
    let mut stale_transition = transition.clone();
    stale_transition["request_id"] = json!("new-stale-transition");
    let failed = run(local.path(), "lifecycle", &stale_transition);
    assert_eq!(failed.status.code(), Some(6));
    let mut conflicting = transition.clone();
    conflicting["target"] = json!("deprecated");
    let failed = run(local.path(), "lifecycle", &conflicting);
    assert_eq!(failed.status.code(), Some(5));
    let mut collision = recovery.clone();
    collision["request_id"] = json!("retire");
    let failed = run(local.path(), "recover-snapshot", &collision);
    assert_eq!(failed.status.code(), Some(5));
    let unknown = "11111111-1111-4111-8111-111111111111";
    for command in ["history", "revision", "snapshot"] {
        let input = if command == "history" {
            json!({"experience_id": unknown})
        } else {
            json!({"experience_id": id, "revision_id": unknown})
        };
        let failed = run(local.path(), command, &input);
        assert_eq!(failed.status.code(), Some(3), "{}", response(&failed));
        assert_eq!(response(&failed)["error"]["code"], "not_found");
    }
    let mut missing_snapshot = recovery;
    missing_snapshot["snapshot_id"] = json!(unknown);
    let failed = run(local.path(), "recover-snapshot", &missing_snapshot);
    assert_eq!(failed.status.code(), Some(3));
    assert!(
        response(&failed)["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no longer retained")
    );
    let current = Workspace::open(local.path())
        .unwrap()
        .read_current(id.parse().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(current).unwrap(),
        json!({"experience": retired["experience"], "state_token": retired["state_token"]})
    );
    let replay = success(run(local.path(), "lifecycle", &transition));
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["experience"], retired["experience"]);
}

#[test]
fn recovery_preserves_exact_bundle_context_causality_and_original_trace_with_bounded_history() {
    use daedamnesis::{
        BundleDraft, CoreFacets, FeedbackCategory, FeedbackDraft, FeedbackOutcome, FeedbackTriage,
        KeywordRetrievalQuery, RetrievalQuery, RevisionContext, UsageContract,
    };
    let (local, id, _) = fixture();
    let workspace = Workspace::open(local.path()).unwrap();
    let experience_id = id.parse().unwrap();
    let draft = |version: &str| BundleDraft {
        name: "Import inspector".into(),
        version: version.into(),
        usage_contract: UsageContract {
            instructions: format!("Run inspector {version} externally"),
        },
        environment: vec![],
        compatibility: CoreFacets::default(),
    };
    let first = workspace.create_bundle(draft("1")).unwrap();
    let second = workspace
        .publish_bundle_version(first.reference.id, draft("2"))
        .unwrap();
    workspace
        .set_bundle_references(experience_id, vec![first.reference.clone()])
        .unwrap();
    let trace_id = workspace
        .retrieve_keywords(KeywordRetrievalQuery {
            keywords: vec!["imports".into()],
            context: RetrievalQuery {
                max_results: 1,
                ..Default::default()
            },
        })
        .unwrap()
        .trace_id;
    let trace = workspace.read_retrieval_trace(trace_id).unwrap().unwrap();
    let feedback = workspace
        .submit_feedback(FeedbackDraft {
            experience_id,
            analysis_context: "Import analysis".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::ExperienceContentError,
            observation: "Old method needs investigation".into(),
            trace_id: Some(trace_id),
            external_result: None,
        })
        .unwrap();
    workspace
        .triage_feedback(
            feedback.id,
            FeedbackTriage::Confirmed {
                reason: "Reproduced the issue".into(),
            },
        )
        .unwrap();
    let current = workspace.read_current(experience_id).unwrap().unwrap();
    let retired = success(run(
        local.path(),
        "lifecycle",
        &json!({"request_id": "retire", "experience_id": id,
        "expected_state": current.state_token, "target": "retired", "revision": {"reason": "Investigate method",
        "summary": "Retired temporarily", "triggering_feedback": feedback.id}}),
    ));
    let snapshot_id = retired["experience"]["revisions"][1]["id"].clone();
    workspace
        .set_bundle_references_with_revision(
            experience_id,
            vec![second.reference.clone()],
            RevisionContext {
                reason: "Use newer tool".into(),
                summary: "Pin version 2".into(),
                triggering_feedback: None,
            },
        )
        .unwrap();
    let history = success(run(local.path(), "history", &json!({"experience_id": id})));
    assert_eq!(
        history["revisions"][1]["feedback_category"],
        "experience_content_error"
    );
    assert_eq!(
        history["revisions"][1]["context"]["triggering_feedback"],
        feedback.id.to_string()
    );
    let snapshot = success(run(
        local.path(),
        "snapshot",
        &json!({"experience_id": id, "revision_id": snapshot_id}),
    ));
    assert_eq!(snapshot["bundle_references"], json!([first.reference]));
    let current = workspace.read_current(experience_id).unwrap().unwrap();
    let recovery = json!({"request_id": "recover-v1", "experience_id": id, "expected_state": current.state_token,
        "snapshot_id": snapshot_id, "revision": context("Version 1 was correct")});
    let recovered = success(run(local.path(), "recover-snapshot", &recovery));
    assert_eq!(
        recovered["experience"]["bundle_references"],
        json!([first.reference])
    );
    assert_eq!(
        recovered["experience"]["revisions"][3]["bundles_before"],
        json!([second.reference])
    );
    assert_eq!(
        recovered["experience"]["revisions"][3]["bundles_after"],
        json!([first.reference])
    );
    let mut current = recovered.clone();
    for index in 0..10 {
        current = success(run(
            local.path(),
            "lifecycle",
            &json!({"request_id": format!("cycle-{index}"),
            "experience_id": id, "expected_state": current["state_token"],
            "target": if index % 2 == 0 { "deprecated" } else { "active" }, "revision": context("Explicit maintenance")}),
        ));
    }
    let history = success(run(local.path(), "history", &json!({"experience_id": id})));
    assert_eq!(history["revisions"].as_array().unwrap().len(), 8);
    assert_eq!(history["stable_snapshots"].as_array().unwrap().len(), 2);
    for command in ["snapshot", "revision"] {
        let failed = run(
            local.path(),
            command,
            &json!({"experience_id": id, "revision_id": snapshot_id}),
        );
        assert_eq!(failed.status.code(), Some(3));
    }
    let replay = success(run(local.path(), "recover-snapshot", &recovery));
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["experience"], recovered["experience"]);
    let mut expired = recovery.clone();
    expired["request_id"] = json!("new-recovery");
    expired["expected_state"] = current["state_token"].clone();
    let failed = run(local.path(), "recover-snapshot", &expired);
    assert_eq!(failed.status.code(), Some(3));
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read_retrieval_trace(trace_id).unwrap().unwrap(),
        trace
    );
    assert_eq!(
        serde_json::to_value(reopened.read(experience_id).unwrap().unwrap()).unwrap(),
        current["experience"]
    );
}
