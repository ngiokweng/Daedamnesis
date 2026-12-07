use daedamnesis::{
    AnalysisDomain, Applicability, CoreFacets, ExperienceDraft, LifecycleState, Review,
    ReviewSource, Workspace,
};

#[test]
fn initializes_and_reopens_a_local_workspace() {
    let local = tempfile::tempdir().unwrap();
    let path = local.path().join("knowledge");

    assert!(Workspace::open(&path).is_err());
    Workspace::initialize(&path).unwrap();
    Workspace::open(&path).unwrap();
}

fn draft() -> ExperienceDraft {
    ExperienceDraft {
        content: "Compare the executable's imports with the build manifest.".into(),
        applicability: Applicability {
            facets: CoreFacets {
                domain: Some(AnalysisDomain::Executable),
                ..CoreFacets::default()
            },
            conditions: vec!["Build manifest available".into()],
        },
        tags: vec!["build-provenance".into()],
    }
}

#[test]
fn reads_the_reviewed_experience_from_a_reopened_workspace() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let expected = draft();
    let id = workspace.admit(expected.clone(), Review::Human).unwrap().id;
    drop(workspace);

    let reopened = Workspace::open(local.path()).unwrap();
    let experience = reopened.read(id).unwrap().unwrap();
    assert_eq!(experience.id, id);
    assert_eq!(experience.content, expected.content);
    assert_eq!(experience.applicability, expected.applicability);
    assert_eq!(experience.tags, expected.tags);
    assert_eq!(experience.lifecycle, LifecycleState::Active);
    assert_eq!(experience.review_source, ReviewSource::Human);
}

#[test]
fn records_explicit_trusted_automation_as_the_review_source() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let id = workspace
        .admit(
            draft(),
            Review::TrustedAutomation {
                pipeline: "review-ci".into(),
            },
        )
        .unwrap()
        .id;

    assert_eq!(
        workspace.read(id).unwrap().unwrap().review_source,
        ReviewSource::TrustedAutomation {
            pipeline: "review-ci".into()
        },
    );
}

#[test]
fn rejects_unreviewed_analysis() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let result = workspace.admit(draft(), Review::Unreviewed);

    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn rejects_invalid_experience_tags() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();

    for tag in [
        "",
        "analysis stage",
        "-analysis",
        "analysis-",
        "../../analysis",
    ] {
        let mut invalid = draft();
        invalid.tags = vec![tag.into()];

        let error = workspace.admit(invalid, Review::Human).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput, "{tag:?}");
    }
}
