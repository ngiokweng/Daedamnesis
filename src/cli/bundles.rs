//! Bundle command adaptation; publication, validation and reference guards belong to Workspace.

use std::io;

use daedamnesis::{
    BundleDraft, BundleId, BundleReference, IdentifiedOutcome, RequestConflict, Workspace,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::CliError;

pub(super) enum Operation {
    Create(CreateInput),
    Publish(PublishInput),
    Read(ReferenceInput),
    Delete(DeleteInput),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateInput {
    #[serde(default)]
    request_id: Option<String>,
    #[serde(flatten)]
    draft: BundleDraft,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PublishInput {
    id: BundleId,
    #[serde(flatten)]
    draft: BundleDraft,
    #[serde(default)]
    request_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReferenceInput {
    id: BundleId,
    version: String,
}

impl ReferenceInput {
    fn reference(&self) -> BundleReference {
        BundleReference {
            id: self.id,
            version: self.version.clone(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeleteInput {
    #[serde(default)]
    request_id: Option<String>,
    #[serde(flatten)]
    reference: ReferenceInput,
}

fn input<T: serde::de::DeserializeOwned>(operation: &str) -> Result<T, CliError> {
    serde_json::from_reader(io::stdin().lock()).map_err(|error| {
        CliError::invalid(format!(
            "bundle {operation} requires JSON on stdin: {error}"
        ))
    })
}

fn failure(error: io::Error) -> CliError {
    let (code, exit) = match error.kind() {
        io::ErrorKind::InvalidInput => ("invalid_input", 2),
        io::ErrorKind::NotFound => ("not_found", 3),
        io::ErrorKind::AlreadyExists
            if error
                .get_ref()
                .is_some_and(|cause| cause.is::<RequestConflict>()) =>
        {
            ("request_conflict", 5)
        }
        io::ErrorKind::AlreadyExists => ("already_exists", 7),
        _ => ("persistence_error", 1),
    };
    CliError {
        code,
        exit,
        message: error.to_string(),
    }
}

fn fresh<T>(value: T) -> IdentifiedOutcome<T> {
    IdentifiedOutcome {
        value,
        replayed: false,
    }
}

impl Operation {
    pub(super) fn parse(command: &str) -> Result<Self, CliError> {
        match command {
            "create" => input(command).map(Self::Create),
            "publish" => input(command).map(Self::Publish),
            "read" => input(command).map(Self::Read),
            "delete" => input(command).map(Self::Delete),
            _ => Err(CliError::invalid(
                "expected bundle create, publish, read, or delete; use --help",
            )),
        }
    }

    pub(super) fn execute(&self, workspace: &Workspace) -> Result<Value, CliError> {
        match self {
            Self::Create(input) => {
                let result = match &input.request_id {
                    Some(id) => workspace.create_bundle_identified(id, input.draft.clone()),
                    None => workspace.create_bundle(input.draft.clone()).map(fresh),
                }
                .map_err(failure)?;
                Ok(json!({"bundle": result.value, "replayed": result.replayed}))
            }
            Self::Publish(input) => {
                let result = match &input.request_id {
                    Some(request_id) => workspace.publish_bundle_version_identified(
                        request_id,
                        input.id,
                        input.draft.clone(),
                    ),
                    None => workspace
                        .publish_bundle_version(input.id, input.draft.clone())
                        .map(fresh),
                }
                .map_err(failure)?;
                Ok(json!({"bundle": result.value, "replayed": result.replayed}))
            }
            Self::Read(input) => {
                let bundle = workspace
                    .read_bundle(&input.reference())
                    .map_err(failure)?
                    .ok_or_else(|| CliError {
                        code: "not_found",
                        exit: 3,
                        message: "Bundle version does not exist".into(),
                    })?;
                Ok(json!({"bundle": bundle}))
            }
            Self::Delete(input) => {
                let reference = input.reference.reference();
                let result = match &input.request_id {
                    Some(id) => workspace.delete_bundle_version_identified(id, &reference),
                    None => workspace.delete_bundle_version(&reference).map(fresh),
                }
                .map_err(failure)?;
                Ok(json!({"deletion": result.value, "replayed": result.replayed}))
            }
        }
    }
}

pub(super) fn help() -> Value {
    json!({
        "commands": ["bundle create", "bundle publish", "bundle read", "bundle delete"],
        "input": "Each command reads one JSON object from stdin. Unknown top-level fields and invalid facet values are rejected.",
        "create": {"description": "Create an independent identity and its first immutable version. Identity remains available after deleting its last version.", "input": {"request_id":"optional exact nonblank string", "name":"Import inspection", "version":"1.0", "usage_contract":{"instructions":"Locate and run inspect.py externally with INPUT; interpret JSON output."}, "environment":[{"name":"Python", "requirement":">=3.12"}], "compatibility":{"platform":"linux"}}},
        "publish": "Same metadata as create, plus id: Bundle UUID. Identity must exist. Exact versions are immutable and case-sensitive. Publication never changes Experience pins.",
        "read": {"input":{"id":"Bundle UUID", "version":"exact version"}, "result":{"bundle":"complete published metadata including Usage Contract, environment and compatibility"}},
        "delete": {"input":{"request_id":"optional exact nonblank string", "id":"Bundle UUID", "version":"exact version"}, "result":{"deletion":{"status":"deleted | not_found | referenced", "experience_ids":"present for referenced: protecting Experience UUIDs"}, "replayed":"original outcome is returned for an identical identified retry"}},
        "validation": "name and Usage Contract instructions must not be blank; declared environment entries need nonblank name and requirement. version is 1..128 ASCII bytes, alphanumeric at both ends, with only letters, digits, '.', '-', '_' or '+' inside. compatibility uses the facets values in help; absent facets impose no restriction.",
        "protection": "Current Experience pins, retained revisions/snapshots, Feedback and immutable Retrieval Traces prevent deletion. Referenced and missing outcomes are successful guarded outcomes; inspect deletion.status.",
        "retries": "create, publish and delete accept request_id, scoped to this workspace across all mutation commands. Identical operation and complete typed input returns the original result with replayed=true, even after later deletion/publication or reference changes. Different operation or input fails request_conflict. Without request_id each invocation is new. An I/O error may follow durable commit: retry the same identifier and input to resolve uncertainty.",
        "boundary": "Only metadata is managed. Package storage, runtime adapters and execution belong to external tools."
    })
}
