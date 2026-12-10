use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use daedamnesis::Workspace;
use serde_json::{Value, json};

fn run(path: &Path, command: &[&str], input: Value) -> Output {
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
    let value = response(&output);
    assert!(output.status.success(), "{value}");
    value["result"].clone()
}

fn fixture() -> (tempfile::TempDir, String) {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let admitted = success(run(
        local.path(),
        &["admit"],
        json!({
            "title": "Import inspection", "content": "Inspect imports through the symbol table.",
            "applicability": {"facets": {}, "conditions": []}, "tags": ["imports"], "review": "human"
        }),
    ));
    (
        local,
        admitted["experience"]["id"].as_str().unwrap().to_owned(),
    )
}

fn diagnosed(path: &Path, id: &str) -> Value {
    let submitted = success(run(
        path,
        &["feedback", "submit"],
        json!({
            "experience_id": id, "analysis_context": "Stripped ELF import analysis",
            "outcome": "unhelpful", "initial_category": "retrieval_mismatch",
            "observation": "The lookup needs a symbol table"
        }),
    ));
    let feedback_id = submitted["feedback"]["id"].as_str().unwrap();
    success(run(path, &["feedback", "triage", feedback_id], json!({
        "triage": {"reclassified": {"category": "applicability_mismatch", "reason": "Reproduced the missing symbol table boundary"}}
    })))["feedback"].clone()
}

fn context(feedback: &Value) -> Value {
    json!({"reason": "Preserve valid symbol lookup", "summary": "Require a symbol table",
        "triggering_feedback": feedback["id"]})
}

#[test]
fn diagnosed_narrowing_preserves_history_evidence_and_replays_after_source_changes() {
    let (local, id) = fixture();
    let workspace = Workspace::open(local.path()).unwrap();
    let bundle = workspace
        .create_bundle(daedamnesis::BundleDraft {
            name: "symbol inspector".into(),
            version: "1".into(),
            usage_contract: daedamnesis::UsageContract {
                instructions: "Inspect externally".into(),
            },
            environment: vec![],
            compatibility: Default::default(),
        })
        .unwrap();
    workspace
        .set_bundle_references(id.parse().unwrap(), vec![bundle.reference.clone()])
        .unwrap();
    let retrieval = success(run(
        local.path(),
        &["retrieve"],
        json!({"keywords": ["imports"]}),
    ));
    let trace_id = retrieval["trace_id"].as_str().unwrap().parse().unwrap();
    let trace = workspace.read_retrieval_trace(trace_id).unwrap().unwrap();
    let feedback = diagnosed(local.path(), &id);
    let before = success(run(local.path(), &["read", &id], Value::Null));
    let input = json!({"request_id": "narrow/1", "experience_id": id,
        "expected_state": before["state_token"],
        "applicability": {"facets": {"format": "elf"}, "conditions": ["symbol table present"]},
        "context": context(&feedback)});
    let narrowed = success(run(local.path(), &["narrow-applicability"], input.clone()));
    assert_eq!(narrowed["replayed"], false);
    assert_ne!(narrowed["state_token"], before["state_token"]);
    let experience = &narrowed["experience"];
    assert_eq!(experience["content"], before["experience"]["content"]);
    assert_eq!(
        experience["applicability"],
        json!({"facets": {"domain": null, "platform": null, "format": "elf", "toolchain": null, "stage": null}, "conditions": ["symbol table present"]})
    );
    let revision = experience["revisions"].as_array().unwrap().last().unwrap();
    let snapshot = experience["stable_snapshots"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(revision["kind"], "applicability_narrowed");
    assert_eq!(revision["context"], context(&feedback));
    assert_eq!(revision["feedback_category"], "applicability_mismatch");
    for field in ["bundles_before", "bundles_after"] {
        assert_eq!(revision[field], json!([bundle.reference]));
    }
    assert_eq!(
        snapshot["applicability"],
        before["experience"]["applicability"]
    );
    assert_eq!(snapshot["bundle_references"], json!([bundle.reference]));
    assert_eq!(
        success(run(
            local.path(),
            &["retrieve"],
            json!({"keywords": ["imports"]})
        ))["results"],
        json!([])
    );
    let matching = success(run(
        local.path(),
        &["retrieve"],
        json!({"keywords": ["imports"], "facets": {"format": "elf"}, "context": ["symbol table present"]}),
    ));
    assert_eq!(matching["results"][0]["experience_id"], id);
    let later = success(run(
        local.path(),
        &["update-content"],
        json!({"request_id": "later/1", "experience_id": id,
        "expected_state": narrowed["state_token"], "change":"textual_correction", "content": "Inspect the named imports through the symbol table."}),
    ));
    let retry = success(run(local.path(), &["narrow-applicability"], input.clone()));
    assert_eq!(retry["experience"], narrowed["experience"]);
    assert_eq!(retry["state_token"], narrowed["state_token"]);
    assert_eq!(retry["replayed"], true);
    let mut stale = input;
    stale["request_id"] = json!("new-stale-request");
    let rejected = run(local.path(), &["narrow-applicability"], stale);
    assert_eq!(rejected.status.code(), Some(6), "{}", response(&rejected));
    assert_eq!(response(&rejected)["error"]["code"], "stale_state");
    assert_eq!(
        success(run(local.path(), &["read", &id], Value::Null))["experience"],
        later["experience"]
    );
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read_retrieval_trace(trace_id).unwrap().unwrap(),
        trace
    );
    assert_eq!(
        serde_json::to_value(
            reopened
                .read_feedback(feedback["id"].as_str().unwrap().parse().unwrap())
                .unwrap()
                .unwrap()
        )
        .unwrap(),
        feedback
    );
}

#[test]
fn reviewed_distinct_split_has_source_provenance_and_concurrent_retries_create_one_experience() {
    let (local, id) = fixture();
    let workspace = Workspace::open(local.path()).unwrap();
    let bundle = workspace
        .create_bundle(daedamnesis::BundleDraft {
            name: "source inspector".into(),
            version: "exact-1".into(),
            usage_contract: daedamnesis::UsageContract {
                instructions: "Run externally".into(),
            },
            environment: vec![],
            compatibility: Default::default(),
        })
        .unwrap();
    workspace
        .set_bundle_references(id.parse().unwrap(), vec![bundle.reference.clone()])
        .unwrap();
    let retrieval = success(run(
        local.path(),
        &["retrieve"],
        json!({"keywords": ["imports"]}),
    ));
    let trace_id = retrieval["trace_id"].as_str().unwrap().parse().unwrap();
    let trace = workspace.read_retrieval_trace(trace_id).unwrap().unwrap();
    let feedback = diagnosed(local.path(), &id);
    let before = success(run(local.path(), &["read", &id], Value::Null));
    let input = json!({"request_id": "split/1", "source_experience_id": id,
        "expected_state": before["state_token"], "title": "Import inspection", "content": "Recover relocation targets in stripped images.",
        "applicability": {"facets": {"format": "elf"}, "conditions": []}, "tags": ["relocations"],
        "review": {"trusted_automation": {"pipeline": "reviewed-relocations"}},
        "distinct_knowledge": "Relocation recovery works without the source method's symbol names",
        "context": context(&feedback)});
    let outputs = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| run(local.path(), &["split-experience"], input.clone())))
            .collect();
        handles
            .into_iter()
            .map(|handle| success(handle.join().unwrap()))
            .collect::<Vec<_>>()
    });
    assert_eq!(
        outputs
            .iter()
            .filter(|value| value["replayed"] == false)
            .count(),
        1
    );
    let split = outputs[0]["experience"].clone();
    for output in &outputs {
        assert_eq!(output["experience"], split);
    }
    assert_ne!(split["id"], id);
    assert_eq!(split["review_source"], input["review"]);
    assert_eq!(split["bundle_references"], json!([]));
    assert_eq!(split["revisions"], json!([]));
    assert_eq!(split["stable_snapshots"], json!([]));
    assert_eq!(
        split["split_origin"],
        json!({"source_experience": id,
        "distinct_knowledge": input["distinct_knowledge"], "context": context(&feedback),
        "feedback_category": "applicability_mismatch"})
    );
    assert_eq!(
        success(run(local.path(), &["read", &id], Value::Null)),
        before
    );
    assert_eq!(
        success(run(
            local.path(),
            &["read", split["id"].as_str().unwrap()],
            Value::Null
        ))["experience"],
        split
    );
    let retrieved = success(run(
        local.path(),
        &["retrieve"],
        json!({"keywords": ["relocations"]}),
    ));
    assert_eq!(retrieved["results"].as_array().unwrap().len(), 1);
    assert_eq!(retrieved["results"][0]["experience_id"], split["id"]);
    let later = success(run(
        local.path(),
        &["update-content"],
        json!({"request_id": "source/later", "experience_id": id,
        "expected_state": before["state_token"], "change":"textual_correction", "content": "Inspect named imports in the symbol table."}),
    ));
    let later_feedback = success(run(
        local.path(),
        &["feedback", "triage", feedback["id"].as_str().unwrap()],
        json!({
            "triage": {"unresolved": {"reason": "The original target is unavailable"}}
        }),
    ));
    let retry = success(run(local.path(), &["split-experience"], input.clone()));
    assert_eq!(retry["replayed"], true);
    assert_eq!(retry["experience"], split);
    let mut stale = input.clone();
    stale["request_id"] = json!("split/stale");
    let rejected = run(local.path(), &["split-experience"], stale);
    assert_eq!(rejected.status.code(), Some(6), "{}", response(&rejected));
    let mut conflicting = input;
    conflicting["distinct_knowledge"] = json!("Changed rationale");
    let rejected = run(local.path(), &["split-experience"], conflicting);
    assert_eq!(rejected.status.code(), Some(5), "{}", response(&rejected));
    assert_eq!(response(&rejected)["error"]["code"], "request_conflict");
    let all = success(run(local.path(), &["retrieve"], json!({"keywords": []})));
    assert_eq!(all["results"].as_array().unwrap().len(), 2);
    assert_eq!(
        success(run(local.path(), &["read", &id], Value::Null))["experience"],
        later["experience"]
    );
    assert_eq!(
        success(run(
            local.path(),
            &["feedback", "read", feedback["id"].as_str().unwrap()],
            Value::Null
        )),
        json!({"feedback": later_feedback["feedback"]})
    );
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read_retrieval_trace(trace_id).unwrap().unwrap(),
        trace
    );
    assert_eq!(
        reopened.read_bundle(&bundle.reference).unwrap(),
        Some(bundle)
    );
}

fn failure(output: Output, exit: i32, code: &str) {
    let value = response(&output);
    assert_eq!(output.status.code(), Some(exit), "{value}");
    assert_eq!(value["error"]["code"], code, "{value}");
}

#[test]
fn invalid_narrowing_evidence_and_broadening_leave_current_state_and_retrieval_intact() {
    let (local, id) = fixture();
    let feedback = diagnosed(local.path(), &id);
    let before = success(run(local.path(), &["read", &id], Value::Null));
    let first = success(run(
        local.path(),
        &["narrow-applicability"],
        json!({
            "request_id": "first-boundary", "experience_id": id, "expected_state": before["state_token"],
            "applicability": {"facets": {"format": "elf"}, "conditions": ["symbol table present"]}, "context": context(&feedback)
        }),
    ));
    let current = success(run(local.path(), &["read", &id], Value::Null));
    assert_eq!(current["experience"], first["experience"]);
    let input = json!({"request_id": "rejected-narrow", "experience_id": id, "expected_state": current["state_token"],
        "applicability": {"facets": {"format": "elf", "platform": "linux"}, "conditions": ["symbol table present"]}, "context": context(&feedback)});
    for applicability in [
        json!({"facets": {}, "conditions": []}),
        json!({"facets": {"format": "pe"}, "conditions": ["symbol table present"]}),
        json!({"facets": {"format": "elf", "platform": "linux"}, "conditions": []}),
        json!({"facets": {"format": "elf"}, "conditions": ["symbol table present"]}),
        json!({"facets": {"format": "elf"}, "conditions": ["symbol table present", " "]}),
    ] {
        let mut invalid = input.clone();
        invalid["applicability"] = applicability;
        failure(
            run(local.path(), &["narrow-applicability"], invalid),
            2,
            "invalid_input",
        );
    }
    let unrelated = success(run(
        local.path(),
        &["admit"],
        json!({"title": "Import inspection", "content": "Separate knowledge", "applicability": {"facets": {}, "conditions": []}, "tags": [], "review": "human"}),
    ));
    let unrelated_feedback = diagnosed(
        local.path(),
        unrelated["experience"]["id"].as_str().unwrap(),
    );
    for source in [Value::Null, unrelated_feedback["id"].clone()] {
        let mut invalid = input.clone();
        invalid["context"]["triggering_feedback"] = source;
        failure(
            run(local.path(), &["narrow-applicability"], invalid),
            2,
            "invalid_input",
        );
    }
    let mut unknown = input.clone();
    unknown["context"]["triggering_feedback"] = json!(daedamnesis::FeedbackId::new_v4());
    failure(
        run(local.path(), &["narrow-applicability"], unknown),
        3,
        "not_found",
    );
    for triage in [
        json!({"unresolved": {"reason": "Insufficient evidence"}}),
        json!({"confirmed": {"reason": "The initial retrieval classification stands"}}),
        json!({"reclassified": {"category": "experience_content_error", "reason": "The conclusion was wrong"}}),
    ] {
        success(run(
            local.path(),
            &["feedback", "triage", feedback["id"].as_str().unwrap()],
            json!({"triage": triage}),
        ));
        failure(
            run(local.path(), &["narrow-applicability"], input.clone()),
            2,
            "invalid_input",
        );
    }
    assert_eq!(
        success(run(local.path(), &["read", &id], Value::Null)),
        current
    );
    assert_eq!(
        success(run(
            local.path(),
            &["retrieve"],
            json!({"keywords": ["imports"]})
        ))["results"],
        json!([])
    );
    assert_eq!(
        success(run(
            local.path(),
            &["retrieve"],
            json!({"keywords": ["imports"], "context": ["symbol table present"]})
        ))["results"][0]["experience_id"],
        id
    );
    // Rejection must not reserve the request identifier: valid reconsideration can commit it.
    success(run(
        local.path(),
        &["feedback", "triage", feedback["id"].as_str().unwrap()],
        json!({
            "triage": {"reclassified": {"category": "applicability_mismatch", "reason": "Confirmed the narrower working context"}}
        }),
    ));
    assert_eq!(
        success(run(local.path(), &["narrow-applicability"], input))["replayed"],
        false
    );
}

#[test]
fn unreviewed_copied_and_undiagnosed_splits_admit_nothing_before_valid_content_diagnosis() {
    let (local, id) = fixture();
    let feedback = diagnosed(local.path(), &id);
    let before = success(run(local.path(), &["read", &id], Value::Null));
    let input = json!({"request_id": "split-after-rejection", "source_experience_id": id,
        "expected_state": before["state_token"], "title": "Import inspection", "content": "Recover stripped relocations.",
        "applicability": {"facets": {}, "conditions": []}, "tags": ["relocations"], "review": "human",
        "distinct_knowledge": "Recover relocation targets without symbol lookup", "context": context(&feedback)});
    for (field, value) in [
        ("review", json!("unreviewed")),
        ("review", json!({"trusted_automation": {"pipeline": " "}})),
        ("distinct_knowledge", json!(" ")),
        ("distinct_knowledge", json!("x".repeat(1025))),
        (
            "content",
            json!("Inspect  imports\nthrough the symbol table."),
        ),
        ("content", json!(" ")),
        ("title", json!(" \t")),
        ("tags", json!(["bad tag"])),
        ("request_id", json!(" ")),
        ("unexpected", json!(true)),
    ] {
        let mut invalid = input.clone();
        invalid[field] = value;
        failure(
            run(local.path(), &["split-experience"], invalid),
            2,
            "invalid_input",
        );
    }
    for triggering_feedback in [Value::Null, json!(daedamnesis::FeedbackId::new_v4())] {
        let mut invalid = input.clone();
        invalid["context"]["triggering_feedback"] = triggering_feedback.clone();
        failure(
            run(local.path(), &["split-experience"], invalid),
            if triggering_feedback.is_null() { 2 } else { 3 },
            if triggering_feedback.is_null() {
                "invalid_input"
            } else {
                "not_found"
            },
        );
    }
    let reported = success(run(local.path(), &["feedback", "submit"], json!({
        "experience_id": id, "analysis_context": "ELF relocation analysis", "outcome": "unhelpful",
        "initial_category": "experience_content_error", "observation": "A separate method is needed"
    })))["feedback"].clone();
    let mut undiagnosed = input.clone();
    undiagnosed["context"]["triggering_feedback"] = reported["id"].clone();
    failure(
        run(local.path(), &["split-experience"], undiagnosed.clone()),
        2,
        "invalid_input",
    );
    success(run(
        local.path(),
        &["feedback", "triage", feedback["id"].as_str().unwrap()],
        json!({
            "triage": {"confirmed": {"reason": "The original retrieval diagnosis stands"}}
        }),
    ));
    failure(
        run(local.path(), &["split-experience"], input),
        2,
        "invalid_input",
    );
    assert_eq!(
        success(run(local.path(), &["read", &id], Value::Null)),
        before
    );
    let all = success(run(local.path(), &["retrieve"], json!({})));
    assert_eq!(all["results"].as_array().unwrap().len(), 1);
    assert_eq!(
        success(run(
            local.path(),
            &["retrieve"],
            json!({"keywords": ["relocations"]})
        ))["results"],
        json!([])
    );
    success(run(
        local.path(),
        &["feedback", "triage", reported["id"].as_str().unwrap()],
        json!({
            "triage": {"confirmed": {"reason": "Reviewed a distinct working relocation method"}}
        }),
    ));
    let split = success(run(local.path(), &["split-experience"], undiagnosed));
    assert_eq!(split["replayed"], false);
    assert_eq!(
        split["experience"]["split_origin"]["feedback_category"],
        "experience_content_error"
    );
}

#[test]
fn help_describes_maintenance_evidence_review_preconditions_and_replay() {
    let local = tempfile::tempdir().unwrap();
    let help = success(run(local.path(), &["help", "--json"], Value::Null));
    for usage in ["narrow-applicability", "split-experience"] {
        let command = help["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["usage"] == usage)
            .unwrap();
        for field in ["request_id", "expected_state", "context"] {
            assert!(!command["input"][field].is_null(), "{command}");
        }
    }
    for (policy, details) in [
        (
            "applicability_maintenance",
            vec![
                "strict narrowing",
                "applicability_mismatch",
                "stale_state",
                "request_conflict",
                "1024",
            ],
        ),
        (
            "reviewed_splitting",
            vec![
                "experience_content_error",
                "unreviewed",
                "split_origin",
                "Bundle pins",
                "expected_state",
                "retries",
            ],
        ),
    ] {
        for detail in details {
            assert!(
                help[policy].as_str().unwrap().contains(detail),
                "missing {detail}: {}",
                help[policy]
            );
        }
    }
}
