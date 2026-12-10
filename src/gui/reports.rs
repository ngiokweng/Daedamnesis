//! Explicit-workspace HTTP read adapter for retained Agent Reports.
use super::{knowledge_error, registry_error};
use crate::{ReportId, ReportQuery, Workspace, WorkspaceRegistry};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;
use std::{io, sync::Arc};

pub(super) fn routes() -> Router<Arc<WorkspaceRegistry>> {
    Router::new()
        .route("/api/workspaces/{name}/reports", get(list))
        .route("/api/workspaces/{name}/reports/{id}", get(detail))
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
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = ReportId::parse_str(&id)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid Agent Report identity"))
        .and_then(|id| Workspace::open(&context.path)?.read_report(id))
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
