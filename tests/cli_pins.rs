//! Exact Bundle pin maintenance through independent CLI processes and public Workspace reads.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use daedamnesis::Workspace;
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

fn success(path: &Path, command: &[&str], input: &Value) -> Value {
    let output = run(path, command, input);
    let response = response(&output);
    assert!(output.status.success(), "{response}");
    response["result"].clone()
}

fn admit(path: &Path) -> String {
    success(path, &["admit"], &json!({
        "title": "Import inspection", "content": "Inspect imports to identify the compiler.",
        "applicability": {"facets": {}, "conditions": []}, "tags": ["imports"], "review": "human"
    }))["experience"]["id"].as_str().unwrap().to_owned()
}

fn bundle(path: &Path, version: &str) -> Value {
    success(path, &["bundle", "create"], &json!({
        "name": "Import inspector", "version": version,
        "usage_contract": {"instructions": "Run the external import inspector with INPUT; read JSON."},
        "environment": [{"name": "Python", "requirement": ">=3.12"}], "compatibility": {"platform": "linux"}
    }))["bundle"].clone()
}

fn pin_input(path: &Path, id: &str, references: Value, request_id: &str) -> Value {
    let current = success(path, &["read", id], &Value::Null);
    json!({"request_id": request_id, "experience_id": id, "expected_state": current["state_token"],
        "references": references,
        "context": {"reason": "Use the externally reviewed tool version", "summary": "Replace exact Bundle pins", "triggering_feedback": null}})
}

#[test]
fn extraction_combines_new_metadata_with_an_existing_pin_without_discarding_it() {
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], &Value::Null);
    let existing = bundle(local.path(), "Case-1");
    let reused = success(local.path(), &["bundle", "read"], &existing["reference"]);
    let draft = json!({
        "experience": {
            "title": "Import inspection", "content": "## Problem or observation\nLocate imported APIs and their callers in an ELF binary.\n\n## Conclusion or method\nInspect the import table, then follow references to distinguish callers from wrappers.\n\n## Limitations\nDynamically resolved APIs require additional analysis.",
            "applicability": {
                "facets": {"domain": "executable", "platform": "linux", "format": "elf", "stage": "static_analysis"},
                "conditions": []
            },
            "tags": ["import-tracing"]
        },
        "bundles": [{
            "name": "ELF caller inspection", "version": "1.0.0",
            "usage_contract": {
                "instructions": "Locate the externally maintained elf-caller-inspection/1.0.0 package. Run python inspect_callers.py INPUT_ELF. Read the JSON array on stdout as import names and referencing call sites; a nonzero exit means analysis failed."
            },
            "environment": [{"name": "Python", "requirement": ">=3.12"}],
            "compatibility": {"platform": "linux", "format": "elf"}
        }],
        "bundle_references": [reused["bundle"]["reference"]]
    });
    let mut admission = draft["experience"].clone();
    admission["request_id"] = json!("extract-import-tracing-admit");
    admission["review"] = json!("human");
    let admitted = success(local.path(), &["admit"], &admission);
    let id = admitted["experience"]["id"].as_str().unwrap();
    assert_eq!(admitted["experience"]["bundle_references"], json!([]));

    let reuse = pin_input(
        local.path(),
        id,
        draft["bundle_references"].clone(),
        "extract-import-tracing-reuse",
    );
    success(local.path(), &["set-bundle-pins"], &reuse);
    let mut publication = draft["bundles"][0].clone();
    publication["request_id"] = json!("extract-caller-inspection-create");
    let created = success(local.path(), &["bundle", "create"], &publication);
    let current = success(local.path(), &["read", id], &Value::Null);
    let mut references = current["experience"]["bundle_references"]
        .as_array()
        .unwrap()
        .clone();
    references.push(created["bundle"]["reference"].clone());
    let pins = json!({
        "request_id": "extract-import-tracing-add-caller-inspection",
        "experience_id": id,
        "expected_state": current["state_token"],
        "references": references,
        "context": {
            "reason": "Add caller inspection while retaining the applicable import inspector.",
            "summary": "Associate both exact external tool versions.",
            "triggering_feedback": null
        }
    });
    success(local.path(), &["set-bundle-pins"], &pins);

    let read = success(local.path(), &["read", id], &Value::Null);
    let actual = read["experience"]["bundle_references"].as_array().unwrap();
    assert_eq!(actual.len(), 2);
    for reference in [&existing["reference"], &created["bundle"]["reference"]] {
        assert!(actual.contains(reference), "{actual:?}");
    }
    let published = success(
        local.path(),
        &["bundle", "read"],
        &created["bundle"]["reference"],
    );
    for field in ["name", "usage_contract", "environment"] {
        assert_eq!(published["bundle"][field], draft["bundles"][0][field]);
    }
    assert_eq!(published["bundle"]["compatibility"]["platform"], "linux");
    assert_eq!(published["bundle"]["compatibility"]["format"], "elf");
    assert_eq!(published["bundle"]["reference"]["version"], "1.0.0");
}

#[test]
fn explicit_pin_changes_preserve_shared_versions_and_original_retrieved_contracts() {
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], &Value::Null);
    let first = admit(local.path());
    let second = admit(local.path());
    let original = bundle(local.path(), "1.0");
    for (id, request) in [(&first, "pin-first"), (&second, "pin-second")] {
        let input = pin_input(local.path(), id, json!([original["reference"]]), request);
        let changed = success(local.path(), &["set-bundle-pins"], &input);
        assert_eq!(changed["replayed"], false);
        assert_eq!(
            changed["experience"]["bundle_references"],
            json!([original["reference"]])
        );
    }
    let query = json!({"keywords": ["imports"], "facets": {"platform": "linux"}});
    let retrieval = success(local.path(), &["retrieve"], &query);
    assert_eq!(retrieval["results"].as_array().unwrap().len(), 2);
    let read_input = json!({"trace_id": retrieval["trace_id"], "experience_id": first});
    let captured = success(local.path(), &["full-read"], &read_input);
    assert_eq!(captured["result"]["bundles"], json!([original]));
    let published = success(
        local.path(),
        &["bundle", "publish"],
        &json!({
            "id": original["reference"]["id"], "name": "Updated import inspector", "version": "2.0",
            "usage_contract": {"instructions": "Run v2 externally using --input INPUT."},
            "environment": [], "compatibility": {"platform": "linux"}
        }),
    )["bundle"]
        .clone();
    assert_eq!(
        success(local.path(), &["read", &first], &Value::Null)["experience"]["bundle_references"],
        json!([original["reference"]])
    );
    let input = pin_input(
        local.path(),
        &first,
        json!([published["reference"]]),
        "upgrade-first",
    );
    let updated = success(local.path(), &["set-bundle-pins"], &input);
    assert_ne!(updated["state_token"], input["expected_state"]);
    let revision = updated["experience"]["revisions"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(revision["kind"], "bundle_references_changed");
    assert_eq!(revision["context"], input["context"]);
    assert_eq!(revision["bundles_before"], json!([original["reference"]]));
    assert_eq!(revision["bundles_after"], json!([published["reference"]]));
    assert_eq!(
        updated["experience"]["stable_snapshots"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["bundle_references"],
        json!([original["reference"]])
    );
    let historical = success(local.path(), &["full-read"], &read_input);
    assert_eq!(historical["result"], captured["result"]);
    assert_eq!(historical["current"]["changed_since_retrieval"], true);
    let reopened = Workspace::open(local.path()).unwrap();
    let daedamnesis::RetrievedExperienceRead::Found(historical) = reopened
        .read_retrieved(
            retrieval["trace_id"].as_str().unwrap().parse().unwrap(),
            first.parse().unwrap(),
        )
        .unwrap()
    else {
        panic!("original retrieved Experience must remain readable")
    };
    assert_eq!(
        serde_json::to_value(historical.result).unwrap(),
        captured["result"]
    );
    let current_retrieval = success(local.path(), &["retrieve"], &query);
    let current_full = success(
        local.path(),
        &["full-read"],
        &json!({"trace_id": current_retrieval["trace_id"], "experience_id": first}),
    );
    assert_eq!(current_full["result"]["bundles"], json!([published]));
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        serde_json::to_value(reopened.read(second.parse().unwrap()).unwrap().unwrap()).unwrap()["bundle_references"],
        json!([original["reference"]])
    );
}

#[test]
fn unchanged_public_pin_maintenance_preserves_current_state() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let id = admit(local.path()).parse().unwrap();
    let before = workspace.read_current(id).unwrap().unwrap();
    workspace.set_bundle_references(id, vec![]).unwrap();
    assert_eq!(workspace.read_current(id).unwrap().unwrap(), before);
}

fn failure(path: &Path, command: &[&str], input: &Value, code: &str, exit: i32) {
    let output = run(path, command, input);
    assert_eq!(output.status.code(), Some(exit), "{}", response(&output));
    assert_eq!(response(&output)["error"]["code"], code);
}

#[test]
fn invalid_and_stale_pin_changes_are_atomic_and_retries_return_the_original_revision() {
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], &Value::Null);
    let id = admit(local.path());
    let first = bundle(local.path(), "1");
    let other = bundle(local.path(), "2");
    let initial = success(local.path(), &["read", &id], &Value::Null);
    let mut input = pin_input(
        local.path(),
        &id,
        json!([first["reference"], {"id": other["reference"]["id"], "version": "unpublished"}]),
        "invalid",
    );
    failure(local.path(), &["set-bundle-pins"], &input, "not_found", 3);
    assert_eq!(success(local.path(), &["read", &id], &Value::Null), initial);
    let mut invalid_context = input.clone();
    invalid_context["references"] = json!([first["reference"]]);
    invalid_context["context"]["reason"] = json!(" ");
    failure(
        local.path(),
        &["set-bundle-pins"],
        &invalid_context,
        "invalid_input",
        2,
    );
    assert_eq!(success(local.path(), &["read", &id], &Value::Null), initial);
    input["references"] = json!([first["reference"], first["reference"]]);
    let changed = success(local.path(), &["set-bundle-pins"], &input);
    assert_eq!(
        changed["experience"]["bundle_references"],
        json!([first["reference"]])
    );
    assert_eq!(
        changed["experience"]["revisions"].as_array().unwrap().len(),
        1
    );
    let mut reused = input.clone();
    reused["references"] = json!([other["reference"]]);
    failure(
        local.path(),
        &["set-bundle-pins"],
        &reused,
        "request_conflict",
        5,
    );
    reused["request_id"] = json!("stale");
    failure(
        local.path(),
        &["set-bundle-pins"],
        &reused,
        "stale_state",
        6,
    );
    let equal = pin_input(local.path(), &id, json!([first["reference"]]), "equal");
    let unchanged = success(local.path(), &["set-bundle-pins"], &equal);
    assert_eq!(unchanged["state_token"], changed["state_token"]);
    assert_eq!(unchanged["experience"], changed["experience"]);
    let replacement = pin_input(local.path(), &id, json!([other["reference"]]), "replace");
    let current = success(local.path(), &["set-bundle-pins"], &replacement);
    let replay = success(local.path(), &["set-bundle-pins"], &input);
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["experience"], changed["experience"]);
    assert_eq!(replay["state_token"], changed["state_token"]);
    assert_eq!(
        success(local.path(), &["read", &id], &Value::Null)["experience"],
        current["experience"]
    );
    let reopened = Workspace::open(local.path()).unwrap();
    let stored = reopened.read_current(id.parse().unwrap()).unwrap().unwrap();
    assert_eq!(stored.experience.revisions.len(), 2);
    assert_eq!(
        serde_json::to_value(&stored).unwrap()["state_token"],
        current["state_token"]
    );
    // The application service exposes the same precondition and retry guarantees to future adapters.
    let references = serde_json::from_value(json!([first["reference"]])).unwrap();
    let context = serde_json::from_value(input["context"].clone()).unwrap();
    let public = reopened
        .set_bundle_references_identified(
            "public",
            stored.experience.id,
            stored.state_token,
            references,
            context,
        )
        .unwrap();
    assert!(!public.replayed);
    assert_eq!(public.value.experience.revisions.len(), 3);
    let remove = pin_input(local.path(), &id, json!([]), "remove");
    assert_eq!(
        success(local.path(), &["set-bundle-pins"], &remove)["experience"]["bundle_references"],
        json!([])
    );
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read(id.parse().unwrap())
            .unwrap()
            .unwrap()
            .revisions
            .len(),
        4
    );
}

#[test]
fn bundle_compatibility_excludes_shared_pins_without_overriding_keyword_matches() {
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], &Value::Null);
    let id = admit(local.path());
    let linux = bundle(local.path(), "linux");
    let input = pin_input(local.path(), &id, json!([linux["reference"]]), "linux-pin");
    success(local.path(), &["set-bundle-pins"], &input);
    let windows = success(
        local.path(),
        &["retrieve"],
        &json!({"keywords": ["imports"], "facets": {"platform": "windows"}}),
    );
    assert_eq!(windows["results"], json!([]));
    let trace = Workspace::open(local.path())
        .unwrap()
        .read_retrieval_trace(windows["trace_id"].as_str().unwrap().parse().unwrap())
        .unwrap()
        .unwrap();
    assert!(
        serde_json::to_value(trace).unwrap()["candidates"][0]["exclusions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason.as_str().unwrap().contains("bundle"))
    );
    let linux_query = success(
        local.path(),
        &["retrieve"],
        &json!({"keywords": ["imports"], "facets": {"platform": "linux"}}),
    );
    assert_eq!(linux_query["results"][0]["experience_id"], id);
}

#[test]
fn external_feedback_uses_captured_pins_and_retries_preserve_reports_and_usage_counts() {
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], &Value::Null);
    let id = admit(local.path());
    let original = bundle(local.path(), "original");
    let replacement = bundle(local.path(), "replacement");
    let pin = pin_input(
        local.path(),
        &id,
        json!([original["reference"]]),
        "initial-pin",
    );
    success(local.path(), &["set-bundle-pins"], &pin);
    let retrieved = success(
        local.path(),
        &["retrieve"],
        &json!({"keywords": ["imports"]}),
    );
    let pin = pin_input(
        local.path(),
        &id,
        json!([replacement["reference"]]),
        "replacement-pin",
    );
    let current = success(local.path(), &["set-bundle-pins"], &pin);
    let report = json!({"request_id": "external-report", "experience_id": id,
        "analysis_context": "Inspecting imports in a Linux ELF sample", "outcome": "unhelpful",
        "initial_category": "bundle_error", "observation": "External inspection failed on this sample",
        "trace_id": retrieved["trace_id"], "external_result": {"reference": original["reference"],
        "runner": "external-python-runner", "outcome": "failed", "diagnostics": "Unexpected import record at offset 42"}});
    // A current pin is unrelated to the old retrieval's execution context.
    let mut invalid = report.clone();
    invalid["external_result"]["reference"] = replacement["reference"].clone();
    failure(
        local.path(),
        &["feedback", "submit"],
        &invalid,
        "invalid_input",
        2,
    );
    invalid = report.clone();
    invalid["trace_id"] = Value::Null;
    failure(
        local.path(),
        &["feedback", "submit"],
        &invalid,
        "invalid_input",
        2,
    );
    for field in ["runner", "diagnostics"] {
        invalid = report.clone();
        invalid["external_result"][field] = json!(" ");
        failure(
            local.path(),
            &["feedback", "submit"],
            &invalid,
            "invalid_input",
            2,
        );
    }
    let submitted = success(local.path(), &["feedback", "submit"], &report);
    assert_eq!(submitted["replayed"], false);
    assert_eq!(
        submitted["feedback"]["external_result"],
        report["external_result"]
    );
    assert_eq!(
        submitted["feedback"]["bundle_references"],
        json!([original["reference"]])
    );
    let feedback_id = submitted["feedback"]["id"].as_str().unwrap();
    success(
        local.path(),
        &["feedback", "triage", feedback_id],
        &json!({"triage": {"confirmed": {"reason": "Reproduced in external runner"}}}),
    );
    for _ in 0..3 {
        let retry = success(local.path(), &["feedback", "submit"], &report);
        assert_eq!(retry["replayed"], true);
        assert_eq!(retry["feedback"], submitted["feedback"]);
    }
    let read = success(
        local.path(),
        &["feedback", "read", feedback_id],
        &Value::Null,
    );
    assert_eq!(
        read["feedback"]["triage"],
        json!({"confirmed": {"reason": "Reproduced in external runner"}})
    );
    let mut conflicting = report.clone();
    conflicting["external_result"]["diagnostics"] = json!("different result");
    failure(
        local.path(),
        &["feedback", "submit"],
        &conflicting,
        "request_conflict",
        5,
    );
    let reopened = Workspace::open(local.path()).unwrap();
    let summary = reopened.feedback_summary(id.parse().unwrap()).unwrap();
    assert_eq!(summary.total, 1);
    assert_eq!(summary.usage.unhelpful, 1);
    assert_eq!(summary.maintenance_events, 1);
    let mut successful = report.clone();
    successful["request_id"] = json!("external-success");
    successful["trace_id"] = Value::Null;
    successful["outcome"] = json!("helpful");
    successful["external_result"]["reference"] = replacement["reference"].clone();
    successful["external_result"]["outcome"] = json!("succeeded");
    successful["external_result"]["diagnostics"] = json!("Compiler imports identified");
    let successful_result = success(local.path(), &["feedback", "submit"], &successful);
    assert_eq!(
        successful_result["feedback"]["external_result"],
        successful["external_result"]
    );
    assert_eq!(
        success(local.path(), &["feedback", "submit"], &successful)["replayed"],
        true
    );
    let summary = Workspace::open(local.path())
        .unwrap()
        .feedback_summary(id.parse().unwrap())
        .unwrap();
    assert_eq!(summary.total, 2);
    assert_eq!(summary.usage.helpful, 1);
    assert_eq!(summary.usage.unhelpful, 1);
    assert_eq!(
        serde_json::to_value(reopened.read_current(id.parse().unwrap()).unwrap().unwrap()).unwrap()
            ["experience"],
        current["experience"]
    );
    assert_eq!(
        success(local.path(), &["read", &id], &Value::Null)["state_token"],
        current["state_token"]
    );
}
