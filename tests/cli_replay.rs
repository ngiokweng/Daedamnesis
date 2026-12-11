use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use daedamnesis::Workspace;
use serde_json::{Value, json};

fn submission(request_id: &str) -> Value {
    json!({
        "request_id": request_id,
        "title": "Import inspection", "content": "Inspect imports before naming the compiler.",
        "applicability": {"facets": {}, "conditions": []},
        "tags": ["imports"],
        "review": "human"
    })
}

fn start(workspace: &Path, input: &Value) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(workspace)
        .arg("admit")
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

fn admit(workspace: &Path, input: &Value) -> Output {
    let mut child = start(workspace, input);
    drop(child.stdin.take());
    child.wait_with_output().unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn identified_admission_replays_original_result_across_processes() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let input = submission("analysis-1/admit-1");
    let first = admit(local.path(), &input);
    assert!(first.status.success(), "{}", response(&first));
    let first = response(&first);
    assert_eq!(first["result"]["replayed"], false);
    let second = admit(local.path(), &input);
    assert!(second.status.success(), "{}", response(&second));
    let second = response(&second);
    assert_eq!(second["result"]["replayed"], true);
    assert_eq!(
        first["result"]["experience"],
        second["result"]["experience"]
    );
    let reopened = Workspace::open(local.path()).unwrap();
    let archive: Value = serde_json::from_slice(&reopened.export().unwrap()).unwrap();
    assert_eq!(
        archive["experiences"],
        json!([first["result"]["experience"]])
    );
}

#[test]
fn rejects_reused_identifiers_with_changed_input_without_another_admission() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let input = submission("same-request");
    let first = admit(local.path(), &input);
    assert!(first.status.success(), "{}", response(&first));
    for (field, value) in [
        ("content", json!("Different conclusion.")),
        (
            "review",
            json!({"trusted_automation": {"pipeline": "review-ci"}}),
        ),
        ("tags", json!(["compiler"])),
        (
            "applicability",
            json!({"facets": {"platform": "linux"}, "conditions": []}),
        ),
    ] {
        let mut changed = input.clone();
        changed[field] = value;
        let output = admit(local.path(), &changed);
        assert_eq!(output.status.code(), Some(5), "{}", response(&output));
        assert_eq!(response(&output)["error"]["code"], "request_conflict");
    }
    let retried = admit(local.path(), &input);
    assert_eq!(
        response(&retried)["result"]["experience"],
        response(&first)["result"]["experience"]
    );
    let archive: Value =
        serde_json::from_slice(&Workspace::open(local.path()).unwrap().export().unwrap()).unwrap();
    assert_eq!(archive["experiences"].as_array().unwrap().len(), 1);
}

#[test]
fn request_identifiers_are_workspace_scoped_exact_strings_not_content_deduplication() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    Workspace::initialize(first.path()).unwrap();
    Workspace::initialize(second.path()).unwrap();
    let mut identities = Vec::new();
    for id in ["CON/../request:A", "con/../request:a", "CON/../request:B"] {
        let result = admit(first.path(), &submission(id));
        assert!(result.status.success(), "{}", response(&result));
        let original = response(&result);
        identities.push(
            original["result"]["experience"]["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
        let retry = admit(first.path(), &submission(id));
        assert_eq!(
            response(&retry)["result"]["experience"],
            original["result"]["experience"]
        );
    }
    identities.sort();
    identities.dedup();
    assert_eq!(identities.len(), 3);
    let other = admit(second.path(), &submission("CON/../request:A"));
    assert!(other.status.success(), "{}", response(&other));
    assert!(
        !identities.contains(
            &response(&other)["result"]["experience"]["id"]
                .as_str()
                .unwrap()
                .to_owned()
        )
    );
    let archive: Value =
        serde_json::from_slice(&Workspace::open(first.path()).unwrap().export().unwrap()).unwrap();
    assert_eq!(archive["experiences"].as_array().unwrap().len(), 3);
}

#[test]
fn overlapping_identical_requests_from_independent_processes_admit_once() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let input = submission("overlapping");
    let mut children: Vec<_> = (0..8).map(|_| start(local.path(), &input)).collect();
    // EOF releases execution only after all independent processes have received the request.
    for child in &mut children {
        drop(child.stdin.take());
    }
    let mut first = None;
    let mut fresh = 0;
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", response(&output));
        let result = response(&output);
        fresh += usize::from(result["result"]["replayed"] == false);
        let experience = &result["result"]["experience"];
        match &first {
            None => first = Some(experience.clone()),
            Some(first) => assert_eq!(experience, first),
        }
    }
    assert_eq!(fresh, 1);
    let archive: Value =
        serde_json::from_slice(&Workspace::open(local.path()).unwrap().export().unwrap()).unwrap();
    assert_eq!(archive["experiences"], json!([first.unwrap()]));
}

#[test]
fn killed_process_after_commit_before_response_replays_without_a_second_effect() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let mut input = submission("lost-response");
    // Exceed the stdout pipe capacity: the process cannot deliver its response until read.
    input["content"] = json!("Inspect imports. ".repeat(32_768));
    let mut child = start(local.path(), &input);
    drop(child.stdin.take());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let committed = loop {
        let reopened = Workspace::open(local.path()).unwrap();
        let archive: Value = serde_json::from_slice(&reopened.export().unwrap()).unwrap();
        if let Some(experience) = archive["experiences"].as_array().unwrap().first() {
            break experience.clone();
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("admission did not become visible before its response");
        }
        std::thread::yield_now();
    };
    assert!(
        child.try_wait().unwrap().is_none(),
        "response should still be blocked"
    );
    child.kill().unwrap();
    child.wait().unwrap();
    let retried = admit(local.path(), &input);
    assert!(retried.status.success(), "{}", response(&retried));
    assert_eq!(response(&retried)["result"]["replayed"], true);
    assert_eq!(response(&retried)["result"]["experience"], committed);
    let archive: Value =
        serde_json::from_slice(&Workspace::open(local.path()).unwrap().export().unwrap()).unwrap();
    assert_eq!(archive["experiences"], json!([committed]));
}

#[test]
fn replay_returns_admission_result_after_subsequent_wording_edit() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let input = submission("before-edit");
    let first = admit(local.path(), &input);
    assert!(first.status.success(), "{}", response(&first));
    let original = response(&first)["result"]["experience"].clone();
    let id = daedamnesis::ExperienceId::parse_str(original["id"].as_str().unwrap()).unwrap();
    let workspace = Workspace::open(local.path()).unwrap();
    let edited = workspace
        .update_content(
            id,
            "Inspect the imports before naming the compiler.".into(),
            daedamnesis::ContentChange::TextualCorrection,
        )
        .unwrap();
    let replayed = admit(local.path(), &input);
    assert!(replayed.status.success(), "{}", response(&replayed));
    assert_eq!(response(&replayed)["result"]["experience"], original);
    assert_eq!(workspace.read(id).unwrap(), Some(edited));
}

#[test]
fn help_explains_identified_retries_and_conflict_exit_status() {
    let output = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("help")
        .arg("--json")
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = response(&output)["result"].clone();
    let retry = help["identified_writes"]
        .as_str()
        .expect("retry contract in help");
    for detail in [
        "request_id",
        "workspace",
        "replayed",
        "different",
        "original",
    ] {
        assert!(retry.contains(detail), "missing {detail}: {retry}");
    }
    assert_eq!(help["exit_status"]["5"], "request_conflict");
}

#[cfg(windows)]
#[test]
fn committed_decision_recovers_after_experience_publication_is_denied() {
    use std::path::PathBuf;

    struct DenyNewFiles {
        path: PathBuf,
        principal: String,
    }
    impl Drop for DenyNewFiles {
        fn drop(&mut self) {
            let output = Command::new("icacls.exe")
                .arg(&self.path)
                .arg("/remove:d")
                .arg(&self.principal)
                .output()
                .expect("restore disposable workspace ACL");
            assert!(
                output.status.success(),
                "could not restore temporary ACL: {output:?}"
            );
        }
    }

    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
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
    assert!(sid.starts_with("S-1-"), "expected a Windows user SID");
    let path = local.path().join("experiences").canonicalize().unwrap();
    assert!(path.starts_with(local.path().canonicalize().unwrap()));
    let guard = DenyNewFiles {
        path,
        principal: format!("*{sid}"),
    };
    // Deny only adding files in this disposable directory. Opening/validating the
    // workspace still succeeds, so the committed plan reaches effect publication.
    let denied = Command::new("icacls.exe")
        .arg(&guard.path)
        .arg("/deny")
        .arg(format!("{}:(WD)", guard.principal))
        .output()
        .unwrap();
    assert!(denied.status.success(), "{denied:?}");
    let input = submission("recover-committed-decision");
    let failed = admit(local.path(), &input);
    drop(guard);
    assert_eq!(failed.status.code(), Some(1), "{}", response(&failed));
    assert_eq!(response(&failed)["error"]["code"], "persistence_error");

    let reopened = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(local.path())
        .arg("open")
        .output()
        .unwrap();
    assert!(reopened.status.success(), "{}", response(&reopened));
    let archive: Value =
        serde_json::from_slice(&Workspace::open(local.path()).unwrap().export().unwrap()).unwrap();
    let committed = archive["experiences"].as_array().unwrap();
    assert_eq!(
        committed.len(),
        1,
        "open must finish the committed admission"
    );
    assert_eq!(committed[0]["content"], input["content"]);
    let retry = admit(local.path(), &input);
    assert!(retry.status.success(), "{}", response(&retry));
    assert_eq!(response(&retry)["result"]["replayed"], true);
    assert_eq!(response(&retry)["result"]["experience"], committed[0]);
}
