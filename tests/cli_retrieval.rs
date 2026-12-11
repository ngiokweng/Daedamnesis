use daedamnesis::{ExperienceId, RetrievalTraceId, Workspace};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn invoke(path: &Path, command: &str, input: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(command.split_whitespace())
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
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["result"].clone()
}

fn admit(path: &Path, content: &str, tags: &[&str]) -> String {
    invoke(path, "admit", json!({"title": "Import inspection", "content":content, "tags":tags, "applicability":{"facets":{},"conditions":[]}, "review":"human"}))["experience"]["id"].as_str().unwrap().into()
}

#[test]
fn retrieves_tag_content_partial_normalized_and_alias_matches_as_bounded_summaries() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let strong = admit(
        local.path(),
        &format!(
            "DLL imports explain this procedure. {}",
            "Long content. ".repeat(80)
        ),
        &["build-provenance"],
    );
    let tag = admit(local.path(), "Compare the manifest.", &["imports"]);
    let content = admit(local.path(), "Inspect a library export.", &[]);
    admit(local.path(), "Recover encryption keys.", &["crypto"]);
    let result = invoke(
        local.path(),
        "retrieve",
        json!({"keywords":["IMPORT", "dll", "absent"]}),
    );
    let summaries = result["results"].as_array().unwrap();
    assert_eq!(summaries.len(), 3);
    assert_eq!(summaries[0]["experience_id"], strong);
    assert!(summaries.iter().any(|item| item["experience_id"] == tag));
    assert!(
        summaries
            .iter()
            .any(|item| item["experience_id"] == content)
    );
    assert!(summaries[0].get("experience").is_none());
    assert!(summaries[0].get("content").is_none());
    assert!(summaries[0]["excerpt"].as_str().unwrap().chars().count() <= 240);
    assert!(
        !summaries[0]["factors"]["keyword_matches"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let trace_id = RetrievalTraceId::parse_str(result["trace_id"].as_str().unwrap()).unwrap();
    let reopened = Workspace::open(local.path()).unwrap();
    let trace = reopened.read_retrieval_trace(trace_id).unwrap().unwrap();
    assert_eq!(trace.results.len(), 3);
    assert_eq!(
        trace.results[0].experience.id,
        ExperienceId::parse_str(&strong).unwrap()
    );
    assert!(trace.results[0].experience.content.len() > 240);
    let encoded = serde_json::to_value(trace).unwrap();
    assert_eq!(encoded["keywords"], json!(["IMPORT", "dll", "absent"]));
    assert!(
        encoded["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["exclusions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|reason| reason == "keywords:no_match"))
    );
    assert_eq!(
        invoke(local.path(), "retrieve", json!({"keywords":["BUILD_prov"]}))["results"][0]["experience_id"],
        strong
    );
}

fn id(value: &str) -> ExperienceId {
    ExperienceId::parse_str(value).unwrap()
}

fn revision() -> daedamnesis::RevisionContext {
    daedamnesis::RevisionContext {
        reason: "Deliberate lifecycle choice".into(),
        summary: "Preserve historical comparison".into(),
        triggering_feedback: None,
    }
}

#[test]
fn enforces_structured_suitability_and_lifecycle_before_lexical_ranking_with_conflict_context() {
    use daedamnesis::{BundleDraft, CoreFacets, LifecycleState, Platform, UsageContract};
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let preferred = admit(local.path(), "Inspect imports", &["exact"]);
    let deprecated = admit(local.path(), "Inspect imports symbols library", &["exact"]);
    let retired = admit(local.path(), "Inspect imports symbols library", &["exact"]);
    let wrong_tag = admit(local.path(), "Inspect imports", &["other"]);
    let incompatible = admit(local.path(), "Inspect imports", &["exact"]);
    let conditional = invoke(local.path(), "admit", json!({"title": "Import inspection", "content":"Inspect imports", "tags":["exact"], "applicability":{"facets":{},"conditions":["symbols present"]},"review":"human"}))["experience"]["id"].as_str().unwrap().to_string();
    let wrong_platform = invoke(local.path(), "admit", json!({"title": "Import inspection", "content":"Inspect imports", "tags":["exact"], "applicability":{"facets":{"platform":"windows"},"conditions":[]},"review":"human"}))["experience"]["id"].as_str().unwrap().to_string();
    workspace
        .transition_lifecycle(id(&deprecated), LifecycleState::Deprecated, revision())
        .unwrap();
    workspace
        .transition_lifecycle(id(&retired), LifecycleState::Retired, revision())
        .unwrap();
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "Import extraction".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Run externally".into(),
            },
            environment: vec![],
            compatibility: CoreFacets {
                platform: Some(Platform::Windows),
                ..Default::default()
            },
        })
        .unwrap();
    workspace
        .set_bundle_references(id(&incompatible), vec![bundle.reference])
        .unwrap();
    workspace
        .declare_conflict(
            id(&preferred),
            id(&wrong_platform),
            "Methods disagree on symbol meaning".into(),
        )
        .unwrap();
    let query = json!({"keywords":["imports", "symbols", "library"], "facets":{"platform":"linux"}, "tags":["exact"]});
    let result = invoke(local.path(), "retrieve", query.clone());
    assert_eq!(result["results"].as_array().unwrap().len(), 2);
    assert_eq!(result["results"][0]["experience_id"], preferred);
    assert_eq!(result["results"][1]["experience_id"], deprecated);
    let context = &result["results"][0]["conflicts"];
    assert_eq!(context["total"], 1);
    assert_eq!(
        context["entries"][0]["peer"]["experience_id"],
        wrong_platform
    );
    assert_eq!(
        context["entries"][0]["peer"]["exclusions"][0],
        "facet:platform"
    );
    let trace = Workspace::open(local.path())
        .unwrap()
        .read_retrieval_trace(
            RetrievalTraceId::parse_str(result["trace_id"].as_str().unwrap()).unwrap(),
        )
        .unwrap()
        .unwrap();
    for (excluded, reason) in [
        (&retired, "lifecycle:retired"),
        (&wrong_tag, "tag:exact"),
        (&conditional, "condition:symbols present"),
    ] {
        assert!(
            trace
                .candidates
                .iter()
                .find(|item| item.experience_id == id(excluded))
                .unwrap()
                .exclusions
                .iter()
                .any(|item| item == reason)
        );
    }
    assert!(
        trace
            .candidates
            .iter()
            .find(|item| item.experience_id == id(&incompatible))
            .unwrap()
            .exclusions
            .iter()
            .any(|item| item.starts_with("bundle:"))
    );
    let mut established = query;
    established["context"] = json!(["symbols present"]);
    assert!(
        invoke(local.path(), "retrieve", established)["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["experience_id"] == conditional)
    );
}

#[test]
fn default_explicit_zero_upper_bound_and_empty_results_are_successful_and_traced() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    for _ in 0..7 {
        admit(local.path(), "Import inspection", &[]);
    }
    assert_eq!(
        invoke(local.path(), "retrieve", json!({"keywords":["import"]}))["results"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        invoke(
            local.path(),
            "retrieve",
            json!({"keywords":["import"], "max_results":2})
        )["results"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    for query in [
        json!({"keywords":["import"], "max_results":0}),
        json!({"keywords":["absent"]}),
    ] {
        let result = invoke(local.path(), "retrieve", query);
        assert_eq!(result["results"], json!([]));
        let trace = Workspace::open(local.path())
            .unwrap()
            .read_retrieval_trace(
                RetrievalTraceId::parse_str(result["trace_id"].as_str().unwrap()).unwrap(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(trace.candidates.len(), 7);
        assert!(trace.results.is_empty());
    }
}

#[test]
fn rejects_invalid_lexical_queries_as_json_and_help_explains_the_protocol() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    for query in [
        json!({"keywords":["imports"],"max_results":101}),
        json!({"keywords":["!!!"]}),
        json!({"keywords":["imports"],"tags":["../invalid"]}),
        json!({"keywords":["imports"],"facets":{"platform":"unknown"}}),
        json!({"keywords":["imports"],"unknown":true}),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
            .arg("--workspace")
            .arg(local.path())
            .arg("retrieve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(query.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["error"]["code"], "invalid_input");
        assert!(output.stderr.is_empty());
    }
    let help = invoke(local.path(), "help --json", json!(null));
    assert_eq!(help["retrieval"]["default_max_results"], 5);
    assert!(
        help["retrieval"]["normalization"]
            .as_str()
            .unwrap()
            .contains("lowercase")
    );
    assert!(
        help["retrieval"]["aliases"]["library"]
            .as_array()
            .unwrap()
            .contains(&json!("dll"))
    );
}

#[test]
fn content_edits_recovery_and_import_refresh_search_while_preserving_original_traces() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let admitted = admit(local.path(), "Original imports guidance", &[]);
    let original = invoke(local.path(), "retrieve", json!({"keywords":["imports"]}));
    let trace_id = RetrievalTraceId::parse_str(original["trace_id"].as_str().unwrap()).unwrap();
    let trace = workspace.read_retrieval_trace(trace_id).unwrap().unwrap();
    let revised = workspace
        .update_content(
            id(&admitted),
            "Updated encryption guidance".into(),
            daedamnesis::ContentChange::MeaningfulRevision(revision()),
        )
        .unwrap();
    assert_eq!(
        invoke(local.path(), "retrieve", json!({"keywords":["imports"]}))["results"],
        json!([])
    );
    assert_eq!(
        invoke(local.path(), "retrieve", json!({"keywords":["encryption"]}))["results"][0]["experience_id"],
        admitted
    );
    workspace
        .recover_snapshot(
            id(&admitted),
            revised.stable_snapshots[0].revision_id,
            revision(),
        )
        .unwrap();
    assert_eq!(
        invoke(local.path(), "retrieve", json!({"keywords":["imports"]}))["results"][0]["experience_id"],
        admitted
    );
    assert_eq!(
        workspace.read_retrieval_trace(trace_id).unwrap().unwrap(),
        trace
    );
    let imported = tempfile::tempdir().unwrap();
    Workspace::initialize(imported.path())
        .unwrap()
        .import(&workspace.export().unwrap())
        .unwrap();
    assert_eq!(
        invoke(imported.path(), "retrieve", json!({"keywords":["imports"]}))["results"][0]["experience_id"],
        admitted
    );
    assert_eq!(
        Workspace::open(imported.path())
            .unwrap()
            .read_retrieval_trace(trace_id)
            .unwrap()
            .unwrap(),
        trace
    );
}
