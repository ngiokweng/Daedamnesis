use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use daedamnesis::{BundleReference, Workspace};
use serde_json::{Value, json};

fn draft(version: &str) -> Value {
    json!({"name":"Import inspection", "version":version,
        "usage_contract":{"instructions":"Run inspect.py externally with INPUT; read JSON output."},
        "environment":[{"name":"Python", "requirement":">=3.12"}],
        "compatibility":{"platform":"linux"}})
}

fn start(path: &Path, operation: &str, input: &Value) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(["bundle", operation])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child
}

fn call(path: &Path, operation: &str, input: &Value) -> Output {
    let mut child = start(path, operation, input);
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn success(path: &Path, operation: &str, input: &Value) -> Value {
    let output = call(path, operation, input);
    assert!(output.status.success(), "{}", response(&output));
    response(&output)["result"].clone()
}

#[test]
fn publishes_independent_immutable_versions_and_reads_persisted_external_metadata() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let first = success(local.path(), "create", &draft("1.0"))["bundle"].clone();
    assert_eq!(
        first["usage_contract"]["instructions"],
        "Run inspect.py externally with INPUT; read JSON output."
    );
    assert_eq!(first["environment"][0]["requirement"], ">=3.12");
    assert_eq!(first["compatibility"]["platform"], "linux");
    let mut second = draft("2.0");
    second["id"] = first["reference"]["id"].clone();
    second["usage_contract"]["instructions"] = json!("Run inspect-v2.py externally.");
    let published = success(local.path(), "publish", &second);
    assert_eq!(
        published["bundle"]["reference"]["id"],
        first["reference"]["id"]
    );
    let reference: BundleReference = serde_json::from_value(first["reference"].clone()).unwrap();
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        serde_json::to_value(reopened.read_bundle(&reference).unwrap().unwrap()).unwrap(),
        first
    );
    assert_eq!(
        success(local.path(), "read", &first["reference"])["bundle"],
        first
    );
    let mut overwrite = second;
    overwrite["usage_contract"]["instructions"] = json!("Changed");
    let rejected = call(local.path(), "publish", &overwrite);
    assert_eq!(rejected.status.code(), Some(7), "{}", response(&rejected));
    assert_eq!(response(&rejected)["error"]["code"], "already_exists");
}

#[test]
fn rejects_invalid_metadata_without_publication_and_discovers_accepted_inputs() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    for (field, invalid) in [
        ("version", json!("../escape")),
        ("name", json!(" ")),
        ("usage_contract", json!({"instructions":"\n"})),
        ("environment", json!([{"name":"Python", "requirement":""}])),
        ("compatibility", json!({"platform":"plan9"})),
        ("unexpected", json!(true)),
        ("request_id", json!(" ")),
    ] {
        let mut input = draft("invalid");
        input[field] = invalid;
        let output = call(local.path(), "create", &input);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{field}: {}",
            response(&output)
        );
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
    }
    let archive: Value =
        serde_json::from_slice(&Workspace::open(local.path()).unwrap().export().unwrap()).unwrap();
    assert_eq!(archive["bundles"], json!([]));
    let output = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(local.path())
        .arg("help")
        .arg("--json")
        .output()
        .unwrap();
    let help = response(&output);
    assert!(
        help["result"]["bundles"]["commands"]
            .as_array()
            .unwrap()
            .contains(&json!("bundle publish"))
    );
    assert!(
        help["result"]["bundles"]["validation"]
            .as_str()
            .unwrap()
            .contains("128")
    );
}

#[test]
fn identified_create_publish_delete_replay_original_results_after_later_mutations() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let mut creation = draft("1.0");
    creation["request_id"] = json!("create");
    let first = success(local.path(), "create", &creation);
    assert_eq!(first["replayed"], false);
    let mut publication = draft("2.0");
    publication["id"] = first["bundle"]["reference"]["id"].clone();
    publication["request_id"] = json!("publish");
    let published = success(local.path(), "publish", &publication);
    let mut deletion = published["bundle"]["reference"].clone();
    deletion["request_id"] = json!("delete");
    let removed = success(local.path(), "delete", &deletion);
    assert_eq!(removed["deletion"]["status"], "deleted");
    let repeated = success(local.path(), "delete", &deletion);
    assert_eq!(repeated["deletion"], removed["deletion"]);
    assert_eq!(repeated["replayed"], true);
    let original_publication = success(local.path(), "publish", &publication);
    assert_eq!(original_publication["bundle"], published["bundle"]);
    assert_eq!(original_publication["replayed"], true);
    assert_eq!(
        call(local.path(), "read", &published["bundle"]["reference"])
            .status
            .code(),
        Some(3)
    );
    let mut republish = publication.clone();
    republish["request_id"] = json!("republish");
    republish["name"] = json!("New metadata after explicit deletion");
    let republished = success(local.path(), "publish", &republish);
    success(local.path(), "delete", &deletion);
    assert_eq!(
        success(local.path(), "read", &republished["bundle"]["reference"])["bundle"],
        republished["bundle"]
    );
    assert_eq!(
        success(local.path(), "create", &creation)["bundle"],
        first["bundle"]
    );
    let mut different = creation.clone();
    different["name"] = json!("Different payload");
    for (operation, input) in [("create", different), ("publish", creation.clone())] {
        let output = if operation == "publish" {
            let mut input = input;
            input["id"] = first["bundle"]["reference"]["id"].clone();
            call(local.path(), operation, &input)
        } else {
            call(local.path(), operation, &input)
        };
        assert_eq!(output.status.code(), Some(5), "{}", response(&output));
    }
    let mut remove_first = first["bundle"]["reference"].clone();
    remove_first["request_id"] = json!("remove-first");
    success(local.path(), "delete", &remove_first);
    assert_eq!(
        success(local.path(), "create", &creation)["bundle"],
        first["bundle"]
    );
    assert_eq!(
        call(local.path(), "read", &first["bundle"]["reference"])
            .status
            .code(),
        Some(3)
    );
}

#[test]
fn empty_identity_survives_deletion_and_case_distinct_exact_versions_remain_independent() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let first = success(local.path(), "create", &draft("Case"));
    success(local.path(), "delete", &first["bundle"]["reference"]);
    let mut input = draft("case");
    input["id"] = first["bundle"]["reference"]["id"].clone();
    let lower = success(local.path(), "publish", &input);
    input["version"] = json!("Case");
    let upper = success(local.path(), "publish", &input);
    assert_eq!(
        success(local.path(), "read", &lower["bundle"]["reference"])["bundle"]["reference"]["version"],
        "case"
    );
    success(local.path(), "delete", &upper["bundle"]["reference"]);
    assert_eq!(
        success(local.path(), "read", &lower["bundle"]["reference"])["bundle"],
        lower["bundle"]
    );
}

#[test]
fn guarded_deletion_preserves_current_history_feedback_and_trace_references() {
    use daedamnesis::{
        Applicability, ExperienceDraft, FeedbackCategory, FeedbackDraft, FeedbackOutcome,
        MAX_REVISION_RECORDS, RetrievalQuery, Review, RevisionContext,
    };
    for evidence in ["history", "feedback", "trace", "excluded-trace"] {
        let local = tempfile::tempdir().unwrap();
        let workspace = Workspace::initialize(local.path()).unwrap();
        let created = success(local.path(), "create", &draft("1.0"));
        let reference: BundleReference =
            serde_json::from_value(created["bundle"]["reference"].clone()).unwrap();
        let experience = workspace
            .admit(
                ExperienceDraft {
                    title: "Import inspection".into(),
                    content: "Inspect the import table".into(),
                    applicability: Applicability::default(),
                    tags: vec![],
                },
                Review::Human,
            )
            .unwrap();
        workspace
            .set_bundle_references(experience.id, vec![reference.clone()])
            .unwrap();
        let mut deletion = created["bundle"]["reference"].clone();
        deletion["request_id"] = json!("guarded-original");
        let protected = success(local.path(), "delete", &deletion);
        assert_eq!(
            protected["deletion"],
            json!({"status":"referenced", "experience_ids":[experience.id]})
        );
        if evidence == "feedback" {
            workspace
                .submit_feedback(FeedbackDraft {
                    experience_id: experience.id,
                    analysis_context: "Linux ELF".into(),
                    outcome: FeedbackOutcome::Unhelpful,
                    initial_category: FeedbackCategory::BundleError,
                    observation: "External inspection failed".into(),
                    trace_id: None,
                    external_result: None,
                })
                .unwrap();
        } else if evidence == "trace" || evidence == "excluded-trace" {
            let facets = if evidence == "excluded-trace" {
                daedamnesis::CoreFacets {
                    platform: Some(daedamnesis::Platform::Windows),
                    ..Default::default()
                }
            } else {
                Default::default()
            };
            let trace = workspace
                .retrieve(RetrievalQuery {
                    facets,
                    max_results: 1,
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(trace.results.is_empty(), evidence == "excluded-trace");
        }
        workspace
            .set_bundle_references(experience.id, vec![])
            .unwrap();
        let retained = success(local.path(), "delete", &created["bundle"]["reference"]);
        assert_eq!(retained["deletion"]["status"], "referenced");
        for index in 0..MAX_REVISION_RECORDS + 1 {
            workspace
                .update_content(
                    experience.id,
                    format!("Revised guidance {index}"),
                    daedamnesis::ContentChange::MeaningfulRevision(RevisionContext {
                        reason: "Clarify guidance".into(),
                        triggering_feedback: None,
                        summary: "Revise method".into(),
                    }),
                )
                .unwrap();
        }
        drop(workspace);
        let current = Workspace::open(local.path())
            .unwrap()
            .read(experience.id)
            .unwrap()
            .unwrap();
        assert!(current.bundle_references.is_empty());
        assert!(
            current
                .stable_snapshots
                .iter()
                .all(|snapshot| snapshot.bundle_references.is_empty())
        );
        assert!(current.revisions.iter().all(
            |revision| revision.bundles_before.is_empty() && revision.bundles_after.is_empty()
        ));
        let replay = success(local.path(), "delete", &deletion);
        assert_eq!(replay["deletion"], protected["deletion"]);
        assert_eq!(replay["replayed"], true);
        deletion["request_id"] = json!("new-deletion");
        let result = success(local.path(), "delete", &deletion);
        if evidence == "history" {
            assert_eq!(result["deletion"]["status"], "deleted");
            assert_eq!(
                Workspace::open(local.path())
                    .unwrap()
                    .read_bundle(&reference)
                    .unwrap(),
                None
            );
        } else {
            assert_eq!(result["deletion"], protected["deletion"], "{evidence}");
            assert!(
                Workspace::open(local.path())
                    .unwrap()
                    .read_bundle(&reference)
                    .unwrap()
                    .is_some()
            );
        }
    }
}

#[test]
fn concurrent_publications_serialize_and_identified_duplicates_publish_once() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let created = success(local.path(), "create", &draft("1.0"));
    for identified in [false, true] {
        let mut input = draft(if identified {
            "identified"
        } else {
            "contended"
        });
        input["id"] = created["bundle"]["reference"]["id"].clone();
        if identified {
            input["request_id"] = json!("concurrent-publication");
        }
        let mut children: Vec<_> = (0..6)
            .map(|_| start(local.path(), "publish", &input))
            .collect();
        // Release the JSON readers together once every independent process is waiting for EOF.
        for child in &mut children {
            drop(child.stdin.take());
        }
        let mut fresh = 0;
        let mut succeeded = 0;
        for child in children {
            let output = child.wait_with_output().unwrap();
            let response = response(&output);
            if output.status.success() {
                succeeded += 1;
                fresh += usize::from(response["result"]["replayed"] == false);
                assert_eq!(
                    response["result"]["bundle"]["reference"]["version"],
                    input["version"]
                );
            } else {
                assert!(!identified);
                assert_eq!(output.status.code(), Some(7), "{response}");
            }
        }
        assert_eq!(fresh, 1);
        assert_eq!(succeeded, if identified { 6 } else { 1 });
        assert_eq!(
            success(
                local.path(),
                "read",
                &json!({"id":input["id"], "version":input["version"]})
            )["bundle"]["name"],
            "Import inspection"
        );
    }
    let mut children = Vec::new();
    for version in ["parallel-a", "parallel-b", "parallel-c"] {
        let mut input = draft(version);
        input["id"] = created["bundle"]["reference"]["id"].clone();
        input["request_id"] = json!(version);
        children.push(start(local.path(), "publish", &input));
    }
    for child in &mut children {
        drop(child.stdin.take());
    }
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", response(&output));
    }
    for version in ["parallel-a", "parallel-b", "parallel-c"] {
        assert_eq!(
            success(
                local.path(),
                "read",
                &json!({"id":created["bundle"]["reference"]["id"], "version":version})
            )["bundle"]["reference"]["version"],
            version
        );
    }
}

#[test]
fn killed_create_after_commit_replays_the_original_identity_without_a_second_bundle() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let mut input = draft("lost-response");
    input["request_id"] = json!("recover-create");
    // A response larger than the stdout pipe blocks delivery after the mutation commits.
    input["usage_contract"]["instructions"] = json!("Inspect imports externally. ".repeat(32_768));
    let mut child = start(local.path(), "create", &input);
    drop(child.stdin.take());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let committed = loop {
        let workspace = Workspace::open(local.path()).unwrap();
        let archive: Value = serde_json::from_slice(&workspace.export().unwrap()).unwrap();
        if let Some(bundle) = archive["bundles"].as_array().unwrap().first() {
            break bundle.clone();
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Bundle creation did not commit before response delivery");
        }
        std::thread::yield_now();
    };
    assert!(
        child.try_wait().unwrap().is_none(),
        "response must still be blocked"
    );
    child.kill().unwrap();
    child.wait().unwrap();
    let retry = success(local.path(), "create", &input);
    assert_eq!(retry["replayed"], true);
    assert_eq!(retry["bundle"], committed);
    let archive: Value =
        serde_json::from_slice(&Workspace::open(local.path()).unwrap().export().unwrap()).unwrap();
    assert_eq!(archive["bundles"], json!([committed]));
}
