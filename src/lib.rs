//! Local application service for the Daedamnesis knowledge workspace.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod atomic_json;
mod bundle;
mod conflict;
mod experience;
mod feedback;
mod identity;
mod interchange;
mod maintenance;
mod retrieval;

pub use bundle::*;
pub use conflict::*;
pub use experience::*;
pub use feedback::*;
pub use identity::*;
pub use maintenance::*;
pub use retrieval::*;

/// Opens a local store for reviewed Experiences and independently versioned Bundle metadata.
pub struct Workspace {
    experiences: PathBuf,
}

impl Workspace {
    /// Initializes a workspace at the given path, preserving any existing Experiences.
    pub fn initialize(path: impl AsRef<Path>) -> io::Result<Self> {
        fs::create_dir_all(path.as_ref().join("experiences"))?;
        Self::open(path)
    }

    /// Opens an initialized workspace at the given path.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let experiences = path.as_ref().join("experiences").canonicalize()?;
        if !experiences.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "workspace Experiences path must be a directory",
            ));
        }
        let workspace = Self { experiences };
        workspace.initialize_feedback()?;
        workspace.initialize_retrieval_index()?;
        Ok(workspace)
    }

    /// Admits a reviewed Experience and returns its newly persisted record.
    pub fn admit(&self, draft: ExperienceDraft, review: Review) -> io::Result<Experience> {
        let experience = Self::prepare_experience(draft, review)?;
        self.persist_experience(&experience, true)?;
        Ok(experience)
    }

    fn prepare_experience(draft: ExperienceDraft, review: Review) -> io::Result<Experience> {
        let review_source = match review {
            Review::Unreviewed => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the originating analysis must be reviewed before admission",
                ));
            }
            Review::Human => ReviewSource::Human,
            Review::TrustedAutomation { pipeline } if !pipeline.trim().is_empty() => {
                ReviewSource::TrustedAutomation { pipeline }
            }
            Review::TrustedAutomation { .. } => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "trusted automated review requires a pipeline name",
                ));
            }
        };
        for tag in &draft.tags {
            if !valid_tag(tag) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("invalid Experience tag: {tag:?}"),
                ));
            }
        }
        let experience = Experience {
            id: ExperienceId::new_v4(),
            content: draft.content,
            applicability: draft.applicability,
            lifecycle: LifecycleState::Active,
            tags: draft.tags,
            review_source,
            bundle_references: Vec::new(),
            lifecycle_reason: None,
            revisions: Vec::new(),
            stable_snapshots: Vec::new(),
            split_origin: None,
        };
        Ok(experience)
    }

    /// Returns the current record for an Experience, or no record if the identity is unknown.
    ///
    /// Identities from other domains cannot address an Experience:
    /// ```compile_fail
    /// use daedamnesis::{BundleId, Workspace};
    /// let workspace = Workspace::initialize("workspace").unwrap();
    /// workspace.read(BundleId::new_v4());
    /// ```
    pub fn read(&self, id: ExperienceId) -> io::Result<Option<Experience>> {
        let file = match fs::File::open(self.experience_path(id)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let experience: Experience = serde_json::from_reader(io::BufReader::new(file))?;
        if experience.id != id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "stored Experience identity does not match its record path",
            ));
        }
        Ok(Some(experience))
    }

    fn experience_path(&self, id: ExperienceId) -> PathBuf {
        self.experiences.join(format!("{id}.json"))
    }

    /// Persists a new or replacement record, leaving a recovery marker until its index is current.
    pub(crate) fn persist_experience(
        &self,
        experience: &Experience,
        create: bool,
    ) -> io::Result<()> {
        // Invalidation must precede content replacement: a failed index write must never
        // allow retrieval to silently rank an Experience using its previous Applicability.
        let pending =
            atomic_json::PreparedJson::prepare(&self.experience_path(experience.id), experience)?;
        let directory = self.experiences.parent().unwrap().join("retrieval-index");
        fs::create_dir_all(&directory)?;
        fs::File::create(directory.join(format!("{}.dirty", experience.id)))?.sync_all()?;
        pending.publish(if create {
            atomic_json::Publication::Create
        } else {
            atomic_json::Publication::Replace
        })?;
        self.refresh_retrieval_summary(experience)
    }
}

fn valid_tag(tag: &str) -> bool {
    tag.starts_with(char::is_alphanumeric)
        && tag.ends_with(char::is_alphanumeric)
        && tag
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_'))
}
