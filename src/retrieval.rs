//! Bounded metadata-first Applicability retrieval.

use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::{
    Applicability, BundleReference, BundleVersion, CoreFacets, Experience, ExperienceId,
    LifecycleState, RetrievalTraceId, WorkspaceSession,
};

/// Maximum complete Experience records accepted in a single retrieval request.
pub const MAX_RETRIEVAL_RESULTS: usize = 100;

/// Analysis facts used to filter Experiences before loading their content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalQuery {
    /// Known facets; conflicting Experience facets are excluded, absent facets are unrestricted.
    pub facets: CoreFacets,
    /// Required validated tags, matched exactly.
    pub tags: Vec<String>,
    /// Confirmed author-defined conditions, matched exactly; unmet conditions exclude an Experience.
    pub context: Vec<String>,
    /// Maximum number of complete Experiences returned, including zero.
    pub max_results: usize,
}

/// Contextual usage observations available to the ranking rule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageInputs {
    /// Number of applications reported as helpful.
    pub helpful: u64,
    /// Number of applications reported as unhelpful.
    pub unhelpful: u64,
}

/// Visible inputs to a deterministic ranking decision, without a composite score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankingFactors {
    /// Core facet names matched explicitly rather than left unrestricted.
    pub matched_facets: Vec<String>,
    /// Required tags present on the Experience.
    pub matched_tags: Vec<String>,
    /// Experience conditions established by the supplied context.
    pub matched_conditions: Vec<String>,
    /// Lifecycle preference at retrieval time.
    pub lifecycle: LifecycleState,
    /// Available contextual usage observations, without a universal confidence claim.
    pub usage: UsageInputs,
    /// Compatibility of each exact Bundle pin against the supplied analysis facets.
    pub bundle_compatibility: Vec<BundleCompatibility>,
}

/// Visible compatibility evidence for one pinned Bundle version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleCompatibility {
    /// Exact version evaluated by the retrieval rule.
    pub reference: BundleReference,
    /// Compatible contexts declared by that version.
    pub compatibility: CoreFacets,
    /// Facets explicitly matched by the supplied query.
    pub matched_facets: Vec<String>,
    /// Known contradictory facets, causing exclusion.
    pub mismatched_facets: Vec<String>,
}

/// One bounded result together with the factors that explain its position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalResult {
    /// Complete Experience for use by the caller.
    pub experience: Experience,
    /// Ranking inputs captured before the response was returned.
    pub factors: RankingFactors,
    /// Exact pinned metadata for an external runner; no Bundle is executed.
    pub bundles: Vec<BundleVersion>,
    /// Outcome counts and at most five recent compact Feedback observations.
    #[serde(default)]
    pub feedback: crate::FeedbackSummary,
    /// Explicit bounded disagreements, including peers excluded or outside the result limit.
    #[serde(default)]
    pub conflicts: crate::ConflictSummary,
}

/// Bounded Experiences and the stable identity of their persisted decision context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetrievalResponse {
    /// Complete records, never exceeding the query bound.
    pub results: Vec<RetrievalResult>,
    /// Stable identity of the immutable Retrieval Trace for later Feedback.
    pub trace_id: RetrievalTraceId,
}

/// Metadata and diagnostics considered for one candidate, including exclusions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateTrace {
    /// Candidate identity, including Experiences excluded before ranking.
    pub experience_id: ExperienceId,
    /// Applicability at the time of the decision.
    pub applicability: Applicability,
    /// Tags at the time of the decision.
    pub tags: Vec<String>,
    /// Explicit ranking inputs at the time of the decision.
    pub factors: RankingFactors,
    /// Exclusion reasons; an empty list identifies a rankable candidate.
    pub exclusions: Vec<String>,
}

/// Immutable evidence for interpreting later Feedback without reconstructing current data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalTrace {
    /// Stable identity addressable by later Feedback.
    pub id: RetrievalTraceId,
    /// Exact supplied query, including its result bound.
    pub query: RetrievalQuery,
    /// Candidate metadata before filtering and result truncation.
    pub candidates: Vec<CandidateTrace>,
    /// Bounded returned content snapshots, preserved even after later Experience edits.
    pub results: Vec<RetrievalResult>,
    /// Version of the deterministic filtering and ranking rule.
    pub rule_version: String,
    /// Version of the lightweight metadata representation.
    pub index_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExperienceSummary {
    id: ExperienceId,
    applicability: Applicability,
    lifecycle: LifecycleState,
    tags: Vec<String>,
    #[serde(default)]
    bundles: Vec<BundleSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BundleSummary {
    reference: BundleReference,
    compatibility: CoreFacets,
}

impl WorkspaceSession {
    pub(crate) fn retrieve(&self, query: RetrievalQuery) -> io::Result<RetrievalResponse> {
        if query.max_results > MAX_RETRIEVAL_RESULTS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "retrieval result limit exceeds 100",
            ));
        }
        for tag in &query.tags {
            if !crate::valid_tag(tag) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid retrieval tag",
                ));
            }
        }
        let mut candidates = Vec::new();
        let mut diagnostics = Vec::new();
        for entry in fs::read_dir(self.experiences.parent().unwrap().join("retrieval-index"))? {
            let entry = entry?;
            if entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "dirty")
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "retrieval index needs recovery; reopen the workspace",
                ));
            }
            if entry
                .path()
                .extension()
                .is_none_or(|extension| extension != "json")
            {
                continue;
            }
            let summary: ExperienceSummary =
                serde_json::from_reader(io::BufReader::new(fs::File::open(entry.path())?))?;
            let (matched_facets, mismatches) =
                match_facets(&summary.applicability.facets, &query.facets);
            let bundle_compatibility = summary
                .bundles
                .iter()
                .map(|bundle| {
                    let (matched_facets, mismatched_facets) =
                        match_facets(&bundle.compatibility, &query.facets);
                    BundleCompatibility {
                        reference: bundle.reference.clone(),
                        compatibility: bundle.compatibility.clone(),
                        matched_facets,
                        mismatched_facets,
                    }
                })
                .collect::<Vec<_>>();
            let exclusions = mismatches
                .into_iter()
                .map(|facet| format!("facet:{facet}"))
                .chain(
                    query
                        .tags
                        .iter()
                        .filter(|tag| !summary.tags.contains(tag))
                        .map(|tag| format!("tag:{tag}")),
                )
                .chain(
                    summary
                        .applicability
                        .conditions
                        .iter()
                        .filter(|condition| !query.context.contains(condition))
                        .map(|condition| format!("condition:{condition}")),
                )
                .chain(
                    (summary.lifecycle == LifecycleState::Retired)
                        .then(|| "lifecycle:retired".into()),
                )
                .chain(bundle_compatibility.iter().flat_map(|bundle| {
                    bundle.mismatched_facets.iter().map(|facet| {
                        format!(
                            "bundle:{}@{}:{facet}",
                            bundle.reference.id, bundle.reference.version
                        )
                    })
                }))
                .collect::<Vec<_>>();
            let factors = RankingFactors {
                matched_facets,
                matched_tags: query
                    .tags
                    .iter()
                    .filter(|tag| summary.tags.contains(tag))
                    .cloned()
                    .collect(),
                matched_conditions: summary
                    .applicability
                    .conditions
                    .iter()
                    .filter(|condition| query.context.contains(condition))
                    .cloned()
                    .collect(),
                lifecycle: summary.lifecycle,
                usage: self.usage_inputs(summary.id)?,
                bundle_compatibility,
            };
            diagnostics.push(CandidateTrace {
                experience_id: summary.id,
                applicability: summary.applicability,
                tags: summary.tags,
                factors: factors.clone(),
                exclusions: exclusions.clone(),
            });
            if exclusions.is_empty() {
                candidates.push((summary.id, factors));
            }
        }
        candidates.sort_by(|(left_id, left), (right_id, right)| {
            lifecycle_preference(left.lifecycle)
                .cmp(&lifecycle_preference(right.lifecycle))
                .then_with(|| right.matched_facets.len().cmp(&left.matched_facets.len()))
                .then_with(|| compatibility_evidence(right).cmp(&compatibility_evidence(left)))
                .then_with(|| right.usage.helpful.cmp(&left.usage.helpful))
                .then_with(|| left.usage.unhelpful.cmp(&right.usage.unhelpful))
                .then_with(|| left_id.cmp(right_id))
        });
        let conflicts = self.stored_conflicts()?;
        let results = candidates
            .into_iter()
            .take(query.max_results)
            .map(|(id, factors)| {
                let experience = self.read(id)?.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "retrieval index references a missing Experience",
                    )
                })?;
                Ok(RetrievalResult {
                    bundles: experience
                        .bundle_references
                        .iter()
                        .map(|reference| {
                            self.read_bundle(reference)?.ok_or_else(|| {
                                io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    "Experience references a missing Bundle version",
                                )
                            })
                        })
                        .collect::<io::Result<Vec<_>>>()?,
                    experience,
                    factors,
                    feedback: self.feedback_summary(id)?,
                    conflicts: {
                        let related = conflicts
                            .iter()
                            .filter(|c| c.left == id || c.right == id)
                            .collect::<Vec<_>>();
                        crate::ConflictSummary {
                            total: related.len(),
                            entries: related
                                .into_iter()
                                .take(crate::MAX_VISIBLE_CONFLICTS)
                                .map(|conflict| {
                                    let peer_id = if conflict.left == id {
                                        conflict.right
                                    } else {
                                        conflict.left
                                    };
                                    let peer = diagnostics
                                        .iter()
                                        .find(|c| c.experience_id == peer_id)
                                        .ok_or_else(|| {
                                            io::Error::new(
                                                io::ErrorKind::InvalidData,
                                                "conflict references a missing candidate",
                                            )
                                        })?;
                                    Ok(crate::ConflictContext {
                                        conflict: conflict.clone(),
                                        peer: peer.clone(),
                                    })
                                })
                                .collect::<io::Result<Vec<_>>>()?,
                        }
                    },
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        diagnostics.sort_by_key(|candidate| candidate.experience_id);
        let trace = RetrievalTrace {
            id: RetrievalTraceId::new_v4(),
            query,
            candidates: diagnostics,
            results: results.clone(),
            rule_version: "applicability-4".into(),
            index_version: "experience-summary-2".into(),
        };
        let directory = self.experiences.parent().unwrap().join("retrieval-traces");
        fs::create_dir_all(&directory)?;
        crate::atomic_json::write(
            &directory.join(format!("{}.json", trace.id)),
            &trace,
            crate::atomic_json::Publication::Create,
        )?;
        Ok(RetrievalResponse {
            results,
            trace_id: trace.id,
        })
    }

    pub(crate) fn read_retrieval_trace(
        &self,
        id: RetrievalTraceId,
    ) -> io::Result<Option<RetrievalTrace>> {
        let path = self
            .experiences
            .parent()
            .unwrap()
            .join("retrieval-traces")
            .join(format!("{id}.json"));
        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let trace: RetrievalTrace = serde_json::from_reader(io::BufReader::new(file))?;
        if trace.id != id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Retrieval Trace identity does not match its record path",
            ));
        }
        Ok(Some(trace))
    }

    pub(crate) fn refresh_retrieval_summary(&self, experience: &Experience) -> io::Result<()> {
        let directory = self.experiences.parent().unwrap().join("retrieval-index");
        fs::create_dir_all(&directory)?;
        let bundles = experience
            .bundle_references
            .iter()
            .map(|reference| {
                let bundle = self.read_bundle(reference)?.ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Experience references a missing Bundle version",
                    )
                })?;
                Ok(BundleSummary {
                    reference: reference.clone(),
                    compatibility: bundle.compatibility,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        let summary = ExperienceSummary {
            id: experience.id,
            applicability: experience.applicability.clone(),
            lifecycle: experience.lifecycle,
            tags: experience.tags.clone(),
            bundles,
        };
        crate::atomic_json::write(
            &directory.join(format!("{}.json", experience.id)),
            &summary,
            crate::atomic_json::Publication::Replace,
        )?;
        match fs::remove_file(directory.join(format!("{}.dirty", experience.id))) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    pub(crate) fn initialize_retrieval_index(&self) -> io::Result<()> {
        let directory = self.experiences.parent().unwrap().join("retrieval-index");
        fs::create_dir_all(&directory)?;
        for entry in fs::read_dir(&self.experiences)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                let id = path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .and_then(|name| ExperienceId::parse_str(name).ok())
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "invalid Experience filename")
                    })?;
                if !directory.join(format!("{id}.json")).exists()
                    || directory.join(format!("{id}.dirty")).exists()
                {
                    self.refresh_retrieval_summary(&self.read(id)?.unwrap())?;
                }
            }
        }
        // Admission can be interrupted after invalidation and before publishing its record.
        for entry in fs::read_dir(&directory)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "dirty")
            {
                let id = path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .and_then(|name| ExperienceId::parse_str(name).ok())
                    .ok_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::InvalidData,
                            "invalid retrieval recovery marker",
                        )
                    })?;
                if !self.experience_path(id).exists() {
                    fs::remove_file(path)?;
                }
            }
        }
        Ok(())
    }
}

fn compatibility_evidence(factors: &RankingFactors) -> usize {
    // Repeating pins must not amplify evidence for the same known analysis fact.
    factors
        .bundle_compatibility
        .iter()
        .flat_map(|bundle| &bundle.matched_facets)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

fn lifecycle_preference(state: LifecycleState) -> u8 {
    match state {
        LifecycleState::Active => 0,
        LifecycleState::Deprecated => 1,
        LifecycleState::Retired => 2,
    }
}

pub(crate) fn match_facets(
    expected: &CoreFacets,
    actual: &CoreFacets,
) -> (Vec<String>, Vec<String>) {
    let mut matched = Vec::new();
    let mut mismatches = Vec::new();
    macro_rules! facet {
        ($name:ident) => {
            if let (Some(expected), Some(actual)) = (expected.$name, actual.$name) {
                if expected == actual {
                    matched.push(stringify!($name).into());
                } else {
                    mismatches.push(stringify!($name).into());
                }
            }
        };
    }
    facet!(domain);
    facet!(platform);
    facet!(format);
    facet!(toolchain);
    facet!(stage);
    (matched, mismatches)
}

impl crate::Workspace {
    /// Retrieves bounded content after metadata filtering; ranks by lifecycle, explicit facet
    /// matches, distinct Bundle compatibility facets, helpful use, then fewer unhelpful uses,
    /// with stable identity breaking ties.
    /// Deprecated records remain discoverable; retired records are available through `read` and traces.
    pub fn retrieve(&self, query: RetrievalQuery) -> io::Result<RetrievalResponse> {
        self.session()?.retrieve(query)
    }

    /// Reads preserved decision evidence by identity, or returns no trace for an unknown identity.
    pub fn read_retrieval_trace(&self, id: RetrievalTraceId) -> io::Result<Option<RetrievalTrace>> {
        self.session()?.read_retrieval_trace(id)
    }
}
