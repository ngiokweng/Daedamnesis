use std::path::PathBuf;
use std::process::{Command, Output};

use daedamnesis::{Applicability, ExperienceDraft, Review, Workspace};
use serde_json::{Value, json};

struct User {
    root: tempfile::TempDir,
}

impl User {
    fn new() -> Self {
        Self {
            root: tempfile::tempdir().unwrap(),
        }
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ddm"));
        command
            .args(arguments)
            .current_dir(self.root.path())
            .env_remove("DAEDAMNESIS_WORKSPACE")
            .env("LOCALAPPDATA", self.root.path())
            .env("XDG_DATA_HOME", self.root.path())
            .env("HOME", self.root.path())
            .env("USERPROFILE", self.root.path());
        command
    }

    fn run(&self, arguments: &[&str]) -> Value {
        success(self.command(arguments).output().unwrap())
    }

    fn initialize(&self, name: &str) -> PathBuf {
        let path = self.root.path().join(name);
        Workspace::initialize(&path).unwrap();
        path.canonicalize().unwrap()
    }

    fn registry(&self) -> PathBuf {
        self.root.path().join("daedamnesis/workspaces.json")
    }
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn success(output: Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    let result = response(&output);
    assert_eq!(result["ok"], true);
    result
}

fn failure(output: Output, exit: i32, code: &str) -> Value {
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    let result = response(&output);
    assert_eq!(result["ok"], false);
    assert_eq!(result["error"]["code"], code);
    result
}

#[test]
fn registers_selects_and_reads_knowledge_across_processes_and_projects() {
    let user = User::new();
    let first = user.initialize("first knowledge");
    let second = user.initialize("second");
    let experience = Workspace::open(&first)
        .unwrap()
        .admit(
            ExperienceDraft {
                title: "Import inspection".into(),
                content: "Inspect the loader imports.".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    let added = user.run(&["workspace", "add", "main", "first knowledge"]);
    assert!(added["workspace"].is_null());
    assert_eq!(added["result"]["current"], "main");
    assert_eq!(added["result"]["workspaces"][0]["path"], json!(first));

    let project = tempfile::tempdir().unwrap();
    let read = success(
        user.command(&["read", &experience.id.to_string()])
            .current_dir(project.path())
            .output()
            .unwrap(),
    );
    assert_eq!(read["workspace"], json!(first));
    assert_eq!(read["result"]["experience"]["content"], experience.content);
    user.run(&["workspace", "add", "other", "second"]);
    assert_eq!(
        user.run(&["workspace", "list"])["result"]["current"],
        "main"
    );
    user.run(&["workspace", "use", "other"]);
    assert_eq!(user.run(&["open"])["workspace"], json!(second));
    assert_eq!(
        user.run(&["workspace", "current"])["result"],
        json!({"current": "other", "path": second, "source": "selected"})
    );
    failure(
        user.command(&["read", &experience.id.to_string()])
            .output()
            .unwrap(),
        3,
        "not_found",
    );
    user.run(&["workspace", "use", "main"]);
    assert_eq!(user.run(&["open"])["workspace"], json!(first));
}

#[test]
fn explicit_and_environment_overrides_preserve_the_saved_selection() {
    let user = User::new();
    let selected = user.initialize("selected");
    let environment = user.initialize("environment");
    let explicit = user.initialize("explicit");
    user.run(&["workspace", "add", "main", "selected"]);
    let overridden = success(
        user.command(&["open"])
            .env("DAEDAMNESIS_WORKSPACE", &environment)
            .output()
            .unwrap(),
    );
    assert_eq!(overridden["workspace"], json!(environment));
    let explicit_result = success(
        user.command(&["--workspace", explicit.to_str().unwrap(), "open"])
            .env("DAEDAMNESIS_WORKSPACE", &environment)
            .output()
            .unwrap(),
    );
    assert_eq!(explicit_result["workspace"], json!(explicit));
    let current = success(
        user.command(&["workspace", "current"])
            .env("DAEDAMNESIS_WORKSPACE", &environment)
            .output()
            .unwrap(),
    );
    assert_eq!(
        current["result"],
        json!({"current": "main", "path": environment, "source": "environment"})
    );
    assert_eq!(user.run(&["open"])["workspace"], json!(selected));
    failure(
        user.command(&["open"])
            .env("DAEDAMNESIS_WORKSPACE", "")
            .output()
            .unwrap(),
        2,
        "invalid_input",
    );
    assert_eq!(
        user.run(&["workspace", "list"])["result"]["current"],
        "main"
    );
}

#[test]
fn removal_preserves_files_and_clears_only_the_removed_selection() {
    let user = User::new();
    let first = user.initialize("first");
    let second = user.initialize("second");
    user.run(&["init"]);
    user.run(&["workspace", "add", "main", "first"]);
    user.run(&["workspace", "add", "other", "second"]);
    user.run(&["workspace", "remove", "other"]);
    assert_eq!(
        user.run(&["workspace", "current"])["result"]["current"],
        "main"
    );
    user.run(&["workspace", "add", "other", "second"]);
    let removed = user.run(&["workspace", "remove", "main"]);
    assert!(removed["result"]["current"].is_null());
    assert_eq!(removed["result"]["workspaces"].as_array().unwrap().len(), 1);
    let current = user.run(&["workspace", "current"]);
    assert_eq!(current["result"]["source"], "default");
    assert_eq!(user.run(&["open"])["workspace"], current["result"]["path"]);
    Workspace::open(first).unwrap();
    Workspace::open(second).unwrap();
}

#[test]
fn gui_unregister_keeps_cli_current_and_effective_workspace_consistent() {
    let user = User::new();
    let selected = user.initialize("selected");
    let replacement = user.initialize("replacement");
    user.run(&["workspace", "add", "main", "selected"]);
    let registry = daedamnesis::WorkspaceRegistry::at(user.root.path().join("daedamnesis"));
    registry.unregister_for_gui("main").unwrap();
    registry.register_for_gui("main", &replacement).unwrap();
    assert_eq!(
        user.run(&["workspace", "current"])["result"],
        json!({"current":"main", "path": selected, "source":"selected"})
    );
    assert_eq!(user.run(&["open"])["workspace"], json!(selected));
    user.run(&["workspace", "use", "main"]);
    assert_eq!(user.run(&["open"])["workspace"], json!(replacement));
}

#[test]
fn empty_registry_inspection_and_help_have_no_filesystem_side_effects() {
    let user = User::new();
    assert_eq!(
        user.run(&["workspace", "list"])["result"],
        json!({"current": null, "workspaces": []})
    );
    assert_eq!(
        user.run(&["workspace", "current"])["result"]["source"],
        "default"
    );
    let help = user.run(&["help", "--json"]);
    for usage in [
        "workspace add NAME PATH",
        "workspace list",
        "workspace use NAME",
        "workspace current",
        "workspace remove NAME",
    ] {
        assert!(
            help["result"]["commands"]
                .as_array()
                .unwrap()
                .iter()
                .any(|command| command["usage"] == usage)
        );
    }
    assert!(!user.root.path().join("daedamnesis").exists());
}

#[test]
fn invalid_commands_and_failed_changes_preserve_the_registry() {
    let user = User::new();
    let first = user.initialize("first");
    user.run(&["workspace", "add", "main", "first"]);
    let original = std::fs::read(user.registry()).unwrap();
    for args in [
        vec!["workspace"],
        vec!["workspace", "add", "name"],
        vec!["workspace", "add", " ", "first"],
        vec!["workspace", "add", "--bad", "first"],
        vec!["workspace", "add", "name", ""],
        vec!["workspace", "list", "extra"],
        vec!["workspace", "use"],
        vec!["workspace", "remove"],
        vec!["--workspace", "first", "workspace", "list"],
    ] {
        failure(user.command(&args).output().unwrap(), 2, "invalid_input");
    }
    failure(
        user.command(&["workspace", "add", "main", "first"])
            .output()
            .unwrap(),
        7,
        "already_exists",
    );
    for operation in ["use", "remove"] {
        failure(
            user.command(&["workspace", operation, "missing"])
                .output()
                .unwrap(),
            3,
            "not_found",
        );
    }
    failure(
        user.command(&["workspace", "add", "missing", "missing"])
            .output()
            .unwrap(),
        4,
        "invalid_workspace",
    );
    assert!(!user.root.path().join("missing").exists());
    assert_eq!(std::fs::read(user.registry()).unwrap(), original);

    // A moved knowledge directory remains visible for repair or removal. Opening it
    // must fail instead of silently directing subsequent writes to another workspace.
    std::fs::rename(first, user.root.path().join("moved")).unwrap();
    assert_eq!(
        user.run(&["workspace", "list"])["result"]["current"],
        "main"
    );
    failure(
        user.command(&["workspace", "use", "main"])
            .output()
            .unwrap(),
        4,
        "invalid_workspace",
    );
    failure(
        user.command(&["open"]).output().unwrap(),
        4,
        "invalid_workspace",
    );
    assert_eq!(std::fs::read(user.registry()).unwrap(), original);
    user.run(&["workspace", "remove", "main"]);
}

#[test]
fn corrupt_registry_is_neither_overwritten_nor_silently_ignored() {
    let user = User::new();
    let first = user.initialize("first");
    user.run(&["workspace", "add", "main", "first"]);
    for corrupt in [
        "{broken",
        r#"{"current":"missing","workspaces":{}}"#,
        r#"{"current":"main","workspaces":{"main":"relative"}}"#,
    ] {
        std::fs::write(user.registry(), corrupt).unwrap();
        for args in [
            vec!["workspace", "list"],
            vec!["workspace", "add", "other", "first"],
            vec!["open"],
        ] {
            failure(
                user.command(&args).output().unwrap(),
                1,
                "persistence_error",
            );
        }
        assert_eq!(std::fs::read_to_string(user.registry()).unwrap(), corrupt);
        user.run(&["--workspace", first.to_str().unwrap(), "open"]);
        success(
            user.command(&["open"])
                .env("DAEDAMNESIS_WORKSPACE", &first)
                .output()
                .unwrap(),
        );
        user.run(&["help", "--json"]);
    }
}

#[test]
fn concurrent_registrations_are_preserved() {
    let user = User::new();
    user.initialize("shared");
    let mut children = Vec::new();
    for index in 0..8 {
        children.push(
            user.command(&["workspace", "add", &format!("name-{index}"), "shared"])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        );
    }
    for child in children {
        success(child.wait_with_output().unwrap());
    }
    let listed = user.run(&["workspace", "list"]);
    let entries = listed["result"]["workspaces"].as_array().unwrap();
    assert_eq!(entries.len(), 8);
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry["current"] == true)
            .count(),
        1
    );
}
