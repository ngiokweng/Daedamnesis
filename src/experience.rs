//! Data accepted and returned by the local Experience application service.

use crate::ExperienceId;
use serde::{Deserialize, Serialize};

/// An originating analysis's review declaration, supplied explicitly on admission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Review {
    /// The originating analysis has not been reviewed.
    Unreviewed,
    /// The originating analysis has been reviewed by a human.
    Human,
    /// A named pipeline explicitly trusted by the caller performed the review.
    TrustedAutomation {
        /// Name of the reviewing pipeline.
        pipeline: String,
    },
}

/// Source of the review recorded when an Experience was admitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewSource {
    /// A human performed the review.
    Human,
    /// An explicitly trusted pipeline performed the review.
    TrustedAutomation {
        /// Name of the reviewing pipeline.
        pipeline: String,
    },
}

/// The Experience lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleState {
    /// Eligible for preference when Applicability matches.
    Active,
    /// Discoverable for comparison and history.
    Deprecated,
    /// Retained for historical interpretation.
    Retired,
}

/// The analysis domain targeted by the Experience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisDomain {
    /// Executable software.
    Executable,
    /// Software embedded in a device.
    Firmware,
    /// Communication protocol.
    Protocol,
}

/// The target platform of the analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// Android operating system.
    Android,
    /// Linux operating system.
    Linux,
    /// macOS operating system.
    MacOs,
    /// Windows operating system.
    Windows,
    /// Device running without an operating system.
    BareMetal,
}

/// The target artifact's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactFormat {
    /// Android application package.
    Apk,
    /// Executable and Linkable Format.
    Elf,
    /// Mach Object format.
    MachO,
    /// Portable Executable format.
    Pe,
    /// Raw bytes without a container.
    Raw,
}

/// The kind of analysis tool used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Toolchain {
    /// Tool that decodes machine instructions.
    Disassembler,
    /// Tool that recovers higher-level code.
    Decompiler,
    /// Tool that inspects running programs.
    Debugger,
}

/// The stage of analysis where the Experience applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisStage {
    /// Initial assessment of the target.
    Triage,
    /// Inspection without running the target.
    StaticAnalysis,
    /// Observation while the target runs.
    DynamicAnalysis,
}

/// Controlled classification dimensions. An absent facet imposes no condition.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreFacets {
    /// Analysis domain.
    pub domain: Option<AnalysisDomain>,
    /// Target platform.
    pub platform: Option<Platform>,
    /// Artifact format.
    pub format: Option<ArtifactFormat>,
    /// Analysis toolchain.
    pub toolchain: Option<Toolchain>,
    /// Analysis stage.
    pub stage: Option<AnalysisStage>,
}

/// Context in which the Experience applies.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Applicability {
    /// Structured dimensions of the analysis context.
    pub facets: CoreFacets,
    /// Additional conditions described by the author.
    pub conditions: Vec<String>,
}

/// Proposed content and classification for a new Experience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperienceDraft {
    /// Recognizable nonblank title supplied by the author.
    pub title: String,
    /// Method or conclusion from the originating analysis.
    pub content: String,
    /// Conditions where the method or conclusion applies.
    pub applicability: Applicability,
    /// Project-specific labels with alphanumeric endpoints and optional interior hyphens or underscores.
    pub tags: Vec<String>,
}

/// Current record of an admitted Experience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Experience {
    /// Application evidence group captured independently of exact content identity.
    pub statistics_group: crate::StatisticsGroupId,
    /// Recognizable title for management and selection.
    pub title: String,
    /// System admission time as Unix milliseconds.
    pub created_at: u64,
    /// System time of the latest actual Experience change as Unix milliseconds.
    pub updated_at: u64,
    /// Identity assigned at admission and retained across changes.
    pub id: ExperienceId,
    /// Current method or conclusion.
    pub content: String,
    /// Current conditions under which the Experience applies.
    pub applicability: Applicability,
    /// Current lifecycle state.
    pub lifecycle: LifecycleState,
    /// Current project-specific labels.
    pub tags: Vec<String>,
    /// Source of the originating analysis's admission review.
    pub review_source: ReviewSource,
    /// Exact independently published Bundle versions used by this Experience.
    #[serde(default)]
    pub bundle_references: Vec<crate::BundleReference>,
    /// Reason for the latest explicit lifecycle transition; absent at initial admission.
    #[serde(default)]
    pub lifecycle_reason: Option<String>,
    /// Bounded meaningful changes, oldest first; routine wording edits add no record.
    #[serde(default)]
    pub revisions: Vec<crate::RevisionRecord>,
    /// Limited pre-change states, oldest first, for inspection and deliberate recovery.
    #[serde(default)]
    pub stable_snapshots: Vec<crate::StableSnapshot>,
    /// Explicit source and rationale when distinct knowledge was split from another Experience.
    #[serde(default)]
    pub split_origin: Option<crate::SplitOrigin>,
}
