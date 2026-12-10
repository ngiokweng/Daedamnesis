//! Persistent per-user workspace registration and selection, independent of project directories.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::*;

/// A registry operation that does not depend on the active knowledge workspace.
pub(super) enum Command {
    Add { name: String, path: PathBuf },
    Remove(String),
    Use(String),
    List,
    Current,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    current: Option<String>,
    workspaces: BTreeMap<String, PathBuf>,
}

impl Command {
    /// Parses workspace management arguments without consulting the selected workspace.
    pub(super) fn parse(arguments: &[OsString]) -> Result<Self, CliError> {
        match (
            arguments.first().and_then(|value| value.to_str()),
            arguments.len(),
        ) {
            (Some("list"), 1) => Ok(Self::List),
            (Some("current"), 1) => Ok(Self::Current),
            (Some("add"), 3) if !arguments[2].is_empty() => Ok(Self::Add {
                name: name(&arguments[1])?,
                path: PathBuf::from(&arguments[2]),
            }),
            (Some("remove"), 2) => Ok(Self::Remove(name(&arguments[1])?)),
            (Some("use"), 2) => Ok(Self::Use(name(&arguments[1])?)),
            _ => Err(CliError::invalid(
                "expected workspace add NAME PATH, remove NAME, use NAME, list or current",
            )),
        }
    }

    /// Reads or atomically updates the registry; removal never touches knowledge files.
    pub(super) fn execute(&self) -> Result<Value, CliError> {
        let directory = user_data_directory()?;
        let path = directory.join("workspaces.json");
        let mutation = !matches!(self, Self::List | Self::Current);
        // Hold a stable lock file through read-modify-publish so concurrent commands
        // cannot overwrite registrations made since their initial read.
        let _lock = if mutation {
            fs::create_dir_all(&directory).map_err(persistence)?;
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
        match self {
            Self::Add { name, path } => {
                if registry.workspaces.contains_key(name) {
                    return Err(CliError {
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
                }
            }
            Self::Use(name) => {
                checked_workspace(registry.require(name)?)?;
                registry.current = Some(name.clone());
            }
            Self::List => {}
            Self::Current => {
                let (path, source) = match std::env::var_os("DAEDAMNESIS_WORKSPACE") {
                    Some(path) if path.is_empty() => {
                        return Err(CliError::invalid(
                            "DAEDAMNESIS_WORKSPACE must be a nonempty path",
                        ));
                    }
                    Some(path) => (PathBuf::from(path), "environment"),
                    None => match &registry.current {
                        Some(name) => (registry.require(name)?.clone(), "selected"),
                        None => (directory.join("workspace"), "default"),
                    },
                };
                let path = if path.is_absolute() {
                    path
                } else {
                    std::env::current_dir().map_err(persistence)?.join(path)
                };
                return Ok(json!({
                    "current": registry.current,
                    "path": path.canonicalize().unwrap_or(path),
                    "source": source,
                }));
            }
        }
        if mutation {
            let mut pending = tempfile::NamedTempFile::new_in(&directory).map_err(persistence)?;
            serde_json::to_writer(pending.as_file_mut(), &registry)
                .map_err(|error| persistence(error.into()))?;
            pending.as_file().sync_all().map_err(persistence)?;
            let published = pending
                .persist(&path)
                .map_err(|error| persistence(error.error))?;
            published.sync_all().map_err(persistence)?;
            #[cfg(unix)]
            fs::File::open(&directory)
                .and_then(|file| file.sync_all())
                .map_err(persistence)?;
        }
        Ok(json!({
            "current": registry.current,
            "workspaces": registry.workspaces.iter().map(|(name, path)| json!({
                "name": name, "path": path, "current": registry.current.as_ref() == Some(name),
            })).collect::<Vec<_>>(),
        }))
    }
}

impl Registry {
    fn read(path: &Path) -> Result<Self, CliError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(persistence(error)),
        };
        let registry: Self = serde_json::from_slice(&bytes)
            .map_err(|error| persistence(io::Error::new(io::ErrorKind::InvalidData, error)))?;
        if registry.workspaces.iter().any(|(key, path)| {
            name(OsString::from(key).as_os_str()).is_err() || !path.is_absolute()
        }) || registry
            .current
            .as_ref()
            .is_some_and(|name| !registry.workspaces.contains_key(name))
        {
            return Err(persistence(io::Error::new(
                io::ErrorKind::InvalidData,
                "workspace registry requires valid names, absolute paths and a registered current name",
            )));
        }
        Ok(registry)
    }

    fn require(&self, name: &str) -> Result<&PathBuf, CliError> {
        self.workspaces.get(name).ok_or_else(|| CliError {
            code: "not_found",
            exit: 3,
            message: format!("workspace {name:?} is not registered; use workspace list"),
        })
    }
}

fn name(value: &std::ffi::OsStr) -> Result<String, CliError> {
    value.to_str().filter(|name| {
        !name.is_empty() && !name.starts_with('-')
            && !name.chars().any(|character| character.is_whitespace() || character.is_control())
    }).map(str::to_owned).ok_or_else(|| CliError::invalid(
        "workspace NAME must be nonempty UTF-8 without whitespace or control characters, and cannot start with '-'",
    ))
}

fn checked_workspace(path: &Path) -> Result<PathBuf, CliError> {
    Workspace::open(path)
        .and_then(|_| path.canonicalize())
        .map_err(|error| CliError {
            code: "invalid_workspace",
            exit: 4,
            message: format!(
                "{}: {error}; initialize it with ddm --workspace PATH init",
                path.display()
            ),
        })
}

fn persistence(error: io::Error) -> CliError {
    CliError {
        code: "persistence_error",
        exit: 1,
        message: format!("workspace registry: {error}"),
    }
}

/// Returns the saved workspace path, leaving explicit and environment overrides to the caller.
pub(super) fn selected() -> Result<Option<PathBuf>, CliError> {
    let registry = Registry::read(&user_data_directory()?.join("workspaces.json"))?;
    registry
        .current
        .as_ref()
        .map(|name| registry.require(name).cloned())
        .transpose()
}

/// Adds workspace arguments, results and selection semantics to machine-readable help.
pub(super) fn extend_help(help: &mut Value) {
    let commands = help["commands"].as_array_mut().unwrap();
    for (usage, description) in [
        (
            "workspace add NAME PATH",
            "Register an existing initialized workspace under a unique name. Store its canonical absolute path; select it when there is no current selection. Does not initialize knowledge files.",
        ),
        (
            "workspace list",
            "List registered names, paths and current markers without opening knowledge files.",
        ),
        (
            "workspace use NAME",
            "Validate and persist the selected workspace for subsequent commands across projects and processes.",
        ),
        (
            "workspace current",
            "Show the effective path, source (environment, selected or default) and saved current name. Does not require an initialized workspace.",
        ),
        (
            "workspace remove NAME",
            "Unregister a workspace without deleting files. Removing the current selection clears it and restores default resolution unless the environment overrides it.",
        ),
    ] {
        commands.push(json!({"usage": usage, "description": description}));
    }
    help["workspace_management"] = json!({
        "input": "Arguments only; no stdin or --workspace. Names are nonempty UTF-8, contain no whitespace or control characters, and cannot start with '-'. Paths may be relative to the current directory.",
        "result": {"current": "saved name or null", "workspaces": [{"name": "registered name", "path": "canonical absolute path", "current": "whether this name is selected"}]},
        "current_result": {"current": "saved name or null (may be overridden by environment)", "path": "effective absolute workspace path", "source": "environment | selected | default"},
        "errors": "Duplicate names: already_exists (7). Unknown names: not_found (3). Add/use of uninitialized or unavailable paths: invalid_workspace (4). Unreadable or corrupt registry: persistence_error (1); no silent fallback or overwrite."
    });
}
