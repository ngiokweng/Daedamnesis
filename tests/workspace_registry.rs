use daedamnesis::{Workspace, WorkspaceRegistry};

#[test]
fn gui_initialization_registers_and_reopens_without_selecting_for_cli() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("new");
    let registry_path = root.path().join("registry");
    let registry = WorkspaceRegistry::at(&registry_path);
    let context = registry.initialize_for_gui("new", &path).unwrap();
    assert_eq!(context.name, "new");
    assert_eq!(context.path, path.canonicalize().unwrap());
    Workspace::open(&path).unwrap();
    let reopened = WorkspaceRegistry::at(registry_path);
    assert_eq!(reopened.open("new").unwrap().path, context.path);
    assert_eq!(reopened.selected().unwrap(), None);
    assert_eq!(reopened.list().unwrap().current, None);
}

#[test]
fn gui_registration_validates_canonical_paths_without_initializing_or_selecting() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("existing");
    Workspace::initialize(&path).unwrap();
    let empty = root.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let registry = WorkspaceRegistry::at(root.path().join("registry"));
    for invalid in [root.path().join("missing"), empty.clone()] {
        assert_eq!(
            registry
                .register_for_gui("invalid", &invalid)
                .unwrap_err()
                .code,
            "invalid_workspace"
        );
    }
    assert!(std::fs::read_dir(&empty).unwrap().next().is_none());
    assert_eq!(
        registry
            .register_for_gui("relative", "existing")
            .unwrap_err()
            .code,
        "invalid_input"
    );
    let context = registry
        .register_for_gui("existing", path.join("."))
        .unwrap();
    assert_eq!(context.path, path.canonicalize().unwrap());
    assert_eq!(registry.selected().unwrap(), None);
    assert_eq!(
        registry
            .register_for_gui("existing", &path)
            .unwrap_err()
            .code,
        "already_exists"
    );
    assert_eq!(
        registry
            .register_for_gui("alias", path.join("."))
            .unwrap_err()
            .code,
        "already_exists"
    );
    assert_eq!(registry.list().unwrap().workspaces.len(), 1);
}

#[test]
fn gui_unregister_preserves_cli_path_and_retained_data_even_after_name_reuse() {
    use daedamnesis::{
        Applicability, BundleDraft, CoreFacets, ExperienceDraft, FeedbackCategory, FeedbackDraft,
        FeedbackOutcome, RetrievalQuery, Review, UsageContract,
    };
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("first");
    let second = root.path().join("second");
    let workspace = Workspace::initialize(&first).unwrap();
    Workspace::initialize(&second).unwrap();
    let experience = workspace
        .admit(
            ExperienceDraft {
                title: "Retained evidence".into(),
                content: "Retain this evidence".into(),
                applicability: Applicability::default(),
                tags: vec![],
            },
            Review::Human,
        )
        .unwrap();
    let bundle = workspace
        .create_bundle(BundleDraft {
            name: "Retained inspection tool".into(),
            version: "1.0".into(),
            usage_contract: UsageContract {
                instructions: "Run the inspection tool externally.".into(),
            },
            environment: vec![],
            compatibility: CoreFacets::default(),
        })
        .unwrap();
    workspace
        .set_bundle_references(experience.id, vec![bundle.reference])
        .unwrap();
    let trace = workspace.retrieve(RetrievalQuery::default()).unwrap();
    workspace
        .submit_feedback(FeedbackDraft {
            experience_id: experience.id,
            analysis_context: "Import inspection".into(),
            outcome: FeedbackOutcome::Unhelpful,
            initial_category: FeedbackCategory::ExperienceContentError,
            observation: "The method requires an unavailable import table.".into(),
            trace_id: Some(trace.trace_id),
            external_result: None,
        })
        .unwrap();
    let before: serde_json::Value = serde_json::from_slice(&workspace.export().unwrap()).unwrap();
    let registry_path = root.path().join("registry");
    let registry = WorkspaceRegistry::at(&registry_path);
    registry.add("main", &first).unwrap();
    let removed = registry.unregister_for_gui("main").unwrap();
    assert_eq!(removed.path, first.canonicalize().unwrap());
    assert_eq!(registry.list().unwrap().current.as_deref(), Some("main"));
    assert!(registry.list().unwrap().workspaces.is_empty());
    let registry = WorkspaceRegistry::at(registry_path);
    assert_eq!(
        registry.selected().unwrap(),
        Some(first.canonicalize().unwrap())
    );
    assert_eq!(
        Workspace::open(&first)
            .unwrap()
            .read(experience.id)
            .unwrap()
            .unwrap()
            .content,
        "Retain this evidence"
    );
    registry.register_for_gui("main", &second).unwrap();
    assert!(!registry.list().unwrap().workspaces[0].current);
    assert_eq!(
        registry.selected().unwrap(),
        Some(first.canonicalize().unwrap())
    );
    registry.register_for_gui("original", &first).unwrap();
    assert_eq!(registry.open("original").unwrap().path, removed.path);
    let after: serde_json::Value =
        serde_json::from_slice(&Workspace::open(&first).unwrap().export().unwrap()).unwrap();
    assert_eq!(after, before);
    registry.select("main").unwrap();
    assert_eq!(
        registry.selected().unwrap(),
        Some(second.canonicalize().unwrap())
    );
    registry.remove("main").unwrap();
    assert_eq!(registry.selected().unwrap(), None);
}

#[test]
fn gui_initialization_rejects_nonempty_paths_and_duplicates_without_touching_their_data() {
    let root = tempfile::tempdir().unwrap();
    let existing = root.path().join("existing");
    std::fs::create_dir(&existing).unwrap();
    std::fs::write(existing.join("keep.txt"), "original").unwrap();
    let registry = WorkspaceRegistry::at(root.path().join("registry"));
    assert_eq!(
        registry
            .initialize_for_gui("existing", &existing)
            .unwrap_err()
            .code,
        "invalid_input"
    );
    assert_eq!(
        std::fs::read_to_string(existing.join("keep.txt")).unwrap(),
        "original"
    );
    assert!(!existing.join("experiences").exists());
    assert_eq!(
        registry
            .initialize_for_gui("relative", "relative")
            .unwrap_err()
            .code,
        "invalid_input"
    );
    let empty = root.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    registry.initialize_for_gui("new", &empty).unwrap();
    let duplicate = root.path().join("duplicate");
    assert_eq!(
        registry
            .initialize_for_gui("new", &duplicate)
            .unwrap_err()
            .code,
        "already_exists"
    );
    assert!(!duplicate.exists());
    assert_eq!(registry.selected().unwrap(), None);
}

#[test]
fn concurrent_gui_and_cli_registration_preserve_every_entry_and_cli_selection() {
    let root = tempfile::tempdir().unwrap();
    let saved = root.path().join("saved");
    Workspace::initialize(&saved).unwrap();
    let directory = root.path().join("registry");
    WorkspaceRegistry::at(&directory)
        .add("saved", &saved)
        .unwrap();
    let mut threads = Vec::new();
    for index in 0..8 {
        let directory = directory.clone();
        let path = root.path().join(format!("workspace-{index}"));
        Workspace::initialize(&path).unwrap();
        threads.push(std::thread::spawn(move || {
            let registry = WorkspaceRegistry::at(directory);
            if index % 2 == 0 {
                registry
                    .register_for_gui(&format!("name-{index}"), &path)
                    .unwrap();
            } else {
                registry.add(&format!("name-{index}"), &path).unwrap();
            }
        }));
    }
    for thread in threads {
        thread.join().unwrap();
    }
    let registry = WorkspaceRegistry::at(directory);
    assert_eq!(registry.list().unwrap().workspaces.len(), 9);
    assert_eq!(
        registry.selected().unwrap(),
        Some(saved.canonicalize().unwrap())
    );
}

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
