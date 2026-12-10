use daedamnesis::*;

fn draft() -> ExperienceDraft {
    ExperienceDraft {
        title: "Disposable method".into(),
        content: "Inspect imports".into(),
        applicability: Applicability::default(),
        tags: vec![],
    }
}

#[test]
fn unreferenced_deletion_survives_reopen_and_completed_admission_retry() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let admitted = workspace
        .admit_identified("admit", draft(), Review::Human)
        .unwrap()
        .value;
    workspace
        .transition_lifecycle(
            admitted.id,
            LifecycleState::Retired,
            RevisionContext {
                reason: "No longer needed".into(),
                summary: "Retain until cleanup".into(),
                triggering_feedback: None,
            },
        )
        .unwrap();
    let current = workspace.read_current(admitted.id).unwrap().unwrap();
    let deleted = workspace
        .delete_experience_identified("delete", admitted.id, current.state_token.clone())
        .unwrap();
    assert_eq!(
        deleted.value,
        ExperienceDeletion::Deleted {
            experience_id: admitted.id
        }
    );
    let workspace = Workspace::open(local.path()).unwrap();
    assert!(workspace.read(admitted.id).unwrap().is_none());
    assert!(
        workspace
            .delete_experience_identified("delete", admitted.id, current.state_token)
            .unwrap()
            .replayed
    );
    assert!(
        workspace
            .admit_identified("admit", draft(), Review::Human)
            .unwrap()
            .replayed
    );
    assert!(workspace.read(admitted.id).unwrap().is_none());
    assert_eq!(
        workspace
            .list_experiences(ManagementQuery::default())
            .unwrap()
            .total,
        0
    );
    assert!(
        workspace
            .retrieve_keywords(KeywordRetrievalQuery::default())
            .unwrap()
            .results
            .is_empty()
    );
}

#[test]
fn retained_authoritative_records_block_deletion_but_allow_retirement() {
    for kind in [
        "feedback",
        "traces",
        "conflicts",
        "agent_reports",
        "experiences",
    ] {
        let local = tempfile::tempdir().unwrap();
        let workspace = Workspace::initialize(local.path()).unwrap();
        let target = workspace.admit(draft(), Review::Human).unwrap();
        match kind {
            "feedback" | "experiences" => {
                let feedback = workspace
                    .submit_feedback(FeedbackDraft {
                        experience_id: target.id,
                        analysis_context: "A stripped executable".into(),
                        outcome: FeedbackOutcome::Unhelpful,
                        initial_category: FeedbackCategory::ExperienceContentError,
                        observation: "Requires a different method".into(),
                        trace_id: None,
                        external_result: None,
                    })
                    .unwrap();
                if kind == "experiences" {
                    workspace
                        .triage_feedback(
                            feedback.id,
                            FeedbackTriage::Confirmed {
                                reason: "Reproduced".into(),
                            },
                        )
                        .unwrap();
                    let mut split = draft();
                    split.content = "Inspect relocations instead".into();
                    workspace
                        .split_experience(
                            target.id,
                            split,
                            Review::Human,
                            "Different knowledge".into(),
                            RevisionContext {
                                reason: "Different method required".into(),
                                summary: "Split relocation method".into(),
                                triggering_feedback: Some(feedback.id),
                            },
                        )
                        .unwrap();
                }
            }
            "traces" => {
                workspace
                    .retrieve(RetrievalQuery {
                        max_results: 0,
                        tags: vec!["excluded".into()],
                        ..Default::default()
                    })
                    .unwrap();
            }
            "conflicts" => {
                let other = workspace.admit(draft(), Review::Human).unwrap();
                workspace
                    .declare_conflict(target.id, other.id, "Different conclusions".into())
                    .unwrap();
            }
            "agent_reports" => {
                let selection = workspace
                    .read_application_selection(target.id)
                    .unwrap()
                    .unwrap();
                workspace
                    .start_report(
                        "start",
                        ReportStart {
                            selection: ApplicationSelectionReference::Current {
                                experience_id: target.id,
                                content_id: selection.content_id,
                                statistics_group: selection.statistics_group,
                            },
                            agent: "agent".into(),
                            task: "task".into(),
                            session: "session".into(),
                            reason: "Inspect imports".into(),
                        },
                    )
                    .unwrap();
            }
            _ => unreachable!(),
        }
        let before = workspace.export().unwrap();
        let current = workspace.read_current(target.id).unwrap().unwrap();
        let result = workspace
            .delete_experience_identified("delete", target.id, current.state_token.clone())
            .unwrap();
        let ExperienceDeletion::Referenced { references, .. } = result.value else {
            panic!("deleted {kind}")
        };
        assert!(
            references.iter().any(|r| r.collection == kind),
            "{references:?}"
        );
        if kind == "agent_reports" {
            assert!(
                references
                    .iter()
                    .any(|r| r.collection == "application_snapshots")
            );
        }
        assert_eq!(workspace.export().unwrap(), before);
        assert!(
            workspace
                .delete_experience_identified("delete", target.id, current.state_token)
                .unwrap()
                .replayed
        );
        workspace
            .transition_lifecycle(
                target.id,
                LifecycleState::Retired,
                RevisionContext {
                    reason: "Retain referenced evidence".into(),
                    summary: "Remove recommendation".into(),
                    triggering_feedback: None,
                },
            )
            .unwrap();
        let reopened = Workspace::open(local.path()).unwrap();
        assert_eq!(
            reopened.read(target.id).unwrap().unwrap().lifecycle,
            LifecycleState::Retired
        );
        reopened.export().unwrap();
    }
}

#[test]
fn stale_delete_rejects_without_losing_the_new_content() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let target = workspace.admit(draft(), Review::Human).unwrap();
    let current = workspace.read_current(target.id).unwrap().unwrap();
    workspace
        .update_content(
            target.id,
            "Revised method".into(),
            ContentChange::TextualCorrection,
        )
        .unwrap();
    assert_eq!(
        workspace
            .delete_experience_identified("stale", target.id, current.state_token)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(
        workspace.read(target.id).unwrap().unwrap().content,
        "Revised method"
    );
}

#[test]
fn unreadable_authoritative_evidence_fails_closed() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let target = workspace.admit(draft(), Review::Human).unwrap();
    let current = workspace.read_current(target.id).unwrap().unwrap();
    let directory = local.path().join("retrieval-traces");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join(format!("{}.json", RetrievalTraceId::new_v4()));
    std::fs::write(&path, b"corrupt retained evidence").unwrap();
    assert!(
        workspace
            .delete_experience_identified("delete", target.id, current.state_token)
            .is_err()
    );
    assert!(workspace.read(target.id).unwrap().is_some());
}

#[cfg(windows)]
#[test]
fn interrupted_removal_rolls_forward_before_any_later_reader() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let target = workspace
        .admit_identified("admit", draft(), Review::Human)
        .unwrap()
        .value;
    let current = workspace.read_current(target.id).unwrap().unwrap();
    let path = local
        .path()
        .join(".experience-state")
        .join(format!("{}.json", target.id));
    use std::os::windows::fs::OpenOptionsExt;
    // A genuine Windows sharing violation interrupts the second removal after the
    // authoritative record disappeared. Readers must finish that committed decision.
    let guard = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1 | 2)
        .open(&path)
        .unwrap();
    assert!(
        workspace
            .delete_experience_identified("delete", target.id, current.state_token.clone())
            .is_err()
    );
    assert!(workspace.read(target.id).is_err());
    drop(guard);
    let workspace = Workspace::open(local.path()).unwrap();
    assert!(workspace.read(target.id).unwrap().is_none());
    assert!(
        workspace
            .delete_experience_identified("delete", target.id, current.state_token)
            .unwrap()
            .replayed
    );
    assert!(
        workspace
            .retrieve_keywords(KeywordRetrievalQuery::default())
            .unwrap()
            .results
            .is_empty()
    );
    assert!(
        workspace
            .admit_identified("admit", draft(), Review::Human)
            .unwrap()
            .replayed
    );
    assert!(workspace.read(target.id).unwrap().is_none());
    workspace.export().unwrap();
}

#[test]
fn ordinary_prose_and_agent_identity_are_not_experience_references() {
    let local = tempfile::tempdir().unwrap();
    let workspace = Workspace::initialize(local.path()).unwrap();
    let target = workspace.admit(draft(), Review::Human).unwrap();
    let text = target.id.to_string();
    let mut other = draft();
    other.title = text.clone();
    other.content = text.clone();
    other.tags = vec![text.clone()];
    let other = workspace.admit(other, Review::Human).unwrap();
    let selection = workspace
        .read_application_selection(other.id)
        .unwrap()
        .unwrap();
    workspace
        .start_report(
            "unrelated",
            ReportStart {
                selection: ApplicationSelectionReference::Current {
                    experience_id: other.id,
                    content_id: selection.content_id,
                    statistics_group: selection.statistics_group,
                },
                reason: text.clone(),
                agent: text.clone(),
                task: text.clone(),
                session: text,
            },
        )
        .unwrap();
    let current = workspace.read_current(target.id).unwrap().unwrap();
    assert!(matches!(
        workspace
            .delete_experience_identified("delete", target.id, current.state_token)
            .unwrap()
            .value,
        ExperienceDeletion::Deleted { .. }
    ));
    assert_eq!(
        workspace
            .list_reports(ReportQuery::default())
            .unwrap()
            .total,
        1
    );
    workspace.export().unwrap();
}
