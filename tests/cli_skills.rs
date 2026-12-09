use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn run(project: &Path, home: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ddm"))
        .args(arguments)
        .current_dir(project)
        .env("HOME", home)
        .env("USERPROFILE", home)
        // Installation must not resolve or initialize the knowledge workspace.
        .env("DAEDAMNESIS_WORKSPACE", "")
        .output()
        .unwrap()
}

fn response(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn collect(root: &Path, directory: &Path, result: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(root, &path, result);
            } else {
                result.insert(
                    path.strip_prefix(root).unwrap().into(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut result = BTreeMap::new();
    collect(root, root, &mut result);
    result
}

#[test]
fn project_install_contains_every_bundled_file_without_a_workspace() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let output = run(
        project.path(),
        home.path(),
        &["skill", "install", "--project"],
    );
    assert!(output.status.success(), "{output:?}");
    let response = response(&output);
    let destination = project.path().join(".agents/skills");
    assert_eq!(response["workspace"], Value::Null);
    assert_eq!(response["result"]["scope"], "project");
    assert_eq!(
        response["result"]["directory"],
        destination.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(response["result"]["written_files"], 6);
    assert_eq!(response["result"]["unchanged_files"], 0);
    assert_eq!(
        files(&destination),
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("skills"))
    );
    assert!(!home.path().join(".agents").exists());
    assert!(!project.path().join("experiences").exists());
    assert!(!project.path().join(".workspace.lock").exists());
}

#[test]
fn global_install_is_shared_across_projects_in_the_selected_home() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let output = run(first.path(), home.path(), &["skill", "install", "--global"]);
    assert!(output.status.success(), "{output:?}");
    let installed = response(&output);
    assert_eq!(installed["workspace"], Value::Null);
    assert_eq!(installed["result"]["scope"], "global");
    assert_eq!(
        installed["result"]["directory"],
        home.path()
            .join(".agents/skills")
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
    );
    assert_eq!(
        files(&home.path().join(".agents/skills")),
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("skills"))
    );
    let repeated = run(
        second.path(),
        home.path(),
        &["skill", "install", "--global"],
    );
    assert!(repeated.status.success(), "{repeated:?}");
    assert_eq!(response(&repeated)["result"]["written_files"], 0);
    assert_eq!(response(&repeated)["result"]["unchanged_files"], 6);
    assert!(!first.path().join(".agents").exists());
    assert!(!second.path().join(".agents").exists());
}

#[test]
fn conflicts_are_checked_before_writes_and_force_preserves_unmanaged_files() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let arguments = ["skill", "install", "--project"];
    assert!(
        run(project.path(), home.path(), &arguments)
            .status
            .success()
    );
    let root = project.path().join(".agents/skills");
    let missing = root.join("daedamnesis-extract/SKILL.md");
    fs::remove_file(&missing).unwrap();
    let changed = root.join("daedamnesis-use/agents/openai.yaml");
    fs::write(&changed, "custom metadata").unwrap();
    let extra = root.join("daedamnesis-use/custom.txt");
    fs::write(&extra, "keep me").unwrap();
    fs::create_dir(root.join("another-skill")).unwrap();
    fs::write(root.join("another-skill/SKILL.md"), "another skill").unwrap();
    let before = files(&root);

    let conflict = run(project.path(), home.path(), &arguments);
    assert_eq!(conflict.status.code(), Some(7), "{conflict:?}");
    assert_eq!(response(&conflict)["error"]["code"], "already_exists");
    assert!(
        response(&conflict)["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--force")
    );
    assert_eq!(files(&root), before);
    assert!(!missing.exists());

    let forced = run(
        project.path(),
        home.path(),
        &["skill", "install", "--project", "--force"],
    );
    assert!(forced.status.success(), "{forced:?}");
    assert_eq!(response(&forced)["result"]["written_files"], 2);
    let mut expected = files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("skills"));
    expected.insert(
        PathBuf::from("daedamnesis-use/custom.txt"),
        b"keep me".to_vec(),
    );
    expected.insert(
        PathBuf::from("another-skill/SKILL.md"),
        b"another skill".to_vec(),
    );
    assert_eq!(files(&root), expected);
}

#[test]
fn invalid_options_and_home_directories_fail_without_creating_files() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    for arguments in [
        vec!["skill"],
        vec!["skill", "unknown"],
        vec!["skill", "install"],
        vec!["skill", "install", "--force"],
        vec!["skill", "install", "--project", "--global"],
        vec!["skill", "install", "--project", "--project"],
        vec!["skill", "install", "--global", "--force", "--force"],
        vec!["skill", "install", "--project", "--unknown"],
        vec!["--workspace", "unused", "skill", "install", "--project"],
    ] {
        let output = run(project.path(), home.path(), &arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}: {output:?}");
        assert_eq!(response(&output)["error"]["code"], "invalid_input");
        assert_eq!(response(&output)["workspace"], Value::Null);
    }
    for invalid_home in ["", "relative-home"] {
        let output = run(
            project.path(),
            Path::new(invalid_home),
            &["skill", "install", "--global"],
        );
        assert_eq!(output.status.code(), Some(2), "{output:?}");
    }
    assert_eq!(fs::read_dir(project.path()).unwrap().count(), 0);
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn force_does_not_replace_directories_or_files_used_as_parent_directories() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    fs::write(project.path().join(".agents"), "keep me").unwrap();
    let arguments = ["skill", "install", "--project", "--force"];
    let output = run(project.path(), home.path(), &arguments);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(
        fs::read(project.path().join(".agents")).unwrap(),
        b"keep me"
    );
    fs::remove_file(project.path().join(".agents")).unwrap();
    let blocked = project
        .path()
        .join(".agents/skills/daedamnesis-use/SKILL.md");
    fs::create_dir_all(&blocked).unwrap();
    let output = run(project.path(), home.path(), &arguments);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(blocked.is_dir());
    assert!(
        !project
            .path()
            .join(".agents/skills/daedamnesis-extract")
            .exists()
    );
}

#[cfg(unix)]
#[test]
fn force_rejects_symlinked_directories_and_files_without_modifying_the_target() {
    use std::os::unix::fs::symlink;

    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let arguments = ["skill", "install", "--project", "--force"];
    let agents = project.path().join(".agents");
    symlink(external.path(), &agents).unwrap();
    assert_eq!(
        run(project.path(), home.path(), &arguments).status.code(),
        Some(2)
    );
    assert_eq!(fs::read_dir(external.path()).unwrap().count(), 0);
    fs::remove_file(&agents).unwrap();
    let extract = agents.join("skills/daedamnesis-extract");
    fs::create_dir_all(&extract).unwrap();
    let target = external.path().join("custom.md");
    fs::write(&target, "keep me").unwrap();
    symlink(&target, extract.join("SKILL.md")).unwrap();
    assert_eq!(
        run(project.path(), home.path(), &arguments).status.code(),
        Some(2)
    );
    assert_eq!(fs::read(&target).unwrap(), b"keep me");
}

#[cfg(windows)]
#[test]
fn force_rejects_directory_junctions_without_writing_outside_the_project() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let junction = project.path().join(".agents");
    let created = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&junction)
        .arg(external.path())
        .output()
        .unwrap();
    assert!(created.status.success(), "{created:?}");
    let output = run(
        project.path(),
        home.path(),
        &["skill", "install", "--project", "--force"],
    );
    // Remove only the junction; its target remains available for the preservation check.
    fs::remove_dir(&junction).unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(fs::read_dir(external.path()).unwrap().count(), 0);
}

#[test]
fn installation_is_discoverable_in_both_help_formats() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let output = run(project.path(), home.path(), &["help"]);
    assert!(output.status.success(), "{output:?}");
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("skill install --project"));
    assert!(help.contains("skill install --global"));
    assert!(help.contains("--force"));
    let output = run(project.path(), home.path(), &["help", "--json"]);
    assert!(output.status.success(), "{output:?}");
    let help = response(&output);
    assert!(
        help["result"]["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|command| command["usage"] == "skill install (--project | --global) [--force]")
    );
    assert!(
        help["result"]["skill_installation"]["global"]
            .as_str()
            .unwrap()
            .contains("USERPROFILE")
    );
    assert_eq!(fs::read_dir(project.path()).unwrap().count(), 0);
}
