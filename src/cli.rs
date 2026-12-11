//! Command parsing and JSON adaptation for the Workspace application service.

mod applicability;
mod conflict;
mod deletion;
mod feedback;
mod historical;
mod interchange;
mod pins;
mod reports;
mod skills;
mod workspaces;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use daedamnesis::{
    AnalysisDomain, AnalysisStage, Applicability, ArtifactFormat, CoreFacets,
    DEFAULT_RETRIEVAL_RESULTS, ExperienceDraft, ExperienceId, ExperienceStateToken,
    KeywordRetrievalQuery, Platform, RetrievalQuery, Review, ReviewSource, Toolchain, Workspace,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

mod bundles;
mod lifecycle;

struct Request {
    path: PathBuf,
    operation: Operation,
}

/// Selects the JSON source and tracks whether the command accepts structured input.
struct RequestInput {
    file: Option<PathBuf>,
    consumed: bool,
}

impl RequestInput {
    fn read<T: DeserializeOwned>(&mut self, command: &str) -> Result<T, CliError> {
        self.consumed = true;
        match &self.file {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|error| {
                    CliError::invalid(format!(
                        "could not read --request-file {} as UTF-8: {error}",
                        path.display()
                    ))
                })?;
                // Windows UTF-8 writers may prepend a BOM; the JSON payload is unchanged.
                let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
                serde_json::from_str(text).map_err(|error| {
                    CliError::invalid(format!(
                        "{command} requires JSON from --request-file {}: {error}",
                        path.display()
                    ))
                })
            }
            None => serde_json::from_reader(io::stdin().lock()).map_err(|error| {
                CliError::invalid(format!("{command} requires JSON on stdin: {error}"))
            }),
        }
    }
}

enum Operation {
    Help,
    JsonHelp,
    Gui { port: u16, open_browser: bool },
    InstallSkills(skills::Install),
    Workspace(workspaces::Command),
    Export,
    Import(interchange::ImportInput),
    Bundle(bundles::Operation),
    Lifecycle(lifecycle::Operation),
    Initialize,
    Open,
    Read(ExperienceId),
    Admit(AdmissionInput),
    Retrieve(RetrievalInput),
    FullRead(historical::Input),
    Feedback(feedback::Command),
    Applicability(applicability::Command),
    DeclareConflict(conflict::Declaration),
    UpdateContent(ContentUpdateInput),
    SetBundlePins(pins::Input),
    DeleteExperience(deletion::Input),
    Report(reports::Command),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContentUpdateInput {
    request_id: String,
    experience_id: ExperienceId,
    expected_state: ExperienceStateToken,
    content: String,
    change: daedamnesis::ContentChange,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdmissionInput {
    title: String,
    #[serde(default)]
    request_id: Option<String>,
    content: String,
    applicability: Applicability,
    tags: Vec<String>,
    review: Review,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetrievalInput {
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    facets: CoreFacets,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    context: Vec<String>,
    #[serde(default = "default_result_limit")]
    max_results: usize,
}

fn default_result_limit() -> usize {
    DEFAULT_RETRIEVAL_RESULTS
}

struct CliError {
    code: &'static str,
    message: String,
    exit: u8,
}

impl CliError {
    fn mutation(error: io::Error) -> Self {
        let (code, exit) = match error.kind() {
            io::ErrorKind::WouldBlock => ("stale_state", 6),
            io::ErrorKind::AlreadyExists => ("request_conflict", 5),
            io::ErrorKind::NotFound => ("not_found", 3),
            io::ErrorKind::InvalidInput => ("invalid_input", 2),
            _ => ("persistence_error", 1),
        };
        Self {
            code,
            exit,
            message: error.to_string(),
        }
    }

    fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: "invalid_input",
            message: message.into(),
            exit: 2,
        }
    }
}

impl Request {
    fn parse(arguments: Vec<OsString>) -> Result<Self, CliError> {
        let mut path = None;
        let mut input = RequestInput {
            file: None,
            consumed: false,
        };
        let mut positional = Vec::new();
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            if argument == "--workspace" {
                if path.is_some() {
                    return Err(CliError::invalid("--workspace may be supplied only once"));
                }
                path = Some(
                    arguments
                        .next()
                        .filter(|value| !value.is_empty())
                        .ok_or_else(|| CliError::invalid("--workspace requires a nonempty path"))?,
                );
            } else if argument == "--request-file" {
                if input.file.is_some() {
                    return Err(CliError::invalid(
                        "--request-file may be supplied only once",
                    ));
                }
                input.file = Some(PathBuf::from(
                    arguments
                        .next()
                        .filter(|value| !value.is_empty())
                        .ok_or_else(|| {
                            CliError::invalid("--request-file requires a nonempty path")
                        })?,
                ));
            } else {
                positional.push(argument);
            }
        }
        let command = positional.first().and_then(|value| value.to_str());
        let operation = match (command, positional.len()) {
            (Some("help" | "--help" | "-h"), 1) => Operation::Help,
            (Some("help" | "--help" | "-h"), 2) if positional[1].to_str() == Some("--json") => {
                Operation::JsonHelp
            }
            (Some("skill"), _) => {
                Operation::InstallSkills(skills::Install::parse(&positional[1..])?)
            }
            (Some("gui"), _) => {
                let mut port = 0;
                let mut open_browser = true;
                let mut args = positional[1..].iter();
                while let Some(arg) = args.next() {
                    match arg.to_str() {
                        Some("--no-open") => open_browser = false,
                        Some("--port") => {
                            port = args
                                .next()
                                .and_then(|x| x.to_str())
                                .and_then(|x| x.parse().ok())
                                .ok_or_else(|| {
                                    CliError::invalid("gui --port requires a port in 0..65535")
                                })?
                        }
                        _ => {
                            return Err(CliError::invalid(
                                "expected gui [--no-open] [--port PORT]",
                            ));
                        }
                    }
                }
                if path.is_some() {
                    return Err(CliError::invalid(
                        "gui uses the workspace chooser and does not accept --workspace",
                    ));
                }
                Operation::Gui { port, open_browser }
            }
            (Some("workspace"), _) => {
                Operation::Workspace(workspaces::Command::parse(&positional[1..])?)
            }
            (Some("bundle"), 2) => Operation::Bundle(bundles::Operation::parse(
                positional[1]
                    .to_str()
                    .ok_or_else(|| CliError::invalid("invalid bundle command"))?,
                &mut input,
            )?),
            (
                Some(
                    command @ ("lifecycle" | "history" | "revision" | "snapshot"
                    | "recover-snapshot"),
                ),
                1,
            ) => Operation::Lifecycle(lifecycle::Operation::parse(command, &mut input)?),
            (Some("report"), _) => {
                Operation::Report(reports::Command::parse(&positional[1..], &mut input)?)
            }
            (Some("init"), 1) => Operation::Initialize,
            (Some("full-read"), 1) => Operation::FullRead(input.read("full-read")?),
            (Some("set-bundle-pins"), 1) => {
                Operation::SetBundlePins(input.read("set-bundle-pins")?)
            }
            (Some("delete-experience"), 1) => {
                Operation::DeleteExperience(input.read("delete-experience")?)
            }
            (Some("open"), 1) => Operation::Open,
            (Some("declare-conflict"), 1) => {
                Operation::DeclareConflict(input.read("declare-conflict")?)
            }
            (Some("export"), 1) => Operation::Export,
            (Some("import"), 1) => Operation::Import(input.read("import")?),
            (Some("feedback"), _) => {
                Operation::Feedback(feedback::parse(&positional[1..], &mut input)?)
            }
            (Some(command @ ("narrow-applicability" | "split-experience")), 1) => {
                Operation::Applicability(applicability::parse(command, &mut input)?)
            }
            (Some("update-content"), 1) => Operation::UpdateContent(input.read("update-content")?),
            (Some("admit"), 1) => Operation::Admit(input.read("admit")?),
            (Some("retrieve"), 1) => Operation::Retrieve(input.read("retrieve")?),
            (Some("read"), 2) => {
                let id = positional[1]
                    .to_str()
                    .and_then(|value| ExperienceId::parse_str(value).ok())
                    .ok_or_else(|| CliError::invalid("read requires a valid Experience UUID"))?;
                Operation::Read(id)
            }
            _ => {
                return Err(CliError::invalid(
                    "expected init, open, admit, retrieve, full-read, update-content, narrow-applicability, split-experience, declare-conflict, set-bundle-pins, delete-experience, read EXPERIENCE_ID, lifecycle, history, revision, snapshot, recover-snapshot, feedback, bundle, export, import, workspace or skill; use --help for command details",
                ));
            }
        };
        if input.file.is_some() && !input.consumed {
            return Err(CliError::invalid(
                "--request-file is only supported for commands that accept JSON input",
            ));
        }
        if matches!(
            operation,
            Operation::Help
                | Operation::JsonHelp
                | Operation::InstallSkills(_)
                | Operation::Workspace(_)
                | Operation::Gui { .. }
        ) {
            if matches!(operation, Operation::Workspace(_)) && path.is_some() {
                return Err(CliError::invalid(
                    "workspace commands manage the per-user registry and do not accept --workspace; use workspace add NAME PATH or workspace use NAME",
                ));
            }
            if matches!(operation, Operation::InstallSkills(_)) && path.is_some() {
                return Err(CliError::invalid(
                    "skill install does not use --workspace; --project selects the current directory",
                ));
            }
            return Ok(Self {
                path: PathBuf::new(),
                operation,
            });
        }
        let path = match path {
            Some(path) => PathBuf::from(path),
            None => default_workspace()?,
        };
        let path = if path.is_absolute() {
            path
        } else {
            std::env::current_dir()
                .map_err(|error| CliError::invalid(error.to_string()))?
                .join(path)
        };
        Ok(Self { path, operation })
    }

    fn execute(&self) -> Result<Value, CliError> {
        if matches!(self.operation, Operation::JsonHelp) {
            return Ok(help());
        }
        if let Operation::InstallSkills(install) = &self.operation {
            return install.execute();
        }
        if let Operation::Workspace(command) = &self.operation {
            return command.execute();
        }
        let workspace = match &self.operation {
            Operation::Initialize => Workspace::initialize(&self.path),
            _ => Workspace::open(&self.path),
        }
        .map_err(|error| CliError {
            code: "invalid_workspace",
            message: error.to_string(),
            exit: 4,
        })?;
        match &self.operation {
            Operation::Help
            | Operation::JsonHelp
            | Operation::InstallSkills(_)
            | Operation::Workspace(_)
            | Operation::Gui { .. } => unreachable!(),
            Operation::Export => unreachable!("export uses the archive output stream"),
            Operation::Import(input) => input.execute(&workspace),
            Operation::Bundle(operation) => operation.execute(&workspace),
            Operation::Lifecycle(operation) => operation.execute(&workspace),
            Operation::Initialize | Operation::Open => Ok(json!({"status": "ready"})),
            Operation::Feedback(command) => command.execute(&workspace),
            Operation::Report(command) => command.execute(&workspace),
            Operation::FullRead(input) => input.execute(&workspace),
            Operation::SetBundlePins(input) => input.execute(&workspace),
            Operation::DeleteExperience(input) => input.execute(&workspace),
            Operation::Applicability(command) => command.execute(&workspace),
            Operation::DeclareConflict(command) => command.execute(&workspace),
            Operation::UpdateContent(input) => {
                let outcome = workspace
                    .update_content_identified(
                        &input.request_id,
                        input.experience_id,
                        input.expected_state.clone(),
                        input.content.clone(),
                        input.change.clone(),
                    )
                    .map_err(CliError::mutation)?;
                Ok(json!({"experience": outcome.value.experience,
                    "state_token": outcome.value.state_token, "replayed": outcome.replayed}))
            }
            Operation::Admit(input) => {
                let draft = ExperienceDraft {
                    title: input.title.clone(),
                    content: input.content.clone(),
                    applicability: input.applicability.clone(),
                    tags: input.tags.clone(),
                };
                let outcome = match &input.request_id {
                    Some(id) => workspace.admit_identified(id, draft, input.review.clone()),
                    None => workspace.admit(draft, input.review.clone()).map(|value| {
                        daedamnesis::IdentifiedOutcome {
                            value,
                            replayed: false,
                        }
                    }),
                }
                .map_err(|error| CliError {
                    code: if error.kind() == io::ErrorKind::AlreadyExists {
                        "request_conflict"
                    } else if error.kind() == io::ErrorKind::InvalidInput {
                        "invalid_input"
                    } else {
                        "persistence_error"
                    },
                    message: error.to_string(),
                    exit: if error.kind() == io::ErrorKind::AlreadyExists {
                        5
                    } else if error.kind() == io::ErrorKind::InvalidInput {
                        2
                    } else {
                        1
                    },
                })?;
                Ok(json!({"experience": outcome.value, "replayed": outcome.replayed}))
            }
            Operation::Retrieve(input) => {
                let result = workspace
                    .retrieve_keywords(KeywordRetrievalQuery {
                        keywords: input.keywords.clone(),
                        context: RetrievalQuery {
                            facets: input.facets.clone(),
                            tags: input.tags.clone(),
                            context: input.context.clone(),
                            max_results: input.max_results,
                        },
                    })
                    .map_err(|error| CliError {
                        code: if error.kind() == io::ErrorKind::InvalidInput {
                            "invalid_input"
                        } else {
                            "persistence_error"
                        },
                        exit: if error.kind() == io::ErrorKind::InvalidInput {
                            2
                        } else {
                            1
                        },
                        message: error.to_string(),
                    })?;
                Ok(json!(result))
            }
            Operation::Read(id) => {
                let experience = workspace
                    .read_current(*id)
                    .map_err(|error| CliError {
                        code: "persistence_error",
                        message: error.to_string(),
                        exit: 1,
                    })?
                    .ok_or_else(|| CliError {
                        code: "not_found",
                        message: format!("Experience {id} does not exist"),
                        exit: 3,
                    })?;
                Ok(json!(experience))
            }
        }
    }
}

fn help() -> Value {
    let mut help = json!({
        "usage": "ddm [--workspace PATH] [--request-file PATH] COMMAND",
        "commands": [
            {"usage": "gui [--no-open] [--port PORT]", "description": "Start the local browser GUI. Choose a registered workspace in each window independently; CLI saved selection is unchanged. Port defaults to an available loopback port. --no-open prints the URL without opening a browser."},
            {"usage": "init", "description": "Initialize or reopen a Workspace, preserving existing records.", "result": {"status": "ready"}},
            {"usage": "admit", "description": "Admit externally reviewed knowledge from JSON on stdin; return the persisted Experience and stable UUID. Optional request_id makes retries safe.", "input": {"request_id": "optional exact nonblank request string", "title": "recognizable title", "content": "method or conclusion", "applicability": {"facets": {}, "conditions": []}, "tags": ["build-provenance"], "review": "human"}, "result": {"experience": "complete original admitted Experience JSON record", "replayed": "true for an identical committed retry; false for a new admission"}},
            {"usage": "retrieve", "description": "Retrieve bounded ranked summaries from a JSON query on stdin. Empty matches succeed. Full original results persist in trace_id.", "input": {"keywords": ["imports", "dll"], "facets": {}, "tags": [], "context": [], "max_results": DEFAULT_RETRIEVAL_RESULTS}, "result": {"results": "summaries with experience_id, excerpt, applicability, lifecycle, factors and bounded conflicts", "trace_id": "immutable Retrieval Trace UUID"}},
            {"usage": "open", "description": "Open an existing initialized Workspace.", "result": {"status": "ready"}},
            {"usage": "read EXPERIENCE_ID", "description": "Read the current persisted Experience by UUID, including retired Experiences.", "result": {"experience": "complete Experience JSON record", "state_token": "opaque workspace-local current-state precondition"}},
            {"usage": "full-read", "description": "Read the original complete retrieved result using trace_id and experience_id JSON on stdin; current status is separate. See historical_reads for input, output and errors."},
            {"usage": "update-content", "description": "Edit content from JSON on stdin using a current read's token and a required request identifier.", "input": {"request_id": "exact nonblank request string", "experience_id": "Experience UUID", "expected_state": "state_token copied from current read", "content": "replacement content", "change": {"meaningful_revision": {"reason": "why the meaningful change is needed", "summary": "what changed", "triggering_feedback": null}}}, "result": {"experience": "original updated Experience", "state_token": "original resulting token", "replayed": "whether this is a committed retry"}},
            {"usage": "lifecycle | history | revision | snapshot | recover-snapshot", "description": "Reasoned lifecycle transitions and bounded history inspection/recovery from JSON on stdin; see lifecycle_history for full input shapes and retry semantics."},
            {"usage": "bundle create|publish|read|delete", "description": "Manage independent immutable Bundle metadata with JSON on stdin; see bundles for input shapes and reference-aware deletion outcomes."},
            {"usage": "help", "description": "Discover commands and serialized values; --help and -h are aliases."}
        ],
        "bundles": bundles::help(),
        "historical_reads": historical::help(),
        "lifecycle_history": lifecycle::help(),
        "input": "Structured commands describe their JSON input below; other commands take arguments as shown. Read one JSON object through EOF from stdin by default, or directly from --request-file PATH. Commands never prompt. Admission requires title, content, applicability, tags and review. Review is human or {trusted_automation: {pipeline: nonempty name}} after actual external review; unreviewed is rejected.",
        "request_file": {
            "usage": "--request-file PATH may appear before or after the command, once, for any command that accepts JSON input. Paths are relative to the current directory unless absolute. Other commands reject this option.",
            "encoding": "Strict UTF-8 with an optional leading UTF-8 BOM. Invalid bytes are rejected, never replaced or decoded using a locale encoding.",
            "source": "Reads the file directly without reading stdin, avoiding shell pipeline transcoding. Existing stdin input remains available when this option is omitted.",
            "errors": "Missing, unreadable, invalid UTF-8 or malformed JSON request files fail with invalid_input (exit 2) before opening a workspace or executing the operation.",
            "example": "ddm --request-file request.json set-bundle-pins"
        },
        "content_updates": "update-content requires request_id, experience_id, expected_state and nonblank content. Copy expected_state from a current read's state_token. Explicit change is required: textual_correction for wording-only edits without new history, or {meaningful_revision: {reason, summary, triggering_feedback}}. Meaningful revisions require reason and summary of 1..1024 bytes and optional triggering_feedback (null or a confirmed/reclassified Feedback UUID belonging to this Experience). Actual meaningful body or free-text condition changes start a fresh statistics_group; structured Applicability facets and changed Bundle pin sets always start a fresh group. Title, tags, textual corrections, lifecycle and no-op pin changes preserve it. Recovery starts a fresh group only when body, conditions, facets or pins differ. Exact content identity remains independent. History retains 8 revisions and 2 stable snapshots. Stale requests fail with stale_state; reread and reconsider with a new request_id. Tokens detect wording changes and edits that restore prior text. Identical retries return the original result and token with replayed=true even after later edits. Changing any input, including expected_state, with the same request_id fails with request_conflict. A historical or replayed token need not describe current state.",
        "retrieval": {"default_max_results": DEFAULT_RETRIEVAL_RESULTS, "maximum_max_results": 100, "excerpt_characters": 240, "conflicts_per_result": 5, "normalization": "Unicode lowercase; split on non-alphanumeric characters (including hyphens/underscores). Distinct query terms match substrings of tag/content tokens; any matching term suffices. Empty keywords use structured filters only.", "aliases": {"library": ["dll", "lib", "libs", "libraries", "so"], "windows": ["win32", "win64"], "mac": ["osx", "macos"]}, "ranking": "Active before Deprecated; matched keyword count, tag evidence, explicit facets, Bundle compatibility, current-group latest effective Agent Report successes, fewer failures, stable identity. Retired, known conflicts in facets or pinned Bundles, unmet conditions and missing exact required tags are excluded. Pending, Cancelled and Inconclusive are neutral. Feedback never adds ranking evidence. Ranking factors expose report_evidence {statistics_group, success, failure}, independently of Feedback diagnostic tallies. No percentage is a usefulness claim.", "bounds": "Omitted max_results defaults to 5; explicit zero returns no results and preserves evidence. More than 100 is invalid. Keywords are separate from exact required tags and confirmed context."},
        "output": {"success": {"ok": true, "workspace": "absolute resolved workspace path; null for help, skill installation and workspace management", "result": {}}, "failure": {"ok": false, "workspace": "absolute selected path, or null when selection failed or no workspace is used", "error": {"code": "machine-readable error code", "message": "actionable description"}}},
        "workspace_selection": "--workspace PATH takes precedence over DAEDAMNESIS_WORKSPACE, then the workspace selected by workspace use NAME. Otherwise use %LOCALAPPDATA%/daedamnesis/workspace on Windows (fallback %USERPROFILE%/AppData/Local), or $XDG_DATA_HOME/daedamnesis/workspace on other platforms (fallback $HOME/.local/share). The registry is workspaces.json beside that default workspace. The selection is shared across projects and persists across processes; init is explicit.",
        "values": {
            "facets": {
                "domain": [AnalysisDomain::Executable, AnalysisDomain::Firmware, AnalysisDomain::Protocol],
                "platform": [Platform::Android, Platform::Linux, Platform::MacOs, Platform::Windows, Platform::BareMetal],
                "format": [ArtifactFormat::Apk, ArtifactFormat::Elf, ArtifactFormat::MachO, ArtifactFormat::Pe, ArtifactFormat::Raw],
                "toolchain": [Toolchain::Disassembler, Toolchain::Decompiler, Toolchain::Debugger],
                "stage": [AnalysisStage::Triage, AnalysisStage::StaticAnalysis, AnalysisStage::DynamicAnalysis]
            },
            "review_source": [ReviewSource::Human, ReviewSource::TrustedAutomation { pipeline: "nonempty pipeline name".into() }]
        },
        "review_policy": "Admission requires an explicitly reviewed originating analysis, by a human or named trusted automation. Review declarations describe external review; Daedamnesis does not perform it.",
        "identified_writes": "Supply optional request_id in admit JSON. Identifiers are exact nonblank strings scoped to the selected workspace. Retry the same operation and complete input with the same identifier after a lost response or persistence error: the original committed Experience is returned with replayed=true, even after later edits. Different operation or payload with that identifier fails as request_conflict. Use different identifiers for intentionally distinct admissions with identical content. Omit request_id to perform a new admission each time. Once committed, interrupted effects recover before later operations; an error can mean the decision committed. Local retry identities remain local and are not exported with knowledge.",
        "exit_status": {"0": "success", "1": "persistence_error", "2": "invalid_input", "3": "not_found", "4": "invalid_workspace", "5": "request_conflict", "6": "stale_state", "7": "already_exists"}
    });
    reports::extend_help(&mut help);
    feedback::extend_help(&mut help);
    interchange::extend_help(&mut help);
    applicability::extend_help(&mut help);
    pins::extend_help(&mut help);
    deletion::extend_help(&mut help);
    conflict::extend_help(&mut help);
    skills::extend_help(&mut help);
    workspaces::extend_help(&mut help);
    help
}

fn human_help() -> &'static str {
    r"Usage: ddm [--workspace PATH] [--request-file PATH] COMMAND

Daedamnesis local reverse-engineering knowledge workspace.
Commands accept one JSON object from stdin or --request-file unless noted; responses are JSON.

Workspace:
  init                         Create or reopen a workspace
  open                         Open an existing workspace
  workspace add NAME PATH      Register an initialized workspace; select if none
  workspace list               List registered workspaces and the current name
  workspace use NAME           Persist the selection across commands and projects
  workspace current            Show the effective path and selection source
  workspace remove NAME        Unregister only; preserve all workspace files

Knowledge:
  admit                        Add reviewed knowledge from JSON
  retrieve                     Find ranked Experience summaries from JSON
  read EXPERIENCE_ID           Read the current Experience
  full-read                    Read an original retrieval result from JSON
  update-content               Revise Experience content from JSON
  narrow-applicability         Narrow applicability from JSON
  split-experience             Admit a reviewed split from JSON
  lifecycle                    Change an Experience lifecycle state from JSON
  history                      Inspect revision history from JSON
  revision                     Inspect a revision from JSON
  snapshot                     Inspect a retained snapshot from JSON
  recover-snapshot             Restore a retained snapshot from JSON
  declare-conflict             Record a disagreement between Experiences from JSON
  delete-experience            Permanently delete only unreferenced knowledge from JSON

Agent Reports:
  report selection ID          Read current exact application content identity
  report start                 Register before applying; JSON stdin
  report complete              Complete the original report; JSON stdin
  report correct               Correct a completed report with Agent identity and reason; JSON stdin
  report interpret             Add an independent human interpretation; JSON stdin
  report list                  List paginated reports; JSON stdin
  report read REPORT_ID        Read immutable application evidence
  report metrics EXPERIENCE_ID Read derived lifetime application totals

Feedback:
  feedback submit              Record an observation from JSON
  feedback read FEEDBACK_ID    Read a Feedback report
  feedback diagnostics ID      Read Feedback with its original retrieval evidence
  feedback triage ID           Diagnose a Feedback report from JSON

Bundles and interchange:
  bundle create|publish|read|delete
                               Manage Bundle metadata from JSON
  set-bundle-pins              Replace an Experience's Bundle pins from JSON
  export                       Write a workspace archive to stdout
  import                       Import an archive from JSON

Agent skills (no workspace or stdin required):
  skill install --project      Install both bundled skills in .agents/skills here
  skill install --global       Install both bundled skills in ~/.agents/skills
  --force                      Replace differing bundled files during installation

Options:
  --workspace PATH             Override environment and saved workspace selection
  --request-file PATH          Read JSON directly from a strict UTF-8 file (BOM optional)
  help --json                  Print the complete machine-readable command schema
  gui [--no-open] [--port N]   Open the local browser GUI
  help, --help, -h             Show this help

Workspace selection: --workspace > DAEDAMNESIS_WORKSPACE > saved selection > default.
Workspace management takes arguments only, needs no stdin, and rejects --workspace.
--request-file accepts relative or absolute paths, once, for JSON input commands only.
It replaces stdin and avoids PowerShell pipeline transcoding of non-ASCII text.
Unreadable files, invalid UTF-8 and invalid JSON fail with invalid_input (exit 2).

Examples:
  ddm --workspace .\knowledge init
  ddm workspace add main .\knowledge
  ddm workspace use main
  ddm skill install --project
  ddm admit --request-file request.json
  ddm retrieve --request-file query.json"
}

fn default_workspace() -> Result<PathBuf, CliError> {
    if let Some(path) = std::env::var_os("DAEDAMNESIS_WORKSPACE") {
        return if path.is_empty() {
            Err(CliError::invalid(
                "DAEDAMNESIS_WORKSPACE must be a nonempty path",
            ))
        } else {
            Ok(PathBuf::from(path))
        };
    }
    if let Some(path) = workspaces::selected()? {
        return Ok(path);
    }
    Ok(user_data_directory()?.join("workspace"))
}

fn user_data_directory() -> Result<PathBuf, CliError> {
    daedamnesis::registry::user_data_directory().map_err(CliError::from)
}
impl From<daedamnesis::RegistryError> for CliError {
    fn from(error: daedamnesis::RegistryError) -> Self {
        Self {
            code: error.code,
            message: error.message,
            exit: error.exit,
        }
    }
}

/// Executes one noninteractive request; export reserves stdout for archive bytes.
pub(crate) fn run() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let mut command = arguments.iter();
    let export_requested = loop {
        match command.next() {
            Some(argument) if argument == "--workspace" || argument == "--request-file" => {
                command.next();
            }
            Some(argument) => break argument == "export",
            None => break false,
        }
    };
    let request = Request::parse(arguments);
    if let Ok(request) = &request {
        match &request.operation {
            Operation::Gui { port, open_browser } => {
                return match daedamnesis::gui::run(*port, *open_browser) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => {
                        println!(
                            "{}",
                            json!({"ok": false, "workspace": null, "error": {"code": "gui_error", "message": error.to_string()}})
                        );
                        ExitCode::FAILURE
                    }
                };
            }
            Operation::Help => {
                let mut stdout = io::stdout().lock();
                if writeln!(stdout, "{}", human_help()).is_err() {
                    eprintln!("could not write help output");
                    return ExitCode::FAILURE;
                }
                return ExitCode::SUCCESS;
            }
            Operation::JsonHelp => {
                let response = json!({"ok": true, "workspace": null, "result": help()});
                let mut stdout = io::stdout().lock();
                if serde_json::to_writer(&mut stdout, &response).is_err()
                    || writeln!(stdout).is_err()
                {
                    eprintln!("could not write help output");
                    return ExitCode::FAILURE;
                }
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }
    if let Ok(request) = &request
        && matches!(request.operation, Operation::Export)
    {
        return interchange::export(&request.path);
    }
    let mut path = None;
    let result = request.and_then(|request| {
        let result = request.execute();
        if !matches!(
            request.operation,
            Operation::InstallSkills(_) | Operation::Workspace(_)
        ) {
            path = Some(request.path.canonicalize().unwrap_or(request.path));
        }
        result
    });
    let (response, exit) = match result {
        Ok(result) => (json!({"ok": true, "workspace": path, "result": result}), 0),
        Err(error) => (
            json!({"ok": false, "workspace": path, "error": {"code": error.code, "message": error.message}}),
            error.exit,
        ),
    };
    let mut output: Box<dyn Write> = if export_requested {
        Box::new(io::stderr().lock())
    } else {
        Box::new(io::stdout().lock())
    };
    if serde_json::to_writer(&mut output, &response).is_err() || writeln!(output).is_err() {
        eprintln!("could not write the JSON response");
        return ExitCode::FAILURE;
    }
    ExitCode::from(exit)
}
