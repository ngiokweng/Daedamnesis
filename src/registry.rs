//! Shared per-user registration, path validation and CLI saved selection.

use crate::Workspace;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// An actionable registry error shared by command-line and HTTP adapters.
#[derive(Debug)]
pub struct RegistryError {
    /// Stable machine-readable category.
    pub code: &'static str,
    /// Actionable description of the failure.
    pub message: String,
    /// Existing command-line exit status.
    pub exit: u8,
}
impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for RegistryError {}
impl RegistryError {
    fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_input",
            message: message.into(),
            exit: 2,
        }
    }
}

/// A registered workspace and its CLI saved-selection marker.
#[derive(Serialize)]
pub struct RegisteredWorkspace {
    /// Unique user-provided registry name.
    pub name: String,
    /// Canonical absolute workspace directory.
    pub path: PathBuf,
    /// Whether this is the CLI's saved selection.
    pub current: bool,
}
/// Registered workspaces without opening their knowledge files.
#[derive(Serialize)]
pub struct RegistryListing {
    /// CLI saved name, independently of browser selections.
    pub current: Option<String>,
    /// Registrations ordered by name, including unavailable paths.
    pub workspaces: Vec<RegisteredWorkspace>,
}
/// A validated workspace context, with no change to the CLI selection.
#[derive(Debug, Serialize)]
pub struct WorkspaceContext {
    /// Registry name used to open this workspace.
    pub name: String,
    /// Canonical workspace directory.
    pub path: PathBuf,
}
/// Persistent registry operations shared by adapters; no active GUI workspace is stored here.
pub struct WorkspaceRegistry {
    directory: PathBuf,
}
impl WorkspaceRegistry {
    /// Uses an explicit registry directory, allowing isolated users and tests.
    pub fn at(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }
    /// Resolves the platform's existing per-user registry directory.
    pub fn for_user() -> Result<Self, RegistryError> {
        Ok(Self::at(user_data_directory()?))
    }
    /// Lists registrations even when their directories have moved or become unavailable.
    pub fn list(&self) -> Result<RegistryListing, RegistryError> {
        Command::List.execute(&self.directory)
    }
    /// Registers an initialized workspace; preserves the CLI's first-registration selection behavior.
    pub fn add(
        &self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> Result<RegistryListing, RegistryError> {
        Command::Add {
            name: validate_name(name)?,
            path: path.as_ref().to_owned(),
        }
        .execute(&self.directory)
    }
    /// Initializes a missing or empty absolute directory and registers it without selecting for CLI.
    pub fn initialize_for_gui(
        &self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> Result<WorkspaceContext, RegistryError> {
        let listing = Command::InitializeForGui {
            name: validate_name(name)?,
            path: path.as_ref().to_owned(),
        }
        .execute(&self.directory)?;
        let registered = listing
            .workspaces
            .into_iter()
            .find(|entry| entry.name == name)
            .expect("successful initialization registers the workspace");
        Ok(WorkspaceContext {
            name: registered.name,
            path: registered.path,
        })
    }
    /// Registers an existing initialized absolute directory without changing the CLI selection.
    pub fn register_for_gui(
        &self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> Result<WorkspaceContext, RegistryError> {
        let listing = Command::RegisterForGui {
            name: validate_name(name)?,
            path: path.as_ref().to_owned(),
        }
        .execute(&self.directory)?;
        let registered = listing
            .workspaces
            .into_iter()
            .find(|entry| entry.name == name)
            .expect("successful registration contains the workspace");
        Ok(WorkspaceContext {
            name: registered.name,
            path: registered.path,
        })
    }
    /// Removes only the registration, clearing the saved name only when it was removed.
    pub fn remove(&self, name: &str) -> Result<RegistryListing, RegistryError> {
        Command::Remove(validate_name(name)?).execute(&self.directory)
    }
    /// Removes only a registration, retaining its data and the CLI's saved workspace path.
    pub fn unregister_for_gui(&self, name: &str) -> Result<WorkspaceContext, RegistryError> {
        let (_, removed) = Command::UnregisterForGui(validate_name(name)?)
            .execute_with_context(&self.directory)?;
        Ok(removed.expect("successful unregister returns the removed workspace"))
    }
    /// Validates and saves the CLI selection. Browser navigation must use `open` instead.
    pub fn select(&self, name: &str) -> Result<RegistryListing, RegistryError> {
        Command::Use(validate_name(name)?).execute(&self.directory)
    }
    /// Reads the CLI saved path without applying environment or explicit overrides.
    pub fn selected(&self) -> Result<Option<PathBuf>, RegistryError> {
        let registry = Registry::read(&self.directory.join("workspaces.json"))?;
        if let Some(path) = registry.saved_path {
            return Ok(Some(path));
        }
        registry
            .current
            .as_ref()
            .map(|name| registry.require(name).cloned())
            .transpose()
    }
    /// Opens a named workspace through the application core without saving a selection.
    pub fn open(&self, name: &str) -> Result<WorkspaceContext, RegistryError> {
        self.open_bound(name, None)
    }

    /// Opens a captured registration only if its path matches the optional selected identity.
    pub(crate) fn open_bound(
        &self,
        name: &str,
        expected: Option<&Path>,
    ) -> Result<WorkspaceContext, RegistryError> {
        validate_name(name)?;
        let registry = Registry::read(&self.directory.join("workspaces.json"))?;
        let path = registry.require(name)?;
        // Core open can recover durable decisions. Refuse rebinding before even that operation.
        if expected.is_some_and(|expected| expected != path) {
            return Err(RegistryError {
                code: "workspace_changed",
                exit: 7,
                message: "Workspace registration changed. Choose the workspace again before continuing; your unsaved form is retained.".into(),
            });
        }
        Ok(WorkspaceContext {
            name: name.to_owned(),
            path: checked_workspace(path)?,
        })
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    current: Option<String>,
    // GUI unregister keeps the CLI's original path, including when another
    // workspace is later registered under the same name. Only CLI selection changes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saved_path: Option<PathBuf>,
    workspaces: BTreeMap<String, PathBuf>,
}
impl Registry {
    fn listing(&self) -> RegistryListing {
        RegistryListing {
            current: self.current.clone(),
            workspaces: self
                .workspaces
                .iter()
                .map(|(name, path)| RegisteredWorkspace {
                    name: name.clone(),
                    path: path.clone(),
                    current: self.current.as_ref() == Some(name)
                        && self.saved_path.as_ref().is_none_or(|saved| saved == path),
                })
                .collect(),
        }
    }
}
enum Command {
    Add { name: String, path: PathBuf },
    InitializeForGui { name: String, path: PathBuf },
    RegisterForGui { name: String, path: PathBuf },
    UnregisterForGui(String),
    Remove(String),
    Use(String),
    List,
}
impl Command {
    /// Reads or atomically updates the registry; removal never touches knowledge files.
    fn execute(&self, directory: &Path) -> Result<RegistryListing, RegistryError> {
        self.execute_with_context(directory)
            .map(|(listing, _)| listing)
    }

    fn execute_with_context(
        &self,
        directory: &Path,
    ) -> Result<(RegistryListing, Option<WorkspaceContext>), RegistryError> {
        let path = directory.join("workspaces.json");
        let mutation = !matches!(self, Self::List);
        // Hold a stable lock file through read-modify-publish so concurrent commands
        // cannot overwrite registrations made since their initial read.
        let _lock = if mutation {
            fs::create_dir_all(directory).map_err(persistence)?;
            let lock = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(directory.join(".workspaces.lock"))
                .map_err(persistence)?;
            lock.lock().map_err(persistence)?;
            Some(lock)
        } else {
            None
        };
        let mut registry = Registry::read(&path)?;
        let mut context = None;
        match self {
            Self::UnregisterForGui(name) => {
                let path = registry.require(name)?.clone();
                if registry.current.as_ref() == Some(name) && registry.saved_path.is_none() {
                    registry.saved_path = Some(path.clone());
                }
                registry.workspaces.remove(name);
                context = Some(WorkspaceContext {
                    name: name.clone(),
                    path,
                });
            }
            Self::RegisterForGui { name, path } => {
                if registry.workspaces.contains_key(name) {
                    return Err(RegistryError {
                        code: "already_exists",
                        exit: 7,
                        message: format!("workspace {name:?} is already registered"),
                    });
                }
                if !path.is_absolute() {
                    return Err(RegistryError::invalid(
                        "GUI workspace paths must be absolute",
                    ));
                }
                // Reject uninitialized directories before opening: even the core's
                // recovery lock would otherwise leave a file in a rejected directory.
                if !path.join("experiences").is_dir() {
                    return Err(RegistryError {
                        code: "invalid_workspace",
                        exit: 4,
                        message: format!(
                            "{} is not initialized; initialize a new empty workspace or register an initialized directory",
                            path.display()
                        ),
                    });
                }
                let path = checked_workspace(path)?;
                if registry
                    .workspaces
                    .values()
                    .any(|registered| registered == &path)
                {
                    return Err(RegistryError {
                        code: "already_exists",
                        exit: 7,
                        message: format!("{} is already registered", path.display()),
                    });
                }
                registry.workspaces.insert(name.clone(), path);
            }
            Self::InitializeForGui { name, path } => {
                if registry.workspaces.contains_key(name) {
                    return Err(RegistryError {
                        code: "already_exists",
                        exit: 7,
                        message: format!("workspace {name:?} is already registered"),
                    });
                }
                if !path.is_absolute() {
                    return Err(RegistryError::invalid(
                        "GUI workspace paths must be absolute",
                    ));
                }
                match fs::read_dir(path) {
                    Ok(mut entries) => {
                        if entries.next().transpose().map_err(persistence)?.is_some() {
                            return Err(RegistryError::invalid(
                                "Initialize requires a missing or empty directory; register an existing initialized workspace instead",
                            ));
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(persistence(error)),
                }
                Workspace::initialize(path).map_err(persistence)?;
                registry
                    .workspaces
                    .insert(name.clone(), checked_workspace(path)?);
            }
            Self::Add { name, path } => {
                if registry.workspaces.contains_key(name) {
                    return Err(RegistryError {
                        code: "already_exists",
                        exit: 7,
                        message: format!("workspace {name:?} is already registered"),
                    });
                }
                let path = checked_workspace(path)?;
                registry.workspaces.insert(name.clone(), path);
                if registry.current.is_none() {
                    registry.current = Some(name.clone());
                }
            }
            Self::Remove(name) => {
                registry.require(name)?;
                registry.workspaces.remove(name);
                if registry.current.as_ref() == Some(name) {
                    registry.current = None;
                    registry.saved_path = None;
                }
            }
            Self::Use(name) => {
                checked_workspace(registry.require(name)?)?;
                registry.current = Some(name.clone());
                registry.saved_path = None;
            }
            Self::List => {}
        }
        if mutation {
            let mut pending = tempfile::NamedTempFile::new_in(directory).map_err(persistence)?;
            serde_json::to_writer(pending.as_file_mut(), &registry)
                .map_err(|error| persistence(error.into()))?;
            pending.as_file().sync_all().map_err(persistence)?;
            let published = pending
                .persist(&path)
                .map_err(|error| persistence(error.error))?;
            published.sync_all().map_err(persistence)?;
            #[cfg(unix)]
            fs::File::open(directory)
                .and_then(|file| file.sync_all())
                .map_err(persistence)?;
        }
        Ok((registry.listing(), context))
    }
}
impl Registry {
    fn read(path: &Path) -> Result<Self, RegistryError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(persistence(error)),
        };
        let registry: Self = serde_json::from_slice(&bytes)
            .map_err(|error| persistence(io::Error::new(io::ErrorKind::InvalidData, error)))?;
        if registry
            .workspaces
            .iter()
            .any(|(key, path)| validate_name(key).is_err() || !path.is_absolute())
            || registry.current.as_ref().is_some_and(|name| {
                validate_name(name).is_err()
                    || (!registry.workspaces.contains_key(name) && registry.saved_path.is_none())
            })
            || registry
                .saved_path
                .as_ref()
                .is_some_and(|path| !path.is_absolute() || registry.current.is_none())
        {
            return Err(persistence(io::Error::new(
                io::ErrorKind::InvalidData,
                "workspace registry requires valid names, absolute paths and a registered current name",
            )));
        }
        Ok(registry)
    }

    fn require(&self, name: &str) -> Result<&PathBuf, RegistryError> {
        self.workspaces.get(name).ok_or_else(|| RegistryError {
            code: "not_found",
            exit: 3,
            message: format!("workspace {name:?} is not registered; use workspace list"),
        })
    }
}

/// Validates a registry name without consulting disk.
pub fn validate_name(value: &str) -> Result<String, RegistryError> {
    if !value.is_empty()
        && !value.starts_with('-')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        Ok(value.to_owned())
    } else {
        Err(RegistryError::invalid(
            "workspace NAME must be nonempty UTF-8 without whitespace or control characters, and cannot start with '-'",
        ))
    }
}

fn checked_workspace(path: &Path) -> Result<PathBuf, RegistryError> {
    Workspace::open(path)
        .and_then(|_| path.canonicalize())
        .map_err(|error| RegistryError {
            code: "invalid_workspace",
            exit: 4,
            message: format!(
                "{}: {error}; initialize it with ddm --workspace PATH init",
                path.display()
            ),
        })
}

fn persistence(error: io::Error) -> RegistryError {
    RegistryError {
        code: "persistence_error",
        exit: 1,
        message: format!("workspace registry: {error}"),
    }
}

/// Returns the existing platform-specific per-user data directory.
pub fn user_data_directory() -> Result<PathBuf, RegistryError> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|home| PathBuf::from(home).join("AppData").join("Local"))
        });
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
        });
    let base = base.filter(|path| path.is_absolute()).ok_or_else(|| {
        RegistryError::invalid("cannot resolve per-user data directory; select --workspace PATH")
    })?;
    Ok(base.join("daedamnesis"))
}
