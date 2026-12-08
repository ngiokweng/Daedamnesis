//! Durable identified mutation decisions and recovery under the Workspace session lock.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::atomic_json::{self, Publication};
use crate::{Experience, ExperienceDraft, Review, Workspace, WorkspaceSession};

/// The original persisted mutation result and whether this invocation replayed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentifiedOutcome<T> {
    /// Domain result captured by the first committed invocation.
    pub value: T,
    /// True when the identifier already had the same committed operation and input.
    pub replayed: bool,
}

/// A request identifier was reused with a different operation or payload.
///
/// Identified mutations return this cause inside an [`io::Error`] with
/// [`io::ErrorKind::AlreadyExists`]. Inspect [`io::Error::get_ref`] to distinguish
/// request conflicts from other records that already exist without parsing messages.
#[derive(Debug)]
pub struct RequestConflict;

impl fmt::Display for RequestConflict {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "request_id already identifies a different operation or payload; use a new identifier",
        )
    }
}

impl std::error::Error for RequestConflict {}

/// Exact authoritative actions, prepared without publishing any mutation.
/// Replacements and removals roll forward only while the workspace lock excludes later writes.
#[derive(Serialize, Deserialize)]
pub(crate) enum MutationEffect {
    Create { path: PathBuf, value: Value },
    Replace { path: PathBuf, value: Value },
    Remove { path: PathBuf },
    CreateDirectory { path: PathBuf },
}

/// A validated result and fixed after-images; preparation must have no domain effects.
pub(crate) struct PreparedMutation<T> {
    pub(crate) value: T,
    pub(crate) effects: Vec<MutationEffect>,
    pub(crate) dirty: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    operation: String,
    input: Value,
    result: Value,
    effects: Vec<MutationEffect>,
    dirty: Vec<PathBuf>,
    complete: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    requests: BTreeMap<String, Decision>,
}

impl Workspace {
    /// Admits reviewed knowledge once for a workspace-scoped, nonblank request identifier.
    ///
    /// Identical operation/input replays its original result, even after later edits. A
    /// different input for an existing identifier fails with `AlreadyExists`. Identifiers
    /// compare as exact strings and are not filenames. Different identifiers permit identical
    /// content. Once the decision is persisted, recovery finishes its exact effects before
    /// another operation; an I/O error can therefore mean the mutation committed. Retry with
    /// the same identifier and input to resolve an uncertain response.
    pub fn admit_identified(
        &self,
        request_id: &str,
        draft: ExperienceDraft,
        review: Review,
    ) -> io::Result<IdentifiedOutcome<Experience>> {
        let session = self.session()?;
        session.identified(request_id, "admit/v1", &(&draft, &review), || {
            let experience = WorkspaceSession::prepare_experience(draft.clone(), review.clone())?;
            Ok(PreparedMutation {
                effects: vec![MutationEffect::Create {
                    path: PathBuf::from("experiences").join(format!("{}.json", experience.id)),
                    value: serde_json::to_value(&experience)?,
                }],
                dirty: vec![
                    PathBuf::from("retrieval-index").join(format!("{}.dirty", experience.id)),
                ],
                value: experience,
            })
        })
    }
}

impl WorkspaceSession {
    /// Checks replay before running validation/preconditions in a side-effect-free preparer.
    /// IDs, sequences, after-images, and result must all be fixed before returning the plan.
    pub(crate) fn identified<T: Serialize + DeserializeOwned>(
        &self,
        request_id: &str,
        operation: &str,
        input: &impl Serialize,
        prepare: impl FnOnce() -> io::Result<PreparedMutation<T>>,
    ) -> io::Result<IdentifiedOutcome<T>> {
        if request_id.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "request_id must not be blank",
            ));
        }
        let mut journal = self.read_journal()?;
        let input = serde_json::to_value(input)?;
        if let Some(decision) = journal.requests.get(request_id) {
            if decision.operation != operation || decision.input != input {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    RequestConflict,
                ));
            }
            return Ok(IdentifiedOutcome {
                value: serde_json::from_value(decision.result.clone())?,
                replayed: true,
            });
        }
        let plan = prepare()?;
        let decision = Decision {
            operation: operation.into(),
            input,
            result: serde_json::to_value(&plan.value)?,
            effects: plan.effects,
            dirty: plan.dirty,
            complete: false,
        };
        validate_paths(&decision)?;
        journal.requests.insert(request_id.into(), decision);
        // This is the commit decision. No authoritative effect may precede it: recovery
        // must never have to infer whether an admission happened or allocate another ID.
        self.write_journal(&journal)?;
        self.finish_decisions(&mut journal)?;
        Ok(IdentifiedOutcome {
            value: plan.value,
            replayed: false,
        })
    }

    pub(crate) fn recover_identified(&self) -> io::Result<()> {
        self.finish_decisions(&mut self.read_journal()?)
    }

    fn journal_path(&self) -> PathBuf {
        self.experiences
            .parent()
            .unwrap()
            .join(".identified-operations.json")
    }

    fn read_journal(&self) -> io::Result<Journal> {
        match fs::File::open(self.journal_path()) {
            Ok(file) => Ok(serde_json::from_reader(io::BufReader::new(file))?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Journal::default()),
            Err(error) => Err(error),
        }
    }

    fn write_journal(&self, journal: &Journal) -> io::Result<()> {
        atomic_json::write(&self.journal_path(), journal, Publication::Replace)
    }

    fn finish_decisions(&self, journal: &mut Journal) -> io::Result<()> {
        let mut changed = false;
        for decision in journal
            .requests
            .values_mut()
            .filter(|decision| !decision.complete)
        {
            validate_paths(decision)?;
            let root = self.experiences.parent().unwrap();
            for marker in &decision.dirty {
                let path = root.join(marker);
                fs::create_dir_all(path.parent().unwrap())?;
                fs::File::create(path)?.sync_all()?;
            }
            for effect in &decision.effects {
                apply(root, effect)?;
            }
            self.recover_derived()?;
            decision.complete = true;
            decision.effects.clear();
            decision.dirty.clear();
            changed = true;
        }
        if changed {
            self.write_journal(journal)?;
        }
        Ok(())
    }
}

fn validate_paths(decision: &Decision) -> io::Result<()> {
    for path in decision
        .effects
        .iter()
        .map(|effect| match effect {
            MutationEffect::Create { path, .. }
            | MutationEffect::Replace { path, .. }
            | MutationEffect::Remove { path }
            | MutationEffect::CreateDirectory { path } => path,
        })
        .chain(&decision.dirty)
    {
        if path.components().count() < 2
            || path
                .components()
                .any(|component| !matches!(component, Component::Normal(_)))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid mutation record path",
            ));
        }
    }
    Ok(())
}

fn apply(root: &Path, effect: &MutationEffect) -> io::Result<()> {
    match effect {
        MutationEffect::Create { path, value } => {
            let path = root.join(path);
            match fs::File::open(&path) {
                Ok(file) => {
                    let existing: Value = serde_json::from_reader(io::BufReader::new(file))?;
                    if existing != *value {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "committed mutation conflicts with an existing record",
                        ));
                    }
                    Ok(())
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    fs::create_dir_all(path.parent().unwrap())?;
                    atomic_json::write(&path, value, Publication::Create)
                }
                Err(error) => Err(error),
            }
        }
        MutationEffect::Replace { path, value } => {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap())?;
            atomic_json::write(&path, value, Publication::Replace)
        }
        MutationEffect::Remove { path } => match fs::remove_file(root.join(path)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        },
        MutationEffect::CreateDirectory { path } => fs::create_dir_all(root.join(path)),
    }
}
