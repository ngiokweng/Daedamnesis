//! Portable archive transport; knowledge validation stays in Workspace.

use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportInput {
    request_id: String,
    archive: Value,
}

impl ImportInput {
    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        let bytes = serde_json::to_vec(&self.archive)
            .map_err(|error| CliError::invalid(error.to_string()))?;
        let result = workspace
            .import_identified(&self.request_id, &bytes)
            .map_err(|error| {
                let (code, exit) = match error.kind() {
                    io::ErrorKind::AlreadyExists => ("request_conflict", 5),
                    io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => {
                        ("invalid_input", 2)
                    }
                    _ => ("persistence_error", 1),
                };
                CliError {
                    code,
                    exit,
                    message: error.to_string(),
                }
            })?;
        Ok(json!({"status": "imported", "replayed": result.replayed}))
    }
}

pub(super) fn export(path: &std::path::Path) -> ExitCode {
    let result = Workspace::open(path)
        .map_err(|error| CliError {
            code: "invalid_workspace",
            message: error.to_string(),
            exit: 4,
        })
        .and_then(|workspace| {
            workspace.export().map_err(|error| CliError {
                code: "persistence_error",
                message: error.to_string(),
                exit: 1,
            })
        });
    let selected = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let (diagnostic, exit) = match result {
        Ok(bytes) => {
            if let Err(error) = io::stdout().lock().write_all(&bytes) {
                (
                    json!({"ok":false, "workspace":selected, "error":{"code":"persistence_error", "message":error.to_string()}}),
                    1,
                )
            } else {
                (
                    json!({"ok":true, "workspace":selected, "result":{"status":"exported"}}),
                    0,
                )
            }
        }
        Err(error) => (
            json!({"ok":false, "workspace":selected, "error":{"code":error.code, "message":error.message}}),
            error.exit,
        ),
    };
    let mut diagnostic_output = io::stderr().lock();
    if serde_json::to_writer(&mut diagnostic_output, &diagnostic).is_err()
        || writeln!(diagnostic_output).is_err()
    {
        return ExitCode::FAILURE;
    }
    ExitCode::from(exit)
}

pub(super) fn extend_help(help: &mut Value) {
    help["commands"].as_array_mut().unwrap().extend([
        json!({"usage":"export", "description":"Write only portable archive JSON bytes to stdout. Success metadata and errors are JSON on stderr; redirect stdout to back up the archive."}),
        json!({"usage":"import", "description":"Merge archive JSON from stdin after complete graph validation. The target must be initialized. Import preserves identical records and rejects conflicting identities.", "input":{"request_id":"required exact nonblank workspace-local retry identifier", "archive":"complete JSON object emitted by export"}, "result":{"status":"imported", "replayed":"whether this is an identical committed retry"}}),
    ]);
    help["interchange"] = json!({
        "versions":[1,2],
        "archive":"Experiences and bounded history, Bundle identities/versions/pins, Feedback/Triage, immutable original Retrieval Traces and conflicts. Bundle payloads remain external. Caches, request ledgers and state tokens are local and excluded.",
        "validation":"The complete combined graph is validated before committing any records. Identical records are retained; different content with an existing identity is rejected without publication. Derived lexical and Feedback metadata are rebuilt.",
        "retries":"Import requires request_id. Retry the same archive and identifier after a lost response or persistence error; committed effects recover before another operation. Replay returns original success even after later edits. A new request_id permits another compatible import. Local state tokens survive identical import; incoming new identities receive local tokens. Foreign retry ledgers and token authority are rejected as unknown archive fields.",
        "streams":"export is the stream exception: stdout contains only archive JSON; diagnostics and workspace selection go to stderr as JSON. Import and other commands use the standard stdout response envelope. Export failure leaves stdout empty unless writing the output stream itself fails."
    });
}
