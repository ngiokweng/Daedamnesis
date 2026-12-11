//! Feedback and triage acceptance through independent CLI processes and real workspaces.

use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use daedamnesis::{Applicability, Experience, ExperienceDraft, Review, Workspace};
use serde_json::{Value, json};

fn start(path: &Path, arguments: &[&str], input: &Value) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(arguments)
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

fn run(path: &Path, arguments: &[&str], input: Value) -> Output {
    let mut child = start(path, arguments, &input);
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn success(output: Output) -> Value {
    assert!(output.status.success(), "{}", response(&output));
    response(&output)["result"].clone()
}

fn admit(workspace: &Workspace) -> Experience {
    workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Inspect the import table before identifying the compiler.".into(),
                applicability: Applicability::default(),
                tags: vec!["imports".into()],
            },
            Review::Human,
        )
        .unwrap()
}

fn report(experience: &Experience) -> Value {
    json!({
        "experience_id": experience.id,
        "analysis_context": "Inspecting imports in a concrete PE sample",
        "outcome": "helpful",
        "initial_category": "retrieval_mismatch",
        "observation": "Import guidance identified the compiler successfully"
    })
}

#[test]
fn helpful_observation_is_durable_and_addressable_without_changing_knowledge() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let submitted = success(run(
        local.path(),
        &["feedback", "submit"],
        report(&experience),
    ));
    assert_eq!(submitted["replayed"], false);
    let feedback = &submitted["feedback"];
    assert_eq!(feedback["outcome"], "helpful");
    assert_eq!(feedback["triage"], "reported");
    assert_eq!(feedback["maintenance_event"], Value::Null);
    let id = feedback["id"].as_str().unwrap();
    let read = success(run(local.path(), &["feedback", "read", id], Value::Null));
    assert_eq!(read["feedback"], *feedback);
    let diagnostics = success(run(
        local.path(),
        &["feedback", "diagnostics", id],
        Value::Null,
    ));
    assert_eq!(diagnostics["feedback"], *feedback);
    assert_eq!(diagnostics["trace"], Value::Null);
    let reopened = Workspace::open(local.path()).unwrap();
    let summary = reopened.feedback_summary(experience.id).unwrap();
    assert_eq!(summary.total, 1);
    assert_eq!(summary.usage.helpful, 1);
    assert_eq!(summary.maintenance_events, 0);
    assert_eq!(reopened.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn missing_and_incorrect_results_keep_original_evidence_through_explicit_diagnoses() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let mut reports = Vec::new();
    for (query, outcome, decision) in [
        (
            json!({"tags": ["absent-tag"]}),
            "unhelpful",
            json!({"confirmed": {"reason": "Required tag excluded the expected import guidance"}}),
        ),
        (
            json!({"keywords": ["imports"]}),
            "irrelevant",
            json!({"reclassified": {"category": "applicability_mismatch", "reason": "The method requires an unstated target condition"}}),
        ),
        (
            json!({"keywords": ["imports"]}),
            "unhelpful",
            json!({"unresolved": {"reason": "The original target is unavailable for diagnosis"}}),
        ),
    ] {
        let retrieval = success(run(local.path(), &["retrieve"], query));
        let trace_id =
            daedamnesis::RetrievalTraceId::parse_str(retrieval["trace_id"].as_str().unwrap())
                .unwrap();
        let trace =
            serde_json::to_value(workspace.read_retrieval_trace(trace_id).unwrap().unwrap())
                .unwrap();
        if reports.is_empty() {
            assert_eq!(retrieval["results"], json!([]));
            assert_eq!(
                trace["candidates"][0]["exclusions"],
                json!(["tag:absent-tag"])
            );
        }
        let mut input = report(&experience);
        input["outcome"] = json!(outcome);
        input["trace_id"] = json!(trace_id);
        input["observation"] =
            json!("Expected guidance was missing or inappropriate for the target");
        let submitted = success(run(local.path(), &["feedback", "submit"], input));
        let id = submitted["feedback"]["id"].as_str().unwrap();
        assert_eq!(
            submitted["feedback"]["maintenance_event"]["feedback_id"],
            id
        );
        let triaged = success(run(
            local.path(),
            &["feedback", "triage", id],
            json!({"triage": decision}),
        ));
        assert_eq!(
            triaged["feedback"]["initial_category"],
            "retrieval_mismatch"
        );
        assert_eq!(triaged["feedback"]["triage"], decision);
        let mut expected = submitted["feedback"].clone();
        expected["triage"] = decision;
        assert_eq!(triaged["feedback"], expected);
        let diagnostics = success(run(
            local.path(),
            &["feedback", "diagnostics", id],
            Value::Null,
        ));
        assert_eq!(diagnostics["feedback"], expected);
        assert_eq!(diagnostics["trace"], trace);
        reports.push((id.to_owned(), expected, trace));
    }
    let reopened = Workspace::open(local.path()).unwrap();
    let summary = reopened.feedback_summary(experience.id).unwrap();
    assert_eq!(summary.total, 3);
    assert_eq!(summary.usage.unhelpful, 3);
    assert_eq!(summary.maintenance_events, 3);
    assert_eq!(reopened.read(experience.id).unwrap(), Some(experience));
    for (id, feedback, trace) in reports {
        let diagnostics = success(run(
            local.path(),
            &["feedback", "diagnostics", &id],
            Value::Null,
        ));
        assert_eq!(diagnostics, json!({"feedback": feedback, "trace": trace}));
    }
}

#[test]
fn overlapping_identified_reports_and_triage_replay_once_even_after_later_diagnosis() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let mut input = report(&experience);
    input["request_id"] = json!("analysis/negative-1");
    input["outcome"] = json!("unhelpful");
    let mut children: Vec<_> = (0..6)
        .map(|_| start(local.path(), &["feedback", "submit"], &input))
        .collect();
    for child in &mut children {
        drop(child.stdin.take());
    }
    let mut original = None;
    let mut fresh = 0;
    for child in children {
        let result = success(child.wait_with_output().unwrap());
        fresh += usize::from(result["replayed"] == false);
        if let Some(original) = &original {
            assert_eq!(result["feedback"], *original);
        } else {
            original = Some(result["feedback"].clone());
        }
    }
    assert_eq!(fresh, 1);
    let original = original.unwrap();
    let id = original["id"].as_str().unwrap();
    let decision = json!({"request_id": "diagnosis/1", "triage": {"confirmed": {"reason": "Original evidence confirms the retrieval mismatch"}}});
    let first = success(run(
        local.path(),
        &["feedback", "triage", id],
        decision.clone(),
    ));
    assert_eq!(first["replayed"], false);
    let later = success(run(
        local.path(),
        &["feedback", "triage", id],
        json!({"triage": {"unresolved": {"reason": "Later analysis cannot reproduce the observed failure"}}}),
    ));
    let retry = success(run(
        local.path(),
        &["feedback", "triage", id],
        decision.clone(),
    ));
    assert_eq!(retry["replayed"], true);
    assert_eq!(retry["feedback"], first["feedback"]);
    let submission_retry = success(run(local.path(), &["feedback", "submit"], input.clone()));
    assert_eq!(submission_retry["replayed"], true);
    assert_eq!(submission_retry["feedback"], original);
    assert_eq!(
        success(run(local.path(), &["feedback", "read", id], Value::Null))["feedback"],
        later["feedback"]
    );
    for (args, mut changed, field, value) in [
        (
            vec!["feedback", "submit"],
            input.clone(),
            "observation",
            json!("Different observation"),
        ),
        (
            vec!["feedback", "triage", id],
            decision.clone(),
            "triage",
            json!({"unresolved": {"reason": "Changed diagnosis"}}),
        ),
        (
            vec!["feedback", "triage", id],
            decision.clone(),
            "request_id",
            json!("analysis/negative-1"),
        ),
    ] {
        changed[field] = value;
        let output = run(local.path(), &args, changed);
        assert_eq!(output.status.code(), Some(5), "{}", response(&output));
        assert_eq!(response(&output)["error"]["code"], "request_conflict");
    }
    let summary = Workspace::open(local.path())
        .unwrap()
        .feedback_summary(experience.id)
        .unwrap();
    assert_eq!(summary.total, 1);
    assert_eq!(summary.usage.unhelpful, 1);
    assert_eq!(summary.maintenance_events, 1);
    assert_eq!(workspace.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn invalid_context_evidence_and_diagnoses_fail_without_reports_or_knowledge_changes() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let retrieval = success(run(
        local.path(),
        &["retrieve"],
        json!({"keywords": ["imports"]}),
    ));
    let unrelated = admit(&workspace);
    let mut linked = report(&experience);
    linked["trace_id"] = retrieval["trace_id"].clone();
    for (field, value, exit, code) in [
        ("analysis_context", json!("  "), 2, "invalid_input"),
        ("observation", json!(""), 2, "invalid_input"),
        (
            "experience_id",
            json!(daedamnesis::ExperienceId::new_v4()),
            3,
            "not_found",
        ),
        ("experience_id", json!(unrelated.id), 2, "invalid_input"),
        (
            "trace_id",
            json!(daedamnesis::RetrievalTraceId::new_v4()),
            3,
            "not_found",
        ),
        ("outcome", json!("bad"), 2, "invalid_input"),
        ("initial_category", json!("bad"), 2, "invalid_input"),
        ("request_id", json!("  "), 2, "invalid_input"),
        ("unexpected", json!(true), 2, "invalid_input"),
        (
            "external_result",
            json!({"reference": {"id": daedamnesis::BundleId::new_v4(), "version": "1"}, "runner": "external", "outcome": "failed", "diagnostics": "exit 1"}),
            2,
            "invalid_input",
        ),
    ] {
        let mut invalid = linked.clone();
        invalid[field] = value;
        let output = run(local.path(), &["feedback", "submit"], invalid);
        assert_eq!(
            output.status.code(),
            Some(exit),
            "{field}: {}",
            response(&output)
        );
        assert_eq!(response(&output)["error"]["code"], code);
    }
    assert_eq!(workspace.feedback_summary(experience.id).unwrap().total, 0);
    let original = success(run(local.path(), &["feedback", "submit"], linked))["feedback"].clone();
    let id = original["id"].as_str().unwrap();
    for triage in [
        json!("reported"),
        json!({"confirmed": {"reason": " "}}),
        json!({"unresolved": {"reason": ""}}),
        json!({"reclassified": {"category": "retrieval_mismatch", "reason": "Same cause"}}),
    ] {
        let output = run(
            local.path(),
            &["feedback", "triage", id],
            json!({"triage": triage}),
        );
        assert_eq!(output.status.code(), Some(2), "{}", response(&output));
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
        assert_eq!(
            success(run(local.path(), &["feedback", "read", id], Value::Null))["feedback"],
            original
        );
    }
    let missing = daedamnesis::FeedbackId::new_v4().to_string();
    for command in ["read", "diagnostics", "triage"] {
        let output = run(
            local.path(),
            &["feedback", command, &missing],
            json!({"triage": {"confirmed": {"reason": "Evidence"}}}),
        );
        assert_eq!(output.status.code(), Some(3), "{}", response(&output));
        assert_eq!(response(&output)["error"]["code"], "not_found");
    }
    for args in [
        vec!["feedback"],
        vec!["feedback", "read"],
        vec!["feedback", "triage", "bad-uuid"],
        vec!["feedback", "submit", "extra"],
    ] {
        let output = run(local.path(), &args, report(&experience));
        assert_eq!(output.status.code(), Some(2), "{}", response(&output));
    }
    let reopened = Workspace::open(local.path()).unwrap();
    let summary = reopened.feedback_summary(experience.id).unwrap();
    assert_eq!(summary.total, 1);
    assert_eq!(summary.usage.helpful, 1);
    assert_eq!(summary.maintenance_events, 0);
    assert_eq!(reopened.read(experience.id).unwrap(), Some(experience));
}

#[test]
fn help_describes_feedback_commands_categories_diagnoses_and_evidence() {
    let local = tempfile::tempdir().unwrap();
    let help = success(run(local.path(), &["help", "--json"], Value::Null));
    let commands = help["commands"].as_array().unwrap();
    for usage in [
        "feedback submit",
        "feedback read FEEDBACK_ID",
        "feedback diagnostics FEEDBACK_ID",
        "feedback triage FEEDBACK_ID",
    ] {
        assert!(
            commands.iter().any(|command| command["usage"] == usage),
            "missing {usage}"
        );
    }
    assert_eq!(
        help["values"]["feedback_category"],
        json!([
            "retrieval_mismatch",
            "applicability_mismatch",
            "experience_content_error",
            "bundle_error"
        ])
    );
    assert_eq!(
        help["values"]["feedback_outcome"],
        json!(["helpful", "unhelpful", "irrelevant"])
    );
    assert_eq!(
        help["values"]["external_execution_outcome"],
        json!(["succeeded", "failed"])
    );
    let policy = help["feedback_policy"].as_str().unwrap();
    for detail in [
        "initial_category",
        "trace_id",
        "excluded",
        "confirmed",
        "reclassified",
        "unresolved",
        "request_id",
        "unchanged",
    ] {
        assert!(policy.contains(detail), "missing {detail}: {policy}");
    }
}

#[test]
fn feedback_committed_before_a_lost_response_replays_without_duplicate_usage() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let mut input = report(&experience);
    input["request_id"] = json!("lost-feedback-response");
    input["outcome"] = json!("unhelpful");
    // The process must block on its large stdout response after committing the report.
    input["observation"] = json!("The observed import location was incorrect. ".repeat(32_768));
    let mut child = start(local.path(), &["feedback", "submit"], &input);
    drop(child.stdin.take());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let committed = loop {
        let summary = Workspace::open(local.path())
            .unwrap()
            .feedback_summary(experience.id)
            .unwrap();
        if let Some(report) = summary.recent.first() {
            break workspace.read_feedback(report.id).unwrap().unwrap();
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("feedback did not become visible before its response");
        }
        std::thread::yield_now();
    };
    assert!(child.try_wait().unwrap().is_none());
    child.kill().unwrap();
    child.wait().unwrap();
    let retry = success(run(local.path(), &["feedback", "submit"], input));
    assert_eq!(retry["replayed"], true);
    assert_eq!(retry["feedback"], serde_json::to_value(committed).unwrap());
    let summary = Workspace::open(local.path())
        .unwrap()
        .feedback_summary(experience.id)
        .unwrap();
    assert_eq!(summary.total, 1);
    assert_eq!(summary.usage.unhelpful, 1);
    assert_eq!(summary.maintenance_events, 1);
}

#[test]
fn external_bundle_observation_uses_original_exact_pin_and_preserves_opaque_diagnostics() {
    use daedamnesis::{BundleDraft, CoreFacets, UsageContract};
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "external import analyzer".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Run using an external tool".into(),
            },
            environment: vec![],
            compatibility: CoreFacets::default(),
        })
        .unwrap();
    workspace
        .set_bundle_references(experience.id, vec![bundle.reference.clone()])
        .unwrap();
    let retrieval = success(run(
        local.path(),
        &["retrieve"],
        json!({"keywords": ["imports"]}),
    ));
    let current = workspace
        .set_bundle_references(experience.id, vec![])
        .unwrap();
    let mut input = report(&experience);
    input["outcome"] = json!("unhelpful");
    input["initial_category"] = json!("bundle_error");
    input["trace_id"] = retrieval["trace_id"].clone();
    input["external_result"] = json!({"reference": bundle.reference, "runner": "external analyzer", "outcome": "failed", "diagnostics": "exit 2; $(opaque and never executed)"});
    let submitted = success(run(local.path(), &["feedback", "submit"], input.clone()));
    assert_eq!(
        submitted["feedback"]["external_result"],
        input["external_result"]
    );
    assert_eq!(
        submitted["feedback"]["bundle_references"],
        json!([bundle.reference])
    );
    let id = submitted["feedback"]["id"].as_str().unwrap();
    assert_eq!(
        success(run(local.path(), &["feedback", "read", id], Value::Null))["feedback"],
        submitted["feedback"]
    );
    assert_eq!(workspace.read(experience.id).unwrap(), Some(current));
    assert_eq!(
        workspace.read_bundle(&bundle.reference).unwrap(),
        Some(bundle)
    );
}

#[cfg(windows)]
#[test]
fn committed_feedback_recovers_after_report_publication_is_denied() {
    struct DenyNewFiles {
        path: std::path::PathBuf,
        principal: String,
    }
    impl Drop for DenyNewFiles {
        fn drop(&mut self) {
            let output = Command::new("icacls.exe")
                .arg(&self.path)
                .arg("/remove:d")
                .arg(&self.principal)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "restore disposable workspace ACL: {output:?}"
            );
        }
    }
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = admit(&workspace);
    // Inject a publication failure at the real filesystem boundary after the decision commits.
    let records = local.path().join("feedback").join("records");
    std::fs::create_dir_all(&records).unwrap();
    let who = Command::new("whoami.exe")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .unwrap();
    assert!(who.status.success());
    let text = String::from_utf8(who.stdout).unwrap();
    let sid = text
        .trim()
        .split(',')
        .next_back()
        .unwrap()
        .trim_matches('"');
    assert!(sid.starts_with("S-1-"));
    let path = records.canonicalize().unwrap();
    assert!(path.starts_with(local.path().canonicalize().unwrap()));
    let guard = DenyNewFiles {
        path,
        principal: format!("*{sid}"),
    };
    let denied = Command::new("icacls.exe")
        .arg(&guard.path)
        .arg("/deny")
        .arg(format!("{}:(WD)", guard.principal))
        .output()
        .unwrap();
    assert!(denied.status.success(), "{denied:?}");
    let mut input = report(&experience);
    input["request_id"] = json!("recover-feedback");
    input["outcome"] = json!("unhelpful");
    let failed = run(local.path(), &["feedback", "submit"], input.clone());
    drop(guard);
    assert_eq!(failed.status.code(), Some(1), "{}", response(&failed));
    assert_eq!(response(&failed)["error"]["code"], "persistence_error");
    success(run(local.path(), &["open"], Value::Null));
    let reopened = Workspace::open(local.path()).unwrap();
    let summary = reopened.feedback_summary(experience.id).unwrap();
    assert_eq!(summary.total, 1);
    assert_eq!(summary.usage.unhelpful, 1);
    assert_eq!(summary.maintenance_events, 1);
    let committed = reopened
        .read_feedback(summary.recent[0].id)
        .unwrap()
        .unwrap();
    let retry = success(run(local.path(), &["feedback", "submit"], input));
    assert_eq!(retry["replayed"], true);
    assert_eq!(retry["feedback"], serde_json::to_value(committed).unwrap());
    assert_eq!(reopened.feedback_summary(experience.id).unwrap(), summary);
    assert_eq!(reopened.read(experience.id).unwrap(), Some(experience));
}
