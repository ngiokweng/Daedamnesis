//! Explicit-workspace adapters for independent review of retained report diagnostics.

use super::{knowledge_error, registry_error};
use crate::*;
use axum::{
    Json, Router,
    extract::{Path, State},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::{io, sync::Arc};

pub(super) fn routes() -> Router<Arc<WorkspaceRegistry>> {
    Router::new()
        .route(
            "/api/workspaces/{name}/reports/{id}/interpretations",
            post(interpret),
        )
        .route("/api/workspaces/{name}/feedback/{id}", get(diagnostics))
        .route("/api/workspaces/{name}/feedback/{id}/triage", post(triage))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InterpretationInput {
    request_id: String,
    reviewer: String,
    interpretation: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TriageInput {
    request_id: String,
    triage: FeedbackTriage,
}

async fn interpret(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<InterpretationInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = (|| {
        let id = ReportId::parse_str(&id).map_err(|_| invalid("invalid Agent Report identity"))?;
        let Json(input) = input.map_err(|e| invalid(e.body_text()))?;
        Workspace::open(&context.path)?.interpret_report(
            &input.request_id,
            id,
            ReportInterpretationDraft {
                reviewer: input.reviewer,
                interpretation: input.interpretation,
            },
        )
    })();
    match result {
        Ok(value) => {
            Json(json!({"ok":true,"workspace":context.path,"result":value})).into_response()
        }
        Err(e) => knowledge_error(&context.path, e),
    }
}

async fn triage(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<TriageInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = (|| {
        let id = FeedbackId::parse_str(&id).map_err(|_| invalid("invalid Feedback identity"))?;
        let Json(input) = input.map_err(|e| invalid(e.body_text()))?;
        Workspace::open(&context.path)?.triage_feedback_identified(
            &input.request_id,
            id,
            input.triage,
        )
    })();
    match result {
        Ok(value) => {
            Json(json!({"ok":true,"workspace":context.path,"result":value})).into_response()
        }
        Err(e) => knowledge_error(&context.path, e),
    }
}

async fn diagnostics(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = (|| {
        let id = FeedbackId::parse_str(&id).map_err(|_| invalid("invalid Feedback identity"))?;
        Workspace::open(&context.path)?
            .feedback_diagnostics(id)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Feedback not found"))
    })();
    match result {
        Ok(value) => {
            Json(json!({"ok":true,"workspace":context.path,"result":value})).into_response()
        }
        Err(e) => knowledge_error(&context.path, e),
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
