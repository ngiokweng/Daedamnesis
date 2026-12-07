//! Independently published Bundle metadata for execution by external tools.

use std::{fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{CoreFacets, Experience, ExperienceId, Workspace};

/// Stable identity shared by all versions of a Bundle.
pub type BundleId = Uuid;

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
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundleDeletion {
    /// The unreferenced version was removed.
    Deleted,
    /// No such version exists.
    NotFound,
    /// These Experiences prevent removal of the version.
    Referenced(Vec<ExperienceId>),
}

impl Workspace {
    /// Creates an independent Bundle identity and publishes its first version from `draft`.
    pub fn create_bundle(&self, draft: BundleDraft) -> io::Result<BundleVersion> {
        validate_draft(&draft)?;
        let id = BundleId::new_v4();
        fs::create_dir_all(self.bundles_path().join(id.to_string()))?;
        self.publish_bundle_version(id, draft)
    }

    /// Publishes a new version under an existing identity without modifying any Experience pins.
    pub fn publish_bundle_version(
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
        let metadata = BundleVersion {
            reference,
            name: draft.name,
            usage_contract: draft.usage_contract,
            environment: draft.environment,
            compatibility: draft.compatibility,
        };
        let mut pending = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(pending.as_file_mut(), &metadata)?;
        pending.as_file().sync_all()?;
        pending
            .persist_noclobber(self.bundle_version_path(&metadata.reference))
            .map_err(|error| error.error)?;
        Ok(metadata)
    }

    /// Replaces an Experience's pins with existing exact Bundle versions and returns its record.
    pub fn set_bundle_references(
        &self,
        id: ExperienceId,
        references: Vec<BundleReference>,
    ) -> io::Result<Experience> {
        let mut experience = self.read(id)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "unknown Experience identity")
        })?;
        for reference in &references {
            if self.read_bundle(reference)?.is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "unknown Bundle version",
                ));
            }
        }
        experience.bundle_references = references;
        let mut pending = tempfile::NamedTempFile::new_in(&self.experiences)?;
        serde_json::to_writer(pending.as_file_mut(), &experience)?;
        pending.as_file().sync_all()?;
        pending
            .persist(self.experience_path(id))
            .map_err(|error| error.error)?;
        Ok(experience)
    }

    /// Returns exact version metadata, or `None` when the Bundle version is unknown.
    pub fn read_bundle(&self, reference: &BundleReference) -> io::Result<Option<BundleVersion>> {
        validate_version(&reference.version)?;
        let file = match fs::File::open(self.bundle_version_path(reference)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let metadata: BundleVersion = serde_json::from_reader(io::BufReader::new(file))?;
        if metadata.reference != *reference {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "stored Bundle reference does not match its record path",
            ));
        }
        Ok(Some(metadata))
    }

    /// Deletes an unreferenced version or reports the Experience identities protecting it.
    pub fn delete_bundle_version(&self, reference: &BundleReference) -> io::Result<BundleDeletion> {
        if self.read_bundle(reference)?.is_none() {
            return Ok(BundleDeletion::NotFound);
        }
        let references = self.bundle_reference_users(reference)?;
        if !references.is_empty() {
            return Ok(BundleDeletion::Referenced(references));
        }
        fs::remove_file(self.bundle_version_path(reference))?;
        Ok(BundleDeletion::Deleted)
    }

    pub(crate) fn bundle_reference_users(
        &self,
        reference: &BundleReference,
    ) -> io::Result<Vec<ExperienceId>> {
        let mut users = Vec::new();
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
                && experience.bundle_references.contains(reference)
            {
                users.push(id);
            }
        }
        users.sort();
        Ok(users)
    }

    fn bundles_path(&self) -> PathBuf {
        self.experiences.parent().unwrap().join("bundles")
    }

    fn bundle_version_path(&self, reference: &BundleReference) -> PathBuf {
        self.bundles_path()
            .join(reference.id.to_string())
            .join(format!("{}.json", reference.version))
    }
}

fn validate_version(version: &str) -> io::Result<()> {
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

fn validate_draft(draft: &BundleDraft) -> io::Result<()> {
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
