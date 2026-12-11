//! Independently published Bundle metadata for execution by external tools.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{BundleId, CoreFacets, Experience, ExperienceId, RevisionContext, WorkspaceSession};

/// A pinned reference to an independently published Bundle version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleReference {
    /// Stable Bundle identity.
    pub id: BundleId,
    /// Exact published version, never resolved to a newer version implicitly.
    pub version: String,
}

/// Instructions for external use; Daedamnesis never interprets or executes them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageContract {
    /// How to locate and invoke the Bundle, including inputs and output interpretation.
    pub instructions: String,
}

/// A runtime or dependency required by an external Bundle runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentRequirement {
    /// Runtime, dependency, or environment component name.
    pub name: String,
    /// Required version or other constraint as declared by the maintainer.
    pub requirement: String,
}

/// Metadata to publish as a new immutable Bundle version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleDraft {
    /// Human-readable package name.
    pub name: String,
    /// Maintainer-assigned version identifier.
    pub version: String,
    /// External usage instructions.
    pub usage_contract: UsageContract,
    /// Requirements for the external execution environment.
    pub environment: Vec<EnvironmentRequirement>,
    /// Compatible analysis contexts; absent facets impose no restriction.
    pub compatibility: CoreFacets,
}

/// Immutable published metadata for an exact Bundle version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleVersion {
    /// Stable identity and exact version to pass to an external tool.
    pub reference: BundleReference,
    /// Human-readable package name at publication.
    pub name: String,
    /// External usage instructions.
    pub usage_contract: UsageContract,
    /// Requirements for the external execution environment.
    pub environment: Vec<EnvironmentRequirement>,
    /// Compatible analysis contexts.
    pub compatibility: CoreFacets,
}

/// Outcome of attempting to remove a published Bundle version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "experience_ids", rename_all = "snake_case")]
pub enum BundleDeletion {
    /// The unreferenced version was removed.
    Deleted,
    /// No such version exists.
    NotFound,
    /// Current or historical evidence associated with these Experiences prevents removal.
    Referenced(Vec<ExperienceId>),
}

impl WorkspaceSession {
    fn prepare_bundle_publication(
        &self,
        id: BundleId,
        draft: BundleDraft,
        create: bool,
    ) -> io::Result<crate::replay::PreparedMutation<BundleVersion>> {
        use crate::replay::{MutationEffect, PreparedMutation};
        validate_draft(&draft)?;
        if !create && !self.bundles_path().join(id.to_string()).is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "unknown Bundle identity",
            ));
        }
        let reference = BundleReference {
            id,
            version: draft.version,
        };
        if self.read_bundle(&reference)?.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Bundle version already published",
            ));
        }
        let value = BundleVersion {
            reference,
            name: draft.name,
            usage_contract: draft.usage_contract,
            environment: draft.environment,
            compatibility: draft.compatibility,
        };
        let mut effects = Vec::new();
        if create {
            effects.push(MutationEffect::CreateDirectory {
                path: PathBuf::from("bundles").join(id.to_string()),
            });
        }
        effects.push(MutationEffect::Create {
            path: PathBuf::from("bundles").join(format!("{}.json", storage_key(&value.reference))),
            value: serde_json::to_value(&value)?,
        });
        Ok(PreparedMutation {
            value,
            effects,
            dirty: vec![],
        })
    }

    fn prepare_bundle_deletion(
        &self,
        reference: &BundleReference,
    ) -> io::Result<crate::replay::PreparedMutation<BundleDeletion>> {
        use crate::replay::{MutationEffect, PreparedMutation};
        let mut effects = Vec::new();
        let value = if self.read_bundle(reference)?.is_none() {
            BundleDeletion::NotFound
        } else {
            let users = self.bundle_reference_users(reference)?;
            if users.is_empty() {
                effects.push(MutationEffect::Remove {
                    path: PathBuf::from("bundles").join(format!("{}.json", storage_key(reference))),
                });
                if let Some(path) = self.legacy_bundle_path(reference)?
                    && read_version(&path, reference, true)?.is_some()
                {
                    effects.push(MutationEffect::Remove {
                        path: path
                            .strip_prefix(self.experiences.parent().unwrap())
                            .map_err(io::Error::other)?
                            .to_path_buf(),
                    });
                }
                BundleDeletion::Deleted
            } else {
                BundleDeletion::Referenced(users)
            }
        };
        Ok(PreparedMutation {
            value,
            effects,
            dirty: vec![],
        })
    }

    pub(crate) fn create_bundle(&self, draft: BundleDraft) -> io::Result<BundleVersion> {
        validate_draft(&draft)?;
        let id = BundleId::new_v4();
        fs::create_dir_all(self.bundles_path().join(id.to_string()))?;
        self.publish_bundle_version(id, draft)
    }

    pub(crate) fn publish_bundle_version(
        &self,
        id: BundleId,
        draft: BundleDraft,
    ) -> io::Result<BundleVersion> {
        validate_draft(&draft)?;
        let directory = self.bundles_path().join(id.to_string());
        if !directory.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "unknown Bundle identity",
            ));
        }
        let reference = BundleReference {
            id,
            version: draft.version.clone(),
        };
        if self.read_bundle(&reference)?.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Bundle version already published",
            ));
        }
        let metadata = BundleVersion {
            reference,
            name: draft.name,
            usage_contract: draft.usage_contract,
            environment: draft.environment,
            compatibility: draft.compatibility,
        };
        crate::atomic_json::write(
            &self.bundle_version_path(&metadata.reference),
            &metadata,
            crate::atomic_json::Publication::Create,
        )?;
        Ok(metadata)
    }

    pub(crate) fn set_bundle_references(
        &self,
        id: ExperienceId,
        references: Vec<BundleReference>,
    ) -> io::Result<Experience> {
        self.set_bundle_references_with_revision(
            id,
            references,
            RevisionContext {
                reason: "Maintainer explicitly replaced exact Bundle references".into(),
                triggering_feedback: None,
                summary: "Updated pinned Bundle versions; before and after pins are retained"
                    .into(),
            },
        )
    }

    pub(crate) fn read_bundle(
        &self,
        reference: &BundleReference,
    ) -> io::Result<Option<BundleVersion>> {
        validate_version(&reference.version)?;
        if let Some(metadata) =
            read_version(&self.bundle_version_path(reference), reference, false)?
        {
            return Ok(Some(metadata));
        }
        match self.legacy_bundle_path(reference)? {
            Some(path) => read_version(&path, reference, true),
            None => Ok(None),
        }
    }

    pub(crate) fn delete_bundle_version(
        &self,
        reference: &BundleReference,
    ) -> io::Result<BundleDeletion> {
        if self.read_bundle(reference)?.is_none() {
            return Ok(BundleDeletion::NotFound);
        }
        let references = self.bundle_reference_users(reference)?;
        if !references.is_empty() {
            return Ok(BundleDeletion::Referenced(references));
        }
        match fs::remove_file(self.bundle_version_path(reference)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        if let Some(path) = self.legacy_bundle_path(reference)?
            && read_version(&path, reference, true)?.is_some()
        {
            fs::remove_file(path)?;
        }
        Ok(BundleDeletion::Deleted)
    }

    pub(crate) fn bundle_reference_users(
        &self,
        reference: &BundleReference,
    ) -> io::Result<Vec<ExperienceId>> {
        let mut users = BTreeSet::new();
        for entry in fs::read_dir(&self.experiences)? {
            let path = entry?.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| ExperienceId::parse_str(stem).ok())
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid Experience path")
                })?;
            if let Some(experience) = self.read(id)?
                && experience_references_bundle(&experience, reference)
            {
                users.insert(id);
            }
        }
        let root = self.experiences.parent().unwrap();
        // Historical evidence can outlive bounded Experience history. Deletion must scan
        // authoritative reports and traces rather than only their compact recent summaries.
        for id in record_ids(&root.join("feedback").join("records"))? {
            let feedback = self.read_feedback(id)?.ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "missing Feedback record")
            })?;
            if feedback.bundle_references.contains(reference)
                || feedback
                    .external_result
                    .as_ref()
                    .is_some_and(|result| result.reference == *reference)
            {
                users.insert(feedback.experience_id);
            }
        }
        for id in record_ids(&root.join("retrieval-traces"))? {
            let trace = self.read_retrieval_trace(id)?.ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "missing Retrieval Trace")
            })?;
            for candidate in trace.candidates {
                if candidate
                    .factors
                    .bundle_compatibility
                    .iter()
                    .any(|bundle| bundle.reference == *reference)
                {
                    users.insert(candidate.experience_id);
                }
            }
            for result in trace.results {
                if experience_references_bundle(&result.experience, reference)
                    || result
                        .bundles
                        .iter()
                        .any(|bundle| bundle.reference == *reference)
                    || result
                        .factors
                        .bundle_compatibility
                        .iter()
                        .any(|bundle| bundle.reference == *reference)
                {
                    users.insert(result.experience.id);
                }
            }
        }
        for snapshot in self.application_snapshots()? {
            snapshot.selection.validate()?;
            if snapshot
                .selection
                .experience
                .bundle_references
                .contains(reference)
            {
                users.insert(snapshot.selection.experience.experience_id);
            }
        }
        Ok(users.into_iter().collect())
    }

    fn bundles_path(&self) -> PathBuf {
        self.experiences.parent().unwrap().join("bundles")
    }

    fn bundle_version_path(&self, reference: &BundleReference) -> PathBuf {
        self.bundles_path()
            .join(format!("{}.json", storage_key(reference)))
    }

    fn legacy_bundle_path(&self, reference: &BundleReference) -> io::Result<Option<PathBuf>> {
        let directory = self.bundles_path().join(reference.id.to_string());
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let expected = format!("{}.json", reference.version);
        // Enumerating real files avoids opening reserved Windows device names such as NUL.json.
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_str().is_some_and(|name| {
                if cfg!(windows) {
                    name.eq_ignore_ascii_case(&expected)
                } else {
                    name == expected
                }
            }) && entry.file_type()?.is_file()
            {
                return Ok(Some(entry.path()));
            }
        }
        Ok(None)
    }
}

fn read_version(
    path: &Path,
    reference: &BundleReference,
    legacy: bool,
) -> io::Result<Option<BundleVersion>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let metadata: BundleVersion = serde_json::from_reader(io::BufReader::new(file))?;
    if metadata.reference == *reference {
        return Ok(Some(metadata));
    }
    if legacy
        && metadata.reference.id == reference.id
        && metadata
            .reference
            .version
            .eq_ignore_ascii_case(&reference.version)
    {
        // Another case-distinct version can occupy the legacy path on Windows.
        return Ok(None);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "stored Bundle reference does not match its record path",
    ))
}

/// Encodes version bytes with a lowercase alphabet so case-insensitive filesystems retain identity.
pub(crate) fn storage_key(reference: &BundleReference) -> String {
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    // An underscore cannot begin a valid legacy version, keeping the two namespaces disjoint.
    let mut encoded = String::from("_v-");
    let mut bits = 0u32;
    let mut count = 0;
    for byte in reference.version.bytes() {
        bits = (bits << 8) | u32::from(byte);
        count += 8;
        while count >= 5 {
            count -= 5;
            encoded.push(ALPHABET[((bits >> count) & 31) as usize] as char);
        }
    }
    if count > 0 {
        encoded.push(ALPHABET[((bits << (5 - count)) & 31) as usize] as char);
    }
    // At most 205 encoded characters for a 128-byte version, below Windows component limits.
    format!("{}/{encoded}", reference.id)
}

fn experience_references_bundle(experience: &Experience, reference: &BundleReference) -> bool {
    experience.bundle_references.contains(reference)
        || experience
            .stable_snapshots
            .iter()
            .any(|snapshot| snapshot.bundle_references.contains(reference))
        || experience.revisions.iter().any(|revision| {
            revision.bundles_before.contains(reference)
                || revision.bundles_after.contains(reference)
        })
}

fn record_ids<T: std::str::FromStr>(directory: &Path) -> io::Result<Vec<T>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let id = path
                .file_stem()
                .and_then(|name| name.to_str())
                .and_then(|name| name.parse().ok())
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid evidence record path")
                })?;
            ids.push(id);
        }
    }
    Ok(ids)
}

pub(crate) fn validate_version(version: &str) -> io::Result<()> {
    if version.is_empty()
        || version.len() > 128
        || !version.starts_with(|character: char| character.is_ascii_alphanumeric())
        || !version.ends_with(|character: char| character.is_ascii_alphanumeric())
        || !version.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | '+')
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Bundle version must have alphanumeric endpoints and contain only ASCII letters, numbers, '.', '-', '_', or '+'",
        ));
    }
    Ok(())
}

pub(crate) fn validate_draft(draft: &BundleDraft) -> io::Result<()> {
    validate_version(&draft.version)?;
    if draft.name.trim().is_empty() || draft.usage_contract.instructions.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Bundle name and Usage Contract instructions must not be blank",
        ));
    }
    if draft.environment.iter().any(|dependency| {
        dependency.name.trim().is_empty() || dependency.requirement.trim().is_empty()
    }) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "declared environment dependencies require a name and requirement",
        ));
    }
    Ok(())
}

impl crate::Workspace {
    /// Lists complete published metadata ordered by Bundle identity and exact version.
    /// Reads under the workspace lock; no version is implicitly selected as latest.
    pub fn list_bundle_versions(&self) -> io::Result<Vec<BundleVersion>> {
        self.session()?.stored_bundle_versions()
    }

    /// Creates an independent identity and first version once for an exact request identifier.
    /// Identical retries return the original metadata, including after deletion; changed input
    /// or another operation with that identifier fails with `AlreadyExists`.
    pub fn create_bundle_identified(
        &self,
        request_id: &str,
        draft: BundleDraft,
    ) -> io::Result<crate::IdentifiedOutcome<BundleVersion>> {
        let session = self.session()?;
        session.identified(request_id, "bundle/create/v1", &draft, || {
            session.prepare_bundle_publication(BundleId::new_v4(), draft.clone(), true)
        })
    }

    /// Publishes an immutable exact version once, returning its original result on retry.
    /// Unknown identities fail with `NotFound`; published versions and request conflicts
    /// fail with `AlreadyExists`. A retry never recreates a subsequently deleted version.
    pub fn publish_bundle_version_identified(
        &self,
        request_id: &str,
        id: BundleId,
        draft: BundleDraft,
    ) -> io::Result<crate::IdentifiedOutcome<BundleVersion>> {
        let session = self.session()?;
        session.identified(request_id, "bundle/publish/v1", &(id, &draft), || {
            session.prepare_bundle_publication(id, draft.clone(), false)
        })
    }

    /// Removes an unreferenced version once, retaining the original guarded outcome on retry.
    /// Protection includes current knowledge, retained history, Feedback and Retrieval Traces.
    /// A committed retry never deletes a version subsequently republished at the same reference.
    pub fn delete_bundle_version_identified(
        &self,
        request_id: &str,
        reference: &BundleReference,
    ) -> io::Result<crate::IdentifiedOutcome<BundleDeletion>> {
        let session = self.session()?;
        session.identified(request_id, "bundle/delete/v1", reference, || {
            session.prepare_bundle_deletion(reference)
        })
    }

    /// Creates an independent Bundle identity and publishes its first version from `draft`.
    pub fn create_bundle(&self, draft: BundleDraft) -> io::Result<BundleVersion> {
        self.session()?.create_bundle(draft)
    }

    /// Publishes a new version under an existing identity without modifying any Experience pins.
    pub fn publish_bundle_version(
        &self,
        id: BundleId,
        draft: BundleDraft,
    ) -> io::Result<BundleVersion> {
        self.session()?.publish_bundle_version(id, draft)
    }

    /// Replaces exact pins, recording an explicit caller-requested revision with no Feedback trigger.
    /// Use `set_bundle_references_with_revision` to supply a specific reason or classified Feedback.
    pub fn set_bundle_references(
        &self,
        id: ExperienceId,
        references: Vec<BundleReference>,
    ) -> io::Result<Experience> {
        self.session()?.set_bundle_references(id, references)
    }

    /// Returns exact version metadata, or `None` when the Bundle version is unknown.
    pub fn read_bundle(&self, reference: &BundleReference) -> io::Result<Option<BundleVersion>> {
        self.session()?.read_bundle(reference)
    }

    /// Deletes a version only when current records, retained history, Feedback, and traces do not use it.
    pub fn delete_bundle_version(&self, reference: &BundleReference) -> io::Result<BundleDeletion> {
        self.session()?.delete_bundle_version(reference)
    }
}
