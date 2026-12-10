use daedamnesis::{Workspace, WorkspaceRegistry};

#[test]
fn opening_a_registered_workspace_does_not_change_the_cli_selection() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("first");
    let second = root.path().join("second");
    Workspace::initialize(&first).unwrap();
    Workspace::initialize(&second).unwrap();
    let registry = WorkspaceRegistry::at(root.path().join("registry"));
    registry.add("first", &first).unwrap();
    registry.add("second", &second).unwrap();
    let before = std::fs::read(root.path().join("registry/workspaces.json")).unwrap();

    let selected = registry.open("second").unwrap();
    assert_eq!(selected.path, second.canonicalize().unwrap());
    assert_eq!(selected.name, "second");
    assert_eq!(
        registry.selected().unwrap(),
        Some(first.canonicalize().unwrap())
    );
    assert_eq!(
        std::fs::read(root.path().join("registry/workspaces.json")).unwrap(),
        before
    );
}
