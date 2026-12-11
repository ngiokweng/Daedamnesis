use daedamnesis::{Applicability, ExperienceDraft, Review, Workspace};

fn draft(title: &str) -> ExperienceDraft {
    ExperienceDraft {
        title: title.into(),
        content: "Inspect the import table.".into(),
        applicability: Applicability::default(),
        tags: vec!["imports".into()],
    }
}

#[test]
fn admission_requires_a_title_and_persists_system_times() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    for title in ["", " \n\t"] {
        assert_eq!(
            workspace
                .admit(draft(title), Review::Human)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::InvalidInput
        );
    }
    let admitted = workspace
        .admit(draft("Identify imports"), Review::Human)
        .unwrap();
    assert_eq!(admitted.title, "Identify imports");
    assert!(admitted.created_at > 0);
    assert_eq!(admitted.created_at, admitted.updated_at);
    assert_eq!(
        Workspace::open(local.path())
            .unwrap()
            .read(admitted.id)
            .unwrap(),
        Some(admitted)
    );
}

#[test]
fn management_pages_cover_all_records_including_retired_and_support_queries() {
    use daedamnesis::{LifecycleState, ManagementQuery, ManagementSort, RevisionContext};
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    for index in 0..107 {
        let record = workspace
            .admit(draft(&format!("Import {index:03}")), Review::Human)
            .unwrap();
        if index == 106 {
            workspace
                .transition_lifecycle(
                    record.id,
                    LifecycleState::Retired,
                    RevisionContext {
                        reason: "Superseded method".into(),
                        summary: "Retained for history".into(),
                        triggering_feedback: None,
                    },
                )
                .unwrap();
        }
    }
    let reopened = Workspace::open(local.path()).unwrap();
    let mut ids = std::collections::BTreeSet::new();
    for offset in (0..107).step_by(25) {
        let page = reopened
            .list_experiences(ManagementQuery {
                offset,
                page_size: 25,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.total, 107);
        for record in page.items {
            assert!(ids.insert(record.id));
        }
    }
    assert_eq!(ids.len(), 107);
    let page = reopened
        .list_experiences(ManagementQuery {
            search: "IMPORT".into(),
            lifecycle: Some(LifecycleState::Retired),
            sort: ManagementSort::Title,
            descending: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].title, "Import 106");
    let sorted = reopened
        .list_experiences(ManagementQuery {
            sort: ManagementSort::Title,
            descending: true,
            page_size: 1,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(sorted.items[0].title, "Import 106");
    let body_match = reopened
        .list_experiences(ManagementQuery {
            search: "import table".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(body_match.total, 107);
    assert_eq!(
        reopened
            .list_experiences(ManagementQuery {
                search: "missing".into(),
                ..Default::default()
            })
            .unwrap()
            .total,
        0
    );
}
