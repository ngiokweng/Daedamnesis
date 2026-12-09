//! Installs embedded agent skills independently of the knowledge workspace.

use std::fs;
use std::path::{Path, PathBuf};

use super::*;

// Embed the maintained sources so a distributed ddm binary needs no repository checkout.
const FILES: &[(&str, &[u8])] = &[
    (
        "daedamnesis-extract/SKILL.md",
        include_bytes!("../../skills/daedamnesis-extract/SKILL.md"),
    ),
    (
        "daedamnesis-extract/agents/openai.yaml",
        include_bytes!("../../skills/daedamnesis-extract/agents/openai.yaml"),
    ),
    (
        "daedamnesis-extract/references/extraction-standard.md",
        include_bytes!("../../skills/daedamnesis-extract/references/extraction-standard.md"),
    ),
    (
        "daedamnesis-extract/references/maintenance-and-bundles.md",
        include_bytes!("../../skills/daedamnesis-extract/references/maintenance-and-bundles.md"),
    ),
    (
        "daedamnesis-use/SKILL.md",
        include_bytes!("../../skills/daedamnesis-use/SKILL.md"),
    ),
    (
        "daedamnesis-use/agents/openai.yaml",
        include_bytes!("../../skills/daedamnesis-use/agents/openai.yaml"),
    ),
];

/// Installation scope and explicit permission to replace differing bundled files.
pub(super) struct Install {
    global: bool,
    force: bool,
}

impl Install {
    /// Parses an install subcommand with exactly one scope and optional replacement.
    pub(super) fn parse(arguments: &[OsString]) -> Result<Self, CliError> {
        if arguments.first().and_then(|argument| argument.to_str()) != Some("install") {
            return Err(CliError::invalid(
                "expected skill install (--project | --global) [--force]",
            ));
        }
        let mut global = None;
        let mut force = false;
        for argument in &arguments[1..] {
            match argument.to_str() {
                Some("--project" | "--global") if global.is_none() => {
                    global = Some(argument == "--global");
                }
                Some("--force") if !force => force = true,
                _ => {
                    return Err(CliError::invalid(
                        "expected exactly one of --project or --global, and optional --force",
                    ));
                }
            }
        }
        Ok(Self {
            global: global.ok_or_else(|| CliError::invalid("choose --project or --global"))?,
            force,
        })
    }

    /// Installs the embedded files and returns their destination and change counts.
    pub(super) fn execute(&self) -> Result<Value, CliError> {
        let base = if self.global {
            #[cfg(windows)]
            let variable = "USERPROFILE";
            #[cfg(not(windows))]
            let variable = "HOME";
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .ok_or_else(|| {
                    CliError::invalid(format!(
                        "{variable} must identify an absolute home directory for --global"
                    ))
                })?
        } else {
            std::env::current_dir().map_err(persistence)?
        };
        let base = base.canonicalize().map_err(persistence)?;
        let directory = base.join(".agents").join("skills");
        let mut pending = Vec::new();

        // Check every destination before writing, so a conflict in either skill leaves both intact.
        for &(relative, content) in FILES {
            let destination = directory.join(relative);
            check_destination(&base, &destination)?;
            match fs::read(&destination) {
                Ok(existing) if existing == content => {}
                Ok(_) if !self.force => {
                    return Err(CliError {
                        code: "already_exists",
                        exit: 7,
                        message: format!(
                            "{} differs from the bundled skill; use --force to replace bundled files",
                            destination.display()
                        ),
                    });
                }
                Ok(_) => pending.push((destination, content, true)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    pending.push((destination, content, false));
                }
                Err(error) => return Err(persistence(error)),
            }
        }

        for (destination, content, replace) in &pending {
            let parent = destination.parent().unwrap();
            fs::create_dir_all(parent).map_err(persistence)?;
            let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(persistence)?;
            temporary.write_all(content).map_err(persistence)?;
            temporary.as_file().sync_all().map_err(persistence)?;
            let publication = if *replace {
                temporary.persist(destination)
            } else {
                temporary.persist_noclobber(destination)
            };
            publication.map_err(|error| persistence(error.error))?;
        }

        Ok(json!({
            "scope": if self.global { "global" } else { "project" },
            "directory": directory,
            "skills": ["daedamnesis-extract", "daedamnesis-use"],
            "written_files": pending.len(),
            "unchanged_files": FILES.len() - pending.len()
        }))
    }
}

fn check_destination(base: &Path, destination: &Path) -> Result<(), CliError> {
    let mut path = base.to_path_buf();
    for component in destination.strip_prefix(base).unwrap().components() {
        path.push(component);
        match fs::symlink_metadata(&path) {
            Ok(metadata) => {
                let valid = if path == destination {
                    metadata.is_file()
                } else {
                    metadata.is_dir()
                };
                if metadata.file_type().is_symlink() || !valid {
                    return Err(CliError::invalid(format!(
                        "{} must be a regular {} and cannot be a symbolic link",
                        path.display(),
                        if path == destination {
                            "file"
                        } else {
                            "directory"
                        }
                    )));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => break,
            Err(error) => return Err(persistence(error)),
        }
    }
    Ok(())
}

fn persistence(error: io::Error) -> CliError {
    CliError {
        code: "persistence_error",
        message: error.to_string(),
        exit: 1,
    }
}

/// Adds installation syntax, destinations, and conflict behavior to the CLI schema.
pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().push(json!({
        "usage": "skill install (--project | --global) [--force]",
        "description": "Install both embedded Daedamnesis skills, including references and agent metadata. No workspace or stdin is required; --workspace is rejected.",
        "result": {"scope": "project or global", "directory": "absolute skills directory", "skills": ["daedamnesis-extract", "daedamnesis-use"], "written_files": "created or replaced file count", "unchanged_files": "identical file count"}
    }));
    help["skill_installation"] = json!({
        "project": "Current working directory/.agents/skills; does not search for a repository root.",
        "global": "User home/.agents/skills; USERPROFILE on Windows, HOME elsewhere. Independent of the knowledge workspace and CODEX_HOME.",
        "conflicts": "Identical files are skipped. Differing bundled files fail with already_exists (exit 7) before any writes unless --force is supplied. Force replaces only bundled files; extra files and other skills are preserved. Symbolic links and unexpected file types are rejected even with --force.",
        "failures": "Each file is published atomically. An I/O failure may leave a partial installation; rerun the same command to complete it.",
        "workspace": null
    });
}
