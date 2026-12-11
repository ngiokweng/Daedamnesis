//! Request files preserve UTF-8 text across the CLI and persisted maintenance history.

use std::path::Path;
use std::process::{Command, Output};

use daedamnesis::Workspace;
use serde_json::{Value, json};

fn run_file(workspace: &Path, arguments: &[&str], file: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ddm"))
        .args(arguments)
        .arg("--request-file")
        .arg(file)
        .arg("--workspace")
        .arg(workspace)
        .env_remove("DAEDAMNESIS_WORKSPACE")
        .output()
        .unwrap()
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

fn request(workspace: &Path, file: &Path, command: &[&str], input: &Value) -> Value {
    std::fs::write(file, serde_json::to_vec(input).unwrap()).unwrap();
    success(run_file(workspace, command, file))
}

#[test]
fn request_file_preserves_chinese_bundle_pin_reason_and_summary_in_history() {
    let local = tempfile::tempdir().unwrap();
    let workspace = local.path().join("knowledge");
    Workspace::initialize(&workspace).unwrap();
    let file = local.path().join("綁定請求 🦀.json");
    let admission = json!({
        "request_id": "admit-fnv", "title": "FNV guard 經驗",
        "content": "先確認 signed-byte FNV guard，再套用對應的 profile。合法問號 ?",
        "applicability": {"facets": {}, "conditions": []}, "tags": [], "review": "human"
    });
    let admitted = request(&workspace, &file, &["admit"], &admission);
    let id = admitted["experience"]["id"].as_str().unwrap();
    assert_eq!(admitted["experience"]["title"], admission["title"]);
    assert_eq!(admitted["experience"]["content"], admission["content"]);

    let current = success(
        Command::new(env!("CARGO_BIN_EXE_ddm"))
            .arg("--workspace")
            .arg(&workspace)
            .args(["read", id])
            .output()
            .unwrap(),
    );
    let bundle = request(
        &workspace,
        &file,
        &["bundle", "create"],
        &json!({
            "name": "PairIP lifter", "version": "1.0",
            "usage_contract": {"instructions": "使用外部 Python 腳本分析輸入檔案。"},
            "environment": [], "compatibility": {}
        }),
    );
    let context = json!({
        "reason": "確認 signed-byte FNV guard 後，選擇適用的 profile 並綁定 guard 工具。",
        "summary": "綁定已驗證的 PairIP lifter 工具。",
        "triggering_feedback": null
    });
    let pins = request(
        &workspace,
        &file,
        &["set-bundle-pins"],
        &json!({
            "request_id": "pin-fnv", "experience_id": id,
            "expected_state": current["state_token"],
            "references": [bundle["bundle"]["reference"]], "context": context
        }),
    );
    assert_eq!(pins["experience"]["revisions"][0]["context"], context);

    let history = request(
        &workspace,
        &file,
        &["history"],
        &json!({"experience_id": id}),
    );
    assert_eq!(history["revisions"][0]["context"], context);
}

#[test]
fn request_file_accepts_bom_relative_paths_and_options_before_the_command_without_reading_stdin() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path().join("knowledge")).unwrap();
    std::fs::write(local.path().join("query.json"), b"\xef\xbb\xbf{}").unwrap();
    let stdin = local.path().join("stdin.json");
    std::fs::write(&stdin, b"not JSON\xff").unwrap();
    let result = success(
        Command::new(env!("CARGO_BIN_EXE_ddm"))
            .current_dir(local.path())
            .args([
                "--request-file",
                "query.json",
                "--workspace",
                "knowledge",
                "retrieve",
            ])
            .stdin(std::fs::File::open(stdin).unwrap())
            .output()
            .unwrap(),
    );
    assert_eq!(result["results"], json!([]));
    assert!(result["trace_id"].is_string());
}

#[test]
fn every_json_command_validates_request_file_utf8_before_opening_the_workspace() {
    let local = tempfile::tempdir().unwrap();
    let workspace = local.path().join("not-initialized");
    let file = local.path().join("invalid.json");
    std::fs::write(&file, b"{\"reason\":\"\xff\"}").unwrap();
    let id = "e55fd947-dc67-4055-b65f-a35bd449a4a7";
    for arguments in [
        vec!["admit"],
        vec!["retrieve"],
        vec!["import"],
        vec!["update-content"],
        vec!["full-read"],
        vec!["set-bundle-pins"],
        vec!["delete-experience"],
        vec!["declare-conflict"],
        vec!["narrow-applicability"],
        vec!["split-experience"],
        vec!["lifecycle"],
        vec!["history"],
        vec!["revision"],
        vec!["snapshot"],
        vec!["recover-snapshot"],
        vec!["bundle", "create"],
        vec!["bundle", "publish"],
        vec!["bundle", "read"],
        vec!["bundle", "delete"],
        vec!["report", "start"],
        vec!["report", "complete"],
        vec!["report", "correct"],
        vec!["report", "interpret"],
        vec!["report", "list"],
        vec!["feedback", "submit"],
        vec!["feedback", "triage", id],
    ] {
        let output = run_file(&workspace, &arguments, &file);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}: {output:?}");
        let value = response(&output);
        assert_eq!(value["error"]["code"], "invalid_input");
        assert_eq!(value["workspace"], Value::Null);
        let message = value["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("--request-file"),
            "{arguments:?}: {message}"
        );
        assert!(message.contains("UTF-8"), "{arguments:?}: {message}");
        assert!(message.contains("invalid.json"), "{arguments:?}: {message}");
    }
    assert!(!workspace.exists());
}

#[test]
fn unreadable_or_invalid_request_files_fail_without_creating_a_workspace() {
    let local = tempfile::tempdir().unwrap();
    let workspace = local.path().join("not-initialized");
    for file in [
        local.path().join("missing.json"),
        local.path().to_path_buf(),
    ] {
        let output = run_file(&workspace, &["admit"], &file);
        assert_eq!(output.status.code(), Some(2));
        let value = response(&output);
        assert_eq!(value["error"]["code"], "invalid_input");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--request-file")
        );
    }

    let file = local.path().join("invalid.json");
    for bytes in [
        &b"{}\xff"[..],
        &b"\xff\xfe{\x00}\x00"[..],
        &b""[..],
        &b"{"[..],
        &b"{} {}"[..],
        &b"{\"unexpected\":true}"[..],
    ] {
        std::fs::write(&file, bytes).unwrap();
        let output = run_file(&workspace, &["retrieve"], &file);
        assert_eq!(output.status.code(), Some(2), "{bytes:?}: {output:?}");
        let value = response(&output);
        assert_eq!(value["error"]["code"], "invalid_input");
        assert_eq!(value["workspace"], Value::Null);
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--request-file")
        );
    }
    assert!(!workspace.exists());
}

#[test]
fn request_file_rejects_missing_empty_or_repeated_paths() {
    let local = tempfile::tempdir().unwrap();
    let workspace = local.path().join("not-initialized");
    for arguments in [
        vec!["admit", "--request-file"],
        vec!["admit", "--request-file", ""],
        vec![
            "admit",
            "--request-file",
            "one.json",
            "--request-file",
            "two.json",
        ],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ddm"))
            .arg("--workspace")
            .arg(&workspace)
            .args(&arguments)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{arguments:?}: {output:?}");
        let value = response(&output);
        assert_eq!(value["error"]["code"], "invalid_input");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--request-file")
        );
    }
    assert!(!workspace.exists());
}

#[test]
fn commands_without_json_input_reject_request_files_before_execution() {
    let local = tempfile::tempdir().unwrap();
    let file = local.path().join("missing.json");
    let id = "e55fd947-dc67-4055-b65f-a35bd449a4a7";
    for arguments in [
        vec!["init"],
        vec!["open"],
        vec!["read", id],
        vec!["help"],
        vec!["help", "--json"],
        vec!["gui", "--no-open"],
        vec!["workspace", "list"],
        vec!["skill", "install", "--project"],
        vec!["report", "selection", id],
        vec!["report", "read", id],
        vec!["report", "metrics", id],
        vec!["feedback", "read", id],
        vec!["feedback", "diagnostics", id],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_ddm"))
            .current_dir(local.path())
            .args(&arguments)
            .arg("--request-file")
            .arg(&file)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{arguments:?}: {output:?}");
        let value = response(&output);
        assert_eq!(value["error"]["code"], "invalid_input");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("only supported")
        );
    }
    assert_eq!(std::fs::read_dir(local.path()).unwrap().count(), 0);
}

#[test]
fn export_rejects_request_files_and_keeps_stdout_empty_in_both_option_positions() {
    let local = tempfile::tempdir().unwrap();
    let file = local.path().join("missing.json");
    for before_command in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ddm"));
        if !before_command {
            command.arg("export");
        }
        command.arg("--request-file").arg(&file);
        if before_command {
            command.arg("export");
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        let value: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(value["error"]["code"], "invalid_input");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--request-file")
        );
    }
}
