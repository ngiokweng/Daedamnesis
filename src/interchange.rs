//! Versioned authoritative interchange, staged separately from derived retrieval metadata.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: u32,
    experiences: Vec<Experience>,
    #[serde(default)]
    bundle_identities: Vec<BundleId>,
    bundles: Vec<BundleVersion>,
    feedback: Vec<Feedback>,
    traces: Vec<RetrievalTrace>,
    conflicts: Vec<ExperienceConflict>,
    agent_reports: Vec<AgentReport>,
    application_snapshots: Vec<ApplicationSnapshot>,
}

impl WorkspaceSession {
    /// Visits domain relationships in the complete validated graph, including retained
    /// full results and excluded candidates. Prose and caller identity strings are not edges.
    pub(crate) fn experience_reference_records(
        &self,
        id: ExperienceId,
    ) -> io::Result<Vec<ExperienceReference>> {
        let archive = self.archive()?;
        archive.validate()?;
        let mut references = Vec::new();
        let mut retain = |collection: &str, record_id: String, referenced: bool| {
            if referenced {
                references.push(ExperienceReference {
                    collection: collection.into(),
                    record_id,
                });
            }
        };
        let origin = |experience: &Experience| {
            experience
                .split_origin
                .as_ref()
                .is_some_and(|o| o.source_experience == id)
        };
        let conflict = |conflict: &ExperienceConflict| conflict.left == id || conflict.right == id;
        for experience in &archive.experiences {
            retain(
                "experiences",
                experience.id.to_string(),
                experience.id != id && origin(experience),
            );
        }
        for feedback in &archive.feedback {
            retain(
                "feedback",
                feedback.id.to_string(),
                feedback.experience_id == id
                    || feedback
                        .maintenance_event
                        .as_ref()
                        .is_some_and(|event| event.experience_id == id),
            );
        }
        for trace in &archive.traces {
            retain(
                "traces",
                trace.id.to_string(),
                trace.candidates.iter().any(|c| c.experience_id == id)
                    || trace.results.iter().any(|r| {
                        r.experience.id == id
                            || origin(&r.experience)
                            || r.conflicts
                                .entries
                                .iter()
                                .any(|c| conflict(&c.conflict) || c.peer.experience_id == id)
                    }),
            );
        }
        for declaration in &archive.conflicts {
            retain(
                "conflicts",
                declaration.id.to_string(),
                conflict(declaration),
            );
        }
        // A report owns its completion/corrections and their evidence relationships. Its
        // original Experience edge remains retained regardless of effective outcome.
        for report in &archive.agent_reports {
            retain(
                "agent_reports",
                report.id.to_string(),
                report.experience_id == id,
            );
        }
        for snapshot in &archive.application_snapshots {
            retain(
                "application_snapshots",
                snapshot.id.to_string(),
                snapshot.selection.experience.experience_id == id,
            );
        }
        Ok(references)
    }

    /// Reads exact versions once, validating paths and merging equal legacy copies.
    pub(crate) fn stored_bundle_versions(&self) -> io::Result<Vec<BundleVersion>> {
        merge(
            Vec::new(),
            records_at(
                &self.experiences.parent().unwrap().join("bundles"),
                true,
                |b: &BundleVersion| {
                    vec![
                        crate::bundle::storage_key(&b.reference),
                        bundle_key(&b.reference),
                    ]
                },
            )?,
            |b| bundle_key(&b.reference),
        )
    }

    pub(crate) fn export(&self) -> io::Result<Vec<u8>> {
        let archive = self.archive()?;
        archive.validate()?;
        Ok(serde_json::to_vec(&archive)?)
    }

    fn prepare_import(&self, bytes: &[u8]) -> io::Result<crate::replay::PreparedMutation<()>> {
        let mut incoming = Archive::parse(bytes)?;
        let current = self.archive()?;
        let mut snapshots = current.application_snapshots;
        let mut snapshot_ids = BTreeMap::new();
        // Validate raw incoming identities before evidence sharing can discard a UUID. Equal
        // duplicate records retain the ordinary merge contract; conflicting evidence must reject.
        for snapshot in merge(Vec::new(), incoming.application_snapshots, |s| {
            s.id.to_string()
        })? {
            let incoming_id = snapshot.id;
            // Existing destination references (including older duplicate evidence) must stay
            // stable on reimport; the same UUID with altered evidence is still a collision.
            let canonical = if let Some(existing) = snapshots.iter().find(|s| s.id == snapshot.id) {
                require(
                    existing == &snapshot,
                    "conflicting Application Snapshot identity",
                )?;
                existing.id
            } else if let Some(existing) =
                snapshots.iter().find(|s| s.selection == snapshot.selection)
            {
                // New identities share complete, group-free evidence with the destination.
                existing.id
            } else {
                let id = snapshot.id;
                snapshots.push(snapshot);
                id
            };
            snapshot_ids.insert(incoming_id, canonical);
        }
        for report in &mut incoming.agent_reports {
            if let Some(canonical) = snapshot_ids.get(&report.snapshot_id) {
                report.snapshot_id = *canonical;
            }
            // Unmapped references may target destination evidence; combined graph validation
            // rejects any still missing before the import prepares publication effects.
        }
        let archive = Archive {
            version: 2,
            experiences: merge(current.experiences, incoming.experiences, |e| {
                e.id.to_string()
            })?,
            bundle_identities: current
                .bundle_identities
                .into_iter()
                .chain(incoming.bundle_identities)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            bundles: merge(current.bundles, incoming.bundles, |b| {
                bundle_key(&b.reference)
            })?,
            feedback: merge(current.feedback, incoming.feedback, |f| f.id.to_string())?,
            traces: merge(current.traces, incoming.traces, |t| t.id.to_string())?,
            conflicts: merge(current.conflicts, incoming.conflicts, |c| c.id.to_string())?,
            agent_reports: merge(current.agent_reports, incoming.agent_reports, |r| {
                r.id.to_string()
            })?,
            application_snapshots: snapshots,
        };
        archive.validate()?;
        let root = self.experiences.parent().unwrap();
        let mut effects = Vec::new();
        let mut dirty = Vec::new();
        for experience in &archive.experiences {
            append_record(&mut effects, root, "experiences", experience.id, experience)?;
            if let Some(effect) = self.prepare_import_state(experience.id)? {
                effects.push(effect);
            }
            dirty
                .push(PathBuf::from("feedback/summaries").join(format!("{}.dirty", experience.id)));
            dirty.push(PathBuf::from("retrieval-index").join(format!("{}.dirty", experience.id)));
        }
        for id in &archive.bundle_identities {
            effects.push(crate::replay::MutationEffect::CreateDirectory {
                path: PathBuf::from("bundles").join(id.to_string()),
            });
        }
        for bundle in &archive.bundles {
            append_record(
                &mut effects,
                root,
                "bundles",
                crate::bundle::storage_key(&bundle.reference),
                bundle,
            )?;
        }
        for report in &archive.feedback {
            append_record(&mut effects, root, "feedback/records", report.id, report)?;
        }
        for trace in &archive.traces {
            append_record(&mut effects, root, "retrieval-traces", trace.id, trace)?;
        }
        for conflict in &archive.conflicts {
            append_record(&mut effects, root, "conflicts", conflict.id, conflict)?;
        }
        for report in &archive.agent_reports {
            append_record(&mut effects, root, "agent-reports", report.id, report)?;
        }
        for snapshot in &archive.application_snapshots {
            append_record(
                &mut effects,
                root,
                "application-snapshots",
                snapshot.id,
                snapshot,
            )?;
        }
        // Publish only fixed after-images through the durable decision protocol. Directory
        // swaps can leave the workspace unopenable after a crash between renames.
        Ok(crate::replay::PreparedMutation {
            value: (),
            effects,
            dirty,
        })
    }

    fn archive(&self) -> io::Result<Archive> {
        let root = self.experiences.parent().unwrap();
        Ok(Archive {
            version: 2,
            experiences: records(&root.join("experiences"), false, |e: &Experience| {
                e.id.to_string()
            })?,
            bundle_identities: bundle_identities(&root.join("bundles"))?,
            bundles: self.stored_bundle_versions()?,
            feedback: records(&root.join("feedback/records"), false, |f: &Feedback| {
                f.id.to_string()
            })?,
            traces: records(
                &root.join("retrieval-traces"),
                false,
                |t: &RetrievalTrace| t.id.to_string(),
            )?,
            conflicts: self.stored_conflicts()?,
            agent_reports: self.stored_reports()?,
            application_snapshots: self.application_snapshots()?,
        })
    }
}

impl Archive {
    fn validate_applications(&self, graph: &Graph<'_>) -> io::Result<()> {
        let snapshots: BTreeMap<_, _> = self
            .application_snapshots
            .iter()
            .map(|s| (s.id, s))
            .collect();
        require(
            snapshots.len() == self.application_snapshots.len(),
            "duplicate Application Snapshot identity",
        )?;
        let mut reports = BTreeSet::new();
        for snapshot in &self.application_snapshots {
            snapshot.selection.validate()?;
            require(
                graph
                    .experiences
                    .contains_key(&snapshot.selection.experience.experience_id),
                "snapshot references missing Experience",
            )?;
            graph.pins(&snapshot.selection.experience.bundle_references)?;
            for bundle in &snapshot.selection.bundles {
                require(
                    graph.bundles.get(&bundle_key(&bundle.reference)).copied() == Some(bundle),
                    "snapshot contains altered immutable Bundle metadata",
                )?;
            }
        }
        for report in &self.agent_reports {
            require(reports.insert(report.id), "duplicate Agent Report identity")?;
            crate::reports::validate_start(&report.start)?;
            report.validate_activity()?;
            crate::report_review::validate_report_declarations(report)?;
            require(
                report.sequence > 0 && report.started_at > 0 && report.workspace.is_absolute(),
                "invalid Agent Report system context",
            )?;
            let snapshot = snapshots
                .get(&report.snapshot_id)
                .ok_or_else(|| invalid("report references missing Application Snapshot"))?;
            require(
                report.experience_id == snapshot.selection.experience.experience_id,
                "report and snapshot identities disagree",
            )?;
            match &report.start.selection {
                ApplicationSelectionReference::Current {
                    experience_id,
                    content_id,
                    statistics_group,
                } => require(
                    *experience_id == report.experience_id
                        && *content_id == snapshot.selection.content_id
                        && *statistics_group == report.statistics_group,
                    "report current selection disagrees with snapshot",
                )?,
                ApplicationSelectionReference::Retrieved {
                    experience_id,
                    trace_id,
                } => {
                    let trace = graph
                        .traces
                        .get(trace_id)
                        .ok_or_else(|| invalid("report references missing Retrieval Trace"))?;
                    let result = trace
                        .results
                        .iter()
                        .find(|r| r.experience.id == *experience_id)
                        .ok_or_else(|| invalid("report Experience was not returned by trace"))?;
                    require(
                        ApplicationSelection::capture(&result.experience, result.bundles.clone())?
                            .evidence()
                            == snapshot.selection
                            && report.statistics_group == result.experience.statistics_group,
                        "report retrieved selection disagrees with snapshot",
                    )?;
                }
                ApplicationSelectionReference::Report { report_id } => {
                    let source = self
                        .agent_reports
                        .iter()
                        .find(|r| r.id == *report_id)
                        .ok_or_else(|| invalid("report references missing source report"))?;
                    require(
                        source.statistics_group == report.statistics_group
                            && snapshots
                                .get(&source.snapshot_id)
                                .is_some_and(|s| s.selection == snapshot.selection),
                        "report source evidence or group disagrees",
                    )?;
                }
            }
        }
        for feedback in self.feedback.iter().filter(|f| f.report_id.is_some()) {
            let report = self
                .agent_reports
                .iter()
                .find(|r| Some(r.id) == feedback.report_id)
                .ok_or_else(|| invalid("linked Feedback references missing Agent Report"))?;
            let snapshot = snapshots
                .get(&report.snapshot_id)
                .ok_or_else(|| invalid("linked Feedback references missing snapshot"))?;
            require(
                report.failure_feedback_ids().any(|id| id == feedback.id),
                "linked Feedback is not retained by a Failure declaration",
            )?;
            crate::report_review::validate_linked_feedback(
                report,
                snapshot,
                feedback,
                feedback
                    .trace_id
                    .and_then(|id| graph.traces.get(&id).copied()),
            )?;
        }
        for report in &self.agent_reports {
            for id in report.failure_feedback_ids() {
                let feedback = graph
                    .feedback
                    .get(&id)
                    .ok_or_else(|| invalid("Failure references missing Feedback"))?;
                require(
                    feedback.report_id == Some(report.id),
                    "Failure Feedback references a different report",
                )?;
            }
        }
        Ok(())
    }

    fn parse(bytes: &[u8]) -> io::Result<Self> {
        let mut incoming: Self = serde_json::from_slice(bytes)?;
        if !matches!(incoming.version, 1 | 2) {
            return Err(invalid("unsupported workspace interchange version"));
        }
        // Local record defaults support upgrades, while the archive boundary rejects
        // unknown or missing knowledge fields instead of silently discarding them.
        let mut expected = serde_json::to_value(&incoming)?;
        if incoming.version == 1 {
            expected
                .as_object_mut()
                .unwrap()
                .remove("bundle_identities");
        }
        let mut supplied: serde_json::Value = serde_json::from_slice(bytes)?;
        // v1/v2 structured-only traces predate lexical fields. Their absence and explicit
        // empty defaults mean the same thing; keep strict shape checks everywhere else.
        for trace in supplied["traces"].as_array_mut().unwrap() {
            omit_empty(trace, "keywords");
            omit_empty(trace, "normalized_keywords");
            for collection in ["candidates", "results"] {
                for entry in trace[collection].as_array_mut().unwrap() {
                    omit_empty(&mut entry["factors"], "keyword_matches");
                }
            }
        }
        shape(&expected, &supplied)?;
        if incoming.version == 1 {
            incoming.bundle_identities = incoming
                .bundles
                .iter()
                .map(|b| b.reference.id)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
        }
        Ok(incoming)
    }

    fn validate(&self) -> io::Result<()> {
        let graph = Graph {
            experiences: self.experiences.iter().map(|e| (e.id, e)).collect(),
            bundles: self
                .bundles
                .iter()
                .map(|b| (bundle_key(&b.reference), b))
                .collect(),
            feedback: self.feedback.iter().map(|f| (f.id, f)).collect(),
            traces: self.traces.iter().map(|t| (t.id, t)).collect(),
            conflicts: self.conflicts.iter().map(|c| (c.id, c)).collect(),
        };
        self.validate_applications(&graph)?;
        for bundle in &self.bundles {
            require(
                self.bundle_identities.contains(&bundle.reference.id),
                "Bundle version has no identity",
            )?;
            crate::bundle::validate_draft(&BundleDraft {
                name: bundle.name.clone(),
                version: bundle.reference.version.clone(),
                usage_contract: bundle.usage_contract.clone(),
                environment: bundle.environment.clone(),
                compatibility: bundle.compatibility.clone(),
            })?;
        }
        for experience in &self.experiences {
            graph.experience(experience)?;
        }
        // Provenance is a directed ancestry graph, not a cycle of mutually originating records.
        for experience in &self.experiences {
            let mut visited = BTreeSet::new();
            let mut current = experience;
            while let Some(origin) = &current.split_origin {
                require(visited.insert(current.id), "cyclic split provenance")?;
                current = graph.experiences[&origin.source_experience];
            }
        }
        let mut sequences: BTreeMap<ExperienceId, BTreeSet<u64>> = BTreeMap::new();
        for report in &self.feedback {
            graph.report(report)?;
            require(
                sequences
                    .entry(report.experience_id)
                    .or_default()
                    .insert(report.sequence),
                "duplicate Feedback sequence",
            )?;
        }
        for sequence in sequences.values() {
            require(
                sequence.last().copied() == Some(sequence.len() as u64),
                "incomplete Feedback sequence",
            )?;
        }
        for trace in &self.traces {
            graph.trace(trace)?;
        }
        for conflict in &self.conflicts {
            graph.conflict(conflict)?;
        }
        Ok(())
    }
}

fn omit_empty(value: &mut serde_json::Value, field: &str) {
    if value
        .get(field)
        .is_some_and(|value| value.as_array().is_some_and(Vec::is_empty))
    {
        value.as_object_mut().unwrap().remove(field);
    }
}

fn bundle_identities(directory: &Path) -> io::Result<Vec<BundleId>> {
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut ids = BTreeSet::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let id = entry
                .file_name()
                .to_str()
                .and_then(|name| BundleId::parse_str(name).ok())
                .ok_or_else(|| invalid("invalid Bundle identity directory"))?;
            ids.insert(id);
        }
    }
    Ok(ids.into_iter().collect())
}

struct Graph<'a> {
    experiences: BTreeMap<ExperienceId, &'a Experience>,
    bundles: BTreeMap<String, &'a BundleVersion>,
    feedback: BTreeMap<FeedbackId, &'a Feedback>,
    traces: BTreeMap<RetrievalTraceId, &'a RetrievalTrace>,
    conflicts: BTreeMap<ConflictId, &'a ExperienceConflict>,
}

impl Graph<'_> {
    fn conflict(&self, conflict: &ExperienceConflict) -> io::Result<()> {
        require(
            conflict.left < conflict.right
                && self.experiences.contains_key(&conflict.left)
                && self.experiences.contains_key(&conflict.right),
            "conflict requires two known distinct Experiences in identity order",
        )?;
        text(&conflict.reason)
    }

    fn pins(&self, pins: &[BundleReference]) -> io::Result<()> {
        let mut unique = BTreeSet::new();
        for pin in pins {
            crate::bundle::validate_version(&pin.version)?;
            let key = bundle_key(pin);
            require(unique.insert(key.clone()), "duplicate Bundle pin")?;
            require(
                self.bundles.contains_key(&key),
                "missing referenced Bundle version",
            )?;
        }
        Ok(())
    }

    fn context(
        &self,
        id: ExperienceId,
        context: &RevisionContext,
        category: Option<FeedbackCategory>,
    ) -> io::Result<()> {
        text(&context.reason)?;
        text(&context.summary)?;
        if let Some(trigger) = context.triggering_feedback {
            let report = self
                .feedback
                .get(&trigger)
                .ok_or_else(|| invalid("missing revision Feedback"))?;
            require(
                report.experience_id == id && category.is_some(),
                "revision Feedback belongs to a different Experience or lacks captured diagnosis",
            )?;
            // Current triage can change after maintenance. The captured diagnosis is historical.
        } else {
            require(
                category.is_none(),
                "revision diagnosis has no triggering Feedback",
            )?;
        }
        Ok(())
    }

    fn state(
        &self,
        tags: &[String],
        lifecycle: LifecycleState,
        reason: &Option<String>,
        pins: &[BundleReference],
    ) -> io::Result<()> {
        require(
            tags.iter().all(|tag| crate::valid_tag(tag)),
            "invalid Experience tag",
        )?;
        if let Some(reason) = reason {
            text(reason)?;
        }
        require(
            lifecycle == LifecycleState::Active || reason.is_some(),
            "non-active lifecycle requires a reason",
        )?;
        self.pins(pins)
    }

    fn experience(&self, experience: &Experience) -> io::Result<()> {
        require(
            !experience.title.trim().is_empty(),
            "Experience title must not be blank",
        )?;
        require(
            experience.created_at > 0 && experience.updated_at >= experience.created_at,
            "invalid Experience system timestamps",
        )?;
        require(
            self.experiences.contains_key(&experience.id),
            "missing Experience",
        )?;
        if let ReviewSource::TrustedAutomation { pipeline } = &experience.review_source {
            require(
                !pipeline.trim().is_empty(),
                "automated review requires a pipeline",
            )?;
        }
        self.state(
            &experience.tags,
            experience.lifecycle,
            &experience.lifecycle_reason,
            &experience.bundle_references,
        )?;
        require(
            experience.revisions.len() <= MAX_REVISION_RECORDS
                && experience.stable_snapshots.len() <= MAX_STABLE_SNAPSHOTS,
            "Experience history exceeds retention bounds",
        )?;
        let mut revisions = BTreeMap::new();
        for revision in &experience.revisions {
            require(
                revisions.insert(revision.id, revision).is_none(),
                "duplicate revision identity",
            )?;
            self.context(experience.id, &revision.context, revision.feedback_category)?;
            self.pins(&revision.bundles_before)?;
            self.pins(&revision.bundles_after)?;
            if revision.kind == RevisionKind::ApplicabilityNarrowed {
                require(
                    revision.feedback_category == Some(FeedbackCategory::ApplicabilityMismatch),
                    "narrowing lacks captured Applicability diagnosis",
                )?;
            }
            // SnapshotRecovered may refer to a state that has since expired from bounded history.
        }
        let mut snapshots = BTreeSet::new();
        for snapshot in &experience.stable_snapshots {
            require(
                !snapshot.title.trim().is_empty(),
                "snapshot title must not be blank",
            )?;
            require(snapshots.insert(snapshot.revision_id), "duplicate snapshot")?;
            let revision = revisions
                .get(&snapshot.revision_id)
                .ok_or_else(|| invalid("snapshot has no retained revision"))?;
            require(
                snapshot.bundle_references == revision.bundles_before,
                "snapshot pins disagree with its revision",
            )?;
            self.state(
                &snapshot.tags,
                snapshot.lifecycle,
                &snapshot.lifecycle_reason,
                &snapshot.bundle_references,
            )?;
        }
        if let Some(origin) = &experience.split_origin {
            require(
                origin.source_experience != experience.id
                    && self.experiences.contains_key(&origin.source_experience),
                "missing or self-referential split source",
            )?;
            text(&origin.distinct_knowledge)?;
            require(
                origin.context.triggering_feedback.is_some()
                    && matches!(
                        origin.feedback_category,
                        FeedbackCategory::ApplicabilityMismatch
                            | FeedbackCategory::ExperienceContentError
                    ),
                "split requires source Feedback diagnosis",
            )?;
            self.context(
                origin.source_experience,
                &origin.context,
                Some(origin.feedback_category),
            )?;
        }
        Ok(())
    }

    fn report(&self, report: &Feedback) -> io::Result<()> {
        require(
            self.experiences.contains_key(&report.experience_id),
            "missing Feedback Experience",
        )?;
        crate::feedback::validate_feedback(report).map_err(invalid)?;
        self.pins(&report.bundle_references)?;
        if let Some(id) = report.trace_id.filter(|_| report.report_id.is_none()) {
            let trace = self
                .traces
                .get(&id)
                .ok_or_else(|| invalid("missing Feedback Retrieval Trace"))?;
            let candidate = trace
                .candidates
                .iter()
                .find(|c| c.experience_id == report.experience_id)
                .ok_or_else(|| invalid("Feedback Experience absent from trace"))?;
            let pins = candidate
                .factors
                .bundle_compatibility
                .iter()
                .map(|b| b.reference.clone())
                .collect::<Vec<_>>();
            require(
                report.bundle_references == pins,
                "Feedback pins disagree with reported trace",
            )?;
        }
        Ok(())
    }

    fn factors(&self, factors: &RankingFactors) -> io::Result<()> {
        self.pins(
            &factors
                .bundle_compatibility
                .iter()
                .map(|b| b.reference.clone())
                .collect::<Vec<_>>(),
        )?;
        for bundle in &factors.bundle_compatibility {
            require(
                self.bundles[&bundle_key(&bundle.reference)].compatibility == bundle.compatibility,
                "trace Bundle compatibility differs from immutable metadata",
            )?;
        }
        Ok(())
    }

    fn trace(&self, trace: &RetrievalTrace) -> io::Result<()> {
        require(
            !trace.rule_version.trim().is_empty() && !trace.index_version.trim().is_empty(),
            "trace versions are required",
        )?;
        require(
            trace.query.max_results <= MAX_RETRIEVAL_RESULTS
                && trace.results.len() <= trace.query.max_results
                && trace.query.tags.iter().all(|t| crate::valid_tag(t)),
            "invalid trace query or bound",
        )?;
        let mut candidates = BTreeMap::new();
        for candidate in &trace.candidates {
            require(
                self.experiences.contains_key(&candidate.experience_id)
                    && candidates
                        .insert(candidate.experience_id, candidate)
                        .is_none(),
                "missing or duplicate trace candidate",
            )?;
            require(
                candidate.tags.iter().all(|t| crate::valid_tag(t)),
                "invalid trace candidate tag",
            )?;
            self.factors(&candidate.factors)?;
        }
        let mut returned = BTreeSet::new();
        for result in &trace.results {
            let id = result.experience.id;
            require(returned.insert(id), "duplicate trace result")?;
            let candidate = candidates
                .get(&id)
                .ok_or_else(|| invalid("trace result missing from candidate set"))?;
            require(
                candidate.exclusions.is_empty()
                    && candidate.factors == result.factors
                    && candidate.applicability == result.experience.applicability
                    && candidate.tags == result.experience.tags
                    && result.experience.lifecycle == result.factors.lifecycle
                    && result.experience.statistics_group
                        == result.factors.report_evidence.statistics_group,
                "trace result disagrees with captured candidate",
            )?;
            self.experience(&result.experience)?;
            self.factors(&result.factors)?;
            let pins = result
                .bundles
                .iter()
                .map(|b| b.reference.clone())
                .collect::<Vec<_>>();
            require(
                pins == result.experience.bundle_references
                    && pins
                        == result
                            .factors
                            .bundle_compatibility
                            .iter()
                            .map(|b| b.reference.clone())
                            .collect::<Vec<_>>(),
                "trace result Bundle pins disagree",
            )?;
            for bundle in &result.bundles {
                require(
                    self.bundles.get(&bundle_key(&bundle.reference)).copied() == Some(bundle),
                    "trace contains altered immutable Bundle metadata",
                )?;
            }
            // Diagnostic tallies are independent of frozen Report ranking evidence. Later
            // corrections cannot retroactively change a trace's captured outcome counts.
            require(
                result.feedback.recent.len() <= MAX_RECENT_FEEDBACK
                    && result.feedback.total
                        == result
                            .feedback
                            .usage
                            .helpful
                            .checked_add(result.feedback.usage.unhelpful)
                            .ok_or_else(|| invalid("Feedback count overflow"))?
                    && result.feedback.maintenance_events == result.feedback.usage.unhelpful,
                "invalid trace Feedback summary",
            )?;
            for overview in &result.feedback.recent {
                let report = self
                    .feedback
                    .get(&overview.id)
                    .ok_or_else(|| invalid("trace summary references missing Feedback"))?;
                require(
                    report.experience_id == id
                        && report.sequence == overview.sequence
                        && report.outcome == overview.outcome
                        && report.initial_category == overview.initial_category,
                    "trace summary disagrees with submitted Feedback",
                )?;
            }
            require(
                result.conflicts.entries.len() <= MAX_VISIBLE_CONFLICTS
                    && result.conflicts.entries.len() <= result.conflicts.total,
                "invalid conflict summary bound",
            )?;
            let mut seen = BTreeSet::new();
            for context in &result.conflicts.entries {
                let conflict = &context.conflict;
                self.conflict(conflict)?;
                require(
                    seen.insert(conflict.id)
                        && self.conflicts.get(&conflict.id).copied() == Some(conflict),
                    "missing, duplicate, or altered conflict declaration",
                )?;
                require(
                    conflict.left == id || conflict.right == id,
                    "unrelated conflict in trace result",
                )?;
                let peer_id = if conflict.left == id {
                    conflict.right
                } else {
                    conflict.left
                };
                require(
                    candidates.get(&peer_id).copied() == Some(&context.peer),
                    "conflict peer differs from captured candidate",
                )?;
            }
        }
        Ok(())
    }
}

fn require(condition: bool, message: &str) -> io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message))
    }
}

fn text(value: &str) -> io::Result<()> {
    require(
        !value.trim().is_empty() && value.len() <= MAX_REVISION_TEXT_BYTES,
        "maintenance text must be nonblank and at most 1024 bytes",
    )
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn shape(expected: &serde_json::Value, supplied: &serde_json::Value) -> io::Result<()> {
    match (expected, supplied) {
        (serde_json::Value::Object(expected), serde_json::Value::Object(supplied)) => {
            require(
                expected.len() == supplied.len(),
                "unknown or missing interchange fields",
            )?;
            for (key, value) in expected {
                shape(
                    value,
                    supplied
                        .get(key)
                        .ok_or_else(|| invalid("missing interchange field"))?,
                )?;
            }
        }
        (serde_json::Value::Array(expected), serde_json::Value::Array(supplied)) => {
            for (expected, supplied) in expected.iter().zip(supplied) {
                shape(expected, supplied)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn bundle_key(reference: &BundleReference) -> String {
    format!("{}/{}", reference.id, reference.version)
}

fn merge<T: PartialEq>(
    current: Vec<T>,
    incoming: Vec<T>,
    key: impl Fn(&T) -> String,
) -> io::Result<Vec<T>> {
    let mut combined = BTreeMap::new();
    for record in current.into_iter().chain(incoming) {
        let id = key(&record);
        if let Some(previous) = combined.get(&id) {
            if previous != &record {
                return Err(invalid(
                    "same identity has different content; import never overwrites records",
                ));
            }
        } else {
            combined.insert(id, record);
        }
    }
    Ok(combined.into_values().collect())
}

pub(crate) fn records<T: DeserializeOwned>(
    directory: &Path,
    nested: bool,
    key: impl Fn(&T) -> String,
) -> io::Result<Vec<T>> {
    records_at(directory, nested, |record| vec![key(record)])
}

fn records_at<T: DeserializeOwned>(
    directory: &Path,
    nested: bool,
    keys: impl Fn(&T) -> Vec<String>,
) -> io::Result<Vec<T>> {
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if nested && path.is_dir() {
            for entry in fs::read_dir(path)? {
                paths.push(entry?.path());
            }
        } else {
            paths.push(path);
        }
    }
    paths.sort();
    let mut records = Vec::new();
    for path in paths {
        if path.extension().is_some_and(|e| e == "json") {
            let record = serde_json::from_reader(io::BufReader::new(fs::File::open(&path)?))?;
            if !keys(&record)
                .iter()
                .any(|key| path == directory.join(format!("{key}.json")))
            {
                return Err(invalid("record identity does not match its stored path"));
            }
            records.push(record);
        }
    }
    Ok(records)
}

fn append_record(
    effects: &mut Vec<crate::replay::MutationEffect>,
    root: &Path,
    directory: &str,
    id: impl std::fmt::Display,
    value: &impl Serialize,
) -> io::Result<()> {
    let path = PathBuf::from(directory).join(format!("{id}.json"));
    // The typed combined graph already established equality. Retain the actual local
    // record: older valid files can omit upgrade defaults present in their typed value.
    if root.join(&path).try_exists()? {
        return Ok(());
    }
    effects.push(crate::replay::MutationEffect::Create {
        path,
        value: serde_json::to_value(value)?,
    });
    Ok(())
}

impl crate::Workspace {
    /// Exports complete authoritative records as portable versioned JSON bytes, excluding caches.
    pub fn export(&self) -> io::Result<Vec<u8>> {
        self.session()?.export()
    }

    /// Imports JSON after full validation, retaining independent identities and rejecting collisions.
    /// Identical records are idempotent. Once committed, interrupted publication rolls forward
    /// before another operation; local tokens and retry outcomes are never imported or erased.
    pub fn import(&self, bytes: &[u8]) -> io::Result<()> {
        self.import_identified(&uuid::Uuid::new_v4().to_string(), bytes)
            .map(|_| ())
    }

    /// Imports a validated combined graph once for a workspace-local request identifier.
    /// Identical archive JSON replays the original success before checking current
    /// identities. Different input with that identifier fails with `AlreadyExists`. A persistence
    /// error may follow a durable commit; retry the same input and identifier to recover it.
    pub fn import_identified(
        &self,
        request_id: &str,
        bytes: &[u8],
    ) -> io::Result<IdentifiedOutcome<()>> {
        let session = self.session()?;
        let input: serde_json::Value = serde_json::from_slice(bytes)?;
        session.identified(request_id, "import/v1", &input, || {
            session.prepare_import(bytes)
        })
    }
}
