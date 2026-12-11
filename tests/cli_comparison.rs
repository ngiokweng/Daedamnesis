//! Supplied extraction policy decisions executed through the public JSON CLI.
//! These fixtures choose the relationship; the CLI does not classify knowledge.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn run(path: &Path, arguments: &[&str], input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("DAEDAMNESIS_WORKSPACE")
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

fn success(path: &Path, arguments: &[&str], input: &Value) -> Value {
    let output = run(path, arguments, input);
    let body = response(&output);
    assert!(output.status.success(), "{body}");
    assert_eq!(body["ok"], true);
    body["result"].clone()
}

fn failure(path: &Path, arguments: &[&str], input: &Value, exit: i32, code: &str) {
    let output = run(path, arguments, input);
    let body = response(&output);
    assert_eq!(output.status.code(), Some(exit), "{body}");
    assert_eq!(body["ok"], false);
    assert_eq!(body["error"]["code"], code);
}

fn workspace() -> tempfile::TempDir {
    let local = tempfile::tempdir().unwrap();
    success(local.path(), &["init"], &Value::Null);
    local
}

fn draft(method: &str) -> Value {
    json!({
        "title": "Import inspection", "content": format!("## Problem or observation\nTrace a PE import call.\n\n## Conclusion or method\n{method}\n\n## Limitations\nRequires an available import table; dynamically resolved APIs need separate analysis."),
        "applicability": {
            "facets": {"platform": "windows", "format": "pe", "stage": "static_analysis"},
            "conditions": ["import_table_present"]
        },
        "tags": ["import-tracing"]
    })
}

fn admission(draft: &Value, request: &str) -> Value {
    let mut input = draft.clone();
    input["request_id"] = json!(request);
    input["review"] = json!("human");
    input
}

fn admit(path: &Path, draft: &Value, request: &str) -> String {
    success(path, &["admit"], &admission(draft, request))["experience"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn read(path: &Path, id: &str) -> Value {
    success(path, &["read", id], &Value::Null)
}

fn query(keywords: &[&str]) -> Value {
    json!({"keywords": keywords, "facets": {"format": "pe"}, "tags": [],
        "context": ["import_table_present"], "max_results": 5})
}

fn full_read(path: &Path, retrieval: &Value, id: &str) -> Value {
    assert!(
        retrieval["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|candidate| candidate["experience_id"] == id)
    );
    success(
        path,
        &["full-read"],
        &json!({
            "trace_id": retrieval["trace_id"], "experience_id": id
        }),
    )
}

fn revision(reason: &str, summary: &str) -> Value {
    json!({"reason": reason, "summary": summary, "triggering_feedback": null})
}

#[test]
fn fully_covered_draft_reuses_the_full_candidate_without_admission_or_revision() {
    let local = workspace();
    let proposed = draft(
        "Follow the import entry's code references and inspect wrappers before interpreting the caller.",
    );
    let id = admit(local.path(), &proposed, "original");
    let before = read(local.path(), &id);
    let shortlist = success(local.path(), &["retrieve"], &query(&["wrappers"]));
    assert_eq!(shortlist["results"].as_array().unwrap().len(), 1);
    let captured = full_read(local.path(), &shortlist, &id);
    assert_eq!(
        captured["result"]["experience"]["content"],
        proposed["content"]
    );

    // Policy: the full candidate already contains this method and its boundary, so reuse its identity.
    let selected_id = captured["result"]["experience"]["id"].as_str().unwrap();
    assert_eq!(read(local.path(), selected_id), before);
    let after = success(local.path(), &["retrieve"], &query(&["wrappers"]));
    assert_eq!(after["results"].as_array().unwrap().len(), 1);
    assert_eq!(after["results"][0]["experience_id"], id);
    assert_eq!(
        read(local.path(), &id)["experience"]["revisions"],
        json!([])
    );
}

#[test]
fn complementary_and_corrected_content_retain_identity_and_recoverable_history() {
    for (original_method, method, reason) in [
        (
            "Follow import references to interpret the caller.",
            "Follow import references, then inspect each wrapper's arguments before interpreting the caller.",
            "Complement the method with argument inspection within the same Applicability.",
        ),
        (
            "Infer execution order from import order before interpreting the caller.",
            "Follow code references to the import entry; do not treat import order as execution order.",
            "Correct the unsupported inference from import order within the same Applicability.",
        ),
    ] {
        let local = workspace();
        let original = draft(original_method);
        let id = admit(local.path(), &original, "original");
        let shortlist = success(local.path(), &["retrieve"], &query(&["import"]));
        let captured = full_read(local.path(), &shortlist, &id);
        let current = read(local.path(), &id);

        // Policy: this improves the same reusable method without changing its Applicability or tags.
        let proposed = draft(method);
        success(
            local.path(),
            &["update-content"],
            &json!({
                "request_id": "revise-method", "experience_id": id,
                "expected_state": current["state_token"], "content": proposed["content"],
                "change": {"meaningful_revision": revision(reason, "Improve the existing import-tracing method.")}
            }),
        );
        let revised = read(local.path(), &id);
        assert_eq!(revised["experience"]["id"], id);
        assert_eq!(revised["experience"]["content"], proposed["content"]);
        assert_eq!(
            revised["experience"]["applicability"],
            current["experience"]["applicability"]
        );
        assert_eq!(revised["experience"]["tags"], current["experience"]["tags"]);
        let history = success(local.path(), &["history"], &json!({"experience_id": id}));
        assert_eq!(history["revisions"].as_array().unwrap().len(), 1);
        assert_eq!(history["revisions"][0]["context"]["reason"], reason);
        let snapshot = success(
            local.path(),
            &["snapshot"],
            &json!({
                "experience_id": id, "revision_id": history["revisions"][0]["id"]
            }),
        );
        assert_eq!(snapshot["content"], original["content"]);
        let historical = full_read(local.path(), &shortlist, &id);
        assert_eq!(historical["result"], captured["result"]);
        assert_eq!(historical["current"]["changed_since_retrieval"], true);
    }
}

#[test]
fn supersession_keeps_original_usable_through_pin_and_stale_lifecycle_failures() {
    let local = workspace();
    let published = success(local.path(), &["bundle", "create"], &json!({
        "request_id": "publish-inspector", "name": "Import thunk inspector", "version": "1.0.0",
        "usage_contract": {"instructions": "Use the external fixture package thunk-inspector/1.0.0; run inspect INPUT_PE and read JSON argument transfers; nonzero exit means failure."},
        "environment": [], "compatibility": {"format": "pe"}
    }))["bundle"].clone();
    let original_id = admit(
        local.path(),
        &draft("Infer the imported call from its name."),
        "original",
    );
    let original = read(local.path(), &original_id);
    let shortlist = success(local.path(), &["retrieve"], &query(&["imported"]));
    full_read(local.path(), &shortlist, &original_id);

    // Policy: the reviewed method supersedes name-based inference and needs this published tool.
    let replacement = draft(
        "Inspect import-thunk instructions with thunk-inspector 1.0.0 to determine argument preservation.",
    );
    let admission = admission(&replacement, "replacement");
    let admitted = success(local.path(), &["admit"], &admission);
    let replacement_id = admitted["experience"]["id"].as_str().unwrap();
    let unpinned = read(local.path(), replacement_id);
    let mut pins = json!({
        "request_id": "pins-unpublished", "experience_id": replacement_id,
        "expected_state": unpinned["state_token"],
        "references": [{"id": published["reference"]["id"], "version": "1.0.1"}],
        "context": revision("The replacement requires the import-thunk inspector.", "Pin the required tool version.")
    });
    failure(local.path(), &["set-bundle-pins"], &pins, 3, "not_found");
    assert_eq!(read(local.path(), &original_id), original);
    assert_eq!(read(local.path(), replacement_id), unpinned);

    // A lost admission response is retried identically; recovery keeps the returned replacement identity.
    let replayed_admission = success(local.path(), &["admit"], &admission);
    assert_eq!(replayed_admission["replayed"], true);
    assert_eq!(replayed_admission["experience"], admitted["experience"]);
    success(
        local.path(),
        &["update-content"],
        &json!({
            "change":"textual_correction", "request_id": "replacement-wording", "experience_id": replacement_id,
            "expected_state": unpinned["state_token"], "content": format!("{}\n", replacement["content"].as_str().unwrap())
        }),
    );
    pins["request_id"] = json!("pins-stale");
    pins["references"] = json!([published["reference"]]);
    failure(local.path(), &["set-bundle-pins"], &pins, 6, "stale_state");
    assert_eq!(read(local.path(), &original_id), original);
    let reconsidered = read(local.path(), replacement_id);
    assert_eq!(
        reconsidered["experience"]["content"],
        format!("{}\n", replacement["content"].as_str().unwrap())
    );
    assert_eq!(reconsidered["experience"]["bundle_references"], json!([]));
    pins["request_id"] = json!("pins-current");
    pins["expected_state"] = reconsidered["state_token"].clone();
    let pinned = success(local.path(), &["set-bundle-pins"], &pins);
    let usable = read(local.path(), replacement_id);
    assert_eq!(
        usable["experience"]["bundle_references"],
        json!([published["reference"]])
    );
    assert_eq!(
        success(local.path(), &["bundle", "read"], &published["reference"])["bundle"],
        published
    );
    let replayed_pins = success(local.path(), &["set-bundle-pins"], &pins);
    assert_eq!(replayed_pins["replayed"], true);
    assert_eq!(replayed_pins["experience"], pinned["experience"]);
    let mut changed_retry = pins.clone();
    changed_retry["references"] = json!([]);
    failure(
        local.path(),
        &["set-bundle-pins"],
        &changed_retry,
        5,
        "request_conflict",
    );
    assert_eq!(read(local.path(), replacement_id), usable);

    let old_read = read(local.path(), &original_id);
    let reason = format!(
        "Superseded by {replacement_id} after verifying required inspector 1.0.0 pins; retain for legacy comparison."
    );
    let mut transition = json!({
        "request_id": "supersede-stale", "experience_id": original_id,
        "expected_state": old_read["state_token"], "target": "deprecated",
        "revision": revision(&reason, "Prefer the usable replacement for new analysis.")
    });
    success(
        local.path(),
        &["update-content"],
        &json!({
            "change":"textual_correction", "request_id": "original-wording", "experience_id": original_id,
            "expected_state": old_read["state_token"], "content": format!("{}\n", original["experience"]["content"].as_str().unwrap())
        }),
    );
    failure(local.path(), &["lifecycle"], &transition, 6, "stale_state");
    let reconsidered_old = read(local.path(), &original_id);
    assert_eq!(reconsidered_old["experience"]["lifecycle"], "active");
    assert_eq!(
        reconsidered_old["experience"]["content"],
        format!("{}\n", original["experience"]["content"].as_str().unwrap())
    );
    assert_eq!(reconsidered_old["experience"]["revisions"], json!([]));
    assert_eq!(read(local.path(), replacement_id), usable);

    // The intervening edit changes wording only; reconsideration still favors the pinned replacement.
    transition["request_id"] = json!("supersede-current");
    transition["expected_state"] = reconsidered_old["state_token"].clone();
    let deprecated = success(local.path(), &["lifecycle"], &transition);
    let retained = read(local.path(), &original_id);
    assert_eq!(retained["experience"]["lifecycle"], "deprecated");
    assert_eq!(retained["experience"]["lifecycle_reason"], reason);
    assert_eq!(
        retained["experience"]["content"],
        reconsidered_old["experience"]["content"]
    );
    assert_eq!(
        retained["experience"]["revisions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        retained["experience"]["revisions"][0]["context"]["reason"],
        reason
    );
    let replayed_lifecycle = success(local.path(), &["lifecycle"], &transition);
    assert_eq!(replayed_lifecycle["replayed"], true);
    assert_eq!(replayed_lifecycle["experience"], deprecated["experience"]);
    assert_eq!(read(local.path(), &original_id), retained);
    let after = success(local.path(), &["retrieve"], &query(&["import"]));
    assert_eq!(after["results"].as_array().unwrap().len(), 2);
    assert_eq!(after["results"][0]["experience_id"], replacement_id);
    assert_eq!(after["results"][1]["experience_id"], original_id);
    assert_eq!(after["results"][1]["lifecycle"], "deprecated");
}

#[test]
fn independently_useful_methods_and_distinct_applicability_coexist_without_splitting() {
    for (method, stage) in [
        (
            "Inspect the delay-import descriptor to locate the delay-load resolver.",
            "static_analysis",
        ),
        (
            "Break on an imported API and observe its runtime arguments.",
            "dynamic_analysis",
        ),
    ] {
        let local = workspace();
        let original_id = admit(
            local.path(),
            &draft("Follow import references to find static call sites."),
            "original",
        );
        let before = read(local.path(), &original_id);
        let shortlist = success(local.path(), &["retrieve"], &query(&["import"]));
        full_read(local.path(), &shortlist, &original_id);

        // Policy: this is independently useful knowledge, including a different analysis stage when supplied.
        let mut proposed = draft(method);
        proposed["applicability"]["facets"]["stage"] = json!(stage);
        let separate_id = admit(local.path(), &proposed, "coexisting-method");
        assert_ne!(separate_id, original_id);
        assert_eq!(read(local.path(), &original_id), before);
        let separate = read(local.path(), &separate_id);
        assert_eq!(separate["experience"]["content"], proposed["content"]);
        assert_eq!(
            separate["experience"]["applicability"]["facets"]["stage"],
            stage
        );
        assert_eq!(separate["experience"]["lifecycle"], "active");
        let after = success(local.path(), &["retrieve"], &query(&["import"]));
        assert_eq!(after["results"].as_array().unwrap().len(), 2);
        for id in [&original_id, &separate_id] {
            let full = full_read(local.path(), &after, id);
            assert_eq!(full["result"]["experience"]["lifecycle"], "active");
            assert_eq!(full["result"]["conflicts"]["total"], 0);
        }
    }
}

#[test]
fn contradictory_conclusions_preserve_both_experiences_and_expose_the_declared_conflict() {
    let local = workspace();
    let original_id = admit(
        local.path(),
        &draft("The import thunk preserves the incoming argument."),
        "original",
    );
    let shortlist = success(local.path(), &["retrieve"], &query(&["thunk", "argument"]));
    full_read(local.path(), &shortlist, &original_id);

    // Policy: the conclusion contradicts the candidate under the same Applicability; neither is overwritten.
    let conflicting_id = admit(
        local.path(),
        &draft("The import thunk clears the incoming argument."),
        "contradictory-conclusion",
    );
    let left = read(local.path(), &original_id);
    let right = read(local.path(), &conflicting_id);
    assert_eq!(
        left["experience"]["applicability"],
        right["experience"]["applicability"]
    );
    let reason = "Under the same Applicability, the conclusions disagree about whether the import thunk preserves the incoming argument.";
    let declared = success(
        local.path(),
        &["declare-conflict"],
        &json!({
            "request_id": "declare-disagreement", "left": original_id, "right": conflicting_id,
            "expected_left_state": left["state_token"], "expected_right_state": right["state_token"],
            "reason": reason
        }),
    );
    assert_eq!(read(local.path(), &original_id), left);
    assert_eq!(read(local.path(), &conflicting_id), right);
    let after = success(local.path(), &["retrieve"], &query(&["thunk", "argument"]));
    assert_eq!(after["results"].as_array().unwrap().len(), 2);
    for (id, peer) in [
        (&original_id, &conflicting_id),
        (&conflicting_id, &original_id),
    ] {
        let candidate = after["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|candidate| candidate["experience_id"] == *id)
            .unwrap();
        assert_eq!(candidate["lifecycle"], "active");
        assert_eq!(candidate["conflicts"]["total"], 1);
        assert_eq!(
            candidate["conflicts"]["entries"][0]["peer"]["experience_id"],
            *peer
        );
        assert_eq!(
            candidate["conflicts"]["entries"][0]["conflict"],
            declared["conflict"]
        );
        assert_eq!(
            candidate["conflicts"]["entries"][0]["conflict"]["reason"],
            reason
        );
    }
}

#[test]
fn empty_lexical_recall_allows_reviewed_admission_even_when_equivalent_wording_was_missed() {
    let local = workspace();
    let original_id = admit(
        local.path(),
        &draft("The invocation passes its incoming pointer through unchanged."),
        "original",
    );
    let before = read(local.path(), &original_id);
    let shortlist = success(
        local.path(),
        &["retrieve"],
        &query(&["argument", "address"]),
    );
    assert_eq!(shortlist["results"], json!([]));
    assert!(shortlist["trace_id"].is_string());

    // Policy: no candidate was recalled, so ordinary reviewed Admission proceeds without a no-match report.
    // The equivalent conclusion above deliberately demonstrates the accepted possibility of missed duplicates.
    let proposed = draft("The argument retains the same address across the call.");
    let new_id = admit(local.path(), &proposed, "after-empty-recall");
    assert_ne!(new_id, original_id);
    assert_eq!(read(local.path(), &original_id), before);
    assert_eq!(
        read(local.path(), &new_id)["experience"]["content"],
        proposed["content"]
    );
    let after = success(local.path(), &["retrieve"], &query(&["import"]));
    assert_eq!(after["results"].as_array().unwrap().len(), 2);
}

#[test]
fn indeterminate_relationship_allows_reviewed_admission_with_known_applicability() {
    let local = workspace();
    let original_id = admit(
        local.path(),
        &draft(
            "The import forwarding wrapper's relationship to resolver dispatch is unestablished.",
        ),
        "original",
    );
    let shortlist = success(
        local.path(),
        &["retrieve"],
        &query(&["resolver", "wrapper"]),
    );
    let captured = full_read(local.path(), &shortlist, &original_id);
    let before = read(local.path(), &original_id);

    // Policy: full content does not establish the relationship, but the new method's own boundaries are known.
    let proposed = draft(
        "Inspect the import resolver's dispatch table to locate the destination. Its relationship to the observed forwarding wrapper remains unestablished.",
    );
    let new_id = admit(local.path(), &proposed, "indeterminate-relationship");
    let admitted = read(local.path(), &new_id);
    assert_ne!(new_id, original_id);
    assert_eq!(admitted["experience"]["content"], proposed["content"]);
    assert_eq!(
        admitted["experience"]["applicability"],
        before["experience"]["applicability"]
    );
    assert_eq!(admitted["experience"]["lifecycle"], "active");
    assert_eq!(read(local.path(), &original_id), before);
    assert_eq!(
        full_read(local.path(), &shortlist, &original_id)["result"],
        captured["result"]
    );
    let after = success(
        local.path(),
        &["retrieve"],
        &query(&["resolver", "wrapper"]),
    );
    assert_eq!(after["results"].as_array().unwrap().len(), 2);
    for candidate in after["results"].as_array().unwrap() {
        assert_eq!(candidate["lifecycle"], "active");
        assert_eq!(candidate["conflicts"]["total"], 0);
    }
}

#[test]
fn unsupported_metadata_merge_leaves_source_intact_and_can_use_separate_reviewed_admission() {
    let local = workspace();
    let original_id = admit(
        local.path(),
        &draft("Follow import references to locate call sites."),
        "original",
    );
    let shortlist = success(local.path(), &["retrieve"], &query(&["import"]));
    full_read(local.path(), &shortlist, &original_id);
    let before = read(local.path(), &original_id);
    let mut proposed = draft("Inspect the delay-import descriptor before following its resolver.");
    proposed["applicability"]["conditions"] =
        json!(["import_table_present", "delay_imports_present"]);
    proposed["tags"] = json!(["delay-imports"]);
    for field in ["applicability", "tags"] {
        let mut unsupported = json!({
            "request_id": format!("unsupported-{field}"), "experience_id": original_id,
            "expected_state": before["state_token"], "content": proposed["content"],
            "revision": revision("Add delay-import guidance.", "Include the new boundary.")
        });
        unsupported[field] = proposed[field].clone();
        failure(
            local.path(),
            &["update-content"],
            &unsupported,
            2,
            "invalid_input",
        );
        assert_eq!(read(local.path(), &original_id), before);
    }

    // Policy: retain separate useful knowledge with its own boundary; comparison is not diagnosed usage Feedback.
    let separate_id = admit(local.path(), &proposed, "separate-delay-import-method");
    let separate = read(local.path(), &separate_id);
    assert_ne!(separate_id, original_id);
    assert_eq!(separate["experience"]["content"], proposed["content"]);
    assert_eq!(
        separate["experience"]["applicability"]["conditions"],
        json!(["import_table_present", "delay_imports_present"])
    );
    assert_eq!(
        separate["experience"]["applicability"]["facets"],
        before["experience"]["applicability"]["facets"]
    );
    assert_eq!(separate["experience"]["tags"], json!(["delay-imports"]));
    assert_eq!(read(local.path(), &original_id), before);
    let mut confirmed = query(&["import"]);
    confirmed["context"] = json!(["import_table_present", "delay_imports_present"]);
    let after = success(local.path(), &["retrieve"], &confirmed);
    assert_eq!(after["results"].as_array().unwrap().len(), 2);
}
