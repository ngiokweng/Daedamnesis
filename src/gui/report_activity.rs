//! Workspace-scoped polling adapter; each request rereads the shared durable core.

use super::{knowledge_error, registry_error};
use crate::{ExperienceId, ReportQuery, ReportStatus, Workspace, WorkspaceRegistry};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::json;
use std::{io, sync::Arc};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LiveQuery {
    agent: Option<String>,
    task: Option<String>,
    session: Option<String>,
    status: Option<ReportStatus>,
    experience_id: Option<ExperienceId>,
    statistics_group: Option<crate::StatisticsGroupId>,
    offset: usize,
    page_size: Option<usize>,
    cursor: Option<u64>,
}

pub(super) fn routes() -> Router<Arc<WorkspaceRegistry>> {
    Router::new().route("/api/workspaces/{name}/reports/live", get(poll))
}

async fn poll(
    State(registry): State<Arc<WorkspaceRegistry>>,
    Path(name): Path<String>,
    query: Result<Query<LiveQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let context = match registry.open(&name) {
        Ok(c) => c,
        Err(e) => return registry_error(e),
    };
    let result = query
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.body_text()))
        .and_then(|Query(query)| {
            Workspace::open(&context.path)?.poll_reports(
                ReportQuery {
                    agent: query.agent,
                    task: query.task,
                    session: query.session,
                    status: query.status,
                    experience_id: query.experience_id,
                    statistics_group: query.statistics_group,
                    offset: query.offset,
                    page_size: query.page_size.unwrap_or(25),
                },
                query.cursor,
            )
        });
    match result {
        Ok(page) => Json(json!({"ok":true,"workspace":context.path,"result":page})).into_response(),
        Err(e) => knowledge_error(&context.path, e),
    }
}
