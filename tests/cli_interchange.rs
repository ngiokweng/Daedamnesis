use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use daedamnesis::*;
use serde_json::{Value, json};

#[path = "common/interchange.rs"]
mod fixture;

fn command(path: &Path, operation: &str, input: Option<&Value>) -> Output {
    let mut child = start(path, operation, input);
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn start(path: &Path, operation: &str, input: Option<&Value>) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(path)
        .args(operation.split_whitespace())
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

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn draft(content: &str) -> ExperienceDraft {
    ExperienceDraft {
        title: "Import inspection".into(),
        content: content.into(),
        applicability: Applicability::default(),
        tags: vec!["elf".into()],
    }
}

#[test]
fn archive_stdout_restores_identity_and_keyword_discovery_in_another_process() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let experience = source
        .admit(draft("Inspect relocation entries"), Review::Human)
        .unwrap();
    let exported = command(source_dir.path(), "export", None);
    assert!(exported.status.success(), "{exported:?}");
    assert_eq!(exported.stdout, source.export().unwrap());
    let diagnostic: Value = serde_json::from_slice(&exported.stderr).unwrap();
    assert_eq!(
        diagnostic["workspace"],
        source_dir.path().canonicalize().unwrap().to_str().unwrap()
    );
    let archive: Value = serde_json::from_slice(&exported.stdout).unwrap();
    assert!(archive.get("ok").is_none());
    let target_dir = tempfile::tempdir().unwrap();
    Workspace::initialize(target_dir.path()).unwrap();
    let input = json!({"request_id": "restore-1", "archive": archive});
    let imported = command(target_dir.path(), "import", Some(&input));
    assert!(imported.status.success(), "{}", response(&imported));
    assert_eq!(
        response(&imported)["result"],
        json!({"status":"imported", "replayed":false})
    );
    let target = Workspace::open(target_dir.path()).unwrap();
    assert_eq!(
        target.read(experience.id).unwrap(),
        Some(experience.clone())
    );
    let result = command(
        target_dir.path(),
        "retrieve",
        Some(&json!({"keywords":["relocation"]})),
    );
    assert!(result.status.success(), "{}", response(&result));
    assert_eq!(
        response(&result)["result"]["results"][0]["experience_id"],
        experience.id.to_string()
    );
}

#[test]
fn legacy_archives_accept_default_lexical_fields_without_rewriting_original_traces() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    source
        .admit(draft("Inspect relocations"), Review::Human)
        .unwrap();
    let retrieved = source
        .retrieve(RetrievalQuery {
            max_results: 5,
            ..Default::default()
        })
        .unwrap();
    let trace = source
        .read_retrieval_trace(retrieved.trace_id)
        .unwrap()
        .unwrap();
    let original: Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    for version in [1, 2] {
        for explicit_defaults in [false, true] {
            let mut archive = original.clone();
            archive["version"] = json!(version);
            if version == 1 {
                archive.as_object_mut().unwrap().remove("bundle_identities");
            }
            if explicit_defaults {
                let trace = &mut archive["traces"][0];
                trace["keywords"] = json!([]);
                trace["normalized_keywords"] = json!([]);
                trace["candidates"][0]["factors"]["keyword_matches"] = json!([]);
                trace["results"][0]["factors"]["keyword_matches"] = json!([]);
            }
            let target_dir = tempfile::tempdir().unwrap();
            Workspace::initialize(target_dir.path()).unwrap();
            let output = command(
                target_dir.path(),
                "import",
                Some(&json!({"request_id":"legacy", "archive":archive})),
            );
            assert!(output.status.success(), "{}", response(&output));
            let reopened = Workspace::open(target_dir.path()).unwrap();
            assert_eq!(
                reopened.read_retrieval_trace(trace.id).unwrap(),
                Some(trace.clone())
            );
            assert_eq!(reopened.export().unwrap(), source.export().unwrap());
        }
    }
}

#[test]
fn complete_graph_backup_preserves_history_and_rebuilds_feedback_metadata() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let graph = fixture::full_graph(&source);
    let exported = command(source_dir.path(), "export", None);
    assert!(exported.status.success(), "{exported:?}");
    let archive: Value = serde_json::from_slice(&exported.stdout).unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    Workspace::initialize(target_dir.path()).unwrap();
    for request_id in ["backup", "backup", "backup-compatible-again"] {
        let imported = command(
            target_dir.path(),
            "import",
            Some(&json!({"request_id":request_id, "archive":archive})),
        );
        assert!(imported.status.success(), "{}", response(&imported));
        assert_eq!(
            Workspace::open(target_dir.path())
                .unwrap()
                .export()
                .unwrap(),
            exported.stdout
        );
    }
    let target = Workspace::open(target_dir.path()).unwrap();
    assert_eq!(
        target.read(graph.experience.id).unwrap(),
        Some(graph.maintained.clone())
    );
    assert_eq!(target.read(graph.split.id).unwrap(), Some(graph.split));
    for bundle in [&graph.old_bundle, &graph.new_bundle] {
        assert_eq!(
            target.read_bundle(&bundle.reference).unwrap().as_ref(),
            Some(bundle)
        );
    }
    assert_eq!(
        target.feedback_diagnostics(graph.report.id).unwrap(),
        Some(FeedbackDiagnostics {
            feedback: graph.report.clone(),
            trace: Some(graph.trace.clone())
        })
    );
    assert_eq!(
        target
            .feedback_summary(graph.experience.id)
            .unwrap()
            .maintenance_events,
        1
    );
    assert_eq!(
        target.read_retrieval_trace(graph.trace.id).unwrap(),
        Some(graph.trace.clone())
    );
    assert_eq!(
        target
            .delete_bundle_version(&graph.old_bundle.reference)
            .unwrap(),
        BundleDeletion::Referenced(vec![graph.experience.id])
    );
    let snapshot = graph.maintained.stable_snapshots.last().unwrap();
    let recovered = target
        .recover_snapshot(
            graph.experience.id,
            snapshot.revision_id,
            RevisionContext {
                reason: "Restore retained state".into(),
                summary: "Recovered imported snapshot".into(),
                triggering_feedback: None,
            },
        )
        .unwrap();
    assert_eq!(recovered.lifecycle, LifecycleState::Active);
    assert_eq!(
        target.read_retrieval_trace(graph.trace.id).unwrap(),
        Some(graph.trace)
    );
    let result = command(
        target_dir.path(),
        "retrieve",
        Some(&json!({"keywords":["relocation"]})),
    );
    assert!(result.status.success(), "{}", response(&result));
    assert!(
        !response(&result)["result"]["results"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn import_preserves_local_tokens_and_replay_but_never_accepts_foreign_authority() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let original = source
        .admit_identified(
            "foreign-admission",
            draft("Imported relocation method"),
            Review::Human,
        )
        .unwrap()
        .value;
    let foreign = source.read_current(original.id).unwrap().unwrap();
    let archive: Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    let local = target
        .admit_identified("local-admission", draft("Local knowledge"), Review::Human)
        .unwrap()
        .value;
    let before = target.read_current(local.id).unwrap().unwrap();
    let input = json!({"request_id":"restore", "archive":archive});
    let first = command(target_dir.path(), "import", Some(&input));
    assert!(first.status.success(), "{}", response(&first));
    let imported = target.read_current(original.id).unwrap().unwrap();
    assert_ne!(imported.state_token, foreign.state_token);
    assert_eq!(target.read_current(local.id).unwrap(), Some(before.clone()));
    let repeat = command(
        target_dir.path(),
        "import",
        Some(&json!({"request_id":"another-compatible-import", "archive":archive})),
    );
    assert!(repeat.status.success(), "{}", response(&repeat));
    assert_eq!(
        target.read_current(original.id).unwrap(),
        Some(imported.clone())
    );
    let update = target
        .update_content_identified(
            "local-edit",
            original.id,
            imported.state_token,
            "Locally corrected relocation method".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap()
        .value;
    let replay = command(target_dir.path(), "import", Some(&input));
    assert!(replay.status.success(), "{}", response(&replay));
    assert_eq!(response(&replay)["result"]["replayed"], true);
    assert_eq!(
        target.read_current(original.id).unwrap(),
        Some(update.clone())
    );
    let conflict = command(
        target_dir.path(),
        "import",
        Some(&json!({"request_id":"fresh-old-archive", "archive":archive})),
    );
    assert_eq!(conflict.status.code(), Some(2), "{}", response(&conflict));
    assert_eq!(target.read_current(original.id).unwrap(), Some(update));
    let local_replay = target
        .admit_identified("local-admission", draft("Local knowledge"), Review::Human)
        .unwrap();
    assert!(local_replay.replayed);
    assert_eq!(local_replay.value, local);
    let new = target
        .admit_identified(
            "foreign-admission",
            draft("Imported relocation method"),
            Review::Human,
        )
        .unwrap();
    assert!(!new.replayed);
    assert_ne!(new.value.id, original.id);
    let mut different = input.clone();
    different["archive"]["experiences"][0]["content"] = json!("Other input");
    let reused = command(target_dir.path(), "import", Some(&different));
    assert_eq!(reused.status.code(), Some(5), "{}", response(&reused));
    assert_eq!(response(&reused)["error"]["code"], "request_conflict");
}

#[test]
fn compatible_import_retains_existing_legacy_records_with_local_upgrade_defaults() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let experience = workspace
        .admit(draft("Legacy symbol lookup"), Review::Human)
        .unwrap();
    let archive = workspace.export().unwrap();
    // Reproduce a pre-upgrade Workspace record. Its omitted default fields remain valid
    // at the public service boundary, unlike an incomplete incoming portable archive.
    let mut legacy = serde_json::to_value(&experience).unwrap();
    for field in [
        "bundle_references",
        "revisions",
        "stable_snapshots",
        "split_origin",
        "lifecycle_reason",
    ] {
        legacy.as_object_mut().unwrap().remove(field);
    }
    std::fs::write(
        local
            .path()
            .join("experiences")
            .join(format!("{}.json", experience.id)),
        serde_json::to_vec(&legacy).unwrap(),
    )
    .unwrap();
    let reopened = Workspace::open(local.path()).unwrap();
    assert_eq!(
        reopened.read(experience.id).unwrap(),
        Some(experience.clone())
    );
    let input = json!({"request_id":"retain-legacy", "archive":serde_json::from_slice::<Value>(&archive).unwrap()});
    let result = command(local.path(), "import", Some(&input));
    assert!(result.status.success(), "{}", response(&result));
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read(experience.id)
            .unwrap(),
        Some(experience)
    );
}

#[test]
fn invalid_combined_graphs_and_foreign_metadata_publish_nothing() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    fixture::full_graph(&source);
    let archive: Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    target
        .admit(draft("Retain local analysis"), Review::Human)
        .unwrap();
    let before = target.export().unwrap();
    let mut invalid = Vec::new();
    for field in ["bundles", "feedback", "traces"] {
        let mut broken = archive.clone();
        broken[field] = json!([]);
        invalid.push(broken);
    }
    for field in ["state_tokens", "request_ledger", "unrecognized_knowledge"] {
        let mut broken = archive.clone();
        broken[field] = json!({"foreign":"authority"});
        invalid.push(broken);
    }
    let mut broken = archive.clone();
    broken["experiences"][0]
        .as_object_mut()
        .unwrap()
        .remove("revisions");
    invalid.push(broken);
    let mut broken = archive.clone();
    broken["experiences"][0]["keywords"] = json!([]);
    invalid.push(broken);
    invalid.push(Value::Null);
    for broken in invalid {
        let result = command(
            target_dir.path(),
            "import",
            Some(&json!({"request_id":"rejected-input-is-not-committed", "archive":broken})),
        );
        assert_eq!(result.status.code(), Some(2), "{}", response(&result));
        assert_eq!(response(&result)["error"]["code"], "invalid_input");
        assert_eq!(
            Workspace::open(target_dir.path())
                .unwrap()
                .export()
                .unwrap(),
            before
        );
    }
    let valid = command(
        target_dir.path(),
        "import",
        Some(&json!({"request_id":"rejected-input-is-not-committed", "archive":archive})),
    );
    assert!(valid.status.success(), "{}", response(&valid));
    let before = target.export().unwrap();
    let mut collision = archive;
    collision["experiences"][0]["content"] = json!("Conflicting conclusion for the same identity");
    let result = command(
        target_dir.path(),
        "import",
        Some(&json!({"request_id":"conflicting-identity", "archive":collision})),
    );
    assert_eq!(result.status.code(), Some(2), "{}", response(&result));
    assert_eq!(target.export().unwrap(), before);
}

#[test]
fn overlapping_identical_imports_replay_once_and_exports_remain_complete() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    fixture::full_graph(&source);
    let bytes = source.export().unwrap();
    let archive: Value = serde_json::from_slice(&bytes).unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    let empty = target.export().unwrap();
    let input = json!({"request_id":"overlapping-import", "archive":archive});
    let mut imports: Vec<_> = (0..8)
        .map(|_| start(target_dir.path(), "import", Some(&input)))
        .collect();
    for child in &mut imports {
        drop(child.stdin.take());
    }
    let exports: Vec<_> = (0..8)
        .map(|_| start(target_dir.path(), "export", None))
        .collect();
    let mut fresh = 0;
    for child in imports {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", response(&output));
        fresh += usize::from(response(&output)["result"]["replayed"] == false);
    }
    assert_eq!(fresh, 1);
    for child in exports {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(
            output.stdout == empty || output.stdout == bytes,
            "export must contain a complete committed graph"
        );
        let diagnostic: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(diagnostic["ok"], true);
    }
    assert_eq!(
        Workspace::open(target_dir.path())
            .unwrap()
            .export()
            .unwrap(),
        bytes
    );
}

#[test]
fn export_errors_leave_archive_stream_empty_and_help_explains_transport() {
    let local = tempfile::tempdir().unwrap();
    let result = command(&local.path().join("missing"), "export", None);
    assert_eq!(result.status.code(), Some(4));
    assert!(result.stdout.is_empty());
    let diagnostic: Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(diagnostic["error"]["code"], "invalid_workspace");
    let invalid = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .args(["export", "unexpected-argument"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
    let diagnostic: Value = serde_json::from_slice(&invalid.stderr).unwrap();
    assert_eq!(diagnostic["error"]["code"], "invalid_input");
    let help = command(local.path(), "help --json", None);
    assert!(help.status.success(), "{}", response(&help));
    let help = response(&help);
    assert!(
        help["result"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["usage"] == "export")
    );
    assert!(
        help["result"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["usage"] == "import")
    );
    assert!(
        help["result"]["interchange"]["streams"]
            .as_str()
            .unwrap()
            .contains("stderr")
    );
}

#[cfg(windows)]
#[test]
fn reopening_finishes_a_committed_import_after_partial_publication_fails() {
    struct DenyNewFiles {
        path: std::path::PathBuf,
        principal: String,
    }
    impl Drop for DenyNewFiles {
        fn drop(&mut self) {
            let result = Command::new("icacls.exe")
                .arg(&self.path)
                .arg("/remove:d")
                .arg(&self.principal)
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "restore disposable workspace ACL: {result:?}"
            );
        }
    }
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let graph = fixture::full_graph(&source);
    let archive: Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    let local = target
        .admit_identified(
            "local-before-import",
            draft("Local record must survive recovery"),
            Review::Human,
        )
        .unwrap()
        .value;
    let before = target.read_current(local.id).unwrap().unwrap();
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
    std::fs::create_dir_all(target_dir.path().join("feedback/records")).unwrap();
    let path = target_dir
        .path()
        .join("feedback/records")
        .canonicalize()
        .unwrap();
    assert!(path.starts_with(target_dir.path().canonicalize().unwrap()));
    let guard = DenyNewFiles {
        path,
        principal: format!("*{sid}"),
    };
    // Experience and Bundle publication precede Feedback. Deny a later authoritative
    // effect to interrupt the committed plan after it has already published records.
    let denied = Command::new("icacls.exe")
        .arg(&guard.path)
        .arg("/deny")
        .arg(format!("{}:(WD)", guard.principal))
        .output()
        .unwrap();
    assert!(denied.status.success(), "{denied:?}");
    let input = json!({"request_id":"recover-import", "archive":archive});
    let failed = command(target_dir.path(), "import", Some(&input));
    drop(guard);
    assert_eq!(failed.status.code(), Some(1), "{}", response(&failed));
    // The failed process has exited: a new CLI process must recover the exact plan
    // before reporting the Workspace ready or allowing any read/export.
    let reopened = command(target_dir.path(), "open", None);
    assert!(reopened.status.success(), "{}", response(&reopened));
    let recovered = Workspace::open(target_dir.path()).unwrap();
    assert_eq!(
        recovered.read(graph.experience.id).unwrap(),
        Some(graph.maintained)
    );
    assert_eq!(recovered.read_current(local.id).unwrap(), Some(before));
    assert_eq!(
        recovered.feedback_diagnostics(graph.report.id).unwrap(),
        Some(FeedbackDiagnostics {
            feedback: graph.report,
            trace: Some(graph.trace)
        })
    );
    assert_eq!(
        recovered
            .feedback_summary(graph.experience.id)
            .unwrap()
            .maintenance_events,
        1
    );
    let replay = command(target_dir.path(), "import", Some(&input));
    assert!(replay.status.success(), "{}", response(&replay));
    assert_eq!(response(&replay)["result"]["replayed"], true);
    let local_replay = recovered
        .admit_identified(
            "local-before-import",
            draft("Local record must survive recovery"),
            Review::Human,
        )
        .unwrap();
    assert!(local_replay.replayed);
    assert_eq!(local_replay.value, local);
}

#[test]
fn import_missing_report_snapshot_returns_json_error_and_leaves_destination_unchanged() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = Workspace::initialize(source_dir.path()).unwrap();
    let experience = source
        .admit(draft("Read retained report evidence"), Review::Human)
        .unwrap();
    fixture::pending_report(&source, experience.id, "source-report");
    let complete: Value = serde_json::from_slice(&source.export().unwrap()).unwrap();
    let mut missing = complete.clone();
    missing["application_snapshots"] = json!([]);
    let target_dir = tempfile::tempdir().unwrap();
    let target = Workspace::initialize(target_dir.path()).unwrap();
    let before = target.export().unwrap();
    let rejected = command(
        target_dir.path(),
        "import",
        Some(&json!({"request_id":"restore", "archive":missing})),
    );
    assert_eq!(rejected.status.code(), Some(2), "{rejected:?}");
    let error = response(&rejected);
    assert_eq!(error["ok"], false);
    assert_eq!(error["error"]["code"], "invalid_input");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("report references missing Application Snapshot")
    );
    assert_eq!(
        error["workspace"],
        json!(target_dir.path().canonicalize().unwrap())
    );
    assert_eq!(
        Workspace::open(target_dir.path())
            .unwrap()
            .export()
            .unwrap(),
        before
    );
    let accepted = command(
        target_dir.path(),
        "import",
        Some(&json!({"request_id":"restore", "archive":complete})),
    );
    assert!(accepted.status.success(), "{accepted:?}");
    assert_eq!(response(&accepted)["result"]["replayed"], false);
}
