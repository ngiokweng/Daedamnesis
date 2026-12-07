use daedamnesis::{
    Applicability, CoreFacets, ExperienceDraft, Platform, RetrievalQuery, Review, Workspace,
};

fn admit(
    workspace: &Workspace,
    platform: Option<Platform>,
    tags: &[&str],
    conditions: &[&str],
) -> daedamnesis::Experience {
    workspace
        .admit(
            ExperienceDraft {
                content: "Inspect the import table.".into(),
                applicability: Applicability {
                    facets: CoreFacets {
                        platform,
                        ..CoreFacets::default()
                    },
                    conditions: conditions.iter().map(|value| (*value).into()).collect(),
                },
                tags: tags.iter().map(|value| (*value).into()).collect(),
            },
            Review::Human,
        )
        .unwrap()
}

#[test]
fn matches_facets_tags_and_analysis_context_before_returning_a_bounded_result() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let expected = admit(
        &workspace,
        Some(Platform::Linux),
        &["imports"],
        &["symbols available"],
    );
    admit(
        &workspace,
        Some(Platform::Android),
        &["imports"],
        &["symbols available"],
    );
    admit(
        &workspace,
        Some(Platform::Linux),
        &["other"],
        &["symbols available"],
    );
    admit(
        &workspace,
        Some(Platform::Linux),
        &["imports"],
        &["source available"],
    );
    admit(&workspace, None, &["imports"], &[]);

    let response = workspace
        .retrieve(RetrievalQuery {
            facets: CoreFacets {
                platform: Some(Platform::Linux),
                ..CoreFacets::default()
            },
            tags: vec!["imports".into()],
            context: vec!["symbols available".into()],
            max_results: 1,
        })
        .unwrap();

    assert_eq!(response.results.len(), 1);
    assert_eq!(response.results[0].experience, expected);
    assert_eq!(response.results[0].factors.matched_facets, vec!["platform"]);
    assert_eq!(response.results[0].factors.matched_tags, vec!["imports"]);
    assert_eq!(
        response.results[0].factors.matched_conditions,
        vec!["symbols available"]
    );
}

#[test]
fn preserves_query_candidates_exclusions_and_bounded_content_in_an_addressable_trace() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let accepted = admit(&workspace, Some(Platform::Linux), &["imports"], &[]);
    let excluded = admit(&workspace, Some(Platform::Windows), &["imports"], &[]);
    let query = RetrievalQuery {
        facets: CoreFacets {
            platform: Some(Platform::Linux),
            ..CoreFacets::default()
        },
        tags: vec!["imports".into()],
        context: vec![],
        max_results: 1,
    };
    let response = workspace.retrieve(query.clone()).unwrap();
    let trace_id = response.trace_id;
    drop(workspace);
    let reopened = Workspace::open(local.path()).unwrap();
    let trace = reopened.read_retrieval_trace(trace_id).unwrap().unwrap();
    assert_eq!(trace.query, query);
    assert_eq!(trace.results[0].experience, accepted);
    assert_eq!(trace.candidates.len(), 2);
    assert!(
        trace
            .candidates
            .iter()
            .find(|candidate| candidate.experience_id == accepted.id)
            .unwrap()
            .exclusions
            .is_empty()
    );
    assert_eq!(
        trace
            .candidates
            .iter()
            .find(|candidate| candidate.experience_id == excluded.id)
            .unwrap()
            .exclusions,
        vec!["facet:platform"]
    );
    assert!(!trace.rule_version.is_empty());
    assert!(!trace.index_version.is_empty());

    reopened
        .retrieve(RetrievalQuery {
            max_results: 0,
            ..RetrievalQuery::default()
        })
        .unwrap();
    assert_eq!(
        reopened.read_retrieval_trace(trace_id).unwrap().unwrap(),
        trace
    );
}

#[test]
fn enforces_the_requested_zero_bound_and_rejects_excessive_result_limits() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    admit(&workspace, None, &[], &[]);
    let response = workspace.retrieve(RetrievalQuery::default()).unwrap();
    assert!(response.results.is_empty());
    let trace = workspace
        .read_retrieval_trace(response.trace_id)
        .unwrap()
        .unwrap();
    assert_eq!(trace.candidates.len(), 1);
    assert!(trace.results.is_empty());
    let error = workspace
        .retrieve(RetrievalQuery {
            max_results: 101,
            ..RetrievalQuery::default()
        })
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn filters_incompatible_bundle_pins_and_preserves_exact_metadata_after_pin_changes() {
    use daedamnesis::{BundleDraft, UsageContract};
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let published = workspace
        .create_bundle(BundleDraft {
            name: "Import inspection".into(),
            version: "1".into(),
            usage_contract: UsageContract {
                instructions: "Run externally".into(),
            },
            environment: vec![],
            compatibility: CoreFacets {
                platform: Some(Platform::Linux),
                ..CoreFacets::default()
            },
        })
        .unwrap();
    let experience = admit(&workspace, None, &[], &[]);
    workspace
        .set_bundle_references(experience.id, vec![published.reference.clone()])
        .unwrap();
    let query = |platform| RetrievalQuery {
        facets: CoreFacets {
            platform: Some(platform),
            ..CoreFacets::default()
        },
        max_results: 1,
        ..RetrievalQuery::default()
    };
    assert!(
        workspace
            .retrieve(query(Platform::Windows))
            .unwrap()
            .results
            .is_empty()
    );
    let response = workspace.retrieve(query(Platform::Linux)).unwrap();
    assert_eq!(response.results[0].bundles, vec![published.clone()]);
    assert_eq!(
        response.results[0].factors.bundle_compatibility[0].matched_facets,
        vec!["platform"]
    );
    let trace = workspace
        .read_retrieval_trace(response.trace_id)
        .unwrap()
        .unwrap();
    assert_eq!(trace.results[0].bundles, vec![published]);
    workspace
        .set_bundle_references(experience.id, vec![])
        .unwrap();
    assert!(
        workspace
            .retrieve(query(Platform::Windows))
            .unwrap()
            .results[0]
            .bundles
            .is_empty()
    );
    assert_eq!(
        workspace.read_retrieval_trace(trace.id).unwrap().unwrap(),
        trace
    );
}
