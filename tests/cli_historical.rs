use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use daedamnesis::Workspace;
use serde_json::{Value, json};

fn call(path: &Path, arguments: &[&str], input: Option<&Value>) -> Output {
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
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn success(path: &Path, arguments: &[&str], input: Option<&Value>) -> Value {
    let output = call(path, arguments, input);
    let response = response(&output);
    assert!(output.status.success(), "{response}");
    response["result"].clone()
}

#[test]
fn full_read_preserves_original_result_and_discloses_revision_and_retirement_after_reopening() {
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], None);
    let admitted = success(
        local.path(),
        &["admit"],
        Some(&json!({
            "title": "Import inspection", "content":"Inspect imports before tracing library calls.",
            "applicability":{"facets":{},"conditions":[]}, "tags":["imports"], "review":"human"
        })),
    );
    let id = admitted["experience"]["id"].as_str().unwrap();
    let summaries = success(
        local.path(),
        &["retrieve"],
        Some(&json!({"keywords":["imports"]})),
    );
    let request = json!({"trace_id":summaries["trace_id"], "experience_id":id});
    let captured_trace = Workspace::open(local.path())
        .unwrap()
        .read_retrieval_trace(serde_json::from_value(request["trace_id"].clone()).unwrap())
        .unwrap()
        .unwrap();
    let original = success(local.path(), &["full-read"], Some(&request));
    assert_eq!(original["result"]["experience"], admitted["experience"]);
    assert_eq!(
        original["current"],
        json!({"changed_since_retrieval":false,"lifecycle":"active"})
    );
    for index in 0..4 {
        let current = success(local.path(), &["read", id], None);
        success(
            local.path(),
            &["update-content"],
            Some(&json!({
                "request_id":format!("revision-{index}"), "experience_id":id,
                "expected_state":current["state_token"], "content":format!("Corrected import guidance {index}"),
                "change":{"meaningful_revision":{"reason":"Correct method", "summary":"Revise guidance", "triggering_feedback":null}}
            })),
        );
    }
    let revised = success(local.path(), &["full-read"], Some(&request));
    assert_eq!(revised["result"], original["result"]);
    assert_eq!(
        revised["current"],
        json!({"changed_since_retrieval":true,"lifecycle":"active"})
    );
    let current = success(local.path(), &["read", id], None);
    success(
        local.path(),
        &["lifecycle"],
        Some(&json!({
            "request_id":"retire", "experience_id":id, "expected_state":current["state_token"],
            "target":"retired", "revision":{"reason":"Superseded method", "summary":"Retire guidance", "triggering_feedback":null}
        })),
    );
    let retired = success(local.path(), &["full-read"], Some(&request));
    assert_eq!(retired["result"], original["result"]);
    assert_eq!(
        retired["current"],
        json!({"changed_since_retrieval":true,"lifecycle":"retired"})
    );
    let current = success(local.path(), &["read", id], None);
    assert_eq!(
        current["experience"]["content"],
        "Corrected import guidance 3"
    );
    assert_eq!(current["experience"]["lifecycle"], "retired");
    let reopened = Workspace::open(local.path()).unwrap();
    let trace = reopened
        .read_retrieval_trace(serde_json::from_value(request["trace_id"].clone()).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(&trace.results[0]).unwrap(),
        original["result"]
    );
    assert_eq!(trace, captured_trace);
    assert!(
        reopened
            .inspect_history(serde_json::from_value(json!(id)).unwrap())
            .unwrap()
            .stable_snapshots
            .iter()
            .all(|snapshot| snapshot.content != "Inspect imports before tracing library calls.")
    );
}

#[test]
fn historical_read_keeps_exact_bundle_metadata_after_repinning_and_new_publication() {
    use daedamnesis::{BundleReference, RetrievedExperienceRead};
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], None);
    let admitted = success(
        local.path(),
        &["admit"],
        Some(&json!({
            "title": "Import inspection", "content":"Inspect imports using the external script.", "applicability":{"facets":{},"conditions":[]},
            "tags":[], "review":"human"
        })),
    );
    let id = admitted["experience"]["id"].as_str().unwrap();
    let bundle = success(local.path(), &["bundle", "create"], Some(&json!({
        "name":"Import inspection", "version":"1.0", "usage_contract":{"instructions":"Fetch https://example.com/inspect-1.0.py and run externally with INPUT; read JSON output."},
        "environment":[{"name":"Python", "requirement":">=3.12"}], "compatibility":{"platform":"linux"}
    })))["bundle"].clone();
    let experience_id = serde_json::from_value(json!(id)).unwrap();
    let reference: BundleReference = serde_json::from_value(bundle["reference"].clone()).unwrap();
    Workspace::open(local.path())
        .unwrap()
        .set_bundle_references(experience_id, vec![reference])
        .unwrap();
    let summaries = success(
        local.path(),
        &["retrieve"],
        Some(&json!({"keywords":["imports"], "facets":{"platform":"linux"}})),
    );
    let request = json!({"trace_id":summaries["trace_id"], "experience_id":id});
    let original = success(local.path(), &["full-read"], Some(&request));
    assert_eq!(original["result"]["bundles"], json!([bundle]));
    assert_eq!(
        original["result"]["experience"]["bundle_references"],
        json!([bundle["reference"]])
    );
    assert_eq!(original["current"]["changed_since_retrieval"], false);
    let newer = success(local.path(), &["bundle", "publish"], Some(&json!({
        "id":bundle["reference"]["id"], "name":"Import inspection", "version":"2.0",
        "usage_contract":{"instructions":"Run inspect-v2.py externally."}, "environment":[], "compatibility":{}
    })))["bundle"].clone();
    let reopened = Workspace::open(local.path()).unwrap();
    reopened
        .set_bundle_references(
            experience_id,
            vec![serde_json::from_value(newer["reference"].clone()).unwrap()],
        )
        .unwrap();
    let preserved = success(local.path(), &["full-read"], Some(&request));
    assert_eq!(preserved["result"], original["result"]);
    assert_eq!(preserved["current"]["changed_since_retrieval"], true);
    let trace_id = serde_json::from_value(request["trace_id"].clone()).unwrap();
    match Workspace::open(local.path())
        .unwrap()
        .read_retrieved(trace_id, experience_id)
        .unwrap()
    {
        RetrievedExperienceRead::Found(captured) => {
            assert_eq!(captured.result.bundles[0].reference.version, "1.0");
            assert_eq!(serde_json::to_value(captured).unwrap(), preserved);
        }
        other => panic!("expected original result: {other:?}"),
    }
    let current = success(local.path(), &["read", id], None);
    assert_eq!(
        current["experience"]["bundle_references"],
        json!([newer["reference"]])
    );
    let help = success(local.path(), &["help", "--json"], None);
    assert_eq!(
        help["historical_reads"]["input"]["trace_id"],
        "Retrieval Trace UUID from retrieve"
    );
    assert!(
        help["historical_reads"]["description"]
            .as_str()
            .unwrap()
            .contains("actual Bundle packages and execution remain external")
    );
}

#[test]
fn absent_trace_and_experiences_outside_returned_results_have_distinct_errors() {
    use daedamnesis::{ExperienceId, RetrievalTraceId, RetrievedExperienceRead};
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], None);
    let mut ids = vec![];
    for content in [
        "Inspect imports first.",
        "Inspect imports second.",
        "Inspect unrelated crypto.",
    ] {
        ids.push(
            success(
                local.path(),
                &["admit"],
                Some(&json!({"title": "Import inspection", "content":content,
            "applicability":{"facets":{},"conditions":[]}, "tags":[], "review":"human"})),
            )["experience"]["id"]
                .clone(),
        );
    }
    let summaries = success(
        local.path(),
        &["retrieve"],
        Some(&json!({"keywords":["imports"], "max_results":1})),
    );
    let returned = &summaries["results"][0]["experience_id"];
    let mut unreturned: Vec<Value> = ids.iter().filter(|id| *id != returned).cloned().collect();
    unreturned.push(json!(ExperienceId::new_v4()));
    for id in unreturned {
        let output = call(
            local.path(),
            &["full-read"],
            Some(&json!({"trace_id":summaries["trace_id"], "experience_id":id})),
        );
        assert_eq!(output.status.code(), Some(3), "{}", response(&output));
        assert_eq!(
            response(&output)["error"]["code"],
            "experience_not_returned"
        );
    }
    let trace_id = RetrievalTraceId::new_v4();
    let request = json!({"trace_id":trace_id, "experience_id":ids[0]});
    let missing = call(local.path(), &["full-read"], Some(&request));
    assert_eq!(missing.status.code(), Some(3));
    assert_eq!(response(&missing)["error"]["code"], "trace_not_found");
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened
            .read_retrieved(trace_id, serde_json::from_value(ids[0].clone()).unwrap())
            .unwrap(),
        RetrievedExperienceRead::TraceNotFound
    );
    assert_eq!(
        reopened
            .read_retrieved(
                serde_json::from_value(summaries["trace_id"].clone()).unwrap(),
                ExperienceId::new_v4()
            )
            .unwrap(),
        RetrievedExperienceRead::ExperienceNotReturned
    );
    for invalid in [
        json!({}),
        json!({"trace_id":"invalid", "experience_id":ids[0]}),
        json!({"trace_id":summaries["trace_id"], "experience_id":ids[0], "current":true}),
    ] {
        let output = call(local.path(), &["full-read"], Some(&invalid));
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
    }
}
