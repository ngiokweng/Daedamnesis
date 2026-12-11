//! Local lexical recall, Applicability filtering, and bounded explained retrieval.

use std::{collections::BTreeSet, fs, io};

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

/// Default shortlist size used by the CLI when no explicit bound is supplied.
pub const DEFAULT_RETRIEVAL_RESULTS: usize = 5;
/// Maximum Unicode characters in a candidate's content excerpt.
pub const MAX_RETRIEVAL_EXCERPT_CHARS: usize = 240;
const INDEX_VERSION: &str = "experience-lexical-3";
const MAX_KEYWORD_SOURCE_TOKENS: usize = 5;

/// Keywords are lexical recall inputs, separate from exact tags and Applicability filters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeywordRetrievalQuery {
    /// Terms searched across tags and content; matching any term is sufficient.
    pub keywords: Vec<String>,
    /// Established exact filters, context, and explicit result bound (including zero).
    pub context: RetrievalQuery,
}

/// One normalized query term and the indexed tokens that explain its lexical match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeywordMatch {
    /// Normalized, alias-expanded query term.
    pub keyword: String,
    /// At most five matching normalized tag tokens.
    pub tags: Vec<String>,
    /// At most five matching normalized content tokens, never the complete body.
    pub content: Vec<String>,
}

/// Bounded candidate information for agent-owned selection before reading full content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalSummary {
    /// Stable Experience identity.
    pub experience_id: ExperienceId,
    /// First at most 240 Unicode characters of the captured content.
    pub excerpt: String,
    /// Captured applicability, including limitations and required conditions.
    pub applicability: Applicability,
    /// Lifecycle at retrieval time.
    pub lifecycle: LifecycleState,
    /// Explanatory lexical and established knowledge-state ranking inputs.
    pub factors: RankingFactors,
    /// At most five disagreements, including excluded peers' metadata.
    pub conflicts: crate::ConflictSummary,
}

/// Bounded summaries and the immutable trace containing original complete results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievalSummaryResponse {
    /// At most the requested number of eligible lexical matches.
    pub results: Vec<RetrievalSummary>,
    /// Identity for subsequent evidence inspection and original-result reads.
    pub trace_id: RetrievalTraceId,
}

/// Captured report outcomes used only after the established retrieval priorities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRankingEvidence {
    /// Current meaningful content group at retrieval time.
    pub statistics_group: crate::StatisticsGroupId,
    /// Latest effective Success declarations in this group.
    pub success: u64,
    /// Latest effective Failure declarations in this group.
    pub failure: u64,
}

/// Visible inputs to a deterministic ranking decision, without a composite score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankingFactors {
    /// Matched normalized query terms, with source tokens explaining partial matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keyword_matches: Vec<KeywordMatch>,
    /// Core facet names matched explicitly rather than left unrestricted.
    pub matched_facets: Vec<String>,
    /// Required tags present on the Experience.
    pub matched_tags: Vec<String>,
    /// Experience conditions established by the supplied context.
    pub matched_conditions: Vec<String>,
    /// Lifecycle preference at retrieval time.
    pub lifecycle: LifecycleState,
    /// Frozen latest report outcomes for the selected current group; Feedback is independent.
    pub report_evidence: ReportRankingEvidence,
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
    /// Original lexical inputs, absent on historical structured-only traces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// Sorted distinct terms after normalization and the explicit alias mapping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub normalized_keywords: Vec<String>,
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
    #[serde(default)]
    index_version: String,
    #[serde(default)]
    tag_tokens: Vec<String>,
    #[serde(default)]
    content_tokens: Vec<String>,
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
        self.retrieve_lexical(query, Vec::new())
    }

    fn retrieve_lexical(
        &self,
        query: RetrievalQuery,
        keywords: Vec<String>,
    ) -> io::Result<RetrievalResponse> {
        let normalized_keywords = normalize(&keywords.join(" "));
        if !keywords.is_empty() && normalized_keywords.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "keywords must contain letters or numbers",
            ));
        }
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
        let reports = self.stored_reports()?;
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
            let keyword_matches = normalized_keywords
                .iter()
                .filter_map(|keyword| {
                    let tags = matching_tokens(&summary.tag_tokens, keyword);
                    let content = matching_tokens(&summary.content_tokens, keyword);
                    (!tags.is_empty() || !content.is_empty()).then(|| KeywordMatch {
                        keyword: keyword.clone(),
                        tags,
                        content,
                    })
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
                .chain(
                    (!normalized_keywords.is_empty() && keyword_matches.is_empty())
                        .then(|| "keywords:no_match".into()),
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
            let experience = self.read(summary.id)?.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "retrieval index references a missing Experience",
                )
            })?;
            let metrics = crate::ExperienceReportMetrics::from_reports(&experience, &reports);
            let factors = RankingFactors {
                keyword_matches,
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
                report_evidence: ReportRankingEvidence {
                    statistics_group: metrics.statistics_group,
                    success: metrics.current_group.success,
                    failure: metrics.current_group.failure,
                },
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
                .then_with(|| right.keyword_matches.len().cmp(&left.keyword_matches.len()))
                .then_with(|| keyword_tag_evidence(right).cmp(&keyword_tag_evidence(left)))
                .then_with(|| right.matched_facets.len().cmp(&left.matched_facets.len()))
                .then_with(|| compatibility_evidence(right).cmp(&compatibility_evidence(left)))
                .then_with(|| {
                    right
                        .report_evidence
                        .success
                        .cmp(&left.report_evidence.success)
                })
                .then_with(|| {
                    left.report_evidence
                        .failure
                        .cmp(&right.report_evidence.failure)
                })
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
            keywords,
            normalized_keywords,
            id: RetrievalTraceId::new_v4(),
            query,
            candidates: diagnostics,
            results: results.clone(),
            rule_version: "lexical-applicability-6".into(),
            index_version: INDEX_VERSION.into(),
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
            index_version: INDEX_VERSION.into(),
            tag_tokens: normalize(&experience.tags.join(" ")),
            content_tokens: normalize(&experience.content),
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
                let summary_path = directory.join(format!("{id}.json"));
                let current = fs::File::open(&summary_path)
                    .ok()
                    .and_then(|file| {
                        serde_json::from_reader::<_, ExperienceSummary>(io::BufReader::new(file))
                            .ok()
                    })
                    .is_some_and(|summary| summary.index_version == INDEX_VERSION);
                if !current || directory.join(format!("{id}.dirty")).exists() {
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

// Aliases are intentionally small and explicit, applied equally to queries and indexed text.
fn normalize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| {
            match token {
                "dll" | "libraries" | "libs" | "lib" => "library",
                "so" => "library",
                "win32" | "win64" => "windows",
                "osx" | "macos" => "mac",
                _ => token,
            }
            .to_string()
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn matching_tokens(tokens: &[String], keyword: &str) -> Vec<String> {
    tokens
        .iter()
        .filter(|token| token.contains(keyword))
        .take(MAX_KEYWORD_SOURCE_TOKENS)
        .cloned()
        .collect()
}

fn keyword_tag_evidence(factors: &RankingFactors) -> usize {
    factors
        .keyword_matches
        .iter()
        .filter(|matched| !matched.tags.is_empty())
        .count()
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
    /// matches, distinct Bundle compatibility facets, current-group Report successes, then fewer failures,
    /// with stable identity breaking ties.
    /// Deprecated records remain discoverable; retired records are available through `read` and traces.
    pub fn retrieve(&self, query: RetrievalQuery) -> io::Result<RetrievalResponse> {
        self.session()?.retrieve(query)
    }

    /// Retrieves lexical summaries using any normalized keyword, then exact filters and context.
    ///
    /// Lowercase Unicode alphanumeric tokens split punctuation, hyphens and underscores. A term
    /// matches a substring of an indexed token. Explicit aliases: dll/lib/libs/libraries/so ->
    /// library, win32/win64 -> windows, osx/macos -> mac. Active records precede Deprecated;
    /// then more matched terms, tag evidence, established facets, compatibility and current-group
    /// latest effective Report successes followed by fewer failures. Neutral outcomes and Feedback
    /// do not add positive or negative ranking evidence.
    /// Empty keywords preserve structured retrieval. The bound includes zero and cannot exceed
    /// 100. Original complete results and all candidate evidence persist in the returned trace.
    pub fn retrieve_keywords(
        &self,
        query: KeywordRetrievalQuery,
    ) -> io::Result<RetrievalSummaryResponse> {
        let response = self
            .session()?
            .retrieve_lexical(query.context, query.keywords)?;
        Ok(RetrievalSummaryResponse {
            trace_id: response.trace_id,
            results: response
                .results
                .into_iter()
                .map(|result| RetrievalSummary {
                    experience_id: result.experience.id,
                    excerpt: result
                        .experience
                        .content
                        .chars()
                        .take(MAX_RETRIEVAL_EXCERPT_CHARS)
                        .collect(),
                    applicability: result.experience.applicability,
                    lifecycle: result.experience.lifecycle,
                    factors: result.factors,
                    conflicts: result.conflicts,
                })
                .collect(),
        })
    }

    /// Reads preserved decision evidence by identity, or returns no trace for an unknown identity.
    pub fn read_retrieval_trace(&self, id: RetrievalTraceId) -> io::Result<Option<RetrievalTrace>> {
        self.session()?.read_retrieval_trace(id)
    }
}
