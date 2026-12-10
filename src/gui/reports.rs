//! Explicit-workspace HTTP adapter for retained Agent Reports and their derived metrics.
use super::{knowledge_error, registry_error};
use crate::{ExperienceId, ReportId, ReportOutcome, ReportQuery, Workspace, WorkspaceRegistry};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::json;
use std::{io, sync::Arc};

pub(super) fn routes() -> Router<Arc<WorkspaceRegistry>> {
    Router::new()
        .route("/api/workspaces/{name}/reports", get(list))
        .route("/api/workspaces/{name}/reports/{id}", get(detail))
        .route(
            "/api/workspaces/{name}/reports/{id}/complete",
            post(complete),
        )
        .route(
            "/api/workspaces/{name}/reports/{id}/corrections",
            post(correct),
        )
        .route(
            "/api/workspaces/{name}/experiences/{id}/report-metrics",
            get(metrics),
        )
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CompletionInput {
    request_id: String,
    outcome: ReportOutcome,
    feedback: Option<crate::FailureFeedbackDraft>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CorrectionInput {
    request_id: String,
    agent: String,
    reason: String,
    outcome: ReportOutcome,
    feedback: Option<crate::FailureFeedbackDraft>,
}

async fn correct(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<CorrectionInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = (|| {
        let id = ReportId::parse_str(&id).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "invalid Agent Report identity")
        })?;
        let Json(input) =
            input.map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.body_text()))?;
        Workspace::open(&context.path)?.correct_report(
            &input.request_id,
            id,
            crate::ReportCorrectionDraft {
                agent: input.agent,
                reason: input.reason,
                outcome: input.outcome,
                feedback: input.feedback,
            },
        )
    })();
    match result {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(e) => knowledge_error(&context.path, e),
    }
}

#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct DetailQuery {
    cursor: Option<u64>,
}

async fn complete(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    input: Result<Json<CompletionInput>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = (|| {
        let id = ReportId::parse_str(&id).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "invalid Agent Report identity")
        })?;
        let Json(input) =
            input.map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.body_text()))?;
        let workspace = Workspace::open(&context.path)?;
        match (input.outcome, input.feedback) {
            (ReportOutcome::Failure, Some(feedback)) => {
                workspace.complete_failed_report(&input.request_id, id, feedback)
            }
            (ReportOutcome::Failure, None) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Failure requires feedback",
            )),
            (_, Some(_)) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "feedback is only accepted for Failure",
            )),
            (_, None) => workspace.complete_report(&input.request_id, id, input.outcome),
        }
    })();
    match result {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(e) => knowledge_error(&context.path, e),
    }
}

async fn metrics(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = ExperienceId::parse_str(&id)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid Experience identity"))
        .and_then(|id| Workspace::open(&context.path)?.read_report_metrics(id))
        .and_then(|metrics| {
            metrics.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Experience not found"))
        });
    match result {
        Ok(result) => {
            Json(json!({"ok":true,"workspace":context.path,"result":result})).into_response()
        }
        Err(e) => knowledge_error(&context.path, e),
    }
}
async fn list(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path(name): Path<String>,
    query: Result<Query<ReportQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = query
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.body_text()))
        .and_then(|Query(query)| Workspace::open(&context.path)?.list_reports(query));
    match result {
        Ok(page) => Json(json!({"ok":true,"workspace":context.path,"result":page})).into_response(),
        Err(e) => knowledge_error(&context.path, e),
    }
}
async fn detail(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path((name, id)): Path<(String, String)>,
    query: Result<Query<DetailQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = ReportId::parse_str(&id)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid Agent Report identity"))
        .and_then(|id| {
            let Query(query) =
                query.map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.body_text()))?;
            Workspace::open(&context.path)?.read_report_at_cursor(id, query.cursor)
        })
        .and_then(|r| {
            r.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Agent Report not found"))
        });
    match result {
        Ok(record) => {
            Json(json!({"ok":true,"workspace":context.path,"result":record})).into_response()
        }
        Err(e) => knowledge_error(&context.path, e),
    }
}
