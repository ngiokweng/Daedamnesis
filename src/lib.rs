//! Local application service for the Daedamnesis knowledge workspace.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod applicability;
mod atomic_json;
mod bundle;
mod conflict;
mod experience;
mod feedback;
pub mod gui;
mod historical;
mod identity;
mod interchange;
mod maintenance;
pub mod registry;
mod replay;
mod retrieval;
mod state;

pub use applicability::ReviewedSplit;
pub use bundle::*;
pub use conflict::*;
pub use experience::*;
pub use feedback::*;
pub use historical::*;
pub use identity::*;
pub use maintenance::*;
pub use registry::{
    RegisteredWorkspace, RegistryError, RegistryListing, WorkspaceContext, WorkspaceRegistry,
};
pub use replay::{IdentifiedOutcome, RequestConflict};
pub use retrieval::*;
pub use state::*;

/// Opens a local store for reviewed Experiences and independently versioned Bundle metadata.
///
/// Operations serialize across threads and local processes sharing the canonical workspace
/// root. Each operation holds an exclusive operating-system lock through validation and
/// publication, including derived writes and recovery on open. The lock releases on return
/// or process exit. Reopen after a failed write to recover interrupted derived updates.
pub struct Workspace {
    root: PathBuf,
}

// Domain operations can call one another only within this already guarded session.
// A fresh file handle per session also serializes independent handles in one process.
struct WorkspaceSession {
    experiences: PathBuf,
    _lock: fs::File,
}

impl WorkspaceSession {
    pub(crate) fn admit(&self, draft: ExperienceDraft, review: Review) -> io::Result<Experience> {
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
        if draft.content.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Experience content must not be blank",
            ));
        }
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

    pub(crate) fn read(&self, id: ExperienceId) -> io::Result<Option<Experience>> {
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
        // Invalidate before publication so an interrupted legacy write cannot leave a
        // token authorizing edits against content that has already changed.
        if self.read(experience.id)?.as_ref() != Some(experience) {
            self.rotate_state_token(experience.id)?;
        }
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

impl Workspace {
    /// Initializes a workspace at the given path, preserving existing records.
    pub fn initialize(path: impl AsRef<Path>) -> io::Result<Self> {
        fs::create_dir_all(path.as_ref())?;
        Self::connect(path.as_ref(), true)
    }

    /// Opens an initialized workspace and recovers interrupted derived updates under its lock.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::connect(path.as_ref(), false)
    }

    fn connect(path: &Path, initialize: bool) -> io::Result<Self> {
        let workspace = Self {
            root: path.canonicalize()?,
        };
        let session = WorkspaceSession::lock(&workspace.root)?;
        if initialize {
            fs::create_dir_all(&session.experiences)?;
        }
        session.recover()?;
        Ok(workspace)
    }

    fn session(&self) -> io::Result<WorkspaceSession> {
        let session = WorkspaceSession::lock(&self.root)?;
        session.recover_identified()?;
        Ok(session)
    }

    /// Admits a reviewed Experience and returns its newly persisted record.
    pub fn admit(&self, draft: ExperienceDraft, review: Review) -> io::Result<Experience> {
        self.session()?.admit(draft, review)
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
        self.session()?.read(id)
    }
}

impl WorkspaceSession {
    fn lock(root: &Path) -> io::Result<Self> {
        // This stable file stays outside directories replaced by import. Never unlink it:
        // locking different underlying files would let two writers enter concurrently.
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(".workspace.lock"))?;
        lock.lock()?;
        Ok(Self {
            experiences: root.join("experiences"),
            _lock: lock,
        })
    }

    fn recover(&self) -> io::Result<()> {
        if !fs::metadata(&self.experiences)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "workspace Experiences path must be a directory",
            ));
        }
        self.recover_identified()?;
        self.recover_derived()
    }

    fn recover_derived(&self) -> io::Result<()> {
        self.initialize_feedback()?;
        self.initialize_retrieval_index()
    }
}
