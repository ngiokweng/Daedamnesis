//! Persistent per-user workspace registration and selection, independent of project directories.

use super::*;

/// A registry operation that does not depend on the active knowledge workspace.
pub(super) enum Command {
    Add { name: String, path: PathBuf },
    Remove(String),
    Use(String),
    List,
    Current,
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

    /// Delegates registry behavior to the same service used by the HTTP adapter.
    pub(super) fn execute(&self) -> Result<Value, CliError> {
        let registry = daedamnesis::WorkspaceRegistry::for_user().map_err(CliError::from)?;
        let result = match self {
            Self::Add { name, path } => registry.add(name, path),
            Self::Remove(name) => registry.remove(name),
            Self::Use(name) => registry.select(name),
            Self::List => registry.list(),
            Self::Current => {
                let listing = registry.list().map_err(CliError::from)?;
                let (path, source) = match std::env::var_os("DAEDAMNESIS_WORKSPACE") {
                    Some(path) if path.is_empty() => {
                        return Err(CliError::invalid(
                            "DAEDAMNESIS_WORKSPACE must be a nonempty path",
                        ));
                    }
                    Some(path) => (PathBuf::from(path), "environment"),
                    None => match listing.workspaces.iter().find(|workspace| workspace.current) {
                        Some(workspace) => (workspace.path.clone(), "selected"),
                        None => (user_data_directory()?.join("workspace"), "default"),
                    },
                };
                let path = if path.is_absolute() {
                    path
                } else {
                    std::env::current_dir().map_err(CliError::mutation)?.join(path)
                };
                return Ok(json!({"current": listing.current, "path": path.canonicalize().unwrap_or(path), "source": source}));
            }
        }.map_err(CliError::from)?;
        Ok(serde_json::to_value(result).expect("registry listing is serializable"))
    }
}
fn name(value: &std::ffi::OsStr) -> Result<String, CliError> {
    daedamnesis::registry::validate_name(
        value
            .to_str()
            .ok_or_else(|| CliError::invalid("workspace NAME must be UTF-8"))?,
    )
    .map_err(CliError::from)
}
/// Reads the CLI saved path independently of override precedence.
pub(super) fn selected() -> Result<Option<PathBuf>, CliError> {
    daedamnesis::WorkspaceRegistry::for_user()
        .and_then(|registry| registry.selected())
        .map_err(CliError::from)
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
