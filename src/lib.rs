//! Local application service for the Daedamnesis knowledge workspace.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod bundle;
mod experience;
mod retrieval;

pub use bundle::*;
pub use experience::*;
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
        workspace.initialize_retrieval_index()?;
        Ok(workspace)
    }

    /// Admits a reviewed Experience and returns its newly persisted record.
    pub fn admit(&self, draft: ExperienceDraft, review: Review) -> io::Result<Experience> {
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
        };

        // A reader must only see a complete record, even if the write is interrupted.
        let mut pending = tempfile::NamedTempFile::new_in(&self.experiences)?;
        serde_json::to_writer(pending.as_file_mut(), &experience)?;
        pending.as_file().sync_all()?;
        pending
            .persist_noclobber(self.experience_path(experience.id))
            .map_err(|error| error.error)?;
        if let Err(error) = self.refresh_retrieval_summary(&experience) {
            fs::remove_file(self.experience_path(experience.id))?;
            return Err(error);
        }
        Ok(experience)
    }

    /// Returns the current record for an Experience, or no record if the identity is unknown.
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
}

fn valid_tag(tag: &str) -> bool {
    tag.starts_with(char::is_alphanumeric)
        && tag.ends_with(char::is_alphanumeric)
        && tag
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_'))
}
