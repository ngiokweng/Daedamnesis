//! Read-only Bundle inspection and exact pin maintenance through Workspace.

use crate::{
    BundleReference, ExperienceId, ExperienceStateToken, RevisionContext, Workspace,
    WorkspaceRegistry,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::{io, sync::Arc};

/// Composes read-only catalog and reasoned pin routes for the selected workspace.
pub(super) fn routes() -> Router<Arc<WorkspaceRegistry>> {
    Router::new()
        .route("/api/workspaces/{name}/bundles", get(list))
        .route(
            "/api/workspaces/{name}/experiences/{id}/pins",
            post(save_pins),
        )
}

async fn list(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path(name): Path<String>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(context) => context,
        Err(error) => return super::registry_error(error),
    };
    match Workspace::open(&context.path).and_then(|workspace| workspace.list_bundle_versions()) {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(error) => super::knowledge_error(&context.path, error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinsInput {
    request_id: String,
    expected_state: ExperienceStateToken,
    references: Vec<BundleReference>,
    context: RevisionContext,
}

async fn save_pins(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<PinsInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(context) => context,
        Err(error) => return super::registry_error(error),
    };
    let result = (|| {
        let Json(input) = input
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.body_text()))?;
        let id = ExperienceId::parse_str(&id).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "invalid Experience identity")
        })?;
        Workspace::open(&context.path)?.set_bundle_references_identified(
            &input.request_id,
            id,
            input.expected_state,
            input.references,
            input.context,
        )
    })();
    match result {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(error) => super::knowledge_error(&context.path, error),
    }
}
