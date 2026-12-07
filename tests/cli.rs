use std::path::Path;
use std::process::{Command, Output};

use daedamnesis::{Applicability, ExperienceDraft, Review, Workspace};
use serde_json::Value;

fn run(workspace: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_daedamnesis"))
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
        Command::new(env!("CARGO_BIN_EXE_daedamnesis"))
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
    let overridden = Command::new(env!("CARGO_BIN_EXE_daedamnesis"))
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
    let selected = Command::new(env!("CARGO_BIN_EXE_daedamnesis"))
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
fn discovers_commands_wire_values_and_review_policy_without_initializing() {
    let local = tempfile::tempdir().unwrap();
    let path = local.path().join("not-initialized");
    for command in ["help", "--help", "-h"] {
        let output = run(&path, &[command]);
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
    }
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
    let output = Command::new(env!("CARGO_BIN_EXE_daedamnesis"))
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
