//! Thin HTTP contracts for reviewed admission and explicit Experience editing.

use std::{io, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, State},
    response::{IntoResponse, Response},
    routing::post,
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    Applicability, BundleReference, ExperienceDraft, ExperienceEdit, ExperienceId,
    ExperienceStateToken, Review, Workspace, WorkspaceRegistry,
};

pub(super) fn routes() -> Router<Arc<WorkspaceRegistry>> {
    Router::new()
        .route("/api/workspaces/{name}/experiences", post(admit))
        .route("/api/workspaces/{name}/experiences/{id}/edit", post(edit))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdmissionInput {
    request_id: String,
    title: String,
    content: String,
    applicability: Applicability,
    tags: Vec<String>,
    bundle_references: Vec<BundleReference>,
    review: Review,
}

async fn admit(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path(name): Path<String>,
    input: Result<Json<AdmissionInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(context) => context,
        Err(error) => return super::registry_error(error),
    };
    let result = (|| {
        let Json(input) = input
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error.body_text()))?;
        Workspace::open(&context.path)?.admit_with_references_identified(
            &input.request_id,
            ExperienceDraft {
                title: input.title,
                content: input.content,
                applicability: input.applicability,
                tags: input.tags,
            },
            input.review,
            input.bundle_references,
        )
    })();
    match result {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(error) => super::knowledge_error(&context.path, error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditInput {
    request_id: String,
    expected_state: ExperienceStateToken,
    edit: ExperienceEdit,
}

async fn edit(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<EditInput>, axum::extract::rejection::JsonRejection>,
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
        Workspace::open(&context.path)?.update_experience_identified(
            &input.request_id,
            id,
            input.expected_state,
            input.edit,
        )
    })();
    match result {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(error) => super::knowledge_error(&context.path, error),
    }
}
