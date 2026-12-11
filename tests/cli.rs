use std::path::Path;
use std::process::{Command, Output};

use daedamnesis::{Applicability, ExperienceDraft, Review, Workspace};
use serde_json::Value;

fn run(workspace: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(workspace)
        .args(arguments)
        .env_remove("DAEDAMNESIS_WORKSPACE")
        .output()
        .unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{:?}", output);
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn initializes_and_reopens_an_explicit_workspace_across_processes() {
    let local = tempfile::tempdir().unwrap();
    let path = local.path().join("knowledge");
    let initialized = run(&path, &["init"]);
    assert!(initialized.status.success());
    let initialized = response(&initialized);
    assert_eq!(initialized["ok"], true);
    assert_eq!(
        initialized["workspace"],
        path.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(initialized["result"]["status"], "ready");

    let reopened = run(&path, &["open"]);
    assert!(reopened.status.success());
    assert_eq!(response(&reopened), initialized);
}

#[test]
fn reads_existing_reviewed_experience_without_reinitialization_losing_records() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let admitted = workspace
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Compare imports with the build manifest.".into(),
                applicability: Applicability::default(),
                tags: vec!["build-provenance".into()],
            },
            Review::TrustedAutomation {
                pipeline: "review-ci".into(),
            },
        )
        .unwrap();
    drop(workspace);

    assert!(run(local.path(), &["init"]).status.success());
    for _ in 0..2 {
        let output = run(local.path(), &["read", &admitted.id.to_string()]);
        assert!(output.status.success());
        assert_eq!(
            response(&output)["result"]["experience"],
            serde_json::to_value(&admitted).unwrap()
        );
    }
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read(admitted.id)
            .unwrap(),
        Some(admitted)
    );
}

#[test]
fn rejects_invalid_requests_as_json_without_prompting_or_opening_a_workspace() {
    let local = tempfile::tempdir().unwrap();
    let path = local.path().join("not-initialized");
    for arguments in [
        vec![],
        vec!["unknown"],
        vec!["read"],
        vec!["read", "not-a-uuid"],
        vec!["init", "unexpected"],
        vec!["open", "--unknown"],
    ] {
        let output = run(&path, &arguments);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let result = response(&output);
        assert_eq!(result["ok"], false);
        assert_eq!(result["error"]["code"], "invalid_input");
        assert!(!result["error"]["message"].as_str().unwrap().is_empty());
    }
    assert!(Workspace::open(&path).is_err());
}

#[test]
fn shares_the_per_user_default_across_projects_and_explicit_selection_wins() {
    let local = tempfile::tempdir().unwrap();
    let user_data = local.path().join("user-data");
    let first_project = tempfile::tempdir().unwrap();
    let second_project = tempfile::tempdir().unwrap();
    let invoke_default = |directory: &Path, command: &str| {
        Command::new(env!("CARGO_BIN_EXE_ddm"))
            .arg(command)
            .current_dir(directory)
            .env_remove("DAEDAMNESIS_WORKSPACE")
            .env("LOCALAPPDATA", &user_data)
            .env("XDG_DATA_HOME", &user_data)
            .env("HOME", local.path())
            .output()
            .unwrap()
    };
    let initialized = invoke_default(first_project.path(), "init");
    assert!(initialized.status.success(), "{initialized:?}");
    let expected = user_data
        .join("daedamnesis")
        .join("workspace")
        .canonicalize()
        .unwrap();
    assert_eq!(
        response(&initialized)["workspace"],
        expected.to_str().unwrap()
    );
    let opened = invoke_default(second_project.path(), "open");
    assert!(opened.status.success());
    assert_eq!(response(&opened), response(&initialized));

    let override_path = local.path().join("overridden");
    let overridden = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("init")
        .env("DAEDAMNESIS_WORKSPACE", &override_path)
        .output()
        .unwrap();
    assert!(overridden.status.success());
    assert_eq!(
        response(&overridden)["workspace"],
        override_path.canonicalize().unwrap().to_str().unwrap()
    );

    let explicit = local.path().join("explicit");
    let selected = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(&explicit)
        .arg("init")
        .env("DAEDAMNESIS_WORKSPACE", &override_path)
        .output()
        .unwrap();
    assert!(selected.status.success());
    assert_eq!(
        response(&selected)["workspace"],
        explicit.canonicalize().unwrap().to_str().unwrap()
    );
}

#[test]
fn help_is_human_readable_and_machine_schema_is_explicit() {
    let local = tempfile::tempdir().unwrap();
    let path = local.path().join("not-initialized");
    for command in ["help", "--help", "-h"] {
        let output = run(&path, &[command]);
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.starts_with("Usage: ddm"), "{text}");
        assert!(!text.starts_with('{'), "{text}");
        assert!(!text.contains(path.to_str().unwrap()), "{text}");
        assert!(
            text.contains("ddm admit --request-file request.json"),
            "{text}"
        );
        assert!(text.contains("strict UTF-8"), "{text}");
        assert!(!text.contains("Get-Content"), "{text}");
    }

    let output = run(&path, &["help", "--json"]);
    let response = response(&output);
    assert_eq!(
        response["result"]["usage"],
        "ddm [--workspace PATH] [--request-file PATH] COMMAND"
    );
    assert!(response["result"]["commands"].is_array());
    assert!(
        response["result"]["request_file"]["encoding"]
            .as_str()
            .unwrap()
            .contains("Strict UTF-8")
    );
    assert!(Workspace::open(&path).is_err());
}

#[test]
fn discovers_commands_wire_values_and_review_policy_without_initializing() {
    let local = tempfile::tempdir().unwrap();
    let path = local.path().join("not-initialized");
    let output = run(&path, &["help", "--json"]);
    assert!(output.status.success(), "{output:?}");
    let result = response(&output);
    let help = &result["result"];
    assert!(
        help["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["usage"] == "read EXPERIENCE_ID")
    );
    assert_eq!(
        help["values"]["facets"]["platform"],
        serde_json::json!(["android", "linux", "mac_os", "windows", "bare_metal"])
    );
    assert_eq!(
        help["values"]["facets"]["format"],
        serde_json::json!(["apk", "elf", "mach_o", "pe", "raw"])
    );
    assert_eq!(help["values"]["review_source"][0], "human");
    assert_eq!(
        help["values"]["review_source"][1]["trusted_automation"]["pipeline"],
        "nonempty pipeline name"
    );
    assert!(help["review_policy"].as_str().unwrap().contains("reviewed"));
    assert!(
        help["workspace_selection"]
            .as_str()
            .unwrap()
            .contains("DAEDAMNESIS_WORKSPACE")
    );
    assert_eq!(help["exit_status"]["2"], "invalid_input");
    assert!(Workspace::open(&path).is_err());
}

#[test]
fn distinguishes_unknown_experiences_from_invalid_workspace_selection() {
    let local = tempfile::tempdir().unwrap();
    Workspace::initialize(local.path()).unwrap();
    let missing = run(
        local.path(),
        &["read", "e55fd947-dc67-4055-b65f-a35bd449a4a7"],
    );
    assert_eq!(missing.status.code(), Some(3));
    assert_eq!(response(&missing)["error"]["code"], "not_found");
    assert_eq!(
        response(&missing)["workspace"],
        local.path().canonicalize().unwrap().to_str().unwrap()
    );

    let not_initialized = local.path().join("missing");
    let occupied = local.path().join("occupied");
    std::fs::write(&occupied, "existing user data").unwrap();
    for (path, operation) in [(&not_initialized, "open"), (&occupied, "init")] {
        let output = run(path, &[operation]);
        assert_eq!(output.status.code(), Some(4));
        let result = response(&output);
        assert_eq!(result["error"]["code"], "invalid_workspace");
        assert!(Path::new(result["workspace"].as_str().unwrap()).is_absolute());
    }
    assert_eq!(
        std::fs::read_to_string(occupied).unwrap(),
        "existing user data"
    );
    for arguments in [
        vec!["--workspace"],
        vec!["--workspace", "", "init"],
        vec!["--workspace", "one", "--workspace", "two", "init"],
    ] {
        let output = run(local.path(), &arguments);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
    }
}

#[test]
fn falls_back_to_the_user_home_when_the_data_directory_is_unset_or_empty() {
    let local = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("init")
        .env_remove("DAEDAMNESIS_WORKSPACE")
        .env("LOCALAPPDATA", "")
        .env("XDG_DATA_HOME", "")
        .env("USERPROFILE", local.path())
        .env("HOME", local.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    #[cfg(windows)]
    let expected = local
        .path()
        .join("AppData")
        .join("Local")
        .join("daedamnesis")
        .join("workspace");
    #[cfg(not(windows))]
    let expected = local
        .path()
        .join(".local")
        .join("share")
        .join("daedamnesis")
        .join("workspace");
    assert_eq!(
        response(&output)["workspace"],
        expected.canonicalize().unwrap().to_str().unwrap()
    );
}

#[test]
fn admits_reviewed_extraction_without_bundles_and_reads_it_in_another_process() {
    use std::io::Write;
    use std::process::Stdio;

    let local = tempfile::tempdir().unwrap();
    assert!(run(local.path(), &["init"]).status.success());
    let draft = extraction_draft();
    for (request_id, review) in [
        (
            "extract-import-tracing-admit-human",
            serde_json::json!("human"),
        ),
        (
            "extract-import-tracing-admit-automation",
            serde_json::json!({"trusted_automation": {"pipeline": "review-ci"}}),
        ),
    ] {
        let mut input = draft["experience"].clone();
        input["request_id"] = serde_json::json!(request_id);
        input["review"] = review;
        let mut child = Command::new(env!("CARGO_BIN_EXE_ddm"))
            .arg("--workspace")
            .arg(local.path())
            .arg("admit")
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
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let admitted = response(&output)["result"]["experience"].clone();
        assert_eq!(admitted["content"], input["content"]);
        assert_eq!(admitted["tags"], input["tags"]);
        assert_eq!(admitted["review_source"], input["review"]);
        assert_eq!(admitted["applicability"], input["applicability"]);
        assert_eq!(admitted["bundle_references"], serde_json::json!([]));
        let read = run(local.path(), &["read", admitted["id"].as_str().unwrap()]);
        assert!(read.status.success(), "{read:?}");
        assert_eq!(response(&read)["result"]["experience"], admitted);
    }
}

fn extraction_draft() -> Value {
    serde_json::json!({
        "experience": {
            "title": "Import inspection", "content": "## Problem or observation\nLocate uses of a statically imported API in a PE binary.\n\n## Conclusion or method\nFind the API's import entry, follow its code references, and inspect any intervening wrappers before interpreting the calling code.\n\n## Limitations\nDynamically resolved APIs and obfuscated dispatch require additional analysis.",
            "applicability": {
                "facets": {
                    "domain": "executable",
                    "platform": "windows",
                    "format": "pe",
                    "toolchain": "disassembler",
                    "stage": "static_analysis"
                },
                "conditions": []
            },
            "tags": ["import-tracing"]
        },
        "bundles": [],
        "bundle_references": []
    })
}

fn admission_command(workspace: &Path) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_ddm"))
        .arg("--workspace")
        .arg(workspace)
        .arg("admit")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

fn submission() -> Value {
    serde_json::json!({
        "title": "Import inspection", "content": "Inspect the import table.",
        "applicability": {"facets": {}, "conditions": []},
        "tags": ["imports"],
        "review": "human"
    })
}

#[test]
fn concurrent_cli_admissions_remain_readable_and_retrievable_after_reopening() {
    use daedamnesis::{ExperienceId, RetrievalQuery};
    use std::io::Write;
    let local = tempfile::tempdir().unwrap();
    assert!(run(local.path(), &["init"]).status.success());
    let mut children = Vec::new();
    for index in 0..8 {
        let mut child = admission_command(local.path());
        let mut input = submission();
        input["content"] = serde_json::json!(format!("Inspect import family {index}."));
        child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        children.push((child, input));
    }
    // Every process has its own request, but EOF gates execution until all are launched.
    for (child, _) in &mut children {
        drop(child.stdin.take());
    }
    let mut expected = Vec::new();
    for (child, input) in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let admitted = response(&output)["result"]["experience"].clone();
        assert_eq!(admitted["content"], input["content"]);
        let read = run(local.path(), &["read", admitted["id"].as_str().unwrap()]);
        assert!(read.status.success(), "{read:?}");
        assert_eq!(response(&read)["result"]["experience"], admitted);
        expected.push(ExperienceId::parse_str(admitted["id"].as_str().unwrap()).unwrap());
    }
    expected.sort();
    expected.dedup();
    assert_eq!(expected.len(), 8);
    let reopened = Workspace::open(local.path()).unwrap();
    let retrieved = reopened
        .retrieve(RetrievalQuery {
            tags: vec!["imports".into()],
            max_results: 8,
            ..Default::default()
        })
        .unwrap();
    let mut actual = retrieved
        .results
        .iter()
        .map(|result| result.experience.id)
        .collect::<Vec<_>>();
    actual.sort();
    assert_eq!(actual, expected);
}

#[test]
fn rejects_invalid_admissions_without_publishing_experiences() {
    use std::io::Write;
    let local = tempfile::tempdir().unwrap();
    assert!(run(local.path(), &["init"]).status.success());
    let mut cases = vec![extraction_draft().to_string()];
    for review in [
        serde_json::json!("unreviewed"),
        serde_json::json!({"trusted_automation": {"pipeline": "  "}}),
    ] {
        let mut input = submission();
        input["review"] = review;
        cases.push(input.to_string());
    }
    let mut missing = submission();
    missing.as_object_mut().unwrap().remove("review");
    cases.push(missing.to_string());
    let mut missing_title = submission();
    missing_title.as_object_mut().unwrap().remove("title");
    cases.push(missing_title.to_string());
    for (field, value) in [
        ("tags", serde_json::json!(["../invalid"])),
        ("content", serde_json::json!(" \n\t")),
        ("title", serde_json::json!(" \n\t")),
        ("unexpected", serde_json::json!(true)),
    ] {
        let mut input = submission();
        input[field] = value;
        cases.push(input.to_string());
    }
    for applicability in [
        serde_json::json!({"facets": {"platfrom": "linux"}, "conditions": []}),
        serde_json::json!({"facets": {}, "conditions": [], "unknown": true}),
    ] {
        let mut input = submission();
        input["applicability"] = applicability;
        cases.push(input.to_string());
    }
    cases.push("{malformed".into());
    for input in cases {
        let mut child = admission_command(local.path());
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{input}: {output:?}");
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
    }
    let exported = run(local.path(), &["export"]);
    assert!(exported.status.success(), "{exported:?}");
    let archive: Value = serde_json::from_slice(&exported.stdout).unwrap();
    assert_eq!(archive["experiences"], serde_json::json!([]));
}
